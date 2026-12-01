//! O loop do turno: modelo → ferramentas → modelo, até a resposta final.

use crate::core::error::Error;
use super::guard::{LOOPING, LoopGuard};
use super::model::{ChatModel, Reply};
use super::report::{Action, Progress, TurnReport, TurnStats};
use super::verify::Verifier;
use super::text_calls::{calls_from_text, normalize_args};
use crate::core::context::{self, ContextManager};
use crate::core::tool::{Approver, Outcome, Registry, ToolContext, specs_value};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::Path;
use std::time::Instant;

pub const MAX_STEPS: usize = 8;
// Quantas vezes por turno uma resposta totalmente vazia (sem texto e sem chamada) é pedida de novo.
const MAX_EMPTY_RETRIES: usize = 2;
// Dito ao modelo, só na nova tentativa, quando a resposta veio vazia. Não entra no histórico.
const EMPTY_REPLY_NUDGE: &str = "Sua resposta anterior veio vazia. Se o pedido exige uma alteração ou leitura, chame a ferramenta agora, \
                                 com todos os argumentos preenchidos; se não, responda em texto.";
// Quantas leituras seguidas do mesmo arquivo valem num turno; da próxima em diante, o modelo é mandado responder.
const MAX_SAME_PATH_READS: usize = 3;
const REPEATED_CALL: &str = "o modelo repetiu a mesma chamada; interrompendo";
// Quantas falhas seguidas da mesma ferramenta encerram o turno.
pub const MAX_CONSECUTIVE_FAILURES: usize = 2;

// Limites de um turno. Os padrões são as constantes acima.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub max_steps: usize,
    pub max_consecutive_failures: usize,
    // Antes da primeira ação do turno, o modelo não vê as ferramentas destrutivas (editar, remover,
    // executar): primeiro olha o projeto. Desligado por padrão.
    pub phased: bool,
    // Teto, em caracteres, do resultado de uma ferramenta que volta ao modelo. 0 = sem teto.
    pub max_tool_output: usize,
    // Um resultado de leitura idêntico a um que já está no histórico volta como uma referência curta,
    // em vez de repetir o texto. A ferramenta roda do mesmo jeito: nada é pulado, só não se repete.
    pub dedup_results: bool,
}

impl Default for Limits {
    fn default() -> Self {
        Self { max_steps: MAX_STEPS, max_consecutive_failures: MAX_CONSECUTIVE_FAILURES, phased: false, max_tool_output: 0, dedup_results: false }
    }
}

// Resultados menores que isto vão inteiros mesmo repetidos: a referência não economizaria nada.
const MIN_DEDUP_CHARS: usize = 200;
const DEDUP_NOTE: &str = "[resultado idêntico a um que já está acima na conversa: nada mudou desde aquela leitura. Use aquele.]";

// Já há, no histórico, um resultado de ferramenta com exatamente este texto.
fn already_in_history(messages: &[Value], content: &str) -> bool {
    messages.iter().any(|m| m.get("role").and_then(Value::as_str) == Some("tool") && m.get("content").and_then(Value::as_str) == Some(content))
}

// Quantas vezes por turno a verificação automática pode devolver um problema ao modelo.
const MAX_VERIFY_ROUNDS: usize = 2;
// Resposta que cita um arquivo sem nenhuma ferramenta ter rodado no turno: volta uma vez para ler.
const MAX_CITE_RETRIES: usize = 1;
const CITE_NUDGE: &str = "Você citou {path} sem usar nenhuma ferramenta neste turno. Antes de responder, procure com \
grep_files usando termos do pedido (em português e em inglês), leia o trecho que ele achou com read_file, e responda \
só com o que a ferramenta devolveu. Se a busca não achar nada, diga isso.";
const FILE_EXTENSIONS: [&str; 14] = ["rs", "md", "toml", "py", "sh", "txt", "json", "svg", "lock", "yml", "yaml", "js", "ts", "html"];

// Primeiro caminho de arquivo que o texto cita (ex.: `src/app/tui/brand.rs`, `docs/MASCOTE.md`).
fn cited_file(text: &str) -> Option<&str> {
    text.split_whitespace()
        .map(|t| t.trim_matches(|c: char| !c.is_alphanumeric()))
        .find(|t| {
            let Some((stem, ext)) = t.rsplit_once('.') else { return false };
            !stem.is_empty() && !stem.ends_with('.') && FILE_EXTENSIONS.contains(&ext)
        })
}

