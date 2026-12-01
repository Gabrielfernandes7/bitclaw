//! Processos filhos (scripts, comandos, `cargo check`) e o que acontece com eles quando o BrickBot termina.
//!
//! Cada filho roda num grupo de processos próprio (`process_group(0)`), para que o prazo mate também o
//! que ele iniciou. Só que esse grupo fica fora do alcance do terminal: ao fechar a janela, o SIGHUP
//! não chega até ele. Por isso o BrickBot guarda os grupos vivos e os encerra:
//!
//! - ao sair pelo caminho normal ou por panic (`Guard`, no `main`);
//! - ao receber SIGHUP, SIGINT ou SIGTERM (o tratador mata os grupos e repete o sinal, para o código de saída ficar certo).
//!
//! Não há como cobrir SIGKILL no próprio BrickBot: nenhum processo consegue tratar esse sinal. Nesse caso
//! o prazo continua sendo o limite, e o filho sobra no máximo o tempo que faltava para ele.

use std::sync::atomic::{AtomicU32, Ordering};

// Quantos grupos podem estar vivos ao mesmo tempo. As ferramentas rodam uma de cada vez; sobra folga.
const SLOTS: usize = 32;

/// Grupos vivos, um pid de líder por vaga (0 = vaga livre). Só átomos: o tratador de sinal lê daqui.
pub struct Registry {
    slots: [AtomicU32; SLOTS],
}

impl Default for Registry {
    fn default() -> Self {
        Self::new()
    }
}

impl Registry {
    pub const fn new() -> Self {
        Registry { slots: [const { AtomicU32::new(0) }; SLOTS] }
    }

    /// Guarda o grupo do filho. `false` quando não há vaga: o filho roda, só sem essa proteção.
    pub fn register(&self, pid: u32) -> bool {
        self.slots.iter().any(|slot| slot.compare_exchange(0, pid, Ordering::SeqCst, Ordering::SeqCst).is_ok())
    }

    /// Tira o grupo da lista quando o filho já foi esperado (o pid pode ser reaproveitado depois).
    pub fn unregister(&self, pid: u32) {
        for slot in &self.slots {
            let _ = slot.compare_exchange(pid, 0, Ordering::SeqCst, Ordering::SeqCst);
        }
    }

    /// Encerra todos os grupos registrados e esvazia a lista. Seguro num tratador de sinal.
    pub fn kill_all(&self) {
        for slot in &self.slots {
            let pid = slot.swap(0, Ordering::SeqCst);
            if pid != 0 {
                kill_group(pid);
            }
        }
    }

    #[cfg(test)]
    fn live(&self) -> usize {
        self.slots.iter().filter(|s| s.load(Ordering::SeqCst) != 0).count()
    }
}

static LIVE: Registry = Registry::new();

/// Guarda um filho que está rodando. Ver `Registry::register`.
pub fn register(pid: u32) -> bool {
    LIVE.register(pid)
}

/// Tira um filho que já foi esperado. Ver `Registry::unregister`.
pub fn unregister(pid: u32) {
    LIVE.unregister(pid);
}

/// Encerra todos os filhos vivos agora. Usar antes de trocar o processo (`exec`), que não roda destrutores.
pub fn kill_all() {
    LIVE.kill_all();
}

/// Encerra o grupo de um filho, líder em `pid`. Um grupo que já acabou não faz nada.
#[cfg(unix)]
pub fn kill_group(pid: u32) {
    // SAFETY: `kill` só envia um sinal; o pid negativo atinge o grupo inteiro.
    unsafe { kill(-(pid as i32), SIGKILL) };
}

#[cfg(not(unix))]
pub fn kill_group(_pid: u32) {}

/// Liga os tratadores de sinal e devolve a guarda. Mantenha-a viva durante o `main`.
pub struct Guard;

impl Guard {
    pub fn install() -> Guard {
        #[cfg(unix)]
        for sig in [SIGHUP, SIGINT, SIGTERM] {
            // SAFETY: o tratador só usa átomos e `kill`/`signal`/`raise`, todos seguros num tratador.
            unsafe { signal(sig, on_signal as *const () as usize) };
        }
        Guard
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        LIVE.kill_all();
    }
}

#[cfg(unix)]
extern "C" fn on_signal(sig: i32) {
    LIVE.kill_all();
    // SAFETY: volta ao comportamento padrão e repete o sinal, para o processo sair com o código certo.
    unsafe {
        signal(sig, SIG_DFL);
        raise(sig);
    }
}

#[cfg(unix)]
const SIGHUP: i32 = 1;
#[cfg(unix)]
const SIGINT: i32 = 2;
#[cfg(unix)]
const SIGKILL: i32 = 9;
#[cfg(unix)]
const SIGTERM: i32 = 15;
#[cfg(unix)]
const SIG_DFL: usize = 0;

#[cfg(unix)]
unsafe extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
    fn raise(sig: i32) -> i32;
    fn signal(sig: i32, handler: usize) -> usize;
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::process::{CommandExt, ExitStatusExt};
    use std::process::Command;

    // Usa um registro próprio: o global é compartilhado com os outros testes que rodam processos.
    #[test]
    fn kill_all_ends_a_registered_group_with_its_children() {
        let registry = Registry::new();
        // O `sh` deixa um `sleep` filho; os dois estão no mesmo grupo.
        let mut child = Command::new("sh").args(["-c", "sleep 30 & wait"]).process_group(0).spawn().unwrap();
        let pid = child.id();
        assert!(registry.register(pid));
        assert_eq!(registry.live(), 1);
        registry.kill_all();
        let status = child.wait().unwrap();
        assert_eq!(status.signal(), Some(SIGKILL), "o grupo foi encerrado");
        assert_eq!(registry.live(), 0, "a lista foi esvaziada");
    }

    #[test]
    fn an_unregistered_child_is_not_touched() {
        let registry = Registry::new();
        let mut child = Command::new("sleep").arg("0.3").process_group(0).spawn().unwrap();
        let pid = child.id();
        assert!(registry.register(pid));
        registry.unregister(pid);
        registry.kill_all();
        assert!(child.wait().unwrap().success(), "depois de tirado da lista, o filho termina sozinho");
    }

    // Sem `kill_all` aqui de propósito: os pids são falsos, e um pid 1 viraria `kill(-1)`.
    #[test]
    fn a_full_registry_says_so_instead_of_overflowing() {
        let registry = Registry::new();
        for pid in 1..=SLOTS as u32 {
            assert!(registry.register(pid));
        }
        assert!(!registry.register(9999));
    }
}
