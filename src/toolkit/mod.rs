//! Toolkit: ferramentas prontas e opcionais, construídas sobre o contrato `Tool` do core.
//!
//! `builtin_catalog` resolve nomes (os do TOML) em ferramentas. Um fork soma as suas ao registro
//! com `Registry::with_tool`, sem tocar no core.

pub mod children;
pub mod claims;
pub mod command;
#[cfg(feature = "http")]
pub mod fetch;
pub mod fs;
#[cfg(feature = "http")]
pub mod search;
pub mod process;
pub mod script;
pub mod verify;

use crate::core::error::Error;
use crate::core::retrieve::{Chain, Retriever};
use crate::core::tool::{Registry, Tool};

// Nomes das ferramentas embutidas, na ordem padrão. `fetch` só existe com a feature `http`.
#[cfg(feature = "http")]
pub const BUILTIN_TOOLS: &[&str] =
    &["list_dir", "read_file", "grep_files", "find_files", "edit_file", "create_file", "create_dir", "delete_file", "run_script", "run_python", "run_command", "fetch", "search"];
#[cfg(not(feature = "http"))]
pub const BUILTIN_TOOLS: &[&str] =
    &["list_dir", "read_file", "grep_files", "find_files", "edit_file", "create_file", "create_dir", "delete_file", "run_script", "run_python", "run_command"];

// Constrói uma ferramenta embutida pelo nome. Nome desconhecido devolve `None`.
pub fn builtin_catalog(name: &str) -> Option<Box<dyn Tool>> {
    match name {
        "list_dir" => Some(Box::new(fs::ListDir)),
        "read_file" => Some(Box::new(fs::ReadFile)),
        "grep_files" => Some(Box::new(fs::GrepFiles)),
        "find_files" => Some(Box::new(fs::FindFiles)),
        "edit_file" => Some(Box::new(fs::EditFile)),
        "create_file" => Some(Box::new(fs::CreateFile)),
        "create_dir" => Some(Box::new(fs::CreateDir)),
        "delete_file" => Some(Box::new(fs::DeleteFile)),
        "run_script" => Some(Box::new(script::RunScript)),
        "run_python" => Some(Box::new(script::RunPython)),
        "run_command" => Some(Box::new(command::RunCommand)),
        #[cfg(feature = "http")]
        "fetch" => Some(Box::new(fetch::Fetch)),
        #[cfg(feature = "http")]
        "search" => Some(Box::new(search::Search)),
        _ => None,
    }
}

// Monta um registro com as ferramentas embutidas pelos nomes dados (ex.: o campo `tools` do TOML).
// Nome desconhecido ou repetido é erro, para que um erro de digitação não passe despercebido.
pub fn registry_from_names<S: AsRef<str>>(names: &[S]) -> Result<Registry, Error> {
    let mut tools: Vec<Box<dyn Tool>> = Vec::with_capacity(names.len());
    for name in names {
        let name = name.as_ref();
        if tools.iter().any(|t| t.name() == name) {
            return Err(Error::Config(format!("ferramenta repetida na configuração: {name}")));
        }
        let tool = builtin_catalog(name).ok_or_else(|| Error::Config({
            format!("ferramenta desconhecida na configuração: {name}. Disponíveis: {}", BUILTIN_TOOLS.join(", "))
        }))?;
        tools.push(tool);
    }
    if tools.is_empty() {
        return Err(Error::Config("nenhuma ferramenta configurada".into()));
    }
    Ok(Registry::new(tools))
}

// Recuperadores embutidos, pelos nomes do campo `retrieval` do TOML.
pub const BUILTIN_RETRIEVERS: &[&str] = &["symbols", "mentions", "bm25"];
// O que vale quando a configuração não diz: o índice de símbolos, como antes da chave existir.
pub const DEFAULT_RETRIEVAL: &[&str] = &["symbols"];

// Constrói um recuperador embutido pelo nome. Nome desconhecido devolve `None`.
pub fn retriever_catalog(name: &str) -> Option<Box<dyn Retriever>> {
    match name {
        "symbols" => Some(Box::new(fs::SymbolIndex::default())),
        "mentions" => Some(Box::new(fs::FileMentions)),
        "bm25" => Some(Box::new(fs::Bm25Index::default())),
        _ => None,
    }
}

// Monta a recuperação pelos nomes dados, na ordem. Lista vazia desliga (`None`); nome desconhecido ou
// repetido é erro, como nas ferramentas.
pub fn retriever_from_names<S: AsRef<str>>(names: &[S]) -> Result<Option<Box<dyn Retriever>>, Error> {
    let mut seen: Vec<&str> = Vec::new();
    let mut parts: Vec<Box<dyn Retriever>> = Vec::new();
    for name in names {
        let name = name.as_ref();
        if seen.contains(&name) {
            return Err(Error::Config(format!("recuperador repetido na configuração: {name}")));
        }
        seen.push(name);
        parts.push(retriever_catalog(name).ok_or_else(|| Error::Config({
            format!("recuperador desconhecido na configuração: {name}. Disponíveis: {}", BUILTIN_RETRIEVERS.join(", "))
        }))?);
    }
    Ok(match parts.len() {
        0 => None,
        1 => parts.pop(),
        _ => Some(Box::new(Chain(parts))),
    })
}

// Todas as ferramentas embutidas.
pub fn default_registry() -> Registry {
    registry_from_names(BUILTIN_TOOLS).expect("as ferramentas embutidas existem")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::config::AgentConfig;

    #[test]
    fn unknown_tool_name_is_an_error() {
        let err = registry_from_names(&["read_fil"]).err().expect("deveria falhar");
        assert!(err.to_string().contains("read_fil"), "{err}");
    }

    #[test]
    fn repeated_and_empty_tool_lists_are_errors() {
        assert!(registry_from_names(&["read_file", "read_file"]).is_err());
        assert!(registry_from_names::<&str>(&[]).is_err());
    }

    #[test]
    fn the_bundled_config_names_only_known_tools() {
        let cfg = AgentConfig::from_toml(include_str!("../../agents/brickbot.toml")).unwrap();
        // Sem a feature `http`, `fetch` e `search` do agente embutido não existem nesta compilação.
        let tools: Vec<&String> = cfg.tools.iter().filter(|t| cfg!(feature = "http") || !matches!(t.as_str(), "fetch" | "search")).collect();
        assert_eq!(registry_from_names(&tools).unwrap().names().len(), BUILTIN_TOOLS.len());
    }

    #[test]
    fn retrievers_are_resolved_by_name() {
        assert!(retriever_from_names::<&str>(&[]).unwrap().is_none(), "lista vazia desliga");
        assert!(retriever_from_names(DEFAULT_RETRIEVAL).unwrap().is_some());
        assert!(retriever_from_names(BUILTIN_RETRIEVERS).unwrap().is_some());
        let err = retriever_from_names(&["bm52"]).err().unwrap();
        assert!(err.to_string().contains("bm52") && err.to_string().contains("bm25"), "{err}");
        assert!(retriever_from_names(&["bm25", "bm25"]).is_err());
    }

    #[test]
    fn every_builtin_has_a_spec_named_after_it() {
        for name in BUILTIN_TOOLS {
            let spec = builtin_catalog(name).unwrap().spec();
            assert_eq!(&spec.name, name);
            assert!(!spec.description.is_empty());
            assert_eq!(spec.parameters["type"], "object");
        }
    }
}
