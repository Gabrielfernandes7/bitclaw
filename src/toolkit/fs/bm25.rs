//! Índice lexical BM25 sobre trechos dos arquivos do projeto, como recuperador antes do turno.
//!
//! O `SymbolIndex` só olha declarações (nomes de função, tipo, constante). Este olha o conteúdo: cada
//! arquivo de texto vira trechos de `CHUNK_LINES` linhas, e a tarefa é comparada com eles por BM25
//! (frequência do termo no trecho, raridade no projeto e tamanho do trecho). Sem embeddings e sem
//! dependências; o índice fica na memória e é refeito depois de `TTL`.
//!
//! O pedido vem em português e o código costuma estar em inglês: a consulta leva também a tradução dos
//! termos comuns (`query::broaden`, a mesma da busca ampliada do `grep_files`).

use super::index::terms;
use super::query::{broaden, normalize};
use super::walk::{relative, walk};
use crate::core::retrieve::Retriever;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const EXTENSIONS: &[&str] = &[
    "rs", "py", "js", "ts", "tsx", "jsx", "go", "java", "c", "h", "cpp", "md", "toml", "txt", "json", "yaml", "yml", "sh", "html", "css",
];
const MAX_FILE_BYTES: u64 = 200_000;
const CHUNK_LINES: usize = 30;
const K1: f32 = 1.2;
const B: f32 = 0.75;
// Trechos sugeridos no máximo, e um por arquivo: mais arquivos diferentes ajudam mais que dois trechos do mesmo.
const MAX_HITS: usize = 4;
// Abaixo desta pontuação é ruído. Trechos com menos de `RELATIVE_CUT` da melhor pontuação também saem.
const MIN_SCORE: f32 = 1.5;
// Termos diferentes da consulta que um trecho precisa ter (quando a consulta tem ao menos esses). Uma
// palavra solta do pedido ("tudo", "fazer") aparece em qualquer documentação em português.
const MIN_MATCHED_TERMS: usize = 2;
const RELATIVE_CUT: f32 = 0.5;
const MAX_LINE: usize = 110;
const TTL: Duration = Duration::from_secs(30);

struct Chunk {
    path: String,
    // Número da primeira linha (a partir de 1) e as linhas, para mostrar a melhor.
    start: usize,
    lines: Vec<String>,
    len: usize,
}

struct Index {
    root: PathBuf,
    chunks: Vec<Chunk>,
    // termo → (trecho, ocorrências no trecho)
    postings: HashMap<String, Vec<(usize, u32)>>,
    avg_len: f32,
}

#[derive(Default)]
pub struct Bm25Index {
    cache: Mutex<Option<(Instant, Index)>>,
}

// Termos de um texto: separados como nos símbolos (snake_case, camelCase), em minúsculas e sem acentos.
fn folded_terms(text: &str) -> Vec<String> {
    terms(text).iter().map(|t| normalize(t)).collect()
}

// Termos da tarefa, mais as traduções dos termos comuns em português. Sem repetição.
fn query_terms(task: &str) -> Vec<String> {
    let mut out = folded_terms(task);
    for extra in broaden(&[normalize(task)]) {
        out.extend(folded_terms(&extra));
    }
    out.sort();
    out.dedup();
    out
}

// O termo do índice conta como o da consulta: igual, ou um começa com o outro (a partir de 4 letras),
// para cobrir plural e sufixos sem um radicalizador (widget/widgets, render/renderer). Como no `SymbolIndex`.
fn same_word(query: &str, term: &str) -> bool {
    term == query || (query.len() >= 4 && term.starts_with(query)) || (term.len() >= 4 && query.starts_with(term))
}

