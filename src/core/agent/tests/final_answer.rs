use super::*;

#[test]
fn the_forced_final_request_is_fitted_to_the_context_window() {
    let registry = Registry::new(vec![Box::new(Peek)]);
    let tools_json = crate::core::tool::specs_value(&registry.specs());
    let budget = ctx().budget_chars(&tools_json);
    let r = root("forced-final-fit");

    // Mede o histórico enviado no 3º passo (o último ajustado antes do pedido final) sem enchimento.
    let (probe, mut msgs) = stuck_on_reads("x");
    run(&probe, &registry, &r, &mut msgs, &AutoApprover).unwrap();
    let third = context::size(&probe.seen.borrow()[2]);

    // Enchimento que deixa esse 3º passo quase no limite: o que for acrescentado depois estoura o orçamento.
    let filler = "x".repeat(budget - third - 10);
    let (model, mut msgs) = stuck_on_reads(&filler);
    let report = run(&model, &registry, &r, &mut msgs, &AutoApprover).unwrap();

    assert_eq!(report.text, "O projeto está vazio.");
    let seen = model.seen.borrow();
    assert!(seen[2].iter().any(|m| m["content"] == filler.as_str()), "o enchimento ainda cabia no 3º passo");
    let last = seen.last().unwrap();
    assert!(
        context::size(last) + context::value_size(&json!([])) <= ctx().budget_chars(&json!([])),
        "o pedido final cabe na janela: {} caracteres",
        context::size(last)
    );
    assert!(!last.iter().any(|m| m["content"] == filler.as_str()), "o histórico antigo saiu para dar lugar ao pedido");
    assert!(last.iter().any(|m| m["content"] == "tarefa"), "o pedido original continua");
    assert!(last.last().unwrap()["content"].as_str().unwrap().contains("sem chamar mais ferramentas"));
}

#[test]
fn an_error_from_the_forced_final_call_is_not_reported_as_a_repeated_call() {
    let r = root("forced-final-error");
    let same = || call("list_dir", json!({"path": "."}));
    // O roteiro acaba antes do pedido final: o provedor falha nessa chamada.
    let model = fake(vec![same(), same(), same()]);
    let result = run(&model, &crate::toolkit::default_registry(), &r, &mut start(), &AutoApprover);
    assert_eq!(result.err().map(|e| e.to_string()).as_deref(), Some("roteiro esgotado"));
}

#[test]
fn a_looping_forced_final_is_cut_off_early() {
    use std::cell::Cell;
    struct StuckAtTheEnd {
        calls: Cell<usize>,
        pieces: Cell<usize>,
    }
    impl ChatModel for StuckAtTheEnd {
        fn complete(&self, _m: &[Value], _t: &[ToolSpec]) -> Result<Reply, crate::core::error::Error> {
            Err(crate::core::error::Error::Model("só o streaming é usado".into()))
        }
        fn complete_streaming(&self, _m: &[Value], tools: &[ToolSpec], on_chunk: &mut dyn FnMut(Chunk) -> bool) -> Result<Reply, crate::core::error::Error> {
            self.calls.set(self.calls.get() + 1);
            if !tools.is_empty() {
                return Ok(Reply { message: call("list_dir", json!({"path": "."})), prompt_tokens: None, output_tokens: None });
            }
            let mut said = String::new();
            for _ in 0..500 {
                let piece = "Taxa: 144 máquina-dias produzem 800 apostilas.\n";
                self.pieces.set(self.pieces.get() + 1);
                said.push_str(piece);
                if !on_chunk(Chunk::Content(piece)) {
                    break;
                }
            }
            Ok(Reply { message: text(&said), prompt_tokens: None, output_tokens: None })
        }
    }
    let r = root("forced-final-loop");
    let model = StuckAtTheEnd { calls: Cell::new(0), pieces: Cell::new(0) };
    let mut msgs = start();
    let report = run(&model, &crate::toolkit::default_registry(), &r, &mut msgs, &AutoApprover).unwrap();
    assert_eq!(report.error.as_deref(), Some(LOOPING));
    assert!(report.text.is_empty());
    assert!(model.pieces.get() < 20, "parou cedo: {} pedaços de 500", model.pieces.get());
    assert!(!msgs.iter().any(|m| m["content"].as_str().is_some_and(|c| c.contains("Taxa:"))), "o laço não entra no histórico");
}

