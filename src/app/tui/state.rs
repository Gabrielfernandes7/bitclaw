//! Estado da interface que não toca o terminal nem as threads: a conversa, os painéis, o turno, os avisos.
//! `App` (em mod.rs) guarda isto e acrescenta o que é de execução (terminal, canais, threads).

use super::*;

pub(super) struct AppState {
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
    // Avisos fora da janela (`/notify`, `BITCLAW_NOTIFY=1`) e se o terminal está em foco. `None`: o
    // terminal ainda não disse (ou não informa foco), e o aviso sai, já que foi pedido.
    pub(super) notify: bool,
    pub(super) focused: Option<bool>,
}