// Corta `text` em `max` caracteres, dizendo quanto ficou de fora. `max == 0` não corta.
pub(crate) fn clip(text: String, max: usize) -> String {
    let total = text.chars().count();
    if max == 0 || total <= max {
        return text;
    }
    let kept: String = text.chars().take(max).collect();
    format!("{kept}\n[… {} caracteres omitidos; peça um trecho menor]", total - max)
}

// Roda o ciclo com os limites padrão. Ver `run_turn_with`.
pub fn run_turn(
    model: &dyn ChatModel,
    registry: &Registry,
    root: &Path,
    messages: &mut Vec<Value>,
    approver: &dyn Approver,
    ctx: &mut ContextManager,
    progress: &dyn Progress,
) -> Result<TurnReport, Error> {
    run_turn_with(model, registry, root, messages, approver, ctx, progress, Limits::default(), None)
}

// Motivo registrado quando o usuário interrompe o turno.
pub const INTERRUPTED: &str = "interrompido pelo usuário";


// Roda o ciclo até o modelo responder sem chamar ferramentas.
// Erros de ferramenta e de nome desconhecido voltam ao modelo como texto e ficam no relatório.
#[allow(clippy::too_many_arguments)]
pub fn run_turn_with(
    model: &dyn ChatModel,
    registry: &Registry,
    root: &Path,
    messages: &mut Vec<Value>,
    approver: &dyn Approver,
    ctx: &mut ContextManager,
    progress: &dyn Progress,
    limits: Limits,
    verifier: Option<&dyn Verifier>,
) -> Result<TurnReport, Error> {
    let started = Instant::now();
    let mut report = turn_loop(model, registry, root, messages, approver, ctx, progress, limits, verifier)?;
    report.stats.elapsed = started.elapsed();
    Ok(report)
}

// Uma chamada ao modelo, com o detector de laço vigiando a geração e as medidas do turno somadas.
// Devolve a resposta e se a geração foi cortada por laço.
fn ask_model(
    model: &dyn ChatModel,
    messages: &[Value],
    tools: &[crate::core::tool::ToolSpec],
    progress: &dyn Progress,
    stats: &mut TurnStats,
) -> Result<(Reply, bool), Error> {
    progress.model_waiting(true);
    let mut guard = LoopGuard::default();
    let started = Instant::now();
    let reply = model.complete_streaming(messages, tools, &mut |chunk| {
        progress.model_chunk(chunk);
        !progress.cancelled() && !guard.feed(chunk)
    });
    stats.model_time += started.elapsed();
    stats.model_calls += 1;
    progress.model_waiting(false);
    let reply = reply?;
    progress.model_tokens(reply.prompt_tokens, reply.output_tokens);
    stats.add_tokens(reply.prompt_tokens, reply.output_tokens);
    Ok((reply, guard.looping))
}

