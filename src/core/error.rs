//! Erros do core, com a categoria. Quem chama decide o que fazer pela categoria (ex.: um argumento inválido
//! volta ao modelo; uma falha de provedor interrompe o turno), sem ler a mensagem.
//!
//! A mensagem (`Display`) é a que o usuário e o modelo leem, em português, e não muda com a categoria.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    // Configuração do agente: TOML inválido, limite fora da faixa, ferramenta ou recuperador desconhecido.
    Config(String),
    // Argumento de ferramenta que não confere com o schema (ausente, tipo errado, valor fora do previsto).
    Argument(String),
    // Caminho que não pode ser resolvido com segurança dentro do projeto (absoluto, `..`, link para fora).
    Sandbox(String),
    // Skill que não carrega, não existe ou não pode ser lida.
    Skill(String),
    // Modelo ou provedor: falha de rede, resposta inválida, contexto que não cabe.
    Model(String),
    // Chave de acesso recusada pelo provedor (HTTP 401 ou 403). Diferente de falha de rede: a chave está errada.
    Auth(String),
    // Estado da sessão: uma operação que não vale agora (ex.: modo Plan, turno em andamento).
    Session(String),
    // Falha de uma ferramenta ao agir no mundo: arquivo que não abre, processo que não sobe ou estoura o prazo.
    Tool(String),
}

impl Error {
    // A mensagem, sem a categoria.
    pub fn message(&self) -> &str {
        match self {
            Error::Config(m) | Error::Argument(m) | Error::Sandbox(m) | Error::Skill(m) | Error::Model(m) | Error::Session(m) | Error::Auth(m) | Error::Tool(m) => m,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for Error {}

// Para as fronteiras que ainda pedem texto (a TUI, o modo simples): a mensagem sai com a categoria descartada.
impl From<Error> for String {
    fn from(e: Error) -> String {
        e.message().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_message_is_the_same_whatever_the_category() {
        assert_eq!(Error::Sandbox("fora do projeto".into()).to_string(), "fora do projeto");
        assert_eq!(String::from(Error::Argument("faltam path".into())), "faltam path");
    }

    #[test]
    fn the_category_is_part_of_the_value() {
        assert_ne!(Error::Argument("x".into()), Error::Model("x".into()));
    }
}
