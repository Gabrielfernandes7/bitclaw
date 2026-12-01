//! Tipos de estado da interface: a configuração de entrada, o turno em andamento e o que fazer ao sair.
//! Não tem I/O nem terminal; é o que as outras partes da TUI leem e mudam.

use bitclaw::agent::ChatModel;
use bitclaw::core::options::{Options, SharedOptions};
use bitclaw::models::{ModelCatalog, ModelInfo, SharedEffort};
use bitclaw::skills::{Disabled, Skill};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub struct Settings {
    pub title: String,
    // Linhas ao lado do mascote, abaixo do nome.
    pub info: Vec<String>,
    // Provedor e dados do modelo do início (ex.: "9.0B · nvfp4"), para a linha do modelo no cabeçalho.
    pub provider: String,
    pub details: String,
    // Skills carregadas, para o painel `/skills`.
    pub skills: Vec<Skill>,
    // Nomes das skills desligadas no painel. Compartilhado com a sessão do agente.
    pub skills_off: Disabled,
    // Modelo ativo (troca com `/model`), o padrão da configuração e o catálogo do provedor.
    pub model: Arc<Mutex<ModelInfo>>,
    pub default_model: String,
    pub catalog: Arc<dyn ModelCatalog + Send + Sync>,
    // Esforço de raciocínio. Compartilhado com o cliente: `/effort` e `/think` o alteram.
    pub effort: SharedEffort,
    // Contexto e temperatura em uso (mudam com `/context` e `/temp`) e os da configuração, para o `reset`.
    pub options: SharedOptions,
    pub default_options: Options,
    pub auto_yes: bool,
    // Modo Plan (só leitura). Compartilhado: `/plan` o liga e desliga, e o rodapé o mostra.
    pub plan: Arc<std::sync::atomic::AtomicBool>,
    pub color: bool,
    pub graphics: bool,
    // Terminal.app: o mascote vai em blocos de fundo colorido, sem imagem nem meios-blocos.
    pub cells: bool,
    // Captura o mouse: a roda rola a conversa e arrastar seleciona e copia. Sem ela (`--no-mouse`), o
    // terminal seleciona sozinho e a conversa rola só pelo teclado.
    pub mouse: bool,
    // Pasta do projeto, de onde vêm as sugestões de arquivo do `@`.
    pub root: std::path::PathBuf,
}

// Como criar o cliente de um modelo, para a troca em tempo de execução. Roda na thread do agente.
pub type ModelFactory = Box<dyn Fn(&ModelInfo) -> Result<Box<dyn ChatModel>, String> + Send>;

// Um turno em andamento.
pub(super) struct Work {
    pub(super) started: Instant,
    pub(super) activity: String,
    // Passos do agente já terminados neste turno e tokens gastos nas chamadas ao modelo.
    pub(super) steps: usize,
    pub(super) tokens: u64,
    // O que o modelo está gerando na chamada em andamento. Some quando a chamada termina.
    pub(super) thinking: String,
    pub(super) answer: String,
    // Pedido de aprovação aguardando resposta e se ele é para executar um script.
    pub(super) approval: Option<Sender<bool>>,
    pub(super) approval_runs: bool,
    // A decisão pendente aceita `a` (aprovar todas as edições do turno): nem scripts nem remoções.
    pub(super) approval_batchable: bool,
    // O usuário respondeu `a`: as próximas edições do turno passam, mostradas na conversa.
    pub(super) approve_all: bool,
    pub(super) cancelling: bool,
    // Tempo esperando o modelo: o que já fechou e, se ele responde agora, desde quando.
    pub(super) model_done: Duration,
    pub(super) model_since: Option<Instant>,
    // Geração da chamada em andamento: quando chegou o primeiro pedaço e quantos caracteres vieram.
    // Dão a velocidade (tok/s) e dizem se o modelo ainda lê o contexto, que em SLM local demora.
    pub(super) gen_since: Option<Instant>,
    pub(super) gen_chars: usize,
}

impl Work {
    pub(super) fn new(activity: &str) -> Self {
        Self {
            started: Instant::now(),
            activity: activity.to_string(),
            steps: 0,
            tokens: 0,
            thinking: String::new(),
            answer: String::new(),
            approval: None,
            approval_runs: false,
            approval_batchable: false,
            approve_all: false,
            cancelling: false,
            model_done: Duration::ZERO,
            model_since: (activity == "pensando").then(Instant::now),
            gen_since: None,
            gen_chars: 0,
        }
    }

    // Troca a atividade e fecha ou abre a contagem do tempo de modelo.
    pub(super) fn set_activity(&mut self, activity: String) {
        match (self.model_since, activity == "pensando") {
            (Some(since), false) => {
                self.model_done += since.elapsed();
                self.model_since = None;
            }
            (None, true) => self.model_since = Some(Instant::now()),
            _ => {}
        }
        self.activity = activity;
    }

    // Velocidade estimada da geração (tokens por segundo, ~4 caracteres por token). `None` até haver
    // um segundo de amostra: antes disso o número oscila demais para valer.
    pub(super) fn tokens_per_second(&self) -> Option<u32> {
        let secs = self.gen_since?.elapsed().as_secs_f64();
        (secs >= 1.0).then(|| (self.gen_chars as f64 / 4.0 / secs).round() as u32)
    }

    // Tempo total que o modelo levou neste turno, incluindo a resposta em andamento.
    pub(super) fn model_time(&self) -> Duration {
        self.model_done + self.model_since.map_or(Duration::ZERO, |t| t.elapsed())
    }
}

// O que a interface faz ao sair. Fora `Quit`, o `run` faz a ação depois de devolver o terminal ao modo normal.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Next {
    Quit,
    // `/restart-dev`: o binário recompilado reabre no lugar deste.
    Restart,
    // `/welcome-dev`: reabre com a tela de boas-vindas.
    Welcome,
    // `/openrouter`: roda o fluxo de `bitclaw openrouter` no terminal e reabre com o agente gerado.
    OpenRouter,
}
