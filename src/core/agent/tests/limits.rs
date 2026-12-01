use super::*;

#[test]
fn consecutive_failures_of_same_tool_stop_the_turn() {
    // Argumentos diferentes a cada vez: a proteção antiga (chamada idêntica) não pegaria isso.
    let r = root("failures");
    let model = fake(vec![
        call("edit_file", json!({"path": "x.md", "old": "a", "new": "b"})),
        call("edit_file", json!({"path": "x.md", "old": "c", "new": "d"})),
        call("edit_file", json!({"path": "x.md", "old": "e", "new": "f"})),
        text("nunca chega aqui"),
    ]);
    let report = run(&model, &crate::toolkit::default_registry(), &r, &mut start(), &AutoApprover).unwrap();
    assert_eq!(report.actions.len(), MAX_CONSECUTIVE_FAILURES);
    assert!(report.error.as_deref().is_some_and(|e| e.contains("falhou 2 vezes")));
}

#[test]
fn failures_of_different_tools_do_not_count_together() {
    let r = root("mixed-failures");
    let model = fake(vec![
        call("edit_file", json!({"path": "x.md", "old": "a", "new": "b"})),
        call("read_file", json!({"path": "nao.md"})),
        text("ok"),
    ]);
    let report = run(&model, &crate::toolkit::default_registry(), &r, &mut start(), &AutoApprover).unwrap();
    assert!(report.error.is_none());
}

#[test]
fn step_limit_stops_the_turn() {
    // Chamadas bem-sucedidas e distintas (o padrão muda a chave): só o limite de passos para o turno.
    let r = root("steps");
    let replies: Vec<Value> = (0..MAX_STEPS + 2)
        .map(|i| call("grep_files", json!({"pattern": format!("trecho{i}")})))
        .collect();
    let model = fake(replies);
    let report = run(&model, &crate::toolkit::default_registry(), &r, &mut start(), &AutoApprover).unwrap();
    assert_eq!(report.actions.len(), MAX_STEPS);
    assert!(report.error.as_deref().is_some_and(|e| e.contains("limite")));
}

#[test]
fn step_limit_asks_for_a_final_answer_without_tools() {
    let r = root("steps-final");
    let mut replies: Vec<Value> = (0..MAX_STEPS).map(|i| call("grep_files", json!({"pattern": format!("trecho{i}")}))).collect();
    replies.push(text("resposta final"));
    let model = fake(replies);
    let report = run(&model, &crate::toolkit::default_registry(), &r, &mut start(), &AutoApprover).unwrap();
    assert_eq!(report.text, "resposta final");
    assert!(report.error.is_none());
}

#[test]
fn many_reads_of_the_same_file_force_an_answer() {
    let r = root("same-path");
    std::fs::write(r.join("a.txt"), "x\ny\nz\n").unwrap();
    // Intervalos diferentes a cada vez: não são chamadas idênticas, mas é o mesmo arquivo.
    let mut replies: Vec<Value> = (1..=5)
        .map(|i| call("read_file", json!({"path": "a.txt", "start_line": i, "end_line": i})))
        .collect();
    replies.push(text("resposta"));
    let model = fake(replies);
    let report = run(&model, &crate::toolkit::default_registry(), &r, &mut start(), &AutoApprover).unwrap();
    assert_eq!(report.text, "resposta");
    assert!(report.actions.len() <= 3, "só as 3 primeiras leituras executam: {}", report.actions.len());
}

#[test]
fn model_error_propagates() {
    let r = root("model-error");
    let model = fake(vec![]); // roteiro vazio: o modelo "falha" na primeira chamada
    let result = run(&model, &crate::toolkit::default_registry(), &r, &mut start(), &AutoApprover);
    assert!(result.is_err());
}

#[test]
fn repeated_call_stops_the_turn() {
    let r = root("repeat");
    let same = || call("list_dir", json!({"path": "."}));
    // A última resposta é o pedido final sem ferramentas; vazia, o turno termina com o erro de repetição.
    let model = fake(vec![same(), same(), same(), text("")]);
    let report = run(&model, &crate::toolkit::default_registry(), &r, &mut start(), &AutoApprover).unwrap();
    assert_eq!(report.error.as_deref(), Some("o modelo repetiu a mesma chamada; interrompendo"));
}
