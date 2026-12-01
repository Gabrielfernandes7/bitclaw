//! Estado da interface que não toca o terminal nem as threads: a conversa, os painéis, o turno, os avisos.
//! `App` (em mod.rs) guarda isto e acrescenta o que é de execução (terminal, canais, threads).

mod actions;
mod keys;
mod screen;

#[cfg(test)]
mod tests;

use super::*;
use ratatui_textarea::CursorMove;
use super::print::{clip_line, harness_note, mark_reply, receipt};
use super::theme::*;
use brickbot::agent::{INTERRUPTED, TurnReport};
use brickbot::tools::Preview;

// O download de uma skill (`/skill install`). A `App` cria a thread: o estado só diz o que pediu.
pub(super) enum SkillJob {
    Idle,
    // Pedido, ainda sem thread: a `App` o inicia na próxima passagem.
    Queued(skill_install::Spec),
    // Em andamento: o resultado chega por este canal.
    Running(std::sync::mpsc::Receiver<Result<skill_install::Staged, String>>),
}

// O que o estado pede à execução (`App`): comandos para o worker e a flag de cancelamento. A `App` esvazia
// a fila depois de cada evento. O cancelamento sai primeiro: `submit` o desliga antes de mandar a tarefa.
#[derive(Default)]
pub(super) struct Outbox {
    pub(super) commands: Vec<Command>,
    pub(super) cancel: Option<bool>,
    // O mascote mudou de quadro: a `App` gera a imagem do protocolo gráfico (quando o terminal tem um).
    pub(super) mascot: Option<MascotRequest>,
}

// O que o mascote deve mostrar: um quadro da animação, ou a pose de repouso.
pub(super) enum MascotRequest {
    Frame(view::Mascot),
    Resting,
}

pub(super) struct AppState {
    // Eventos do worker (o turno, os passos, as aprovações), lidos a cada passagem do laço.
    pub(super) events: std::sync::mpsc::Receiver<UiEvent>,
    // Download de skill em andamento, na fila ou nenhum.
    pub(super) skill_job: SkillJob,
    // Pedidos à execução: ver `Outbox`.
    pub(super) outbox: Outbox,
    // Largura da tela, para quebrar o texto que vai para a conversa. A `App` a atualiza antes de cada desenho.
    pub(super) width: u16,
    pub(super) editor: TextArea<'static>,
    pub(super) work: Option<Work>,
    pub(super) usage: Option<Usage>,
    pub(super) settings: Settings,
    // Item escolhido no menu de comandos.
    pub(super) menu_index: usize,
    // A conversa, a rolagem e a seleção.
    pub(super) transcript: Transcript,
    // Onde a conversa foi desenhada da última vez, para saber o que o mouse clicou.
    pub(super) chat_area: Rect,
    // Arrastando para selecionar: o botão foi apertado dentro da conversa e ainda não soltou.
    pub(super) dragging: bool,
    // Aviso curto no rodapé (ex.: "copiado") e quando apareceu.
    pub(super) flash: Option<(Instant, String)>,
    // A saudação do mascote está rodando no topo da conversa. Termina sozinha, ou na primeira tecla.
    pub(super) greeting: bool,
    pub(super) history: History,
    // Painel de skills aberto, se houver.
    pub(super) picker: Option<Picker>,
    // Painel de modelos aberto, se houver.
    pub(super) model_picker: Option<ModelPicker>,
    // Painel de esforço aberto, se houver.
    pub(super) effort_panel: Option<EffortPanel>,
    // Paleta de comandos (`ctrl+k`) aberta, se houver.
    pub(super) palette: Option<CommandPalette>,
    // O número do mascote em andamento (a saudação de abertura).
    pub(super) play: Option<(Instant, brand::Mood)>,
    // `Esc` fechou as sugestões de `@`; voltam ao digitar de novo.
    pub(super) mention_off: bool,
    // Painel `/status`, se estiver aberto.
    pub(super) status_panel: Option<StatusPanel>,
    // Turnos, passos e tempo da sessão, mostrados no painel `/status`.
    pub(super) stats: SessionStats,
    // Chamadas seguidas da mesma ferramenta, ainda sem ir para a conversa (viram um bloco só).
    pub(super) group: Option<steps::Group>,
    // O que fazer ao sair da interface (`/restart-dev`, `/welcome-dev`, `/openrouter`); ver `Next`.
    pub(super) next: Next,
    pub(super) skill_pending: Option<Staged>,
    // Avisos fora da janela (`/notify`, `BRICKBOT_NOTIFY=1`) e se o terminal está em foco. `None`: o
    // terminal ainda não disse (ou não informa foco), e o aviso sai, já que foi pedido.
    pub(super) notify: bool,
    pub(super) focused: Option<bool>,
}

// O que a paleta pediu que a interface fizesse além de mudar o estado. Hoje: rodar um comando.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum PaletteEffect {
    None,
    // Roda o comando (como se tivesse sido digitado). Precisa do worker, então a `App` executa.
    Submit(&'static str),
}

// O que uma tecla fez numa decisão pendente.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Decision {
    // Não havia decisão pendente: a tecla segue o caminho normal.
    Pass,
    // A resposta foi enviada (aprovar ou recusar).
    Replied,
    // Ctrl+C: recusou e pediu para cancelar o turno.
    Cancelled,
    // Tecla que não responde: a decisão continua pendente.
    Held,
}

impl AppState {
    // Estado inicial da interface, logo depois de abrir. `mood` é o número do mascote da abertura.
    pub(super) fn new(settings: Settings, mood: brand::Mood, events: std::sync::mpsc::Receiver<UiEvent>) -> Self {
        AppState {
            events,
            skill_job: SkillJob::Idle,
            editor: new_editor(),
            work: None,
            usage: None,
            settings,
            menu_index: 0,
            transcript: Transcript::default(),
            chat_area: Rect::default(),
            dragging: false,
            flash: None,
            greeting: false,
            history: History::default(),
            picker: None,
            model_picker: None,
            effort_panel: None,
            palette: None,
            // Ao abrir, o mascote faz um dos números, sorteado a cada abertura.
            play: Some((Instant::now(), mood)),
            mention_off: false,
            status_panel: None,
            stats: SessionStats::new(),
            group: None,
            next: Next::Quit,
            skill_pending: None,
            notify: std::env::var("BRICKBOT_NOTIFY").is_ok_and(|v| !v.is_empty() && v != "0"),
            focused: None,
            outbox: Outbox::default(),
            width: 80,
        }
    }

    // Manda um comando ao worker (na próxima passagem da `App`).
    pub(super) fn send(&mut self, command: Command) {
        self.outbox.commands.push(command);
    }

    // Liga ou desliga o cancelamento do turno (na próxima passagem da `App`).
    pub(super) fn set_cancel(&mut self, on: bool) {
        self.outbox.cancel = Some(on);
    }
}
