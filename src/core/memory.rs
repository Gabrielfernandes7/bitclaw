//! Memória operacional da sessão: o estado que as ferramentas confirmaram (o que foi lido, o que foi
//! alterado, o que falhou) e onde o último turno parou. Fica separada do histórico da conversa.
//!
//! Não é conhecimento nem busca: não guarda conteúdo de arquivo, só fatos sobre a execução, tirados das
//! ações que de fato rodaram (nunca do texto do modelo). Não usa embeddings nem disco, e some com a sessão.
//!
//! O histórico perde turnos antigos quando a janela enche (`ContextManager`), e um turno que falha volta
//! atrás na conversa, mas não no disco. A memória cobre esses buracos: na tarefa seguinte, `note` devolve
//! só o que o modelo não vê mais na conversa, num bloco curto. Com o histórico inteiro, não acrescenta nada.

use crate::core::tool::Outcome;
use serde_json::Value;
use std::collections::VecDeque;

// Teto, em caracteres, do bloco que vai para a tarefa. Num modelo pequeno, cada token do pedido conta.
pub const MAX_NOTE_CHARS: usize = 700;
// Quantos arquivos e quantas falhas a memória guarda. Os mais antigos saem primeiro.
const MAX_ARTIFACTS: usize = 40;
const MAX_FAILURES: usize = 6;
// Tamanho máximo da mensagem de uma falha guardada.
const MAX_FAILURE_CHARS: usize = 120;

// Uma ação que rodou: o que a sessão registra depois de cada ferramenta.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub tool: String,
    pub args: Value,
    pub outcome: Outcome,
    // A chamada altera algo (pelas anotações da ferramenta, não pelo nome).
    pub mutates: bool,
}

// O que se sabe de um caminho do projeto.
#[derive(Debug, Clone, PartialEq)]
struct Artifact {
    path: String,
    // Último turno em que foi lido com sucesso, e a ferramenta.
    read: Option<(usize, String)>,
    // Último turno em que foi alterado com sucesso, e a ferramenta.
    changed: Option<(usize, String)>,
}

#[derive(Debug, Clone, PartialEq)]
struct Failure {
    turn: usize,
    tool: String,
    path: Option<String>,
    message: String,
    refused: bool,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct WorkMemory {
    // Turnos registrados até aqui; o próximo é `turn + 1`.
    turn: usize,
    artifacts: Vec<Artifact>,
    failures: VecDeque<Failure>,
    // Por que o último turno parou antes da resposta final (limite, falha do provedor, recusa).
    stopped: Option<String>,
}

fn path_of(args: &Value) -> Option<String> {
    let path = args.get("path").and_then(Value::as_str)?.trim().trim_start_matches("./");
    (!path.is_empty() && path != ".").then(|| path.to_string())
}

fn first_line(text: &str, max: usize) -> String {
    let line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
    let line = line.strip_prefix("ERRO: ").unwrap_or(line);
    if line.chars().count() <= max {
        return line.to_string();
    }
    let cut: String = line.chars().take(max).collect();
    format!("{cut}…")
}

impl WorkMemory {
    pub fn new() -> Self {
        Self::default()
    }

    // Registra um turno: as ações que rodaram e, se ele não chegou à resposta final, o motivo.
    // Chamado também quando o turno falha no meio: o que já rodou continua valendo no disco.
    pub fn record_turn(&mut self, events: &[Event], stopped: Option<&str>) {
        self.turn += 1;
        let turn = self.turn;
        for e in events {
            let path = path_of(&e.args);
            match &e.outcome {
                Outcome::Done(_) => {
                    let Some(path) = path else { continue };
                    let entry = self.artifact(&path);
                    if e.mutates {
                        entry.changed = Some((turn, e.tool.clone()));
                    } else {
                        entry.read = Some((turn, e.tool.clone()));
                    }
                }
                Outcome::Error(_) | Outcome::Refused(_) => {
                    let refused = matches!(e.outcome, Outcome::Refused(_));
                    // A mensagem sem o prefixo `ERRO:` que `Outcome::text` põe para o modelo.
                    let message = match &e.outcome {
                        Outcome::Error(err) => err.to_string(),
                        Outcome::Refused(text) | Outcome::Done(text) => text.clone(),
                    };
                    self.failures.push_back(Failure { turn, tool: e.tool.clone(), path, message: first_line(&message, MAX_FAILURE_CHARS), refused });
                    while self.failures.len() > MAX_FAILURES {
                        self.failures.pop_front();
                    }
                }
            }
        }
        self.stopped = stopped.map(|s| format!("o turno {turn} parou antes da resposta final: {}", first_line(s, MAX_FAILURE_CHARS * 2)));
    }

