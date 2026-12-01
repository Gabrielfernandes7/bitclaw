//! Métodos de estado de um grupo: ver `state/mod.rs` para o tipo e a fila.

use super::*;

impl AppState {
    // Aviso fora da janela: só com `/notify` ligado e o terminal sem foco. Não move o cursor nem desenha
    // nada, então pode sair no meio da tela da ratatui.
    pub(in crate::app::tui) fn alert(&self, text: &str) {
        if !self.notify || self.focused == Some(true) {
            return;
        }
        use std::io::Write;
        let program = std::env::var("TERM_PROGRAM").ok();
        let mut out = io::stdout();
        let _ = out.write_all(alert_sequence(program.as_deref(), text).as_bytes());
        let _ = out.flush();
    }

    // Acrescenta linhas à conversa. Elas são quebradas na largura da janela na hora de desenhar, então
    // redimensionar reflui o texto em vez de cortá-lo.
    pub(in crate::app::tui) fn print(&mut self, lines: Vec<Line<'static>>) -> io::Result<()> {
        self.transcript.push(lines);
        Ok(())
    }

    // Imprime o bloco de passos que estiver aberto, se houver, e o fecha.
    pub(in crate::app::tui) fn flush_group(&mut self) -> Result<(), String> {
        let Some(group) = self.group.take() else { return Ok(()) };
        let width = self.width().map_err(|e| e.to_string())?;
        let (closed, open, detail) = group.parts(width);
        self.transcript.push_fold(closed, open, detail);
        Ok(())
    }

    // A abertura, no topo da conversa: o mascote com o nome, o projeto e o modelo ao lado, e depois o
    // que não cabe ali (skills, pastas ignoradas) e os avisos de partida.
    pub(in crate::app::tui) fn print_header(&mut self) -> io::Result<()> {
        let width = self.width;
        let idle = view::Mascot { mood: brand::Mood::Idle, ms: 0 };
        let (banner, _) = view::banner_lines(&self.settings, &self.stats, idle, width);
        let mut lines: Vec<Line<'static>> = banner.into_iter().map(|l| clip_line(l, usize::from(width))).collect();
        for extra in self.settings.info.iter().skip(view::INFO_ROWS - 1) {
            lines.push(note(extra));
        }
        if self.settings.auto_yes {
            lines.push(aviso_line("--yes ativo: edições serão aplicadas sem confirmação; executar scripts continua pedindo"));
        }
        if !locked(&self.settings.effort).is_off() {
            lines.extend(self.warning(brand::THINK_WARNING)?);
        }
        lines.push(Line::default());
        self.print(lines)
    }

    // Prévia de uma alteração, com diff colorido (e o trecho que mudou em cada linha), antes de pedir a
    // decisão. Cada bloco de alteração fica marcado na conversa, para `ctrl+n`/`ctrl+p` pularem entre eles.
    pub(in crate::app::tui) fn print_preview(&mut self, preview: &Preview, runs: bool) -> io::Result<()> {
        let width = self.width()?.saturating_sub(4).max(10);
        let (lines, hunks) = diff::preview_lines(preview, width, runs);
        self.transcript.push_marked(lines, &hunks);
        Ok(())
    }

    // Raciocínio do modelo: texto cinza e recuado, limitado a algumas linhas para não tomar a conversa.
    pub(in crate::app::tui) fn print_reasoning(&mut self, text: &str) -> io::Result<()> {
        const MAX_LINES: usize = 12;
        let width = self.width()?.saturating_sub(4).max(10);
        let all: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        let mut lines = vec![Line::from(Span::styled("  raciocínio do modelo", bold(GRAY)))];
        for line in all.iter().take(MAX_LINES) {
            let cut: String = line.chars().take(width).collect();
            lines.push(Line::from(Span::styled(format!("  {cut}"), fg(GRAY))));
        }
        if all.len() > MAX_LINES {
            lines.push(note(&format!("… mais {} linhas de raciocínio", all.len() - MAX_LINES)));
        }
        lines.push(Line::default());
        self.print(lines)
    }