#[allow(clippy::too_many_arguments)]
fn turn_loop(
    model: &dyn ChatModel,
    registry: &Registry,
    root: &Path,
    messages: &mut Vec<Value>,
    approver: &dyn Approver,
    ctx: &mut ContextManager,
    progress: &dyn Progress,
    limits: Limits,
    verifier: Option<&dyn Verifier>,
) -> Result<TurnReport, Error> {
    let mut verify_rounds = 0;
    let mut report = TurnReport::default();
    let mut last_call: Option<String> = None;
    let mut repeats = 0;
    let mut failing: Option<(String, usize)> = None;
    // Alterações já executadas neste turno. Repetir a mesma alteração não a reaplica.
    let mut applied: HashSet<String> = HashSet::new();
    // Leituras já feitas desde a última alteração ou execução. Repeti-las devolveria o mesmo resultado.
    let mut seen_reads: HashSet<String> = HashSet::new();
    // Passos seguidos em que o modelo só pediu leituras que já tinha.
    let mut stalled = 0;
    // Leituras seguidas do mesmo arquivo (mesma ferramenta e mesmo `path`), mesmo com argumentos diferentes.
    let mut same_path: Option<(String, usize)> = None;
    let mut empty_retries = 0;
    let mut nudge = false;
    let mut cite_retries = 0;

    for _ in 0..limits.max_steps {
        if progress.cancelled() {
            report.error = Some(INTERRUPTED.into());
            return Ok(report);
        }
        // Fase de exploração: sem ação ainda, o modelo só vê o que não destrói nada.
        let phased = limits.phased && report.actions.is_empty();
        let tools = if phased { registry.specs_without_destructive() } else { registry.specs() };
        let tools_json = specs_value(&tools);
        if let Some(trim) = ctx.fit(messages, &tools_json)? {
            report.trims.push(trim);
        }
        let sent_chars = context::size(messages) + context::value_size(&tools_json);
        // Na nova tentativa de uma resposta vazia, o empurrão vai só nesta chamada.
        let retry_messages = nudge.then(|| {
            let mut sent = messages.clone();
            sent.push(json!({"role": "user", "content": EMPTY_REPLY_NUDGE}));
            sent
        });
        nudge = false;
        let (reply, looping) = ask_model(model, retry_messages.as_deref().unwrap_or(messages), &tools, progress, &mut report.stats)?;
        if let Some(text) = reply.message.get("thinking").and_then(Value::as_str).filter(|t| !t.trim().is_empty()) {
            progress.model_reasoning(text);
        }
        // Laço: o que veio é descartado, mas o raciocínio parcial já foi mostrado acima.
        if looping {
            report.error = Some(LOOPING.into());
            return Ok(report);
        }
        // Interrompido durante a espera: descarta a resposta, sem deixar chamadas sem resultado no histórico.
        if progress.cancelled() {
            report.error = Some(INTERRUPTED.into());
            return Ok(report);
        }
        if let Some(tokens) = reply.prompt_tokens {
            ctx.calibrate(sent_chars, tokens);
        }
        let msg = reply.message;
        let empty = msg.get("content").and_then(Value::as_str).unwrap_or("").trim().is_empty()
            && msg.get("tool_calls").and_then(Value::as_array).is_none_or(|c| c.is_empty());
        if empty && empty_retries < MAX_EMPTY_RETRIES {
            // Nada utilizável (alguns provedores descartam uma chamada que não conseguem interpretar):
            // a resposta vazia não entra no histórico, e o modelo tenta de novo.
            empty_retries += 1;
            report.stats.empty_retries += 1;
            nudge = true;
            continue;
        }
        messages.push(msg.clone());

        let mut calls = msg.get("tool_calls").and_then(Value::as_array).cloned().unwrap_or_default();
        if calls.is_empty() {
            let known = registry.names();
            let (from_text, rest) = calls_from_text(msg.get("content").and_then(Value::as_str).unwrap_or(""), &known);
            if !from_text.is_empty() {
                // Regrava a chamada no histórico no formato estruturado. Como texto solto, o resultado da
                // ferramenta não responde a nenhuma chamada do modelo, e ele a repete; assim o template do
                // modelo mostra o par chamada/resultado do jeito nativo.
                if let Some(last) = messages.last_mut() {
                    last["content"] = Value::String(rest);
                    last["tool_calls"] = Value::Array(from_text.clone());
                }
                report.stats.from_text += from_text.len();
                calls = from_text;
            }
        }
        if calls.is_empty()
            && let Some(v) = verifier
            && verify_rounds < MAX_VERIFY_ROUNDS
            && report.changed()
            && let Some(problem) = v.verify(root, &report.actions)
        {
            verify_rounds += 1;
            report.stats.verify_failures += 1;
            messages.push(json!({
                "role": "user",
                "content": format!("A verificação automática encontrou um problema na sua alteração:\n{problem}\nCorrija com a ferramenta de edição e responda só depois.")
            }));
            continue;
        }
        if calls.is_empty() {
            let text = msg.get("content").and_then(Value::as_str).unwrap_or("").trim().to_string();
            // Sem nenhuma ferramenta no turno, um arquivo citado é palpite: pede a leitura antes de aceitar.
            if let Some(path) = cited_file(&text)
                && report.actions.is_empty()
                && cite_retries < MAX_CITE_RETRIES
            {
                cite_retries += 1;
                messages.push(json!({"role": "user", "content": CITE_NUDGE.replace("{path}", path)}));
                continue;
            }
            report.text = text;
            return Ok(report);
        }

        let mut suppressed = 0;
        let total_calls = calls.len();
        report.stats.tool_calls += total_calls;
        for call in calls {
            let func = call.get("function").cloned().unwrap_or(Value::Null);
            let name = func.get("name").and_then(Value::as_str).unwrap_or("").to_string();
            let args = normalize_args(func.get("arguments"));

            // Leitura idêntica a uma já feita: não executa de novo; devolve o aviso e o resultado segue acima.
            let read_key = format!("{name}{args}");
            if registry.idempotent_call(&name, &args) && seen_reads.contains(&read_key) {
                suppressed += 1;
                report.stats.suppressed += 1;
                messages.push(json!({
                    "role": "tool",
                    "tool_name": name.clone(),
                    "content": "você já fez esta chamada neste turno e o resultado está acima na conversa. \
                                Não repita: use-o e responda ao usuário, ou chame outra ferramenta."
                }));
                continue;
            }
            // Muitas leituras seguidas do mesmo arquivo, mesmo com intervalos diferentes: o modelo está dando
            // voltas. Não executa; o aviso diz o que fazer, e a insistência vira resposta sem ferramentas.
            let path_key = (name == "read_file").then(|| args.get("path").and_then(Value::as_str)).flatten().map(|p| format!("{name}\u{0}{p}"));
            if registry.idempotent_call(&name, &args)
                && let (Some(key), Some((last, count))) = (&path_key, &same_path)
                && key == last
                && *count >= MAX_SAME_PATH_READS
            {
                suppressed += 1;
                report.stats.suppressed += 1;
                messages.push(json!({
                    "role": "tool",
                    "tool_name": name.clone(),
                    "content": "você já leu este arquivo várias vezes seguidas neste turno. Use o que já leu e responda ao usuário, \
                                ou procure em outro lugar com grep_files ou find_files."
                }));
                continue;
            }
            progress.tool_call(&name, &args);

            // Mesma chamada repetida: o modelo está preso, interrompe.
            let key = format!("{name}{args}");
            if last_call.as_deref() == Some(key.as_str()) {
                repeats += 1;
                if repeats >= 2 {
                    report.error = Some(REPEATED_CALL.into());
                    return Ok(report);
                }
            } else {
                repeats = 0;
            }
            last_call = Some(key.clone());

            let mutates = registry.mutates_call(&name, &args);
            if mutates && !applied.insert(key.clone()) {
                // Alteração idêntica já feita neste turno: não reaplica nem conta como ação nova.
                report.stats.blocked += 1;
                messages.push(json!({
                    "role": "tool",
                    "tool_name": name.clone(),
                    "content": "esta alteração já foi feita neste turno. Responda ao usuário sem chamar mais ferramentas."
                }));
                continue;
            }

            if phased && registry.destructive_call(&name, &args) {
                report.stats.blocked += 1;
                messages.push(json!({
                    "role": "tool",
                    "tool_name": name.clone(),
                    "content": "ERRO: esta ferramenta ainda não está disponível. Olhe o projeto primeiro (leia ou procure) e então altere."
                }));
                continue;
            }
            let tool_ctx = ToolContext::new(root, approver);
            // Leitura com um argumento de correção óbvia (caminho que não existe, arquivo único com o nome):
            // roda com a correção, que fica no relatório, e a nota vai junto do resultado.
            let mut args = args;
            let mut repair_note = None;
            if !mutates && let Some((fixed, note)) = registry.repair(&tool_ctx, &name, &args) {
                report.stats.repaired += 1;
                args = fixed;
                repair_note = Some(note);
            }
            let outcome = registry.execute(&tool_ctx, &name, &args);
            progress.tool_done(&name, &args, &outcome);
            if registry.idempotent_call(&name, &args) {
                seen_reads.insert(read_key);
                same_path = match (path_key, same_path.take()) {
                    (Some(k), Some((last, n))) if k == last => Some((k, n + 1)),
                    (Some(k), _) => Some((k, 1)),
                    (None, _) => None,
                };
            } else {
                same_path = None;
                // Alteração ou execução pode mudar o que as leituras devolvem: valem de novo.
                seen_reads.clear();
            }

            // Falhas seguidas da mesma ferramenta, mesmo com argumentos diferentes, encerram o turno.
            if matches!(outcome, Outcome::Error(_)) {
                if !registry.contains(&name) {
                    report.stats.unknown_tools += 1;
                } else if registry.argument_problem(&name, &args).is_some() {
                    report.stats.arg_errors += 1;
                } else {
                    report.stats.tool_errors += 1;
                }
                failing = match failing {
                    Some((n, count)) if n == name => Some((n, count + 1)),
                    _ => Some((name.clone(), 1)),
                };
            } else {
                failing = None;
            }

            let mut content = clip(outcome.text(), limits.max_tool_output);
            if let Some(note) = repair_note {
                content = format!("{note}\n{content}");
            }
            if limits.dedup_results
                && matches!(outcome, Outcome::Done(_))
                && registry.idempotent_call(&name, &args)
                && content.chars().count() >= MIN_DEDUP_CHARS
                && already_in_history(messages, &content)
            {
                report.stats.deduplicated += 1;
                content = DEDUP_NOTE.to_string();
            }
            messages.push(json!({"role": "tool", "tool_name": name.clone(), "content": content}));
            // Recusa do usuário encerra o turno: insistir na mesma alteração só o irrita e gasta passos.
            if matches!(outcome, Outcome::Refused(_)) {
                report.actions.push(Action { name: name.clone(), args, outcome, mutates });
                report.error = Some("alteração recusada pelo usuário; turno encerrado sem aplicar mais nada".into());
                return Ok(report);
            }
            report.actions.push(Action { name: name.clone(), args, outcome, mutates });

            if let Some((_, count)) = &failing
                && *count >= limits.max_consecutive_failures
            {
                report.error = Some(format!(
                    "a ferramenta {name} falhou {count} vezes seguidas; interrompendo para não repetir o erro"
                ));
                return Ok(report);
            }
        }

        // O modelo só repetiu leituras que já tinha: avisou uma vez; se insiste, pede a resposta sem ferramentas.
        if suppressed == total_calls {
            stalled += 1;
            if stalled >= 2 {
                return finish_without_tools(model, messages, ctx, progress, report, REPEATED_CALL.into());
            }
        } else {
            stalled = 0;
        }
    }

    // Passos esgotados: em vez de terminar mudo, pede a resposta com o que já foi lido.
    let fallback = format!("limite de {} passos atingido sem resposta final", limits.max_steps);
    finish_without_tools(model, messages, ctx, progress, report, fallback)
}