#[test]
fn reading_again_after_a_change_runs_again() {
    let r = root("read-after-write");
    let model = fake(vec![
        call("list_dir", json!({"path": "."})),
        call("create_file", json!({"path": "novo.txt", "content": "x"})),
        call("list_dir", json!({"path": "."})),
        text("Criei novo.txt."),
    ]);
    let report = run(&model, &crate::toolkit::default_registry(), &r, &mut start(), &AutoApprover).unwrap();
    assert_eq!(report.actions.len(), 3);
    assert!(report.error.is_none());
}

#[test]
fn non_idempotent_tools_are_not_deduplicated() {
    let r = root("echo-twice");
    let reg = Registry::new(vec![Box::new(Echo)]);
    let model = fake(vec![call("echo", json!({"texto": "a"})), call("echo", json!({"texto": "a"})), text("fim")]);
    let report = run(&model, &reg, &r, &mut start(), &AutoApprover).unwrap();
    assert_eq!(report.actions.len(), 2, "uma ferramenta que não se declara idempotente roda sempre");
}

#[test]
fn an_empty_reply_is_asked_again_and_leaves_no_trace_in_the_history() {
    let r = root("empty-retry");
    let model = fake(vec![text(""), call("create_file", json!({"path": "a.txt", "content": "x"})), text("Criei a.txt.")]);
    let mut msgs = start();
    let report = run(&model, &crate::toolkit::default_registry(), &r, &mut msgs, &AutoApprover).unwrap();
    assert!(report.changed());
    assert_eq!(report.text, "Criei a.txt.");
    assert!(
        !msgs.iter().any(|m| m["content"].as_str().is_some_and(|c| c.contains("veio vazia")) || (m["role"] == "assistant" && m["content"] == "" && m.get("tool_calls").is_none())),
        "a resposta vazia e o empurrão não entram no histórico: {msgs:?}"
    );
}

#[test]
fn the_retry_nudge_is_sent_only_with_the_retry() {
    use std::cell::Cell;
    struct Spy(FakeModel, Cell<usize>, RefCell<Vec<bool>>);
    impl ChatModel for Spy {
        fn complete(&self, messages: &[Value], tools: &[ToolSpec]) -> Result<Reply, crate::core::error::Error> {
            let nudged = messages.last().is_some_and(|m| m["content"].as_str().is_some_and(|c| c.contains("veio vazia")));
            self.2.borrow_mut().push(nudged);
            self.1.set(self.1.get() + 1);
            self.0.complete(messages, tools)
        }
    }
    let r = root("empty-nudge");
    let spy = Spy(fake(vec![text(""), text("Olá.")]), Cell::new(0), RefCell::new(vec![]));
    let report = run(&spy, &crate::toolkit::default_registry(), &r, &mut start(), &AutoApprover).unwrap();
    assert_eq!(report.text, "Olá.");
    assert_eq!(*spy.2.borrow(), vec![false, true]);
}

#[test]
fn a_model_that_stays_silent_ends_with_an_empty_report_after_two_retries() {
    let r = root("empty-forever");
    let model = fake(vec![text(""), text(""), text(""), text("nunca chega")]);
    let report = run(&model, &crate::toolkit::default_registry(), &r, &mut start(), &AutoApprover).unwrap();
    assert!(report.text.is_empty());
    assert!(report.actions.is_empty());
}

// ---- Fases, teto de saída e verificação automática ----
