//! Sessão de um agente: histórico, orçamento de contexto e um turno por vez.
//! É a API pública do core. Um agente novo monta uma `Session` e chama `submit`; não precisa
//! conhecer o loop nem o adaptador de modelo.

use crate::core::error::Error;
use crate::core::agent::{self, ChatModel, Chunk, Limits, Progress, TurnHook, TurnReport, Verifier};
use crate::core::config::{AgentConfig, MemoryConfig};
use crate::core::context::{self, ContextManager, Usage};
use crate::core::memory::{Event, WorkMemory};
use crate::core::retrieve::Retriever;
use crate::core::skill::{self as skills, Disabled, Skill};
use std::collections::HashSet;
use std::sync::Arc;
use crate::core::tool::{Approver, Outcome, Registry, specs_value};
use std::cell::RefCell;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

mod builder;
mod skill_prompt;
// Junta a rodada original e a repetida depois de uma correção: as ações das duas, a resposta final da
// segunda, e as medidas somadas.
fn join_runs(first: TurnReport, mut second: TurnReport) -> TurnReport {
    let mut actions = first.actions;
    actions.append(&mut second.actions);
    second.actions = actions;
    let mut trims = first.trims;
    trims.append(&mut second.trims);
    second.trims = trims;
    let mut warnings = first.warnings;
    warnings.append(&mut second.warnings);
    second.warnings = warnings;
    let mut stats = first.stats;
    stats.absorb(&second.stats);
    stats.corrections += 1;
    second.stats = stats;
    second
}

#[cfg(test)]
mod tests;

pub use builder::{SessionBuilder, MAX_PERSONA_CHARS};

pub struct Session {
    model: Box<dyn ChatModel>,
    registry: Registry,
    approver: Box<dyn Approver>,
    hooks: Vec<Box<dyn TurnHook>>,
    retriever: Option<Box<dyn Retriever>>,
    verifier: Option<Box<dyn Verifier>>,
    root: PathBuf,
    limits: Limits,
    ctx: ContextManager,
    messages: Vec<Value>,
    // Prompt do sistema sem o catálogo de skills, e todas as skills carregadas.
    base_system: String,
    all_skills: Vec<Skill>,
    // Skills desligadas pelo usuário, e as que já estão refletidas no prompt do sistema.
    disabled: Disabled,
    applied: Option<HashSet<String>>,
    // Estado confirmado pelas ferramentas, turno a turno, e o que dele volta ao modelo.
    memory: WorkMemory,
    memory_cfg: MemoryConfig,
}

// Repassa o progresso à interface e guarda cada ferramenta que rodou, para a memória da sessão.
// Registra mesmo quando o turno falha no meio: o que rodou já está no disco.
struct Recorder<'a> {
    inner: &'a dyn Progress,
    registry: &'a Registry,
    events: RefCell<Vec<Event>>,
}

impl Progress for Recorder<'_> {
    fn model_waiting(&self, waiting: bool) {
        self.inner.model_waiting(waiting);
    }

    fn tool_call(&self, name: &str, args: &Value) {
        self.inner.tool_call(name, args);
    }

    fn tool_done(&self, name: &str, args: &Value, outcome: &Outcome) {
        let mutates = self.registry.mutates_call(name, args);
        self.events.borrow_mut().push(Event { tool: name.to_string(), args: args.clone(), outcome: outcome.clone(), mutates });
        self.inner.tool_done(name, args, outcome);
    }

    fn cancelled(&self) -> bool {
        self.inner.cancelled()
    }

    fn model_tokens(&self, prompt: Option<u64>, output: Option<u64>) {
        self.inner.model_tokens(prompt, output);
    }

    fn model_reasoning(&self, text: &str) {
        self.inner.model_reasoning(text);
    }

    fn model_chunk(&self, chunk: Chunk) {
        self.inner.model_chunk(chunk);
    }
}

