//! Status do turno: uma lâmpada que pulsa e a fase atual em amarelo, enquanto o agente trabalha.

use super::super::Work;
use super::super::theme::*;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

// Amarelo que respira: vai do escuro ao claro e volta, num ciclo de 1,4 s.
fn pulse(ms: u128) -> Color {
    let phase = (ms % 1400) as f32 / 1400.0;
    let wave = if phase < 0.5 { phase * 2.0 } else { (1.0 - phase) * 2.0 };
    let lerp = |from: u8, to: u8| (from as f32 + (to as f32 - from as f32) * wave) as u8;
    Color::Rgb(lerp(150, 255), lerp(115, 204), lerp(0, 0))
}

// A lâmpada: um ponto que acende e apaga no mesmo ritmo do pulso. Dá para trocar o glifo aqui.
fn lamp(ms: u128) -> (&'static str, Color) {
    ("●", pulse(ms))
}

// Brilho que passa pelo texto: uma onda de cor de 8 letras que anda 8 letras a cada 1,2 s. Escuro e
// claro são amarelos; a onda só troca a intensidade, então a leitura não muda.
const SHIMMER_DARK: (f32, f32, f32) = (120.0, 96.0, 0.0);
const SHIMMER_BRIGHT: (f32, f32, f32) = (255.0, 226.0, 90.0);
const SHIMMER_WAVELENGTH: f32 = 8.0;
const SHIMMER_PERIOD_MS: f32 = 1200.0;

// Cor de uma letra na posição `index` do texto, no instante `ms`.
fn shimmer_color(index: usize, ms: u128) -> Color {
    let phase = index as f32 / SHIMMER_WAVELENGTH - ms as f32 / SHIMMER_PERIOD_MS;
    // 0 no vale, 1 no pico; suave nas duas pontas.
    let wave = 0.5 - 0.5 * (std::f32::consts::TAU * phase).cos();
    let lerp = |a: f32, b: f32| (a + (b - a) * wave).round() as u8;
    Color::Rgb(
        lerp(SHIMMER_DARK.0, SHIMMER_BRIGHT.0),
        lerp(SHIMMER_DARK.1, SHIMMER_BRIGHT.1),
        lerp(SHIMMER_DARK.2, SHIMMER_BRIGHT.2),
    )
}

// O texto com o brilho em movimento, uma cor por letra. Sem cor (`--no-color`), vira texto comum em negrito.
fn shimmer(text: &str, ms: u128) -> Vec<Span<'static>> {
    text.chars()
        .enumerate()
        .map(|(i, c)| Span::styled(c.to_string(), bold(shimmer_color(i, ms))))
        .collect()
}

fn seconds(ms: u128) -> String {
    format!("{}s", ms / 1000)
}

// Quantas linhas do fim de cada texto a área ao vivo mostra.
const LIVE_TAIL: usize = 4;

// O que o modelo está gerando agora, as últimas linhas do raciocínio e da resposta, antes de
// elas entrarem na conversa. Vazio quando nada está sendo gerado.
pub(in crate::app::tui) fn live_lines(work: Option<&Work>, width: u16) -> Vec<Line<'static>> {
    let Some(work) = work else { return Vec::new() };
    let room = (width as usize).saturating_sub(6).max(10);
    let mut lines = Vec::new();
    for (title, text) in [("raciocinando", &work.thinking), ("respondendo", &work.answer)] {
        let tail: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        if tail.is_empty() {
            continue;
        }
        lines.push(
            Line::from(Span::styled(format!("  {title}"), bold(if title == "raciocinando" { DIM } else { GRAY }))));
        let from = tail.len().saturating_sub(LIVE_TAIL);
        for line in &tail[from..] {
            // Só o fim da linha, que é o que acabou de chegar.
            let chars: Vec<char> = line.chars().collect();
            let shown: String = chars[chars.len().saturating_sub(room)..].iter().collect();
            // O raciocínio fica mais apagado e em itálico: é rascunho, a resposta é o que importa.
            let body = if title == "raciocinando" { fg(DIM).add_modifier(Modifier::ITALIC) } else { fg(GRAY) };
            lines.push(Line::from(vec![Span::styled("  │ ", fg(DIM)), Span::styled(shown, body)]));
        }
    }
    lines
}