fn build(root: &Path) -> Index {
    let mut chunks = Vec::new();
    let mut postings: HashMap<String, Vec<(usize, u32)>> = HashMap::new();
    for file in walk(root, root, false).entries {
        let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("");
        if !EXTENSIONS.contains(&ext) || fs::metadata(&file).map(|m| m.len() > MAX_FILE_BYTES).unwrap_or(true) {
            continue;
        }
        let Ok(content) = fs::read_to_string(&file) else { continue };
        let path = relative(root, &file);
        let path_terms = folded_terms(&path);
        let lines: Vec<&str> = content.lines().collect();
        // Os testes de um arquivo Rust repetem o vocabulário dele e afogam o código que importa.
        let end = if ext == "rs" { lines.iter().position(|l| l.starts_with("#[cfg(test)]")).unwrap_or(lines.len()) } else { lines.len() };
        for (n, window) in lines[..end].chunks(CHUNK_LINES).enumerate() {
            let mut tf: HashMap<String, u32> = HashMap::new();
            // O caminho conta uma vez em cada trecho: "theme.rs" ajuda a achar a cor.
            for t in window.iter().flat_map(|l| folded_terms(l)).chain(path_terms.iter().cloned()) {
                *tf.entry(t).or_insert(0) += 1;
            }
            let len = tf.values().sum::<u32>() as usize;
            if len == 0 {
                continue;
            }
            let id = chunks.len();
            for (term, count) in tf {
                postings.entry(term).or_default().push((id, count));
            }
            chunks.push(Chunk { path: path.clone(), start: n * CHUNK_LINES + 1, lines: window.iter().map(|l| l.to_string()).collect(), len });
        }
    }
    let avg_len = if chunks.is_empty() { 1.0 } else { chunks.iter().map(|c| c.len).sum::<usize>() as f32 / chunks.len() as f32 };
    Index { root: root.to_path_buf(), chunks, postings, avg_len }
}

impl Index {
    fn idf(&self, term: &str) -> f32 {
        let n = self.chunks.len() as f32;
        let df = self.postings.get(term).map_or(0, Vec::len) as f32;
        (1.0 + (n - df + 0.5) / (df + 0.5)).ln()
    }

    // Os melhores trechos para a consulta, um por arquivo, com a pontuação.
    fn search(&self, query: &[String]) -> Vec<(f32, usize)> {
        let mut scores: HashMap<usize, (f32, usize)> = HashMap::new();
        for q in query {
            // Cada termo da consulta vale uma vez por trecho: a melhor das suas variantes (widget, widgets).
            let mut best: HashMap<usize, f32> = HashMap::new();
            for (term, list) in self.postings.iter().filter(|(t, _)| same_word(q, t)) {
                let idf = self.idf(term);
                for &(id, tf) in list {
                    let tf = tf as f32;
                    let norm = 1.0 - B + B * self.chunks[id].len as f32 / self.avg_len;
                    let score = idf * tf * (K1 + 1.0) / (tf + K1 * norm);
                    let slot = best.entry(id).or_insert(0.0);
                    *slot = slot.max(score);
                }
            }
            for (id, score) in best {
                let entry = scores.entry(id).or_insert((0.0, 0));
                entry.0 += score;
                entry.1 += 1;
            }
        }
        let needed = MIN_MATCHED_TERMS.min(query.len());
        let mut ranked: Vec<(f32, usize)> = scores.into_iter().filter(|(_, (_, matched))| *matched >= needed).map(|(id, (s, _))| (s, id)).collect();
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| self.chunks[a.1].path.cmp(&self.chunks[b.1].path)).then(a.1.cmp(&b.1)));
        let Some(&(top, _)) = ranked.first() else { return Vec::new() };
        if top < MIN_SCORE {
            return Vec::new();
        }
        let mut seen: Vec<&str> = Vec::new();
        ranked
            .into_iter()
            .filter(|(s, _)| *s >= top * RELATIVE_CUT)
            .filter(|(_, id)| {
                let path = self.chunks[*id].path.as_str();
                let new = !seen.contains(&path);
                if new {
                    seen.push(path);
                }
                new
            })
            .take(MAX_HITS)
            .collect()
    }

    // A linha do trecho que mais pesa para a consulta: é ela que vai para o modelo.
    fn best_line(&self, id: usize, query: &[String]) -> (usize, String) {
        let chunk = &self.chunks[id];
        let weight = |line: &str| -> f32 {
            let found = folded_terms(line);
            query.iter().filter(|q| found.iter().any(|t| same_word(q, t))).map(|q| self.idf(q)).sum()
        };
        let (i, line) = chunk
            .lines
            .iter()
            .enumerate()
            .max_by(|a, b| weight(a.1).total_cmp(&weight(b.1)).then(b.0.cmp(&a.0)))
            .map(|(i, l)| (i, l.as_str()))
            .unwrap_or((0, ""));
        (chunk.start + i, line.trim().chars().take(MAX_LINE).collect())
    }
}

