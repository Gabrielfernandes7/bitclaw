//! O que um turno produz e como ele avisa o mundo: `Progress`, `Silent`, `Action` e `TurnReport`.

use super::model::Chunk;
use crate::core::context::Trim;
use crate::core::tool::Outcome;
use serde_json::Value;
use std::time::Duration;

// Recebe sinais de progresso do loop, para a interface mostrar que o modelo está trabalhando.
pub trait Progress {
    fn model_waiting(&self, waiting: bool);

    // Uma ferramenta foi chamada, com os argumentos enviados pelo modelo.
    fn tool_call(&self, _name: &str, _args: &Value) {}

    // A ferramenta terminou (ou foi recusada): a interface mostra o resultado na hora.
    fn tool_done(&self, _name: &str, _args: &Value, _outcome: &Outcome) {}

    // O usuário pediu para interromper. O loop confere entre uma chamada ao modelo e outra:
    // uma requisição em andamento não é abortada, mas o turno para assim que ela volta.
    fn cancelled(&self) -> bool {
        false
    }

    // Uma chamada ao modelo terminou: tokens de entrada e de saída, quando o provedor informou.
    fn model_tokens(&self, _prompt: Option<u64>, _output: Option<u64>) {}

    // O modelo raciocinou antes de responder: o texto do raciocínio, quando ele o enviou.
    fn model_reasoning(&self, _text: &str) {}

    // Texto que o modelo acabou de gerar, ainda no meio da chamada.
    fn model_chunk(&self, _chunk: Chunk) {}
}

// Progresso que não mostra nada (útil em testes e em agentes sem terminal).
pub struct Silent;

impl Progress for Silent {
    fn model_waiting(&self, _waiting: bool) {}
}

// Uma chamada de ferramenta feita pelo modelo e o que aconteceu com ela.
pub struct Action {
    pub name: String,
    pub args: Value,
    pub outcome: Outcome,
    // Veio do registro: a ferramenta altera arquivos.
    pub mutates: bool,
}

// Medidas de um turno: quanto o modelo trabalhou e quanto o harness fez sem ele. São a linha de base
// para comparar mudanças (ver docs/AVALIACAO.md); medir não muda o comportamento do turno.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TurnStats {
    // Chamadas ao modelo, contando a nova tentativa de uma resposta vazia e a resposta final sem ferramentas.
    pub model_calls: usize,
    // Tokens de entrada e de saída somados, nas chamadas em que o provedor informou.
    pub prompt_tokens: u64,
    pub output_tokens: u64,
    // A maior entrada de uma chamada: quanto o histórico chegou a pesar no turno.
    pub peak_prompt_tokens: u64,
    // Tempo esperando o modelo e tempo total do turno.
    pub model_time: Duration,
    pub elapsed: Duration,
    // Chamadas de ferramenta que o modelo pediu, rodando ou não.
    pub tool_calls: usize,
    // Leituras repetidas que não rodaram de novo.
    pub suppressed: usize,
    // Chamadas barradas antes de rodar: alteração já feita no turno, ferramenta fora da fase de exploração.
    pub blocked: usize,
    // Chamadas que o modelo escreveu como texto e o harness reconheceu.
    pub from_text: usize,
    // Leituras com argumento consertado pela ferramenta antes de rodar (`Tool::repair`).
    pub repaired: usize,
    // Respostas vazias pedidas de novo.
    pub empty_retries: usize,
    // Chamadas que falharam: argumentos fora do schema, ferramenta que não existe, falha da própria ferramenta.
    pub arg_errors: usize,
    pub unknown_tools: usize,
    pub tool_errors: usize,
    // Verificações automáticas que acharam problema numa alteração.
    pub verify_failures: usize,
    // Resultados idênticos a um que já estava no histórico, trocados por uma referência curta.
    pub deduplicated: usize,
    // Trabalho feito pelo harness, sem o modelo: caracteres anexados à tarefa pela recuperação, skills
    // anexadas pelo nome e caracteres da memória da sessão.
    pub retrieval_chars: usize,
    pub skills_attached: usize,
    pub memory_chars: usize,
    // Vezes que o gancho pediu uma correção e o turno rodou de novo (no máximo uma por tarefa).
    pub corrections: usize,
}

