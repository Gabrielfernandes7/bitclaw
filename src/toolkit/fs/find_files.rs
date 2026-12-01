//! `find_files`: acha arquivos e pastas pelo nome ou pelo caminho, em todas as subpastas.
//! É outra operação que `grep_files`: aqui não se lê o conteúdo. Serve para "onde fica o widget de
//! status?" sem percorrer pasta por pasta com `list_dir`.

use crate::core::error::Error;
use super::query::{self, broaden, find_any, normalize};
use super::walk::{relative, walk};
use crate::core::sandbox::resolve;
use crate::core::tool::{Outcome, Tool, ToolContext, ToolSpec, wrap};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

// Caminhos devolvidos no máximo.
const MAX_RESULTS: usize = 40;

pub struct FindFiles;

impl Tool for FindFiles {
    fn name(&self) -> &'static str {
        "find_files"
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec::new(
            "find_files",
            "Acha arquivos e pastas pelo NOME ou caminho (não lê o conteúdo), em todas as subpastas. \
             Ignora maiúsculas e acentos; separe alternativas com | (ex.: \"theme|color\", \"widgets/status\"). \
             Para listar ou contar arquivos de um tipo, use ext (ex.: {\"ext\": \"rs\"}): a resposta diz o total. \
             Use quando souber parte do nome; para texto dentro dos arquivos use grep_files.",
            json!({
                "type": "object",
                "properties": {
                    "pattern": {"type": "string", "description": "Parte do nome ou do caminho; alternativas separadas por |"},
                    "ext": {"type": "string", "description": "Extensão do arquivo, sem o ponto (ex.: rs, md)"},
                    "path": {"type": "string", "description": "Pasta onde procurar; padrão \".\" (o projeto todo)"}
                }
            }),
        )
    }

    fn annotations(&self) -> crate::core::tool::Annotations {
        crate::core::tool::Annotations { read_only: true, destructive: false, idempotent: true }
    }

    // `pattern` que só pode significar uma extensão ("*.rs", ".rs"): o modelo quis `ext`. Conserta antes de
    // rodar e avisa. Padrão ambíguo (só curingas) não é consertado: `find` responde ensinando o parâmetro.
    fn repair(&self, _ctx: &ToolContext, args: &Value) -> Option<(Value, String)> {
        if args.get("ext").and_then(Value::as_str).is_some_and(|e| !e.trim().is_empty()) {
            return None;
        }
        let pattern = args.get("pattern")?.as_str()?;
        let ext = extension_in(pattern)?;
        let mut fixed = args.clone();
        fixed.as_object_mut()?.remove("pattern");
        fixed["ext"] = Value::String(ext.clone());
        Some((fixed, format!("[\"{}\" é uma extensão; usei ext \"{ext}\". Para um tipo de arquivo, o parâmetro certo é ext.]", pattern.trim())))
    }

    fn run(&self, ctx: &ToolContext, args: &Value) -> Outcome {
        wrap(find(ctx.root, args).map(Outcome::Done))
    }
}

// A extensão que um padrão como "*.rs" ou ".rs" pede, em minúsculas. Qualquer outro padrão é um nome.
fn extension_in(pattern: &str) -> Option<String> {
    let p = pattern.trim();
    let rest = p.strip_prefix('*').unwrap_or(p).strip_prefix('.')?;
    (!rest.is_empty() && rest.len() <= 8 && rest.chars().all(|c| c.is_ascii_alphanumeric())).then(|| rest.to_lowercase())
}

// Padrão só de curingas ("." "*" "**" "./" "*.*"): casa com tudo e não filtra nada.
fn is_wildcard(pattern: &str) -> bool {
    !pattern.is_empty() && pattern.chars().all(|c| matches!(c, '.' | '*' | '/'))
}

