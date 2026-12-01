//! Arquivos citados no pedido, conferidos no disco antes do turno. "em calc.py troque..." e "leia
//! theme.rs" trazem o nome, mas um modelo pequeno não sabe se o caminho existe nem em que pasta está, e
//! gasta passos listando pastas. Aqui o harness confere: o arquivo existe onde foi dito, ou está em
//! outro lugar (um só, ou vários). Nome que não existe em lugar nenhum não gera pista (pode ser um
//! arquivo a criar).

use super::walk::same_name;
use crate::core::retrieve::Retriever;
use crate::core::sandbox::resolve;
use std::fs;
use std::path::Path;

// Citações conferidas por tarefa, no máximo.
const MAX_MENTIONS: usize = 5;
// Lugares listados quando há vários arquivos com o mesmo nome.
const MAX_PLACES: usize = 3;
const MAX_EXT_CHARS: usize = 6;
const MAX_DOTFILE_CHARS: usize = 20;

#[derive(Default)]
pub struct FileMentions;

// Palavras do pedido que parecem caminho de arquivo: `nome.ext` ou `pasta/nome.ext`, sem URL nem número.
fn mentions(task: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in task.split_whitespace() {
        let word = word.trim_matches(|c: char| matches!(c, ',' | ';' | ':' | '!' | '?' | '(' | ')' | '"' | '\'' | '`' | '[' | ']' | '{' | '}' | '<' | '>'));
        let word = word.trim_end_matches('.');
        if word.contains("://") || word.starts_with('/') || word.contains("..") {
            continue;
        }
        let name = word.rsplit('/').next().unwrap_or(word);
        let Some((stem, ext)) = name.rsplit_once('.') else { continue };
        // `.gitignore` e `.env` também são nomes de arquivo: sem nada antes do ponto, o nome todo vem depois.
        let max_ext = if stem.is_empty() { MAX_DOTFILE_CHARS } else { MAX_EXT_CHARS };
        let plausible_ext = !ext.is_empty() && ext.len() <= max_ext && ext.chars().all(|c| c.is_ascii_alphanumeric()) && ext.chars().any(|c| c.is_ascii_alphabetic());
        let plausible_stem = stem.is_empty() || stem.chars().any(|c| c.is_alphabetic());
        if plausible_ext && plausible_stem && word.chars().all(|c| c.is_alphanumeric() || "._-/".contains(c)) && !out.iter().any(|w| w == word) {
            out.push(word.to_string());
        }
        if out.len() == MAX_MENTIONS {
            break;
        }
    }
    out
}

fn lines_of(path: &Path) -> Option<usize> {
    fs::read_to_string(path).ok().map(|c| c.lines().count())
}

fn describe(root: &Path, word: &str) -> Option<String> {
    let rel = word.trim_start_matches("./");
    if let Ok(path) = resolve(root, rel)
        && path.is_file()
    {
        let size = lines_of(&path).map(|n| format!(" ({n} linha{})", if n == 1 { "" } else { "s" })).unwrap_or_default();
        return Some(format!("- {rel}: existe{size}"));
    }
    match same_name(root, rel).as_slice() {
        [] => None,
        [only] => Some(format!("- {rel}: não existe nesse caminho; o arquivo com esse nome é {only}")),
        many => {
            let shown: Vec<&str> = many.iter().take(MAX_PLACES).map(String::as_str).collect();
            let more = if many.len() > MAX_PLACES { format!(" e mais {}", many.len() - MAX_PLACES) } else { String::new() };
            Some(format!("- {rel}: não existe nesse caminho; há arquivos com esse nome em {}{more}", shown.join(", ")))
        }
    }
}

impl Retriever for FileMentions {
    fn retrieve(&self, root: &Path, task: &str) -> Option<String> {
        let words = mentions(task);
        if words.is_empty() {
            return None;
        }
        let lines: Vec<String> = words.iter().filter_map(|w| describe(root, w)).collect();
        if lines.is_empty() {
            return None;
        }
        Some(format!("[Arquivos citados no pedido, conferidos no disco]\n{}", lines.join("\n")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("brickbot-mentions-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("src/ui")).unwrap();
        fs::create_dir_all(dir.join("a")).unwrap();
        fs::create_dir_all(dir.join("b")).unwrap();
        fs::write(dir.join("calc.py"), "print(soma(3, 4))\n").unwrap();
        fs::write(dir.join("src/ui/theme.rs"), "a\nb\n").unwrap();
        fs::write(dir.join("a/mod.rs"), "").unwrap();
        fs::write(dir.join("b/mod.rs"), "").unwrap();
        fs::write(dir.join(".gitignore"), "target/\n").unwrap();
        dir.canonicalize().unwrap()
    }

    #[test]
    fn words_that_look_like_files_are_found() {
        assert_eq!(mentions("em calc.py troque soma(3, 4) por soma(10, 20)."), vec!["calc.py"]);
        assert_eq!(mentions("leia `src/ui/theme.rs`, e o .gitignore"), vec!["src/ui/theme.rs", ".gitignore"]);
        assert!(mentions("quanto é 3.5 vezes 2? veja https://x.com/a.html e /etc/hosts.txt").is_empty());
        assert!(mentions("o qwen3.5 é bom; o../x.rs não").is_empty());
        assert!(mentions("olá, tudo bem?").is_empty());
    }

    #[test]
    fn the_hint_says_where_each_cited_file_is() {
        let dir = project("where");
        let out = FileMentions.retrieve(&dir, "em calc.py e theme.rs, e também mod.rs e .gitignore").unwrap();
        assert!(out.contains("- calc.py: existe (1 linha)"), "{out}");
        assert!(out.contains("- theme.rs: não existe nesse caminho; o arquivo com esse nome é src/ui/theme.rs"), "{out}");
        assert!(out.contains("- mod.rs: não existe nesse caminho; há arquivos com esse nome em a/mod.rs, b/mod.rs"), "{out}");
        assert!(out.contains("- .gitignore: existe (1 linha)"), "{out}");
    }

    #[test]
    fn a_file_that_does_not_exist_anywhere_adds_nothing() {
        let dir = project("new");
        assert_eq!(FileMentions.retrieve(&dir, "crie um arquivo hello.txt com ola"), None);
    }
}