// A decisão pendente, desenhada no lugar do editor: pergunta e teclas como botões (a tecla em vídeo
// reverso, a ação ao lado). Sem cor, o vídeo reverso e o negrito ainda distinguem as teclas.
pub(in crate::app::tui) fn approval_prompt(work: &Work, width: usize) -> Line<'static> {
    let question = if work.approval_runs { "Executar este script?" } else { "Aplicar esta alteração?" };
    let (yes, all, no) = if work.approval_runs { ("executar", "", "recusar") } else { ("aplicar", "todas neste turno", "recusar") };
    let build = |question: &str, yes: &str, all: &str, no: &str| {
        let key = |k: &str, color| Span::styled(format!(" {k} "), bold(color).add_modifier(Modifier::REVERSED));
        let mut spans = vec![Span::styled(format!("{question}  "), bold(YELLOW)), key("s", GREEN), Span::raw(format!(" {yes}  "))];
        if work.approval_batchable {
            spans.extend([key("a", GREEN), Span::raw(format!(" {all}  "))]);
        }
        spans.extend([key("n", RED), Span::raw(format!(" {no}"))]);
        Line::from(spans)
    };
    // Do mais completo ao mais curto, o primeiro que cabe.
    let tiers = [
        build(question, yes, all, no),
        build(question, "sim", "todas", "não"),
        build("Aplicar?", "sim", "todas", "não"),
    ];
    let last = tiers.len() - 1;
    tiers.into_iter().enumerate().find(|(i, l)| *i == last || l.width() <= width).map(|(_, l)| l).unwrap_or_default()
}

// Atividade do turno com pulso, ou a pergunta de aprovação.
pub(in crate::app::tui) fn status_line(work: Option<&Work>) -> Line<'static> {
    let Some(work) = work else { return Line::default() };
    // Com uma decisão pendente, a pergunta fica só no compositor (`approval_prompt`).
    let ms = work.started.elapsed().as_millis();
    // "pensando" é o estado interno de esperar o modelo; na tela aparece em inglês, com brilho.
    let thinking = !work.cancelling && work.activity == "pensando";
    let label = if work.cancelling {
        "interrompendo, aguardando o modelo".to_string()
    } else if thinking {
        "thinking".to_string()
    } else {
        work.activity.clone()
    };
    let (mark, mark_color) = lamp(ms);
    let model_ms = work.model_time().as_millis();
    let mut detail = seconds(ms);
    if model_ms >= 1000 {
        detail.push_str(&format!(" · modelo {}", seconds(model_ms)));
    }
    if work.tokens > 0 {
        detail.push_str(&format!(" · {} tok", work.tokens));
    }
    match work.tokens_per_second() {
        Some(rate) if rate > 0 => detail.push_str(&format!(" · ~{rate} tok/s")),
        // Nada gerado ainda: o modelo está lendo o contexto (ou carregando). Diz isso em vez de parecer travado.
        None if work.gen_since.is_none() && work.model_since.is_some() && model_ms >= 2000 => detail.push_str(" · lendo o contexto"),
        _ => {}
    }
    if work.steps > 0 {
        let plural = if work.steps == 1 { "passo" } else { "passos" };
        detail.push_str(&format!(" · {} {plural}", work.steps));
    }
    let mut spans = vec![Span::styled(format!("{mark} "), Style::default().patch(bold(mark_color)))];
    if thinking {
        spans.extend(shimmer(&label, ms));
        spans.push(Span::styled("…", fg(GRAY)));
    } else {
        spans.push(Span::styled(format!("{label}…"), bold(YELLOW)));
    }
    spans.push(Span::styled(format!(" ({detail})"), fg(GRAY)));
    Line::from(spans)
}