fn find(root: &Path, args: &Value) -> Result<String, Error> {
    let pattern = args.get("pattern").and_then(Value::as_str).map(str::trim).filter(|p| !p.is_empty());
    let ext = args.get("ext").and_then(Value::as_str).map(|e| e.trim().trim_start_matches('.').to_lowercase()).filter(|e| !e.is_empty());
    if pattern.is_none() && ext.is_none() {
        return Err(Error::Tool("informe 'pattern' (parte do nome) ou 'ext' (extensão, ex.: rs)".into()));
    }
    if ext.is_none() && pattern.is_some_and(is_wildcard) {
        return Err(Error::Argument(format!(
            "o pattern \"{}\" casa com tudo e não filtra nada. Para listar ou contar arquivos de um tipo, use ext (ex.: {{\"ext\": \"rs\"}}); para achar pelo nome, passe parte do nome.",
            pattern.unwrap_or_default()
        )));
    }
    let start = resolve(root, args.get("path").and_then(Value::as_str).unwrap_or("."))?;
    let walked = walk(root, &start, true);
    if let Some(ext) = ext {
        let terms = pattern.map(query::terms).unwrap_or_default();
        return Ok(by_extension(root, &walked.entries, &ext, &terms, walked.skipped));
    }
    let pattern = pattern.unwrap_or_default();
    let terms = query::terms(pattern);
    if terms.is_empty() {
        return Err(Error::Tool("'pattern' vazio".into()));
    }

    let found = matching(root, &walked.entries, &terms);
    if !found.is_empty() {
        return Ok(render(found));
    }
    let wider = broaden(&terms);
    let found = matching(root, &walked.entries, &wider);
    if !wider.is_empty() && !found.is_empty() {
        return Ok(format!("nada com \"{pattern}\" no nome; busca ampliada com \"{}\":\n{}", wider.join("|"), render(found)));
    }
    let mut msg = format!(
        "nenhum arquivo ou pasta com \"{pattern}\" no nome ({} caminhos vistos). Tente parte do nome em inglês, \
         ou grep_files para procurar no conteúdo.",
        walked.entries.len()
    );
    if walked.skipped > 0 {
        msg.push_str(&format!(" {} itens ocultos ou ignorados (.gitignore, target) ficaram de fora.", walked.skipped));
    }
    Ok(msg)
}

// Caminhos relativos (pastas com `/` no fim) cujo caminho contém um dos termos.
fn matching(root: &Path, entries: &[PathBuf], terms: &[String]) -> Vec<String> {
    if terms.is_empty() {
        return Vec::new();
    }
    entries
        .iter()
        .filter_map(|p| {
            let rel = relative(root, p);
            find_any(&normalize(&rel), terms)?;
            Some(if p.is_dir() { format!("{rel}/") } else { rel })
        })
        .collect()
}

fn render(mut found: Vec<String>) -> String {
    let total = found.len();
    found.truncate(MAX_RESULTS);
    if total > MAX_RESULTS {
        found.push(format!("[mostrando {MAX_RESULTS} de {total} caminhos; refine o nome ou a pasta]"));
    }
    found.join("\n")
}

// Arquivos com a extensão dada (e, se houver, que casam com o padrão). Responde com o total antes da lista,
// para contar não depender de o modelo somar linhas.
fn by_extension(root: &Path, entries: &[PathBuf], ext: &str, terms: &[String], skipped: usize) -> String {
    let found: Vec<String> = entries
        .iter()
        .filter(|p| !p.is_dir() && p.extension().is_some_and(|e| e.to_string_lossy().to_lowercase() == ext))
        .map(|p| relative(root, p))
        .filter(|rel| terms.is_empty() || find_any(&normalize(rel), terms).is_some())
        .collect();
    if found.is_empty() {
        let mut msg = format!("nenhum arquivo .{ext} encontrado.");
        if skipped > 0 {
            msg.push_str(&format!(" {skipped} itens ocultos ou ignorados (.gitignore, target) ficaram de fora."));
        }
        return msg;
    }
    let total = found.len();
    let word = if total == 1 { "arquivo" } else { "arquivos" };
    let mut out = vec![format!("{total} {word} .{ext}")];
    out.extend(found.into_iter().take(MAX_RESULTS));
    if total > MAX_RESULTS {
        out.push(format!("[mostrando {MAX_RESULTS} de {total}; refine a pasta ou o padrão]"));
    }
    out.join("\n")
}
