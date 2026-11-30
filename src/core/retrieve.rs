//! Recuperação antes do turno: quem sabe o que é "código" (ex.: `toolkit::fs::SymbolIndex`) sugere
//! trechos prováveis para a tarefa, e a sessão os anexa à mensagem. O core não sabe de arquivos.

use std::path::Path;

pub trait Retriever {
    // Texto curto com o que provavelmente importa para `task`, ou `None` se nada se destaca.
    fn retrieve(&self, root: &Path, task: &str) -> Option<String>;
}

// Vários recuperadores, na ordem dada: as pistas de cada um, separadas por uma linha em branco.
pub struct Chain(pub Vec<Box<dyn Retriever>>);

impl Retriever for Chain {
    fn retrieve(&self, root: &Path, task: &str) -> Option<String> {
        let parts: Vec<String> = self.0.iter().filter_map(|r| r.retrieve(root, task)).collect();
        (!parts.is_empty()).then(|| parts.join("\n\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixed(Option<&'static str>);

    impl Retriever for Fixed {
        fn retrieve(&self, _root: &Path, _task: &str) -> Option<String> {
            self.0.map(str::to_string)
        }
    }

    #[test]
    fn a_chain_joins_what_each_retriever_found() {
        let root = Path::new(".");
        let chain = Chain(vec![Box::new(Fixed(Some("a"))), Box::new(Fixed(None)), Box::new(Fixed(Some("b")))]);
        assert_eq!(chain.retrieve(root, "x").as_deref(), Some("a\n\nb"));
        assert_eq!(Chain(vec![Box::new(Fixed(None))]).retrieve(root, "x"), None);
        assert_eq!(Chain(Vec::new()).retrieve(root, "x"), None);
    }
}