impl Retriever for Bm25Index {
    fn retrieve(&self, root: &Path, task: &str) -> Option<String> {
        let query = query_terms(task);
        if query.is_empty() {
            return None;
        }
        let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        if cache.as_ref().is_none_or(|(at, index)| at.elapsed() > TTL || index.root != root) {
            *cache = Some((Instant::now(), build(root)));
        }
        let (_, index) = cache.as_ref()?;
        let hits = index.search(&query);
        if hits.is_empty() {
            return None;
        }
        let lines: Vec<String> = hits
            .iter()
            .map(|&(_, id)| {
                let (line, text) = index.best_line(id, &query);
                format!("{}:{line}: {text}", index.chunks[id].path)
            })
            .collect();
        Some(format!("[Pistas da busca no projeto: confira com read_file (start_line/end_line) antes de afirmar]\n{}", lines.join("\n")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("brickbot-bm25-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("src/ui/widgets")).unwrap();
        fs::create_dir_all(dir.join("target")).unwrap();
        fs::write(dir.join("src/ui/theme.rs"), "//! Cores da interface.\nuse ratatui::style::Color;\n\npub const ACCENT: Color = Color::Yellow;\npub const MUTED: Color = Color::Gray;\n").unwrap();
        fs::write(dir.join("src/ui/widgets/status.rs"), "use crate::ui::theme::ACCENT;\n\n// Barra de status: fase atual em destaque.\npub fn render() {}\n").unwrap();
        fs::write(dir.join("src/main.rs"), "mod ui;\nfn main() { ui::run(); }\n").unwrap();
        fs::write(dir.join("target/theme.rs"), "pub const ACCENT: Color = Color::Yellow;\n").unwrap();
        fs::write(dir.join("src/other.rs"), "pub fn x() {}\n#[cfg(test)]\nmod t { fn yellow_yellow_yellow() {} }\n").unwrap();
        dir
    }

    #[test]
    fn a_portuguese_request_finds_the_english_code() {
        let dir = project("pt");
        let out = Bm25Index::default().retrieve(&dir, "troque a cor amarela da interface para vermelho").unwrap();
        let first = out.lines().nth(1).unwrap();
        assert!(first.starts_with("src/ui/theme.rs:4: pub const ACCENT: Color = Color::Yellow;"), "{out}");
        assert!(!out.contains("target/"), "pastas geradas ficam de fora: {out}");
        assert!(!out.contains("src/other.rs"), "os testes não entram no índice: {out}");
    }

    #[test]
    fn content_words_find_the_file_even_without_a_symbol() {
        let dir = project("content");
        let out = Bm25Index::default().retrieve(&dir, "onde fica a barra de status?").unwrap();
        assert!(out.lines().nth(1).unwrap().starts_with("src/ui/widgets/status.rs:3:"), "{out}");
    }

    #[test]
    fn a_task_with_no_match_adds_nothing() {
        let dir = project("none");
        assert_eq!(Bm25Index::default().retrieve(&dir, "olá, tudo bem?"), None);
        assert_eq!(Bm25Index::default().retrieve(&dir, ""), None);
    }

    #[test]
    fn rarer_terms_weigh_more_and_hits_are_one_per_file() {
        let dir = project("rare");
        let out = Bm25Index::default().retrieve(&dir, "ACCENT MUTED theme").unwrap();
        let files: Vec<&str> = out.lines().skip(1).map(|l| l.split(':').next().unwrap()).collect();
        assert_eq!(files.first(), Some(&"src/ui/theme.rs"), "{out}");
        let mut unique = files.clone();
        unique.dedup();
        assert_eq!(unique.len(), files.len(), "um trecho por arquivo: {out}");
    }

    #[test]
    fn the_index_follows_the_root() {
        let a = project("root-a");
        let b = std::env::temp_dir().join(format!("brickbot-bm25-root-b-{}", std::process::id()));
        let _ = fs::remove_dir_all(&b);
        fs::create_dir_all(&b).unwrap();
        fs::write(b.join("notas.md"), "A capital do Brasil é Brasília.\n").unwrap();
        fs::write(b.join("receita.md"), "Bolo de fubá com café.\n").unwrap();
        fs::write(b.join("lista.txt"), "alfa\nbeta\ngama\n").unwrap();
        let index = Bm25Index::default();
        assert!(index.retrieve(&a, "cor amarela").is_some());
        let out = index.retrieve(&b, "qual é a capital do Brasil").unwrap();
        assert!(out.contains("notas.md:1:"), "{out}");
    }
}
