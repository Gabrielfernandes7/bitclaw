//! Gancho pós-turno: política de domínio que o core não conhece.

use super::report::TurnReport;

// Roda depois de cada turno e devolve avisos para o usuário. O core não sabe o que é "arquivo" ou
// "remoção": quem sabe (ex.: `toolkit::claims`) se liga aqui. Um gancho só avisa, nunca bloqueia.
pub trait TurnHook {
    fn after_turn(&self, report: &TurnReport) -> Vec<String>;

    // Se o turno pede uma correção, devolve a mensagem que o modelo recebe antes de tentar de novo. A
    // sessão faz isso no máximo uma vez por tarefa. Padrão: nenhuma correção.
    fn correction(&self, _report: &TurnReport) -> Option<String> {
        None
    }
}