impl Session {
    pub fn builder(cfg: &AgentConfig) -> SessionBuilder<'_> {
        SessionBuilder { cfg, model: None, approver: None, tools: None, hooks: Vec::new(), retriever: None, verifier: None, persona: None, root: PathBuf::from(".") }
    }

    // Envia uma tarefa e roda o ciclo até a resposta final (ou um limite).
    //
    // Se o turno falhar (ex.: o provedor do modelo está fora), o histórico volta ao estado anterior.
    // Assim, a tarefa que falhou não fica pendente e não é reenviada junto com a próxima.
    // Uma rodada do laço (modelo, ferramentas, modelo) sobre o histórico atual, com os eventos da memória.
    fn run_once(&mut self, progress: &dyn Progress) -> (Result<TurnReport, Error>, Vec<Event>) {
        let recorder = Recorder { inner: progress, registry: &self.registry, events: RefCell::new(Vec::new()) };
        let result = agent::run_turn_with(
            self.model.as_ref(),
            &self.registry,
            &self.root,
            &mut self.messages,
            self.approver.as_ref(),
            &mut self.ctx,
            &recorder,
            self.limits,
            self.verifier.as_deref(),
        );
        (result, recorder.events.into_inner())
    }

    pub fn submit(&mut self, input: &str, progress: &dyn Progress) -> Result<TurnReport, Error> {
        self.apply_skills();
        // Cópia do histórico: o `trim` pode remover mensagens antigas durante o turno,
        // então desfazer por índice não seria seguro.
        let snapshot = self.messages.clone();
        // O raciocínio de turnos anteriores não volta ao modelo: só gastaria contexto. O deste turno
        // fica no histórico, para o modelo continuar o raciocínio entre uma ferramenta e outra.
        for message in &mut self.messages {
            if let Some(object) = message.as_object_mut() {
                object.remove("thinking");
            }
        }
        let (mut input, skills_attached) = self.with_named_skills(input);
        let mut retrieval_chars = 0;
        if let Some(found) = self.retriever.as_ref().and_then(|r| r.retrieve(&self.root, &input)) {
            retrieval_chars = found.chars().count();
            input.push_str(&format!("\n\n{found}"));
        }
        self.messages.push(json!({"role": "user", "content": input}));
        let (memory_chars, early_trim) = match self.attach_memory_note() {
            Ok(done) => done,
            Err(e) => {
                self.messages = snapshot;
                return Err(e);
            }
        };
        let (first, mut events) = self.run_once(progress);
        // Se um gancho pede correção (ex.: o texto afirma o que as ações não fazem), o modelo recebe o
        // problema e o turno roda de novo, uma vez. As duas rodadas formam um só relatório.
        let result = match first {
            Ok(first) => match self.hooks.iter().find_map(|h| h.correction(&first)) {
                Some(nudge) => {
                    self.messages.push(json!({"role": "user", "content": nudge}));
                    let (second, more) = self.run_once(progress);
                    events.extend(more);
                    second.map(|second| join_runs(first, second))
                }
                None => Ok(first),
            },
            Err(e) => Err(e),
        };
        match &result {
            Ok(report) => self.memory.record_turn(&events, report.error.as_deref()),
            Err(e) if events.is_empty() => self.memory.record_turn(&events, Some(&e.to_string())),
            // A conversa volta atrás, mas o disco não: a memória avisa o que já rodou.
            Err(e) => self.memory.record_turn(&events, Some(&format!("{e} (as ferramentas registradas aqui já rodaram; a conversa deste turno foi descartada)"))),
        }
        if result.is_err() {
            self.messages = snapshot;
        }
        result.map(|mut report| {
            if let Some(trim) = early_trim {
                report.trims.insert(0, trim);
            }
            report.stats.retrieval_chars = retrieval_chars;
            report.stats.skills_attached = skills_attached;
            report.stats.memory_chars = memory_chars;
            for hook in &self.hooks {
                report.warnings.extend(hook.after_turn(&report));
            }
            report
        })
    }

    // Com `[memory] note`, anexa à tarefa recém-posta o que a memória sabe e a conversa não mostra mais:
    // resultados que saíram com turnos descartados e o motivo de o último turno ter parado. O histórico é
    // ajustado ao contexto antes, para a nota já contar o que este ajuste tira. Devolve o tamanho da nota
    // e o ajuste feito, se houve.
    fn attach_memory_note(&mut self) -> Result<(usize, Option<context::Trim>), Error> {
        if !self.memory_cfg.note || self.memory.is_empty() {
            return Ok((0, None));
        }
        let trim = self.ctx.fit(&mut self.messages, &specs_value(&self.registry.specs()))?;
        let Some(note) = self.memory.note(&context::results_in_history(&self.messages)) else { return Ok((0, trim)) };
        let last = self.messages.last_mut().expect("a tarefa acabou de entrar");
        let text = format!("{}\n\n{note}", last["content"].as_str().unwrap_or(""));
        last["content"] = Value::String(text);
        Ok((note.chars().count(), trim))
    }

    // Quem aprova as alterações desta sessão (ex.: o `/init` do app a reaproveita).
    pub fn approver(&self) -> &dyn Approver {
        self.approver.as_ref()
    }

    // Troca o modelo no meio da conversa. O histórico é mensagens neutras de provedor, então segue
    // com a sessão; a próxima tarefa vai para o novo modelo.
    pub fn set_model(&mut self, model: Box<dyn ChatModel>) {
        self.model = model;
    }

    // Troca a janela de contexto. O histórico não muda; só o orçamento a partir do próximo turno.
    pub fn set_context_window(&mut self, num_ctx: usize) -> Result<(), Error> {
        self.ctx.set_num_ctx(num_ctx)
    }

    // Uso atual da janela de contexto.
    pub fn usage(&self) -> Usage {
        self.ctx.usage(&self.messages, &specs_value(&self.registry.specs()))
    }

    // Apaga o histórico e a memória da sessão, e mantém o prompt do sistema.
    pub fn clear(&mut self) {
        context::clear(&mut self.messages);
        self.memory.clear();
    }

    #[cfg(test)]
    fn clear_history_for_test(&mut self) {
        context::clear(&mut self.messages);
    }

    // O estado que as ferramentas confirmaram nesta sessão (ver `core::memory`).
    pub fn memory(&self) -> &WorkMemory {
        &self.memory
    }

    // Liga ou desliga o modo Plan (só ferramentas de leitura) no meio da sessão.
    pub fn set_plan(&mut self, on: bool) {
        self.registry.set_plan(on);
    }

    pub fn plan(&self) -> bool {
        self.registry.plan()
    }

    pub fn messages(&self) -> &[Value] {
        &self.messages
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
}
