//! Execução de scripts: `run_script` aplica `chmod u+x` num script do projeto e o roda com prazo,
//! saída limitada e ambiente reduzido.
//!
//! É a única ferramenta que executa código, então pede aprovação sempre: `Approver::approve_run`
//! não é concedido por `--yes`. O script roda com as permissões do usuário, sem isolamento. O que
//! esta ferramenta garante é que o usuário só aprova o que vê e que o processo não fica pendurado.

use crate::core::error::Error;
use super::process;
use crate::core::sandbox::resolve;
use crate::core::tool::{Approver, Outcome, Preview, PreviewLine, Tool, ToolContext, ToolSpec, str_arg, wrap};
use serde_json::{json, Value};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::Path;
use std::time::Duration;

#[cfg(unix)]
use std::process::Command;

// Tempo máximo de um script. Passou disso, o processo e o grupo dele são encerrados.
pub const RUN_TIMEOUT: Duration = Duration::from_secs(60);
// Quanto da saída volta ao modelo (e à conversa). O resto é cortado com um aviso.
const MAX_OUTPUT_BYTES: usize = 6_000;
// Tamanho máximo do script: o usuário precisa conseguir revisá-lo inteiro antes de aprovar.
const MAX_SCRIPT_LINES: usize = 120;
const MAX_SCRIPT_BYTES: u64 = 32 * 1024;
// Variáveis de ambiente que o script herda. O resto (chaves de API, tokens) não passa.
#[cfg(unix)]
const KEPT_ENV: &[&str] = &["PATH", "HOME", "USER", "LANG", "LC_ALL", "TMPDIR"];
// Quanto de cada fluxo o BrickBot guarda na memória; o excedente é lido e descartado.
#[cfg(unix)]
const MAX_CAPTURE_BYTES: usize = 64 * 1024;

pub struct RunScript;

impl Tool for RunScript {
    fn name(&self) -> &'static str {
        "run_script"
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec::new(
            "run_script",
            "Executa um script que JÁ EXISTE no projeto: aplica chmod u+x e o roda com a pasta do projeto como diretório atual. Crie o script antes com create_file, começando por um shebang como #!/bin/bash. O usuário vê o script inteiro e confirma antes de executar. Devolve o código de saída e a saída real (stdout e stderr); o tempo máximo é de 60 s. Chamada exata, com estes nomes: {\"path\": \"scripts/contar.sh\", \"args\": [\".\"]}. Sem argumentos, omita args.",
            json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "Caminho do script, relativo ao projeto"},
                    "args": {"type": "array", "items": {"type": "string"}, "description": "Argumentos opcionais, um texto por item"}
                },
                "required": ["path"]
            }),
        )
    }

    fn run(&self, ctx: &ToolContext, args: &Value) -> Outcome {
        wrap(run_script(ctx.root, args, ctx.approver, RUN_TIMEOUT))
    }
}

pub struct RunPython;

impl Tool for RunPython {
    fn name(&self) -> &'static str {
        "run_python"
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec::new(
            "run_python",
            "Executa um trecho de código Python 3 sem criar arquivo: o código vai direto no argumento 'code' e roda com a pasta do projeto como diretório atual. O usuário vê o código inteiro e confirma antes de executar. Devolve o código de saída e a saída real (stdout e stderr); o tempo máximo é de 60 s. Use print() para mostrar o resultado. Use para contas e conversões em vez de calcular de cabeça; números binários se escrevem 0b1010. Chamada exata, com estes nomes: {\"code\": \"print(bin(0b1111 - 0b1010))\"}.",
            json!({
                "type": "object",
                "properties": {
                    "code": {"type": "string", "description": "Código Python 3 a executar"}
                },
                "required": ["code"]
            }),
        )
    }

    fn run(&self, ctx: &ToolContext, args: &Value) -> Outcome {
        wrap(run_python(ctx.root, args, ctx.approver, RUN_TIMEOUT))
    }
}

