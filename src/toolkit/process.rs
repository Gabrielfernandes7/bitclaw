//! Execução de um processo com prazo. É o único lugar que espera filhos: scripts, comandos, `cargo check`,
//! `py_compile` e o `git clone` das skills passam por aqui.
//!
//! O que este módulo garante, para todos os chamadores:
//! - o processo roda num grupo próprio, e no prazo o grupo inteiro é encerrado (netos incluídos);
//! - o grupo fica registrado em `children` enquanto roda, para ser encerrado se o BrickBot sair;
//! - stdout e stderr são lidos enquanto o processo roda, então um processo que escreve muito não trava
//!   esperando alguém ler (a versão anterior só lia depois, e podia travar até o prazo);
//! - cada fluxo guarda até `cap` bytes; o resto é lido e descartado.

use crate::core::error::Error;
use super::children;
use std::ffi::{OsStr, OsString};
use std::io::{self, Read};
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

// Quanto esperar os leitores depois que o processo termina. Um neto que escapou do grupo pode manter
// o fluxo aberto; passou disso, o que já foi lido é o que vale.
const DRAIN_GRACE: Duration = Duration::from_millis(500);

/// Confinamento de código que o modelo pede para rodar (`run_python`, `run_script`). No macOS, o processo
/// roda no `sandbox-exec` do sistema: sem rede e com escrita só dentro da pasta do projeto. Em outros
/// sistemas não há confinamento, e quem chama avisa isso na prévia.
pub const SANDBOX_EXEC: &str = "/usr/bin/sandbox-exec";

pub fn confinement_available() -> bool {
    cfg!(target_os = "macos") && Path::new(SANDBOX_EXEC).exists()
}

/// Perfil do `sandbox-exec` para a pasta `root`: tudo pode ser lido; a escrita vai só para `root`
/// (e para `/dev/null`); rede é negada.
pub fn profile_for(root: &Path) -> String {
    // Dentro de uma string do perfil, `\` e `"` precisam de escape.
    let quoted = root.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\"");
    format!(
        "(version 1)\n(allow default)\n(deny network*)\n(deny file-write*)\n(allow file-write* (subpath \"{quoted}\"))\n(allow file-write-data (literal \"/dev/null\"))\n"
    )
}

/// Monta o comando `program args…` que roda confinado em `root`, quando o confinamento existe.
/// Sem ele, devolve o comando direto.
pub fn confined(program: &OsStr, args: Vec<OsString>, root: &Path) -> Command {
    if confinement_available() {
        let mut wrapped = Command::new(SANDBOX_EXEC);
        wrapped.arg("-p").arg(profile_for(root)).arg(program).args(args);
        wrapped
    } else {
        let mut direct = Command::new(program);
        direct.args(args);
        direct
    }
}

/// O que um processo produziu, depois de terminado ou encerrado pelo prazo.
pub struct Output {
    pub status: ExitStatus,
    pub timed_out: bool,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

/// Roda `command` com prazo `limit`. `cap` limita o que cada fluxo guarda. `spawn_error` diz, em
/// português, por que o processo não subiu. A `command` chega com argumentos, pasta e ambiente prontos;
/// este módulo define só o grupo, o stdin (nulo) e os fluxos (canalizados).
pub fn run(mut command: Command, limit: Duration, cap: usize, spawn_error: impl FnOnce(&io::Error) -> String) -> Result<Output, Error> {
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command.spawn().map_err(|e| Error::Tool(spawn_error(&e)))?;
    let pid = child.id();
    children::register(pid);
    let stdout = reader(child.stdout.take(), cap);
    let stderr = reader(child.stderr.take(), cap);
    let waited = wait_within(&mut child, pid, limit);
    children::unregister(pid);
    let (status, timed_out) = waited?;
    let grace = Instant::now();
    while !(stdout.finished() && stderr.finished()) && grace.elapsed() < DRAIN_GRACE {
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(Output { status, timed_out, stdout: stdout.bytes(), stderr: stderr.bytes() })
}

// Espera até o prazo. Passou disso, encerra o grupo e o próprio filho, e devolve `timed_out = true`.
fn wait_within(child: &mut Child, pid: u32, limit: Duration) -> Result<(ExitStatus, bool), Error> {
    let started = Instant::now();
    loop {
        match child.try_wait().map_err(|e| Error::Tool(e.to_string()))? {
            Some(status) => return Ok((status, false)),
            None if started.elapsed() >= limit => {
                children::kill_group(pid);
                let _ = child.kill();
                return Ok((child.wait().map_err(|e| Error::Tool(e.to_string()))?, true));
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    }
}

// Leitura de um fluxo numa thread: guarda até `cap` bytes e descarta o resto, drenando até o fim.
struct Reader {
    buffer: Arc<Mutex<Vec<u8>>>,
    handle: JoinHandle<()>,
}

impl Reader {
    fn finished(&self) -> bool {
        self.handle.is_finished()
    }

    fn bytes(&self) -> Vec<u8> {
        self.buffer.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

fn reader<R: Read + Send + 'static>(pipe: Option<R>, cap: usize) -> Reader {
    let buffer = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&buffer);
    let handle = std::thread::spawn(move || {
        let Some(mut pipe) = pipe else { return };
        let mut chunk = [0u8; 4096];
        loop {
            match pipe.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let mut buf = sink.lock().unwrap_or_else(|e| e.into_inner());
                    let room = cap.saturating_sub(buf.len());
                    buf.extend_from_slice(&chunk[..n.min(room)]);
                }
            }
        }
    });
    Reader { buffer, handle }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_chatty_process_does_not_block_until_the_deadline() {
        // Bem mais que o buffer do pipe (64 KB): antes, isso travava até o prazo.
        let mut c = Command::new("sh");
        c.args(["-c", "head -c 300000 /dev/zero"]);
        let out = run(c, Duration::from_secs(10), 1024, |e| e.to_string()).unwrap();
        assert!(!out.timed_out);
        assert!(out.status.success());
        assert_eq!(out.stdout.len(), 1024, "guarda só o limite");
    }

    #[test]
    fn the_deadline_kills_the_whole_group() {
        let mut c = Command::new("sh");
        c.args(["-c", "sleep 30 & wait"]);
        let started = Instant::now();
        let out = run(c, Duration::from_millis(300), 1024, |e| e.to_string()).unwrap();
        assert!(out.timed_out);
        assert!(started.elapsed() < Duration::from_secs(5), "não esperou o neto");
    }

    #[test]
    fn a_missing_program_is_reported_with_the_caller_message() {
        let err = run(Command::new("programa-que-nao-existe-xyz"), Duration::from_secs(1), 64, |_| "não subiu".into()).err().unwrap();
        assert_eq!(err.to_string(), "não subiu");
    }
}
