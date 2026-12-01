//! Painel de status (`/status`): versão, modelo, contexto e estatísticas da sessão, em abas.

use super::keys::key_hints;
use super::super::{Settings, theme::*};
use bitclaw::context::Usage;
use bitclaw::skills;
use bitclaw::toolkit::BUILTIN_TOOLS;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use std::time::Instant;

// Nomes das abas, na ordem em que aparecem.
pub(in crate::app::tui) const TABS: [&str; 4] = ["Status", "Config", "Usage", "Stats"];

// Largura da barra de contexto, em células.
const BAR_CELLS: usize = 20;

// Aba escolhida. Começa em Status.
#[derive(Default)]
pub(in crate::app::tui) struct StatusPanel {
    pub(in crate::app::tui) tab: usize,
}

impl StatusPanel {
    // Próxima aba, dando a volta no fim. `back` vai para a anterior.
    pub(in crate::app::tui) fn step(&mut self, back: bool) {
        self.tab = if back { (self.tab + TABS.len() - 1) % TABS.len() } else { (self.tab + 1) % TABS.len() };
    }
}

// Contagens da sessão: turnos enviados, passos do agente e o instante em que a sessão começou.
pub(in crate::app::tui) struct SessionStats {
    pub(in crate::app::tui) turns: usize,
    pub(in crate::app::tui) steps: usize,
    pub(in crate::app::tui) started: Instant,
    // Tokens de entrada e de saída somados em todas as chamadas ao modelo da sessão.
    pub(in crate::app::tui) tokens: u64,
}

impl SessionStats {
    pub(in crate::app::tui) fn new() -> Self {
        Self { turns: 0, steps: 0, started: Instant::now(), tokens: 0 }
    }
}

// O que o painel mostra, já lido do estado da interface.
pub(in crate::app::tui) struct Snapshot<'a> {
    pub(in crate::app::tui) settings: &'a Settings,
    pub(in crate::app::tui) model: String,
    pub(in crate::app::tui) effort: String,
    pub(in crate::app::tui) usage: Option<Usage>,
    pub(in crate::app::tui) stats: &'a SessionStats,
}

// Barra de contexto: `█` até a porcentagem, `░` o resto.
fn bar(percent: f64) -> String {
    let filled = ((percent.clamp(0.0, 100.0) / 100.0) * BAR_CELLS as f64).round() as usize;
    format!("{}{}", "█".repeat(filled), "░".repeat(BAR_CELLS - filled))
}

// Duração como `12min 03s`.
fn elapsed(secs: u64) -> String {
    format!("{}min {:02}s", secs / 60, secs % 60)
}

// Pares rótulo e valor da aba escolhida.
pub(in crate::app::tui) fn rows(tab: usize, s: &Snapshot) -> Vec<(&'static str, String)> {
    let st = s.settings;
    let off = skills::disabled_now(&st.skills_off);
    let on = st.skills.iter().filter(|k| !off.contains(&k.name)).count();
    let mode = if st.auto_yes { "automático" } else { "manual" };
    let options = *super::super::locked(&st.options);
    match tab {
        0 => {
            let model = if s.model == st.default_model {
                s.model.clone()
            } else {
                format!("{} · padrão {}", s.model, st.default_model)
            };
            vec![
                ("Versão", env!("CARGO_PKG_VERSION").to_string()),
                ("Projeto", st.root.display().to_string()),
                ("Modelo", model),
                ("Esforço", s.effort.clone()),
                ("Modo", mode.to_string()),
                ("Skills", format!("{on} ativas de {} carregadas", st.skills.len())),
                ("Ferramentas", BUILTIN_TOOLS.join(", ")),
            ]
        }
        1 => vec![
            ("Modelo padrão", st.default_model.clone()),
            ("Contexto", format!("{} tokens (padrão {})", options.num_ctx, st.default_options.num_ctx)),
            ("Temperatura", format!("{} (padrão {})", options.temperature, st.default_options.temperature)),
            ("Modo", mode.to_string()),
            ("Cores", if st.color { "ligadas" } else { "desligadas" }.to_string()),
            ("Skills desligadas", (st.skills.len() - on).to_string()),
        ],
        2 => match s.usage {
            Some(u) => vec![
                ("Contexto", format!("{} {:.0}%", bar(u.percent), u.percent)),
                ("Tokens (estimativa)", format!("{} de {}", u.tokens, u.window)),
                ("Último envio (real)", u.real.map_or("ainda não respondeu".to_string(), |t| format!("{t} tokens de entrada"))),
            ],
            None => vec![("Contexto", "ainda não há uso: envie uma tarefa".to_string())],
        },
        _ => vec![
            ("Tempo da sessão", elapsed(s.stats.started.elapsed().as_secs())),
            ("Turnos", s.stats.turns.to_string()),
            ("Passos do agente", s.stats.steps.to_string()),
            ("Tokens gastos", s.stats.tokens.to_string()),
        ],
    }
}

// Altura do painel: título, folga, abas, folga, o conteúdo da aba (até 8 linhas) e a dica.
// Sem mascote: ele já está no topo da conversa, logo acima.
pub(in crate::app::tui) const STATUS_PANEL_ROWS: u16 = 13;