fn run_python(root: &Path, args: &Value, approver: &dyn Approver, limit: Duration) -> Result<Outcome, Error> {
    let code = str_arg(args, "code")?;
    if code.trim().is_empty() {
        return Err(Error::Tool("'code' está vazio".into()));
    }
    let total = code.lines().count();
    if total > MAX_SCRIPT_LINES || code.len() as u64 > MAX_SCRIPT_BYTES {
        return Err(Error::Tool(format!("o código tem {total} linhas; o máximo é {MAX_SCRIPT_LINES} linhas e {MAX_SCRIPT_BYTES} bytes para o usuário conseguir revisar. Divida em partes menores")));
    }
    let mut lines = vec![PreviewLine::Context("$ python3 -I -c <código abaixo>".into()), PreviewLine::Context(String::new())];
    lines.extend(code.lines().map(|l| PreviewLine::Context(visible(l))));
    lines.push(PreviewLine::Note(isolation_note("o código")));
    if !approver.approve_run(&Preview::new("executar código Python", lines)) {
        return Ok(Outcome::Refused("usuário recusou a execução; nada foi executado".into()));
    }
    execute_python(root, code, limit)
}

#[cfg(not(unix))]
fn execute_python(_root: &Path, _code: &str, _limit: Duration) -> Result<Outcome, Error> {
    Err(Error::Tool("run_python só funciona em macOS e Linux".into()))
}

#[cfg(unix)]
fn execute_python(root: &Path, code: &str, limit: Duration) -> Result<Outcome, Error> {
    // -I: modo isolado, sem variáveis PYTHON* nem o diretório atual no caminho de importação.
    let args = vec!["-I".into(), "-c".into(), code.into()];
    let command = process::confined(OsStr::new("python3"), args, root);
    run_process(command, root, limit, |e| format!("não consegui executar python3: {e}"))
}

// O que a prévia diz sobre o que o código pode fazer. Com o confinamento, a rede e a escrita fora do projeto
// ficam bloqueadas; sem ele, o código tem as permissões do usuário.
fn isolation_note(what: &str) -> String {
    if process::confinement_available() {
        format!("{what} roda sem rede e só grava dentro do projeto (sandbox do macOS). Confira antes de aceitar.")
    } else {
        format!("{what} roda com as suas permissões, sem isolamento neste sistema: confira antes de aceitar.")
    }
}

// Troca caracteres de controle por `\xNN`: um script não pode esconder texto na prévia com `\r`
// ou sequências de escape do terminal.
pub(super) fn visible(line: &str) -> String {
    line.chars()
        .map(|c| if c.is_control() && c != '\t' { format!("\\x{:02x}", c as u32) } else { c.to_string() })
        .collect()
}

fn run_preview(rel: &str, extra: &[String], content: &str) -> Preview {
    let interpreter = interpreter_for(rel, content);
    let program = match interpreter {
        Some(i) => format!("{i} {rel}"),
        None => format!("./{rel}"),
    };
    let command = if extra.is_empty() { program } else { format!("{program} {}", visible(&extra.join(" "))) };
    let mut lines = Vec::new();
    if interpreter.is_none() {
        lines.push(PreviewLine::Context(format!("$ chmod u+x {rel}")));
    }
    lines.push(PreviewLine::Context(format!("$ {command}")));
    lines.push(PreviewLine::Context(String::new()));
    lines.extend(content.lines().map(|l| PreviewLine::Context(visible(l))));
    lines.push(PreviewLine::Note(isolation_note("o script")));
    Preview::new(format!("executar {rel}"), lines)
}

// Script sem shebang de uma linguagem conhecida: roda com o interpretador da extensão. Sem isso, o sistema
// o entregaria ao `sh`, e um `.py` daria erro de sintaxe de shell (os modelos pequenos esquecem o shebang).
// Com shebang, ele decide.
fn interpreter_for(rel: &str, content: &str) -> Option<&'static str> {
    if content.starts_with("#!") {
        return None;
    }
    match Path::new(rel).extension().and_then(|e| e.to_str()) {
        Some("py") => Some("python3"),
        Some("js" | "mjs") => Some("node"),
        Some("rb") => Some("ruby"),
        Some("sh") => Some("bash"),
        _ => None,
    }
}

