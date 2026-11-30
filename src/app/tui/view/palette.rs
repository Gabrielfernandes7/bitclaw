//! Paleta de comandos (`ctrl+k`): busca difusa entre os comandos com `/` e as ações que têm tecla
//! própria. A tecla aparece ao lado da ação, para quem usa a paleta aprender o atalho.

use super::keys::key_hints;
use super::super::commands::{self, fuzzy_score};
use super::super::theme::*;
use super::PICKER_VISIBLE;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Paragraph};

// O que uma linha da paleta faz ao ser escolhida.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::app::tui) enum Action {
    // Roda o comando com `/`, como se tivesse sido digitado.
    Command(&'static str),
    // Pula para a próxima (`true`) ou a anterior alteração da conversa.
    Jump(bool),
    // Abre ou fecha o último bloco de passos.
    ToggleSteps,
    // Volta ao fim da conversa.
    End,
}

pub(in crate::app::tui) struct Entry {
    pub(in crate::app::tui) name: &'static str,
    pub(in crate::app::tui) desc: &'static str,
    // Atalho que faz o mesmo fora da paleta; vazio se não há.
    pub(in crate::app::tui) key: &'static str,
    pub(in crate::app::tui) action: Action,
}

// Ações de tecla, depois dos comandos.
const ACTIONS: [Entry; 4] = [
    Entry { name: "próxima alteração", desc: "rola a conversa até o próximo bloco de - e + das prévias", key: "ctrl+n", action: Action::Jump(true) },
    Entry { name: "alteração anterior", desc: "rola a conversa até o bloco de - e + anterior", key: "ctrl+p", action: Action::Jump(false) },
    Entry { name: "abrir ou fechar passos", desc: "mostra ou esconde os comandos do último bloco de passos", key: "ctrl+o", action: Action::ToggleSteps },
    Entry { name: "ir ao fim", desc: "volta a conversa ao fim, onde chega o que é novo", key: "ctrl+end", action: Action::End },
];

pub(in crate::app::tui) struct CommandPalette {
    pub(in crate::app::tui) query: String,
    pub(in crate::app::tui) index: usize,
    pub(in crate::app::tui) entries: Vec<Entry>,
}

impl CommandPalette {
    pub(in crate::app::tui) fn new() -> Self {
        let mut entries: Vec<Entry> =
            commands::visible().map(|c| Entry { name: c.name, desc: c.desc, key: "", action: Action::Command(c.name) }).collect();
        entries.extend(ACTIONS);
        Self { query: String::new(), index: 0, entries }
    }

    // A ação da linha escolhida, se houver alguma linha.
    pub(in crate::app::tui) fn chosen(&self) -> Option<Action> {
        palette_rows(self).get(self.index).map(|&i| self.entries[i].action)
    }
}

// Linhas visíveis, índices em `entries`, da que casa melhor para a pior. O nome pesa mais que a
// descrição; sem busca, a ordem original. A barra é opcional: "/und" e "und" acham "/undo".
pub(in crate::app::tui) fn palette_rows(p: &CommandPalette) -> Vec<usize> {
    let query = p.query.trim_start_matches('/');
    let mut scored: Vec<(i32, usize)> = p
        .entries
        .iter()
        .enumerate()
        .filter_map(|(i, e)| {
            let name = fuzzy_score(query, e.name.trim_start_matches('/')).map(|s| s + 100);
            let desc = fuzzy_score(query, e.desc);
            name.max(desc).map(|s| (s, i))
        })
        .collect();
    scored.sort_by_key(|&(score, _)| std::cmp::Reverse(score));
    scored.into_iter().map(|(_, i)| i).collect()
}

pub(in crate::app::tui) fn draw_palette(f: &mut Frame, area: Rect, p: &CommandPalette) {
    let rows = palette_rows(p);
    let [title, search, list, hint] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(3),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .areas(area);

    let head = vec![
        Span::styled("Comandos", bold(YELLOW)),
        Span::styled(format!(" · {} de {}", rows.len(), p.entries.len()), fg(GRAY)),
    ];
    f.render_widget(Paragraph::new(Line::from(head)), title);

    let box_style = Block::default().borders(Borders::ALL).border_type(BorderType::Rounded).border_style(fg(GRAY));
    let search_text = if p.query.is_empty() {
        Line::from(Span::styled("⌕ Buscar comandos e ações…", fg(GRAY)))
    } else {
        Line::from(vec![Span::styled("⌕ ", fg(GRAY)), Span::raw(p.query.clone())])
    };
    f.render_widget(Paragraph::new(search_text).block(box_style), search);

    let name_w = p.entries.iter().map(|e| e.name.chars().count()).max().unwrap_or(0).clamp(12, 24);
    let key_w = p.entries.iter().map(|e| e.key.chars().count()).max().unwrap_or(0);
    let mut lines: Vec<Line<'static>> = Vec::new();
    if rows.is_empty() {
        lines.push(Line::from(Span::styled("  nada encontrado", fg(GRAY))));
    } else {
        let start = if p.index >= PICKER_VISIBLE { p.index + 1 - PICKER_VISIBLE } else { 0 };
        for (pos, &i) in rows.iter().enumerate().skip(start).take(PICKER_VISIBLE) {
            let e = &p.entries[i];
            let (cursor, name_style) = if pos == p.index { ("❯ ", bold(YELLOW)) } else { ("  ", Style::default()) };
            lines.push(Line::from(vec![
                Span::styled(cursor, fg(YELLOW)),
                Span::styled(format!("{:<name_w$}  ", e.name), name_style),
                Span::styled(format!("{:<key_w$}  ", e.key), bold(KEYWORD)),
                Span::styled(e.desc, fg(GRAY)),
            ]));
        }
    }
    f.render_widget(Paragraph::new(lines), list);

    let keys = key_hints(
        &[("↑/↓", "navega"), ("enter", "executa"), ("tab", "completa no editor"), ("digite", "busca"), ("esc", "fecha")],
        hint.width as usize,
    );
    f.render_widget(Paragraph::new(keys), hint);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(query: &str) -> Vec<&'static str> {
        let mut p = CommandPalette::new();
        p.query = query.into();
        palette_rows(&p).into_iter().map(|i| p.entries[i].name).collect()
    }

    #[test]
    fn without_a_query_it_lists_the_commands_then_the_actions() {
        let all = names("");
        assert_eq!(all[0], "/help");
        assert_eq!(all.last(), Some(&"ir ao fim"));
        assert!(all.contains(&"próxima alteração"));
    }

    #[test]
    fn the_search_is_fuzzy_and_prefers_the_name() {
        assert_eq!(names("und")[0], "/undo");
        assert_eq!(names("/und")[0], "/undo", "a barra é opcional");
        assert_eq!(names("mdl")[0], "/model", "letras na ordem, não juntas");
        assert!(names("alteracao")[..2].contains(&"próxima alteração"), "sem acento");
        assert!(names("desfaz").contains(&"/undo"), "a descrição também conta");
        assert!(names("zzzz").is_empty());
    }

    #[test]
    fn the_chosen_line_follows_the_filter() {
        let mut p = CommandPalette::new();
        p.query = "fim".into();
        assert_eq!(p.chosen(), Some(Action::End));
        p.query = "zzzz".into();
        assert_eq!(p.chosen(), None);
    }
}
