//! Prévia de alteração na conversa: o diff colorido por linha e, dentro de cada par de linhas trocadas,
//! o trecho exato que mudou. Também diz onde começa cada bloco de alteração, para `ctrl+n`/`ctrl+p`.

use super::print::clip_line;
use super::theme::*;
use brickbot::tools::{Preview, PreviewLine};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

// Acima disto (tokens da linha antiga × da nova), o par fica só com a cor da linha: a tabela do LCS
// cresce com o produto, e uma linha tão longa não se revisa palavra por palavra mesmo.
const MAX_CELLS: usize = 40_000;

// Abaixo desta fração de texto em comum, a linha foi reescrita: destacar "tudo" não ajuda a ler.
const MIN_SIMILARITY: f64 = 0.4;

// Um pedaço da linha e se ele mudou.
pub(super) type Piece = (String, bool);

// Quebra a linha em palavras (letras, dígitos e `_`), sequências de espaço e cada sinal sozinho.
fn tokens(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut kind = None;
    for (i, c) in s.char_indices() {
        let k = if c.is_alphanumeric() || c == '_' { 0 } else if c.is_whitespace() { 1 } else { 2 };
        if kind.is_some_and(|prev| prev != k || k == 2) {
            out.push(&s[start..i]);
            start = i;
        }
        kind = Some(k);
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

// Junta pedaços vizinhos com a mesma marca. Um espaço que sobrou igual entre dois trechos trocados
// entra no destaque, para "a b" → "x y" sair como um trecho só.
fn merge(mut pieces: Vec<Piece>) -> Vec<Piece> {
    for i in 1..pieces.len().saturating_sub(1) {
        if !pieces[i].1 && pieces[i].0.trim().is_empty() && pieces[i - 1].1 && pieces[i + 1].1 {
            pieces[i].1 = true;
        }
    }
    let mut out: Vec<Piece> = Vec::new();
    for (text, changed) in pieces {
        match out.last_mut() {
            Some(last) if last.1 == changed => last.0.push_str(&text),
            _ => out.push((text, changed)),
        }
    }
    out
}

// O que mudou entre `old` e `new`, palavra por palavra. `None` quando não vale destacar: linhas
// iguais, longas demais ou reescritas quase por inteiro.
pub(super) fn word_diff(old: &str, new: &str) -> Option<(Vec<Piece>, Vec<Piece>)> {
    let (a, b) = (tokens(old), tokens(new));
    let (n, m) = (a.len(), b.len());
    if old == new || n == 0 || m == 0 || n * m > MAX_CELLS {
        return None;
    }
    // LCS: lcs[i][j] é o tamanho da maior subsequência comum de a[i..] e b[j..].
    let mut lcs = vec![vec![0u16; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lcs[i][j] = if a[i] == b[j] { lcs[i + 1][j + 1] + 1 } else { lcs[i + 1][j].max(lcs[i][j + 1]) };
        }
    }
    let (mut i, mut j) = (0, 0);
    let (mut left, mut right) = (Vec::new(), Vec::new());
    let mut same = 0;
    while i < n || j < m {
        if i < n && j < m && a[i] == b[j] {
            same += a[i].chars().filter(|c| !c.is_whitespace()).count();
            left.push((a[i].to_string(), false));
            right.push((b[j].to_string(), false));
            i += 1;
            j += 1;
        } else if j < m && (i == n || lcs[i][j + 1] >= lcs[i + 1][j]) {
            right.push((b[j].to_string(), true));
            j += 1;
        } else {
            left.push((a[i].to_string(), true));
            i += 1;
        }
    }
    let visible = |s: &str| s.chars().filter(|c| !c.is_whitespace()).count();
    let total = visible(old) + visible(new);
    if total == 0 || (2 * same) as f64 / (total as f64) < MIN_SIMILARITY {
        return None;
    }
    Some((merge(left), merge(right)))
}

// A linha `+`/`-` com o trecho que mudou em vídeo reverso: sem cor, o destaque continua.
fn marked_line(prefix: &str, pieces: &[Piece], style: Style) -> Line<'static> {
    let mut spans = vec![Span::styled(prefix.to_string(), style)];
    for (text, changed) in pieces {
        let s = if *changed { style.add_modifier(Modifier::REVERSED | Modifier::BOLD) } else { style };
        spans.push(Span::styled(text.clone(), s));
    }
    Line::from(spans)
}

// As linhas da prévia e os índices (nessas linhas) onde começa cada bloco de `-`/`+`.
// Com `runs` (executar um script), nada é cortado: as linhas longas quebram, para que nada do que
// será executado fique escondido além da borda. Sem `runs`, cada linha é cortada em `width` colunas.
pub(super) fn preview_lines(preview: &Preview, width: usize, runs: bool) -> (Vec<Line<'static>>, Vec<usize>) {
    let mut lines = vec![Line::from(Span::styled(format!("── {} ──", preview.title), bold(YELLOW)))];
    let mut hunks = Vec::new();
    let plain = |lines: &mut Vec<Line<'static>>, prefix: &str, text: &str, style: Style| {
        if runs {
            lines.extend(rows(text, width).into_iter().map(|row| Line::from(Span::styled(format!("{prefix}{row}"), style))));
        } else {
            lines.push(clip_line(Line::from(Span::styled(format!("{prefix}{text}"), style)), prefix.len() + width));
        }
    };
    let src = &preview.lines;
    let mut i = 0;
    while i < src.len() {
        let changed = |l: &PreviewLine| matches!(l, PreviewLine::Removed(_) | PreviewLine::Added(_));
        if changed(&src[i]) && (i == 0 || !changed(&src[i - 1])) {
            hunks.push(lines.len());
        }
        // Um bloco de `-` seguido de um de `+`: a i-ésima removida forma par com a i-ésima adicionada.
        let removed: Vec<&str> = src[i..].iter().map_while(|l| if let PreviewLine::Removed(t) = l { Some(t.as_str()) } else { None }).collect();
        if !removed.is_empty() {
            let added: Vec<&str> =
                src[i + removed.len()..].iter().map_while(|l| if let PreviewLine::Added(t) = l { Some(t.as_str()) } else { None }).collect();
            let pairs: Vec<Option<(Vec<Piece>, Vec<Piece>)>> =
                (0..removed.len().min(added.len())).map(|k| if runs { None } else { word_diff(removed[k], added[k]) }).collect();
            for (k, old) in removed.iter().enumerate() {
                match pairs.get(k) {
                    Some(Some((left, _))) => lines.push(clip_line(marked_line("- ", left, fg(RED)), width + 2)),
                    _ => plain(&mut lines, "- ", old, fg(RED)),
                }
            }
            for (k, new) in added.iter().enumerate() {
                match pairs.get(k) {
                    Some(Some((_, right))) => lines.push(clip_line(marked_line("+ ", right, fg(GREEN)), width + 2)),
                    _ => plain(&mut lines, "+ ", new, fg(GREEN)),
                }
            }
            i += removed.len() + added.len();
            continue;
        }
        let (text, prefix, style) = match &src[i] {
            PreviewLine::Context(t) => (t, "  ", fg(GRAY)),
            PreviewLine::Removed(t) => (t, "- ", fg(RED)),
            PreviewLine::Added(t) => (t, "+ ", fg(GREEN)),
            PreviewLine::Note(t) => (t, "", fg(RED)),
        };
        plain(&mut lines, prefix, text, style);
        i += 1;
    }
    (lines, hunks)
}