// Shebang sugerido pela extensão do script, para o erro dizer a linha exata que falta.
fn shebang_for(rel: &str) -> &'static str {
    match Path::new(rel).extension().and_then(|e| e.to_str()) {
        Some("py") => "#!/usr/bin/env python3",
        Some("js" | "mjs") => "#!/usr/bin/env node",
        Some("rb") => "#!/usr/bin/env ruby",
        _ => "#!/bin/bash",
    }
}

fn run_script(root: &Path, args: &Value, approver: &dyn Approver, limit: Duration) -> Result<Outcome, Error> {
    let rel = str_arg(args, "path")?;
    let extra: Vec<String> = match args.get("args") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(items)) => items
            .iter()
            .map(|v| v.as_str().map(str::to_string).ok_or(Error::Tool("'args' deve ter só textos".into())))
            .collect::<Result<_, _>>()?,
        Some(_) => return Err(Error::Tool("'args' deve ser uma lista de textos".into())),
    };
    let path = resolve(root, rel)?;
    let meta = fs::metadata(&path).map_err(|_| Error::Tool(format!("{rel} não existe: crie o script antes com create_file")))?;
    if !meta.is_file() {
        return Err(Error::Tool(format!("{rel} não é um arquivo")));
    }
    if meta.len() > MAX_SCRIPT_BYTES {
        return Err(Error::Tool(format!("{rel} tem {} bytes; o máximo é {MAX_SCRIPT_BYTES}. Divida em scripts menores", meta.len())));
    }
    let content = fs::read_to_string(&path).map_err(|_| Error::Tool(format!("{rel} não é um arquivo de texto")))?;
    let total = content.lines().count();
    if total > MAX_SCRIPT_LINES {
        return Err(Error::Tool(format!("{rel} tem {total} linhas; o máximo é {MAX_SCRIPT_LINES} para o usuário conseguir revisar. Divida em scripts menores")));
    }

    if !approver.approve_run(&run_preview(rel, &extra, &content)) {
        return Ok(Outcome::Refused("usuário recusou a execução; nada foi executado".into()));
    }
    // O que foi aprovado é o que roda: se o arquivo mudou no meio do caminho, não executa.
    if fs::read_to_string(&path).ok().as_deref() != Some(content.as_str()) {
        return Err(Error::Tool(format!("{rel} mudou depois da aprovação; nada foi executado")));
    }
    execute(root, rel, &path, interpreter_for(rel, &content), &extra, limit)
}

#[cfg(not(unix))]
pub(super) fn run_process(
    _command: std::process::Command,
    _root: &Path,
    _limit: Duration,
    _spawn_error: impl FnOnce(&std::io::Error) -> String,
) -> Result<Outcome, Error> {
    Err(Error::Tool("executar comandos só funciona em macOS e Linux".into()))
}

#[cfg(not(unix))]
fn execute(_root: &Path, _rel: &str, _path: &Path, _interpreter: Option<&str>, _extra: &[String], _limit: Duration) -> Result<Outcome, Error> {
    Err(Error::Tool("run_script só funciona em macOS e Linux".into()))
}

#[cfg(unix)]
fn execute(root: &Path, rel: &str, path: &Path, interpreter: Option<&str>, extra: &[String], limit: Duration) -> Result<Outcome, Error> {
    use std::os::unix::fs::PermissionsExt;

    // Programa e argumentos: pelo interpretador, o arquivo é lido, não executado (sem chmod); sem ele, o
    // próprio arquivo é o programa, com `chmod u+x` só para o dono.
    let (program, mut args): (OsString, Vec<OsString>) = match interpreter {
        Some(program) => (program.into(), vec![path.into()]),
        None => {
            let mut permissions = fs::metadata(path).map_err(|e| Error::Tool(e.to_string()))?.permissions();
            permissions.set_mode(permissions.mode() | 0o100);
            fs::set_permissions(path, permissions).map_err(|e| Error::Tool(format!("não consegui aplicar chmod em {rel}: {e}")))?;
            (path.into(), Vec::new())
        }
    };
    args.extend(extra.iter().map(OsString::from));
    let command = process::confined(&program, args, root);
    run_process(command, root, limit, |e| match e.raw_os_error() {
        // ENOEXEC: sem shebang, o sistema não sabe qual interpretador usar.
        Some(8) => format!("{rel} não pôde ser executado: a primeira linha precisa ser um shebang, como {}", shebang_for(rel)),
        _ if interpreter.is_some() => format!("não consegui executar {rel} com {}: {e}", interpreter.unwrap_or("")),
        _ => format!("não consegui executar {rel}: {e}"),
    })
}