    // Relatório do turno: o que sobrou depois dos passos (que já apareceram ao vivo), o texto do modelo e avisos.
    pub(in crate::app::tui) fn print_report(&mut self, report: &TurnReport) -> io::Result<()> {
        let width = self.width()?;
        let mut lines: Vec<Line<'static>> = Vec::new();
        for t in &report.trims {
            lines.push(note(&t.summary()));
        }
        if let Some(text) = harness_note(&report.stats) {
            lines.push(note(&text));
        }
        if std::env::var_os("BRICKBOT_STATS").is_some() {
            lines.push(note(&report.stats.line()));
            let usage = report.tool_usage_line();
            if !usage.is_empty() {
                lines.push(note(&usage));
            }
        }
        let interrupted = report.error.as_deref() == Some(INTERRUPTED);
        if report.text.is_empty() {
            if !interrupted {
                lines.push(Line::default());
                lines.push(note("(sem resposta)"));
            }
        } else {
            lines.push(Line::default());
            lines.extend(mark_reply(markdown::render(&report.text, width, &palette())));
        }
        if let Some(e) = &report.error {
            lines.push(if interrupted {
                note("interrompido")
            } else {
                Line::from(Span::styled(format!("  interrompido: {e}"), fg(RED)))
            });
        }
        for w in &report.warnings {
            lines.push(aviso_line(w));
        }
        if let Some(text) = receipt(report) {
            lines.push(note(&text));
        }
        lines.push(Line::default());
        self.print(lines)
    }

    // Aviso em amarelo, quebrado na largura da janela.
    pub(in crate::app::tui) fn warning(&mut self, text: &str) -> io::Result<Vec<Line<'static>>> {
        let width = self.width()?;
        Ok(markdown::plain(text, width, Span::styled("  aviso: ", bold(ORANGE)), fg(ORANGE), &palette()))
    }

    // Largura da tela, vinda do estado (a `App` a mantém em dia).
    pub(in crate::app::tui) fn width(&self) -> io::Result<usize> {
        Ok(usize::from(self.width))
    }

    // Enquanto o mascote faz o número de abertura, a primeira linha da conversa acompanha o quadro.
    pub(in crate::app::tui) fn animate_greeting(&mut self) -> io::Result<()> {
        if !self.greeting {
            return Ok(());
        }
        if self.play.is_none_or(|(at, _)| at.elapsed().as_millis() >= brand::TRICK_MS) {
            return self.finish_greeting();
        }
        let width = self.width;
        let mascot = mascot_for(self.play);
        self.outbox.mascot = Some(MascotRequest::Frame(mascot));
        let (banner, _) = view::banner_lines(&self.settings, &self.stats, mascot, width);
        self.transcript.replace_head(banner.into_iter().map(|l| print::clip_line(l, usize::from(width))).collect());
        Ok(())
    }

    // O cabeçalho acompanha o que muda na sessão (modelo, esforço, janela, tokens). Só reescreve se o
    // texto mudou. Durante a saudação, quem o redesenha é `animate_greeting`.
    pub(in crate::app::tui) fn refresh_banner(&mut self) -> io::Result<()> {
        if self.greeting {
            return Ok(());
        }
        let width = self.width;
        let (banner, _) = view::banner_lines(&self.settings, &self.stats, mascot_for(None), width);
        self.transcript.replace_head(banner.into_iter().map(|l| print::clip_line(l, usize::from(width))).collect());
        Ok(())
    }

    // A saudação acabou (sozinha ou com uma tecla): o mascote para no primeiro quadro.
    pub(in crate::app::tui) fn finish_greeting(&mut self) -> io::Result<()> {
        if !self.greeting {
            return Ok(());
        }
        self.greeting = false;
        self.play = None;
        self.outbox.mascot = Some(MascotRequest::Resting);
        let width = self.width;
        let (banner, _) = view::banner_lines(&self.settings, &self.stats, mascot_for(None), width);
        self.transcript.replace_head(banner.into_iter().map(|l| print::clip_line(l, usize::from(width))).collect());
        Ok(())
    }

    // `/clear`: apaga a conversa e recomeça com o cabeçalho, como no Claude Code.
    pub(in crate::app::tui) fn clear_screen(&mut self) -> io::Result<()> {
        self.finish_greeting()?;
        self.transcript.clear();
        self.print_header()?;
        self.print(vec![note("contexto limpo; o prompt do sistema foi mantido."), Line::default()])
    }
}