// O texto em pedaços de `width` caracteres, sem procurar espaço: num script, o que importa é não
// esconder nada, não a quebra bonita. Uma linha vazia continua sendo uma linha.
fn rows(text: &str, width: usize) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() { vec![String::new()] } else { chars.chunks(width.max(1)).map(|c| c.iter().collect()).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(pieces: &[Piece]) -> String {
        pieces.iter().map(|(t, c)| if *c { format!("[{t}]") } else { t.clone() }).collect()
    }

    fn text(line: &Line) -> String {
        line.spans.iter().map(|s| s.content.as_ref()).collect()
    }

    #[test]
    fn words_spaces_and_signs_are_separate_tokens() {
        assert_eq!(tokens("let x = foo(1);"), ["let", " ", "x", " ", "=", " ", "foo", "(", "1", ")", ";"]);
        assert_eq!(tokens("  ação_2  "), ["  ", "ação_2", "  "]);
        assert!(tokens("").is_empty());
    }

    #[test]
    fn only_the_changed_word_is_marked() {
        let (old, new) = word_diff("let total = soma(a, b);", "let total = soma(a, c);").unwrap();
        assert_eq!(shown(&old), "let total = soma(a, [b]);");
        assert_eq!(shown(&new), "let total = soma(a, [c]);");
    }

    #[test]
    fn neighbouring_changed_words_become_one_mark() {
        let (old, new) = word_diff("o valor fica em dez reais hoje", "o valor fica em vinte dólares hoje").unwrap();
        assert_eq!(shown(&old), "o valor fica em [dez reais] hoje");
        assert_eq!(shown(&new), "o valor fica em [vinte dólares] hoje");
    }

    #[test]
    fn an_insertion_marks_only_the_new_side() {
        let (old, new) = word_diff("fn a(x: u8)", "fn a(x: u8, y: u8)").unwrap();
        assert_eq!(shown(&old), "fn a(x: u8)");
        assert_eq!(shown(&new), "fn a(x: u8[, y: u8])");
    }

    #[test]
    fn rewritten_equal_or_huge_lines_are_left_plain() {
        assert!(word_diff("use std::io;", "fn main() { println!(\"oi\") }").is_none(), "reescrita");
        assert!(word_diff("igual", "igual").is_none());
        let long = "a ".repeat(300);
        assert!(word_diff(&long, &format!("{long}b")).is_none(), "grande demais");
    }

    fn edit() -> Preview {
        Preview::new(
            "edição proposta em a.rs",
            vec![
                PreviewLine::Context("fn main() {".into()),
                PreviewLine::Removed("    let n = 1;".into()),
                PreviewLine::Added("    let n = 2;".into()),
                PreviewLine::Context("    ok(n);".into()),
                PreviewLine::Added("    fim();".into()),
                PreviewLine::Context("}".into()),
            ],
        )
    }

    #[test]
    fn the_preview_marks_the_start_of_every_hunk() {
        let (lines, hunks) = preview_lines(&edit(), 76, false);
        let all: Vec<String> = lines.iter().map(text).collect();
        assert_eq!(all[0], "── edição proposta em a.rs ──");
        assert_eq!(hunks, vec![2, 5], "{all:?}");
        assert_eq!(all[2], "-     let n = 1;");
        assert_eq!(all[5], "+     fim();");
    }

    #[test]
    fn paired_lines_highlight_the_changed_piece_with_reverse_video() {
        let (lines, _) = preview_lines(&edit(), 76, false);
        let reversed = |l: &Line| -> String {
            l.spans.iter().filter(|s| s.style.add_modifier.contains(Modifier::REVERSED)).map(|s| s.content.as_ref()).collect()
        };
        assert_eq!(reversed(&lines[2]), "1");
        assert_eq!(reversed(&lines[3]), "2");
        assert_eq!(reversed(&lines[5]), "", "linha só adicionada não tem par: fica com a cor da linha");
    }

    #[test]
    fn long_lines_are_cut_but_a_script_wraps_so_nothing_hides() {
        let p = Preview::new("executar s.sh", vec![PreviewLine::Context("x".repeat(30))]);
        let (cut, _) = preview_lines(&p, 10, false);
        assert_eq!(cut.len(), 2);
        assert_eq!(text(&cut[1]).chars().count(), 12, "o recuo e 10 colunas de texto");
        let (wrapped, _) = preview_lines(&p, 10, true);
        let rows: Vec<String> = wrapped[1..].iter().map(text).collect();
        assert_eq!(rows, vec![format!("  {}", "x".repeat(10)); 3], "cada pedaço com o recuo");
    }
}