// Roda um processo já montado (programa e argumentos) como o `run_script` roda um script: na pasta do
// projeto, com ambiente reduzido, sem stdin, em grupo próprio, com prazo e saída limitada (ver process.rs).
// `spawn_error` diz, em português, por que o processo não subiu.
#[cfg(unix)]
pub(super) fn run_process(
    mut command: Command,
    root: &Path,
    limit: Duration,
    spawn_error: impl FnOnce(&std::io::Error) -> String,
) -> Result<Outcome, Error> {
    command.current_dir(root).env_clear();
    for key in KEPT_ENV {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    let out = process::run(command, limit, MAX_CAPTURE_BYTES, spawn_error)?;
    let output = join_output(&out.stdout, &out.stderr);
    Ok(match (out.status.code(), out.timed_out) {
        (_, true) => Outcome::Error(Error::Tool(format!("tempo esgotado ({} s): o processo foi interrompido\n{output}", limit.as_secs()))),
        (Some(0), _) => Outcome::Done(format!("código de saída: 0\n{output}")),
        (Some(code), _) => Outcome::Error(Error::Tool(format!("saiu com código {code}\n{output}"))),
        (None, _) => Outcome::Error(Error::Tool(format!("encerrado por um sinal\n{output}"))),
    })
}

// Junta stdout e stderr num texto só, cortado em `MAX_OUTPUT_BYTES`.
fn join_output(stdout: &[u8], stderr: &[u8]) -> String {
    let out = String::from_utf8_lossy(stdout);
    let err = String::from_utf8_lossy(stderr);
    let mut text = out.trim_end().to_string();
    if !err.trim().is_empty() {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str("[stderr]\n");
        text.push_str(err.trim_end());
    }
    if text.is_empty() {
        return "(sem saída)".into();
    }
    if text.len() > MAX_OUTPUT_BYTES {
        let mut cut = MAX_OUTPUT_BYTES;
        while !text.is_char_boundary(cut) {
            cut -= 1;
        }
        let omitted = text.len() - cut;
        text.truncate(cut);
        text.push_str(&format!("\n[saída cortada: {omitted} bytes omitidos; para ler o resto, sed -n 'N,Mp' arquivo com as linhas que faltam]"));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::tool::AutoApprover;
    use std::cell::RefCell;
    use std::time::Instant;

    // Aprova a execução e guarda a prévia que viu.
    struct Yes(RefCell<Option<Preview>>);
    impl Approver for Yes {
        fn approve(&self, _p: &Preview) -> bool {
            true
        }
        fn approve_run(&self, p: &Preview) -> bool {
            *self.0.borrow_mut() = Some(p.clone());
            true
        }
    }

    struct No;
    impl Approver for No {
        fn approve(&self, _p: &Preview) -> bool {
            true
        }
        fn approve_run(&self, _p: &Preview) -> bool {
            false
        }
    }

    fn yes() -> Yes {
        Yes(RefCell::new(None))
    }

    fn project(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("brickbot-run-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir.canonicalize().unwrap()
    }

    fn run(root: &Path, args: Value, approver: &dyn Approver, limit: Duration) -> Outcome {
        wrap(run_script(root, &args, approver, limit))
    }

    fn script(root: &Path, name: &str, body: &str) {
        fs::write(root.join(name), body).unwrap();
    }

    #[test]
    fn it_makes_the_script_executable_runs_it_and_returns_the_real_output() {
        let root = project("ok");
        script(&root, "ola.sh", "#!/bin/bash\necho \"Olá, mundo!\"\n");
        let approver = yes();
        let out = run(&root, json!({"path": "ola.sh"}), &approver, RUN_TIMEOUT);
        assert_eq!(out, Outcome::Done("código de saída: 0\nOlá, mundo!".into()));
        use std::os::unix::fs::PermissionsExt;
        assert_ne!(fs::metadata(root.join("ola.sh")).unwrap().permissions().mode() & 0o100, 0, "chmod u+x aplicado");
        let preview = approver.0.borrow().clone().expect("o usuário viu uma prévia");
        assert_eq!(preview.title, "executar ola.sh");
        assert!(preview.lines.contains(&PreviewLine::Context("echo \"Olá, mundo!\"".into())), "a prévia traz o script");
        assert!(preview.lines.contains(&PreviewLine::Context("$ chmod u+x ola.sh".into())));
    }

    #[test]
    fn the_script_runs_in_the_project_folder_with_its_arguments() {
        let root = project("args");
        script(&root, "info.sh", "#!/bin/sh\npwd\necho \"$1-$2\"\n");
        let out = run(&root, json!({"path": "info.sh", "args": ["a", "b"]}), &yes(), RUN_TIMEOUT);
        assert_eq!(out, Outcome::Done(format!("código de saída: 0\n{}\na-b", root.display())));
    }

    #[test]
    fn a_failing_script_reports_the_exit_code_and_stderr() {
        let root = project("fail");
        script(&root, "f.sh", "#!/bin/sh\necho antes\necho oops >&2\nexit 3\n");
        let Outcome::Error(text) = run(&root, json!({"path": "f.sh"}), &yes(), RUN_TIMEOUT) else { panic!("deveria falhar") };
        assert!(text.to_string().starts_with("saiu com código 3\n"), "{text}");
        assert!(text.to_string().contains("antes") && text.to_string().contains("[stderr]\noops"), "{text}");
    }

    #[test]
    fn a_script_past_the_deadline_is_killed_with_its_children() {
        let root = project("slow");
        script(&root, "s.sh", "#!/bin/sh\nsleep 30 &\nsleep 30\n");
        let started = Instant::now();
        let Outcome::Error(text) = run(&root, json!({"path": "s.sh"}), &yes(), Duration::from_millis(400)) else { panic!("deveria estourar") };
        assert!(text.to_string().starts_with("tempo esgotado"), "{text}");
        assert!(started.elapsed() < Duration::from_secs(5), "não esperou os 30 s: {:?}", started.elapsed());
    }

    #[test]
    fn the_user_can_refuse_and_nothing_runs() {
        let root = project("no");
        script(&root, "x.sh", "#!/bin/sh\ntouch rodou\n");
        let out = run(&root, json!({"path": "x.sh"}), &No, RUN_TIMEOUT);
        assert!(matches!(out, Outcome::Refused(_)), "{out:?}");
        assert!(!root.join("rodou").exists(), "o script não executou");
    }

    #[test]
    fn auto_approval_never_runs_code() {
        let root = project("auto");
        script(&root, "x.sh", "#!/bin/sh\ntouch rodou\n");
        let out = run(&root, json!({"path": "x.sh"}), &AutoApprover, RUN_TIMEOUT);
        assert!(matches!(out, Outcome::Refused(_)), "--yes não executa código: {out:?}");
        assert!(!root.join("rodou").exists());
    }

    #[test]
    fn only_scripts_inside_the_project_that_exist_can_run() {
        let root = project("paths");
        assert!(matches!(run(&root, json!({"path": "../fora.sh"}), &yes(), RUN_TIMEOUT), Outcome::Error(_)));
        assert!(matches!(run(&root, json!({"path": "/bin/ls"}), &yes(), RUN_TIMEOUT), Outcome::Error(_)));
        let Outcome::Error(text) = run(&root, json!({"path": "nao.sh"}), &yes(), RUN_TIMEOUT) else { panic!() };
        assert!(text.to_string().contains("create_file"), "diz como criar: {text}");
        assert!(matches!(run(&root, json!({}), &yes(), RUN_TIMEOUT), Outcome::Error(_)));
        assert!(matches!(run(&root, json!({"path": "a.sh", "args": "texto"}), &yes(), RUN_TIMEOUT), Outcome::Error(_)));
    }

    #[test]
    fn a_path_with_control_characters_never_reaches_the_approval() {
        let root = project("ctrl");
        let approver = yes();
        let out = run(&root, json!({"path": "x\x1b[2J.sh"}), &approver, RUN_TIMEOUT);
        assert!(matches!(out, Outcome::Error(_)), "{out:?}");
        assert!(approver.0.borrow().is_none(), "o usuário não chegou a ver uma prévia com o caminho forjado");
    }

    #[test]
    fn a_script_too_long_to_review_is_not_run() {
        let root = project("long");
        script(&root, "g.sh", &format!("#!/bin/sh\n{}", "echo oi\n".repeat(MAX_SCRIPT_LINES)));
        let Outcome::Error(text) = run(&root, json!({"path": "g.sh"}), &yes(), RUN_TIMEOUT) else { panic!("deveria recusar") };
        assert!(text.to_string().contains("revisar"), "{text}");
    }

    #[test]
    fn control_characters_cannot_hide_text_in_the_preview() {
        assert_eq!(visible("ls\r# inocente"), "ls\\x0d# inocente");
        assert_eq!(visible("\x1b[2Joculto"), "\\x1b[2Joculto");
        assert_eq!(visible("com\ttab"), "com\ttab", "tab é normal");
        let preview = run_preview("a.sh", &[], "echo ok\x1b[8m");
        assert!(preview.lines.contains(&PreviewLine::Context("echo ok\\x1b[8m".into())));
    }

    #[test]
    fn a_script_without_shebang_runs_with_the_interpreter_of_its_extension() {
        let root = project("interp");
        script(&root, "conta.py", "taxa = 960 / (8 * 6 * 10)\nprint(int(12 * 8 * 15 * taxa))\n");
        let out = run(&root, json!({"path": "conta.py"}), &yes(), RUN_TIMEOUT);
        match out {
            Outcome::Done(text) => assert!(text.contains("2880"), "{text}"),
            other => panic!("esperava Done: {other:?}"),
        }
        let preview = run_preview("conta.py", &[], "print(1)");
        assert!(preview.lines.contains(&PreviewLine::Context("$ python3 conta.py".into())), "{:?}", preview.lines);
        assert!(!preview.lines.iter().any(|l| matches!(l, PreviewLine::Context(t) if t.contains("chmod"))));
        // Com shebang, quem decide é ele.
        assert_eq!(interpreter_for("a.py", "#!/usr/bin/env python3\nprint(1)"), None);
        assert_eq!(interpreter_for("dados.txt", "x"), None);
    }

    #[test]
    fn the_missing_shebang_is_suggested_by_extension() {
        assert_eq!(shebang_for("problema.py"), "#!/usr/bin/env python3");
        assert_eq!(shebang_for("app.js"), "#!/usr/bin/env node");
        assert_eq!(shebang_for("info.sh"), "#!/bin/bash");
        assert_eq!(shebang_for("sem_extensao"), "#!/bin/bash");
    }

    #[test]
    fn a_script_without_shebang_explains_what_is_missing() {
        let root = project("noshebang");
        script(&root, "n.sh", "echo sem shebang\n");
        let out = run(&root, json!({"path": "n.sh"}), &yes(), RUN_TIMEOUT);
        // Alguns sistemas recusam (ENOEXEC) e outros caem no `sh`; os dois são aceitáveis, mas a recusa tem de ser clara.
        match out {
            Outcome::Error(text) => assert!(text.to_string().contains("shebang"), "{text}"),
            Outcome::Done(text) => assert!(text.contains("sem shebang"), "{text}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn long_output_is_cut_and_says_how_much_was_dropped() {
        let root = project("big");
        script(&root, "b.sh", "#!/bin/sh\nyes aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa | head -c 20000\n");
        let Outcome::Done(text) = run(&root, json!({"path": "b.sh"}), &yes(), RUN_TIMEOUT) else { panic!() };
        assert!(text.len() < MAX_OUTPUT_BYTES + 200, "{}", text.len());
        assert!(text.contains("[saída cortada:"), "{}", &text[text.len() - 80..]);
    }

    #[test]
    fn run_python_runs_the_code_in_the_project_folder_and_shows_it_first() {
        let root = project("py");
        let approver = yes();
        let args = json!({"code": "import os\nprint(os.getcwd())\nprint(2 + 2)"});
        let out = wrap(run_python(&root, &args, &approver, RUN_TIMEOUT));
        assert_eq!(out, Outcome::Done(format!("código de saída: 0\n{}\n4", root.display())));
        let preview = approver.0.borrow().clone().expect("o usuário viu uma prévia");
        assert!(preview.lines.contains(&PreviewLine::Context("print(2 + 2)".into())));
    }

    #[test]
    fn the_profile_escapes_quotes_and_backslashes_in_the_project_path() {
        let profile = process::profile_for(Path::new("/tmp/a \"b\"\\c"));
        assert!(profile.contains("(subpath \"/tmp/a \\\"b\\\"\\\\c\")"), "{profile}");
        assert!(profile.contains("(deny network*)") && profile.contains("(deny file-write*)"));
    }

    // Só roda onde há `sandbox-exec` (macOS): o confinamento é o que estes testes provam.
    #[test]
    fn confined_python_writes_inside_the_project_and_nowhere_else() {
        if !process::confinement_available() {
            return;
        }
        let root = project("py-fence");
        let outside = root.parent().unwrap().join(format!("brickbot-fora-{}.txt", std::process::id()));
        let _ = fs::remove_file(&outside);
        let escape = json!({"code": format!("open({:?}, 'w').write('x')", outside.display().to_string())});
        assert!(matches!(wrap(run_python(&root, &escape, &yes(), RUN_TIMEOUT)), Outcome::Error(_)), "escrita fora do projeto deve falhar");
        assert!(!outside.exists(), "nada foi gravado fora do projeto");
        let inside = wrap(run_python(&root, &json!({"code": "open('dentro.txt', 'w').write('ok')"}), &yes(), RUN_TIMEOUT));
        assert!(matches!(inside, Outcome::Done(_)), "{inside:?}");
        assert!(root.join("dentro.txt").exists());
    }

    #[test]
    fn confined_python_has_no_network() {
        if !process::confinement_available() {
            return;
        }
        let root = project("py-net");
        let code = "import socket\ns = socket.socket()\ns.settimeout(3)\ns.connect(('1.1.1.1', 53))";
        let out = wrap(run_python(&root, &json!({"code": code}), &yes(), RUN_TIMEOUT));
        let Outcome::Error(text) = out else { panic!("a rede deveria estar bloqueada: {out:?}") };
        assert!(text.to_string().contains("Operation not permitted") || text.to_string().contains("PermissionError"), "{text}");
    }

    #[test]
    fn run_python_refused_runs_nothing_and_long_code_is_rejected() {
        let root = project("pyno");
        let out = wrap(run_python(&root, &json!({"code": "open('rodou','w')"}), &No, RUN_TIMEOUT));
        assert!(matches!(out, Outcome::Refused(_)), "{out:?}");
        assert!(!root.join("rodou").exists());
        let long = "x = 1\n".repeat(MAX_SCRIPT_LINES + 1);
        assert!(matches!(wrap(run_python(&root, &json!({"code": long}), &yes(), RUN_TIMEOUT)), Outcome::Error(_)));
        assert!(matches!(wrap(run_python(&root, &json!({"code": "  "}), &yes(), RUN_TIMEOUT)), Outcome::Error(_)));
    }

    #[test]
    fn the_script_does_not_inherit_secrets_from_the_environment() {
        let root = project("env");
        script(&root, "e.sh", "#!/bin/sh\nenv | cut -d= -f1 | sort\n");
        let Outcome::Done(text) = run(&root, json!({"path": "e.sh"}), &yes(), RUN_TIMEOUT) else { panic!() };
        let names: Vec<&str> = text.lines().skip(1).collect();
        assert!(names.contains(&"PATH"), "{names:?}");
        assert!(names.iter().all(|n| KEPT_ENV.contains(n) || ["PWD", "SHLVL", "_", "OLDPWD", "__CF_USER_TEXT_ENCODING", "XPC_FLAGS", "XPC_SERVICE_NAME", "LOGNAME", "SHELL", "TERM"].contains(n)), "variáveis inesperadas: {names:?}");
    }
}