impl TurnStats {
    // Soma as medidas de outra rodada do mesmo turno (a repetição após uma correção).
    pub fn absorb(&mut self, other: &TurnStats) {
        self.model_calls += other.model_calls;
        self.prompt_tokens += other.prompt_tokens;
        self.output_tokens += other.output_tokens;
        self.peak_prompt_tokens = self.peak_prompt_tokens.max(other.peak_prompt_tokens);
        self.model_time += other.model_time;
        self.elapsed += other.elapsed;
        self.tool_calls += other.tool_calls;
        self.suppressed += other.suppressed;
        self.blocked += other.blocked;
        self.from_text += other.from_text;
        self.repaired += other.repaired;
        self.empty_retries += other.empty_retries;
        self.arg_errors += other.arg_errors;
        self.unknown_tools += other.unknown_tools;
        self.tool_errors += other.tool_errors;
        self.verify_failures += other.verify_failures;
        self.deduplicated += other.deduplicated;
        self.corrections += other.corrections;
    }
}

impl TurnStats {
    pub(super) fn add_tokens(&mut self, prompt: Option<u64>, output: Option<u64>) {
        if let Some(p) = prompt {
            self.prompt_tokens += p;
            self.peak_prompt_tokens = self.peak_prompt_tokens.max(p);
        }
        self.output_tokens += output.unwrap_or(0);
    }

    // Falhas de chamada, de qualquer tipo.
    pub fn errors(&self) -> usize {
        self.arg_errors + self.unknown_tools + self.tool_errors
    }

    // Uma linha `chave=valor`, estável, para o terminal e para `scripts/eval.sh` lerem.
    pub fn line(&self) -> String {
        format!(
            "[métricas] modelo={} tok_in={} tok_out={} pico={} ferramentas={} repetidas={} barradas={} texto={} reparadas={} vazias={} \
             erro_args={} erro_nome={} erro_ferr={} verif={} dedup={} recup={} skills={} memoria={} seg={:.1} seg_modelo={:.1}",
            self.model_calls,
            self.prompt_tokens,
            self.output_tokens,
            self.peak_prompt_tokens,
            self.tool_calls,
            self.suppressed,
            self.blocked,
            self.from_text,
            self.repaired,
            self.empty_retries,
            self.arg_errors,
            self.unknown_tools,
            self.tool_errors,
            self.verify_failures,
            self.deduplicated,
            self.retrieval_chars,
            self.skills_attached,
            self.memory_chars,
            self.elapsed.as_secs_f64(),
            self.model_time.as_secs_f64(),
        )
    }
}

// Registro do turno. O texto do modelo é só uma parte; as ações são o que o programa executou.
#[derive(Default)]
pub struct TurnReport {
    pub text: String,
    pub actions: Vec<Action>,
    pub error: Option<String>,
    // Descartes de histórico feitos durante o turno, para o terminal mostrar.
    pub trims: Vec<Trim>,
    // Avisos sobre o turno, preenchidos pelos `TurnHook` da sessão depois que ele termina.
    pub warnings: Vec<String>,
    pub stats: TurnStats,
}

impl TurnReport {
    // Quanto cada ferramenta devolveu ao modelo neste turno: (nome, chamadas, caracteres), das que
    // mais pesaram para as que menos. É o que mostra onde o contexto está sendo gasto.
    pub fn tool_usage(&self) -> Vec<(String, usize, usize)> {
        let mut rows: Vec<(String, usize, usize)> = Vec::new();
        for a in &self.actions {
            let chars = a.outcome.text().chars().count();
            match rows.iter_mut().find(|r| r.0 == a.name) {
                Some(r) => {
                    r.1 += 1;
                    r.2 += chars;
                }
                None => rows.push((a.name.clone(), 1, chars)),
            }
        }
        rows.sort_by_key(|r| std::cmp::Reverse(r.2));
        rows
    }

    // Uma linha com `tool_usage`, ou vazio se nenhuma ferramenta rodou.
    pub fn tool_usage_line(&self) -> String {
        let rows = self.tool_usage();
        if rows.is_empty() {
            return String::new();
        }
        let parts: Vec<String> = rows.iter().map(|(n, c, ch)| format!("{n} {c}× {ch} car.")).collect();
        format!("[ferramentas] {}", parts.join(", "))
    }

    // Houve alteração de fato no disco neste turno.
    pub fn changed(&self) -> bool {
        self.actions.iter().any(|a| a.mutates && matches!(a.outcome, Outcome::Done(_)))
    }

    // O modelo tentou alterar algo, com sucesso ou não.
    pub fn attempted_changes(&self) -> bool {
        self.actions.iter().any(|a| a.mutates)
    }
}