// Última tentativa quando o modelo não sai das mesmas leituras: pede a resposta com o que já foi lido,
// sem oferecer ferramentas. Se nem assim vier texto, o turno termina com o erro de repetição.
// Como nas outras chamadas, o histórico é ajustado ao contexto, o detector de laço vigia a geração e um
// erro do provedor sobe como está, em vez de virar um diagnóstico de repetição que não aconteceu.
fn finish_without_tools(
    model: &dyn ChatModel,
    messages: &mut Vec<Value>,
    ctx: &ContextManager,
    progress: &dyn Progress,
    mut report: TurnReport,
    fallback: String,
) -> Result<TurnReport, Error> {
    let prompt = json!({
        "role": "user",
        "content": "Você já tem os resultados das ferramentas acima. Responda agora ao pedido usando só o que eles trouxeram, sem chamar mais ferramentas."
    });
    // Ajusta antes de acrescentar o pedido: depois, ele seria o turno atual e o pedido original sairia do histórico.
    let mut ask = messages.clone();
    if let Some(trim) = ctx.fit_reserving(&mut ask, &json!([]), context::value_size(&prompt))? {
        report.trims.push(trim);
    }
    ask.push(prompt);

    let (reply, looping) = ask_model(model, &ask, &[], progress, &mut report.stats)?;
    if looping {
        report.error = Some(LOOPING.into());
    } else if progress.cancelled() {
        report.error = Some(INTERRUPTED.into());
    } else {
        let text = reply.message.get("content").and_then(Value::as_str).unwrap_or("").trim().to_string();
        if text.is_empty() {
            report.error = Some(fallback);
        } else {
            messages.push(reply.message);
            report.text = text;
        }
    }
    Ok(report)
}

#[cfg(test)]
mod cite_tests {
    use super::cited_file;

    #[test]
    fn finds_a_file_path_in_an_answer() {
        assert_eq!(cited_file("O mascote está em src/app/tui/brand.rs."), Some("src/app/tui/brand.rs"));
        assert_eq!(cited_file("veja (docs/MASCOTE.md), linha 3"), Some("docs/MASCOTE.md"));
        assert_eq!(cited_file("Olá! Posso ajudar."), None);
        assert_eq!(cited_file("versão 0.2.0 e 3.5 vezes"), None);
    }
}