// Desenha o painel inteiro: título com a versão, abas e o conteúdo da aba.
pub(in crate::app::tui) fn draw_status_panel(f: &mut Frame, area: Rect, s: &Snapshot, panel: &StatusPanel) {
    let [head, _, tabs, _, body, hint] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .areas(area);

    let title = Line::from(vec![
        Span::styled(s.settings.title.clone(), bold(YELLOW)),
        Span::styled(format!("  v{}", env!("CARGO_PKG_VERSION")), fg(GRAY)),
    ]);
    f.render_widget(Paragraph::new(title), head);

    // Abas: a escolhida em amarelo e sublinhada.
    let tab_line: Vec<Span> = TABS
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let style = if i == panel.tab { bold(YELLOW).add_modifier(Modifier::REVERSED) } else { fg(GRAY) };
            Span::styled(format!(" {name} "), style)
        })
        .collect();
    f.render_widget(Paragraph::new(Line::from(tab_line)), tabs);

    // Rótulos alinhados à esquerda; valores logo depois.
    let pairs = rows(panel.tab, s);
    let label_w = pairs.iter().map(|(l, _)| l.chars().count()).max().unwrap_or(0) + 2;
    let lines: Vec<Line> = pairs
        .into_iter()
        .map(|(label, value)| {
            Line::from(vec![
                Span::styled(format!("{label:<label_w$}"), fg(GRAY)),
                Span::raw(value),
            ])
        })
        .collect();
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), body);

    let keys = key_hints(&[("←/→", "troca de aba"), ("esc", "fecha")], hint.width as usize);
    f.render_widget(Paragraph::new(keys), hint);
}

#[cfg(test)]
mod tests {
    use super::*;
    use bitclaw::skills;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use std::sync::{Arc, Mutex};

    // Catálogo vazio: o painel não consulta o provedor.
    struct NoCatalog;

    impl bitclaw::models::ModelCatalog for NoCatalog {
        fn list(&self) -> Result<Vec<bitclaw::models::ModelInfo>, bitclaw::core::error::Error> {
            Ok(Vec::new())
        }
    }

    fn settings() -> Settings {
        Settings {
            title: "BitClaw".into(),
            info: vec![],
            provider: "Ollama".into(),
            details: String::new(),
            skills: vec![],
            skills_off: skills::new_disabled(),
            model: Arc::new(Mutex::new(bitclaw::models::ModelInfo::unknown("m:1b"))),
            default_model: "m:1b".into(),
            catalog: Arc::new(NoCatalog),
            effort: Arc::new(Mutex::new(bitclaw::models::Effort::Off)),
            options: Arc::new(Mutex::new(bitclaw::core::options::Options::default())),
            default_options: bitclaw::core::options::Options::default(),
            auto_yes: false,
            plan: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            color: false,
            graphics: false,
            cells: false,
            mouse: true,
            root: std::path::PathBuf::from("/projeto"),
        }
    }

    fn snapshot<'a>(settings: &'a Settings, stats: &'a SessionStats, usage: Option<Usage>, model: &str) -> Snapshot<'a> {
        Snapshot { settings, model: model.into(), effort: "desligado".into(), usage, stats }
    }

    #[test]
    fn tabs_wrap_around_in_both_directions() {
        let mut p = StatusPanel::default();
        p.step(true);
        assert_eq!(p.tab, TABS.len() - 1, "voltar no começo cai na última");
        p.step(false);
        assert_eq!(p.tab, 0, "avançar na última volta ao começo");
    }

    #[test]
    fn the_status_tab_shows_the_model_and_says_when_it_was_switched() {
        let st = settings();
        let stats = SessionStats::new();
        let same = rows(0, &snapshot(&st, &stats, None, "m:1b"));
        assert!(same.iter().any(|(l, v)| *l == "Modelo" && v == "m:1b"));
        let switched = rows(0, &snapshot(&st, &stats, None, "outro:3b"));
        assert!(switched.iter().any(|(l, v)| *l == "Modelo" && v == "outro:3b · padrão m:1b"));
    }

    #[test]
    fn the_context_bar_fills_in_proportion() {
        assert_eq!(bar(0.0), "░".repeat(BAR_CELLS));
        assert_eq!(bar(50.0), format!("{}{}", "█".repeat(10), "░".repeat(10)));
        assert_eq!(bar(100.0), "█".repeat(BAR_CELLS));
    }

    #[test]
    fn stats_count_turns_and_steps() {
        let st = settings();
        let mut stats = SessionStats::new();
        stats.turns = 2;
        stats.steps = 5;
        let values: Vec<String> = rows(3, &snapshot(&st, &stats, None, "m:1b")).into_iter().map(|(_, v)| v).collect();
        assert_eq!(values[1], "2");
        assert_eq!(values[2], "5");
    }

    #[test]
    fn the_panel_draws_its_title_and_tabs_without_a_second_mascot() {
        let st = settings();
        let stats = SessionStats::new();
        let usage = Usage { tokens: 861, window: 16384, percent: 5.0, real: None };
        let mut terminal = Terminal::new(TestBackend::new(80, 10)).unwrap();
        let panel = StatusPanel { tab: 2 };
        terminal.draw(|f| draw_status_panel(f, f.area(), &snapshot(&st, &stats, Some(usage), "m:1b"), &panel)).unwrap();
        let buffer = terminal.backend().buffer().clone();
        let lines: Vec<String> = (0..buffer.area.height)
            .map(|y| (0..buffer.area.width).map(|x| buffer[(x, y)].symbol().to_string()).collect::<String>().trim_end().to_string())
            .collect();
        assert!(lines[0].contains("BitClaw") && lines[0].contains("v0."), "{lines:?}");
        assert!(lines.iter().all(|l| !l.contains("██")), "o mascote fica só no topo da conversa: {lines:?}");
        assert!(lines[2].contains("Status") && lines[2].contains("Usage") && lines[2].contains("Stats"), "{lines:?}");
        assert!(lines.iter().any(|l| l.contains("861 de 16384")), "{lines:?}");
        assert!(lines[9].contains("esc fecha"), "{lines:?}");
    }
}
