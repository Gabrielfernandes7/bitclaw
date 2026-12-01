//! Construtor da sessão: `Session::builder(cfg)` e os passos até `build()`.

use super::*;

// Monta uma `Session`. O modelo, o aprovador e as ferramentas são injetados: o core não cria
// adaptadores nem escolhe ferramentas.
//
// ```ignore
// let session = Session::builder(&cfg)
//     .model(model)
//     .approver(approver)
//     .tools(registry) // toolkit::registry_from_names(&cfg.tools)? + as ferramentas do fork
//     .root(path)
//     .build()?;
// ```
pub struct SessionBuilder<'a> {
    pub(super) cfg: &'a AgentConfig,
    pub(super) model: Option<Box<dyn ChatModel>>,
    pub(super) approver: Option<Box<dyn Approver>>,
    pub(super) tools: Option<Registry>,
    pub(super) hooks: Vec<Box<dyn TurnHook>>,
    pub(super) retriever: Option<Box<dyn Retriever>>,
    pub(super) verifier: Option<Box<dyn Verifier>>,
    pub(super) persona: Option<String>,
    pub(super) root: PathBuf,
}

// Teto, em caracteres, da persona (SOUL.md) que entra no prompt do sistema. Num modelo pequeno, cada
// token do prompt tira espaço da conversa; o que passa disto é cortado.
pub const MAX_PERSONA_CHARS: usize = 1_200;
// Título da persona no prompt. Diz que ela já está aqui: sem isso, o modelo pequeno procura o SOUL.md
// no projeto com as ferramentas (ele fica fora da pasta do projeto) e não responde sobre a pessoa.
pub(super) const PERSONA_HEADER: &str = "SOBRE A PESSOA E O SOUL.md (já está aqui, não use ferramenta para consultar; responda perguntas sobre a pessoa com isto):";

impl<'a> SessionBuilder<'a> {
    // Quem o agente é e como fala (o conteúdo do SOUL.md). Vai depois do prompt da configuração,
    // cortado em `MAX_PERSONA_CHARS`. Texto vazio não muda nada.
    pub fn persona(mut self, text: impl Into<String>) -> Self {
        let text = text.into();
        let text = text.trim();
        self.persona = (!text.is_empty()).then(|| text.chars().take(MAX_PERSONA_CHARS).collect());
        self
    }

    pub fn model(mut self, model: Box<dyn ChatModel>) -> Self {
        self.model = Some(model);
        self
    }

    pub fn approver(mut self, approver: Box<dyn Approver>) -> Self {
        self.approver = Some(approver);
        self
    }

    pub fn tools(mut self, tools: Registry) -> Self {
        self.tools = Some(tools);
        self
    }

    // Liga um gancho que roda depois de cada turno e pode acrescentar avisos ao relatório.
    pub fn hook(mut self, hook: Box<dyn TurnHook>) -> Self {
        self.hooks.push(hook);
        self
    }

    // Anexa a cada tarefa os trechos do projeto que o `Retriever` achar prováveis.
    pub fn retriever(mut self, retriever: Box<dyn Retriever>) -> Self {
        self.retriever = Some(retriever);
        self
    }

    // Depois de uma alteração, roda a verificação e devolve o problema ao modelo para corrigir.
    pub fn verifier(mut self, verifier: Box<dyn Verifier>) -> Self {
        self.verifier = Some(verifier);
        self
    }

    // Pasta do projeto. Sem esta chamada, a pasta atual.
    pub fn root(mut self, root: impl Into<PathBuf>) -> Self {
        self.root = root.into();
        self
    }

    pub fn build(self) -> Result<Session, Error> {
        let cfg = self.cfg;
        cfg.validate()?;
        let model = self.model.ok_or(Error::Session("sessão sem modelo: chame .model(...)".into()))?;
        let approver = self.approver.ok_or(Error::Session("sessão sem aprovador: chame .approver(...)".into()))?;
        let registry = self.tools.ok_or(Error::Session("sessão sem ferramentas: chame .tools(...)".into()))?;
        let root = self.root.canonicalize().map_err(|e| Error::Session(format!("diretório inválido: {e}")))?;
        let limits = Limits {
            max_steps: cfg.limits.max_steps,
            max_consecutive_failures: cfg.limits.max_consecutive_failures,
            phased: cfg.limits.phased,
            max_tool_output: cfg.limits.max_tool_output,
            dedup_results: cfg.memory.dedup,
        };
        let ctx = ContextManager::new(cfg.model.context_window as usize, cfg.limits.reserve_output_tokens);
        let base_system = match &self.persona {
            Some(persona) => format!("{}\n\n{PERSONA_HEADER}\n{persona}", cfg.system_prompt),
            None => cfg.system_prompt.clone(),
        };
        let messages = vec![json!({"role": "system", "content": base_system})];
        Ok(Session {
            model,
            registry,
            approver,
            hooks: self.hooks,
            retriever: self.retriever,
            verifier: self.verifier,
            root,
            limits,
            ctx,
            messages,
            base_system,
            all_skills: Vec::new(),
            disabled: skills::new_disabled(),
            applied: None,
            memory: WorkMemory::new(),
            memory_cfg: cfg.memory.clone(),
        })
    }
}