// Barra de ocupação da janela de contexto, de `cells` células. Em SLM a janela é pequena (4k–8k) e
// enche rápido, então a barra mostra o aperto antes do número.
pub(in crate::app::tui) fn context_bar(percent: f64, cells: usize) -> String {
    let filled = ((percent.clamp(0.0, 100.0) / 100.0) * cells as f64).ceil() as usize;
    let filled = if percent > 0.0 { filled.max(1) } else { 0 }.min(cells);
    format!("{}{}", "▰".repeat(filled), "▱".repeat(cells - filled))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_context_bar_fills_with_the_window() {
        assert_eq!(context_bar(0.0, 8), "▱▱▱▱▱▱▱▱");
        assert_eq!(context_bar(1.0, 8), "▰▱▱▱▱▱▱▱", "qualquer uso acende a primeira célula");
        assert_eq!(context_bar(50.0, 8), "▰▰▰▰▱▱▱▱");
        assert_eq!(context_bar(100.0, 8), "▰▰▰▰▰▰▰▰");
        assert_eq!(context_bar(250.0, 8), "▰▰▰▰▰▰▰▰", "nunca passa da largura");
    }

    #[test]
    fn the_pulse_stays_between_dark_and_bright_yellow() {
        for ms in (0..3000).step_by(50) {
            let Color::Rgb(r, g, b) = pulse(ms) else { panic!("cor inesperada") };
            assert!((150..=255).contains(&r) && (115..=204).contains(&g) && b == 0, "{ms} ms: {r},{g},{b}");
        }
        assert_ne!(pulse(0), pulse(700), "respira");
    }

    #[test]
    fn live_lines_show_only_the_tail_of_what_the_model_is_generating() {
        let text = |l: &Line| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>();
        assert!(live_lines(None, 80).is_empty());
        let mut w = Work::new("pensando");
        assert!(live_lines(Some(&w), 80).is_empty(), "nada gerado, nada a mostrar");
        w.thinking = (1..=10).map(|n| format!("passo {n}\n")).collect();
        let lines: Vec<String> = live_lines(Some(&w), 80).iter().map(text).collect();
        assert_eq!(lines[0], "  raciocinando");
        assert_eq!(lines.len(), 1 + LIVE_TAIL, "{lines:?}");
        assert_eq!(lines.last().unwrap(), "  │ passo 10");
        w.answer = "18 dias".into();
        let lines: Vec<String> = live_lines(Some(&w), 80).iter().map(text).collect();
        assert!(lines.iter().any(|l| l == "  respondendo") && lines.last().unwrap() == "  │ 18 dias", "{lines:?}");
    }

    #[test]
    fn the_status_line_counts_the_steps_done_in_this_turn() {
        let text = |w: &Work| status_line(Some(w)).spans.iter().map(|s| s.content.as_ref()).collect::<String>();
        let mut w = Work::new("lendo AGENTS.md");
        assert!(!text(&w).contains("passo"), "sem passos, a linha não fala deles");
        w.steps = 1;
        assert!(text(&w).ends_with("passo)"), "{}", text(&w));
        w.steps = 3;
        assert!(text(&w).ends_with("3 passos)"), "{}", text(&w));
    }

    #[test]
    fn the_thinking_label_shimmers_letter_by_letter() {
        let colors = |ms| shimmer("thinking", ms).iter().map(|s| s.style.fg).collect::<Vec<_>>();
        let at = colors(0);
        assert_eq!(at.len(), "thinking".chars().count(), "uma cor por letra");
        assert_ne!(colors(0), colors(400), "a onda anda com o tempo");
        assert!(at.iter().any(|c| *c != at[0]), "há gradiente, não cor única");
        let text = |l: &Line| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>();
        let work = Work::new("pensando");
        assert!(text(&status_line(Some(&work))).contains("thinking…"), "{}", text(&status_line(Some(&work))));
    }

    #[test]
    fn the_lamp_pulses_with_the_same_rhythm_as_the_text() {
        assert_eq!(lamp(0).0, "●", "um só glifo: só a cor pulsa");
        assert_eq!(lamp(700).1, pulse(700));
        assert_ne!(lamp(0).1, lamp(700).1);
    }
}