    // O registro do caminho, criado se ainda não existe. O mais recente vai para o fim.
    fn artifact(&mut self, path: &str) -> &mut Artifact {
        let entry = match self.artifacts.iter().position(|a| a.path == path) {
            Some(i) => self.artifacts.remove(i),
            None => Artifact { path: path.to_string(), read: None, changed: None },
        };
        self.artifacts.push(entry);
        if self.artifacts.len() > MAX_ARTIFACTS {
            self.artifacts.remove(0);
        }
        self.artifacts.last_mut().expect("acabou de entrar")
    }

    pub fn turns(&self) -> usize {
        self.turn
    }

    pub fn is_empty(&self) -> bool {
        self.artifacts.is_empty() && self.failures.is_empty() && self.stopped.is_none()
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    // Bloco para a próxima tarefa, com o que o modelo não vê mais na conversa: arquivos lidos ou
    // alterados cujo resultado saiu do histórico, falhas idem, e o motivo de o último turno ter parado
    // (que nunca entra no histórico). `visible` são as chamadas (ferramenta, caminho) cujo resultado
    // ainda está lá (`context::results_in_history`). `None` quando não há nada a dizer.
    pub fn note(&self, visible: &[(String, Option<String>)]) -> Option<String> {
        let shown = |tool: &str, path: Option<&str>| visible.iter().any(|(t, p)| t == tool && p.as_deref() == path);
        let mut lines: Vec<String> = Vec::new();
        if let Some(stopped) = &self.stopped {
            lines.push(format!("- {stopped}"));
        }
        // Do mais recente para o mais antigo: se o teto cortar, perde-se o mais velho.
        for a in self.artifacts.iter().rev() {
            if let Some((turn, tool)) = &a.changed
                && !shown(tool, Some(&a.path))
            {
                lines.push(format!("- alterado: {} com {tool} (turno {turn})", a.path));
            }
            if let Some((turn, tool)) = &a.read
                && !shown(tool, Some(&a.path))
                && a.changed.as_ref().is_none_or(|(t, _)| t < turn)
            {
                lines.push(format!("- lido: {} com {tool} (turno {turn})", a.path));
            }
        }
        for f in self.failures.iter().rev() {
            if shown(&f.tool, f.path.as_deref()) {
                continue;
            }
            let target = f.path.as_deref().map(|p| format!(" {p}")).unwrap_or_default();
            let what = if f.refused { "recusado pelo usuário" } else { "falhou" };
            lines.push(format!("- {what}: {}{target} (turno {}): {}", f.tool, f.turn, f.message));
        }
        if lines.is_empty() {
            return None;
        }
        let mut note = String::from(
            "[Memória da sessão: fatos confirmados pelas ferramentas em turnos anteriores que já saíram da conversa. \
             Não traz o conteúdo: para usá-lo, leia de novo.]",
        );
        for line in lines {
            if note.chars().count() + line.chars().count() + 1 > MAX_NOTE_CHARS {
                break;
            }
            note.push('\n');
            note.push_str(&line);
        }
        Some(note)
    }

    // Resumo completo, para a pessoa ver (`/memoria`): tudo o que a memória guarda, visível ou não.
    pub fn summary(&self) -> String {
        if self.is_empty() {
            return format!("memória da sessão vazia ({} turno(s) registrados).", self.turn);
        }
        let mut out = vec![format!("memória da sessão ({} turno(s)):", self.turn)];
        if let Some(stopped) = &self.stopped {
            out.push(format!("  {stopped}"));
        }
        for a in self.artifacts.iter().rev() {
            let mut facts = Vec::new();
            if let Some((t, tool)) = &a.read {
                facts.push(format!("lido com {tool} no turno {t}"));
            }
            if let Some((t, tool)) = &a.changed {
                facts.push(format!("alterado com {tool} no turno {t}"));
            }
            out.push(format!("  {}: {}", a.path, facts.join("; ")));
        }
        for f in self.failures.iter().rev() {
            let target = f.path.as_deref().map(|p| format!(" {p}")).unwrap_or_default();
            let what = if f.refused { "recusado" } else { "falhou" };
            out.push(format!("  {what}: {}{target} no turno {}: {}", f.tool, f.turn, f.message));
        }
        out.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn done(tool: &str, path: &str, mutates: bool) -> Event {
        Event { tool: tool.into(), args: json!({"path": path}), outcome: Outcome::Done("ok".into()), mutates }
    }

    fn failed(tool: &str, path: &str, msg: &str) -> Event {
        Event { tool: tool.into(), args: json!({"path": path}), outcome: Outcome::Error(crate::core::error::Error::Tool(msg.into())), mutates: false }
    }

    #[test]
    fn an_empty_memory_says_nothing() {
        assert_eq!(WorkMemory::new().note(&[]), None);
        assert!(WorkMemory::new().is_empty());
    }

    #[test]
    fn what_is_still_in_the_history_is_not_repeated() {
        let mut m = WorkMemory::new();
        m.record_turn(&[done("read_file", "a.txt", false), done("edit_file", "b.py", true)], None);
        let visible = vec![("read_file".to_string(), Some("a.txt".to_string())), ("edit_file".to_string(), Some("b.py".to_string()))];
        assert_eq!(m.note(&visible), None, "tudo ainda está na conversa");
        let note = m.note(&visible[..1]).unwrap();
        assert!(note.contains("alterado: b.py com edit_file (turno 1)"), "{note}");
        assert!(!note.contains("a.txt"), "{note}");
    }

    #[test]
    fn facts_come_from_actions_that_ran_not_from_intent() {
        let mut m = WorkMemory::new();
        m.record_turn(&[failed("edit_file", "c.py", "ERRO: trecho não encontrado em c.py\nmais detalhes")], None);
        let note = m.note(&[]).unwrap();
        assert!(note.contains("falhou: edit_file c.py (turno 1): trecho não encontrado em c.py"), "{note}");
        assert!(!note.contains("alterado"), "uma falha não vira alteração: {note}");
        assert!(!note.contains("mais detalhes"), "só a primeira linha: {note}");
    }

    #[test]
    fn a_refusal_is_recorded_as_such() {
        let mut m = WorkMemory::new();
        let e = Event { tool: "delete_file".into(), args: json!({"path": "a.txt"}), outcome: Outcome::Refused("recusado".into()), mutates: true };
        m.record_turn(&[e], None);
        assert!(m.note(&[]).unwrap().contains("recusado pelo usuário: delete_file a.txt"));
    }

    #[test]
    fn the_reason_a_turn_stopped_lasts_one_turn() {
        let mut m = WorkMemory::new();
        m.record_turn(&[], Some("limite de 8 passos atingido sem resposta final"));
        let note = m.note(&[]).unwrap();
        assert!(note.contains("o turno 1 parou antes da resposta final: limite de 8 passos"), "{note}");
        m.record_turn(&[], None);
        assert_eq!(m.note(&[]), None, "o turno seguinte terminou: o aviso sai");
    }

    #[test]
    fn a_read_after_the_change_is_the_latest_fact() {
        let mut m = WorkMemory::new();
        m.record_turn(&[done("read_file", "a.py", false)], None);
        m.record_turn(&[done("edit_file", "a.py", true)], None);
        let note = m.note(&[]).unwrap();
        assert!(note.contains("alterado: a.py com edit_file (turno 2)"), "{note}");
        assert!(!note.contains("lido: a.py"), "a leitura do turno 1 é anterior à alteração: {note}");
        m.record_turn(&[done("read_file", "a.py", false)], None);
        assert!(m.note(&[]).unwrap().contains("lido: a.py com read_file (turno 3)"));
    }

    #[test]
    fn calls_without_a_path_or_on_the_root_are_not_artifacts() {
        let mut m = WorkMemory::new();
        let grep = Event { tool: "grep_files".into(), args: json!({"pattern": "x"}), outcome: Outcome::Done("a".into()), mutates: false };
        m.record_turn(&[grep, done("list_dir", ".", false), done("list_dir", "./", false)], None);
        assert_eq!(m.note(&[]), None);
    }

    #[test]
    fn the_note_is_capped_and_keeps_the_newest() {
        let mut m = WorkMemory::new();
        let events: Vec<Event> = (0..MAX_ARTIFACTS + 10).map(|i| done("read_file", &format!("pasta/arquivo_{i:03}.rs"), false)).collect();
        m.record_turn(&events, None);
        let note = m.note(&[]).unwrap();
        assert!(note.chars().count() <= MAX_NOTE_CHARS, "{}", note.chars().count());
        assert!(note.contains(&format!("arquivo_{:03}", MAX_ARTIFACTS + 9)), "o mais novo fica: {note}");
        assert!(!note.contains("arquivo_000"), "o mais velho sai: {note}");
        assert_eq!(m.artifacts.len(), MAX_ARTIFACTS);
    }

    #[test]
    fn failures_are_capped() {
        let mut m = WorkMemory::new();
        let events: Vec<Event> = (0..10).map(|i| failed("read_file", &format!("f{i}"), "não existe")).collect();
        m.record_turn(&events, None);
        assert_eq!(m.failures.len(), MAX_FAILURES);
        assert_eq!(m.failures.front().unwrap().path.as_deref(), Some("f4"));
    }

    #[test]
    fn clear_forgets_everything() {
        let mut m = WorkMemory::new();
        m.record_turn(&[done("read_file", "a", false)], Some("x"));
        m.clear();
        assert!(m.is_empty());
        assert_eq!(m.turns(), 0);
    }

    #[test]
    fn summary_lists_everything_for_the_person() {
        let mut m = WorkMemory::new();
        assert!(m.summary().contains("vazia"));
        m.record_turn(&[done("read_file", "a.txt", false), failed("read_file", "b.txt", "não existe")], None);
        let s = m.summary();
        assert!(s.contains("a.txt: lido com read_file no turno 1") && s.contains("falhou: read_file b.txt"), "{s}");
    }
}
