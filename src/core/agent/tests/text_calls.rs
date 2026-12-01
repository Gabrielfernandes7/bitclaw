use super::*;

#[test]
fn tagged_text_call_from_the_model_runs_as_a_real_tool() {
    let r = root("tagged-call");
    std::fs::write(r.join("a.txt"), "oi").unwrap();
    let model = fake(vec![
        text(r#"list_dir{path:<|"|>.<|"|>}"#),
        text("Há um arquivo: a.txt."),
    ]);
    let report = run(&model, &crate::toolkit::default_registry(), &r, &mut start(), &AutoApprover).unwrap();
    assert_eq!(report.actions.len(), 1);
    assert!(matches!(report.actions[0].outcome, Outcome::Done(_)));
    assert_eq!(report.text, "Há um arquivo: a.txt.");
}

#[test]
fn native_tool_calls_take_precedence_over_text() {
    let r = root("native-precedence");
    let mut msg = call("list_dir", json!({"path": "."}));
    msg["content"] = json!(r#"read_file{path:<|"|>x<|"|>}"#);
    let model = fake(vec![msg, text("ok")]);
    let report = run(&model, &crate::toolkit::default_registry(), &r, &mut start(), &AutoApprover).unwrap();
    assert_eq!(report.actions.len(), 1);
    assert_eq!(report.actions[0].name, "list_dir");
}

#[test]
fn text_call_is_rewritten_as_a_structured_call_in_the_history() {
    // O resultado da ferramenta precisa responder a uma chamada do modelo no histórico; texto solto não serve.
    let r = root("rewrite-history");
    let model = fake(vec![tagged("list_dir", "."), text("Pronto.")]);
    let mut msgs = start();
    run(&model, &crate::toolkit::default_registry(), &r, &mut msgs, &AutoApprover).unwrap();
    let assistant = &msgs[2];
    assert_eq!(assistant["tool_calls"][0]["function"]["name"], "list_dir");
    assert_eq!(assistant["tool_calls"][0]["function"]["arguments"], json!({"path": "."}));
    assert_eq!(assistant["content"], "", "o texto da chamada não fica no histórico");
    assert_eq!(msgs[3]["role"], "tool");
}

#[test]
fn prose_around_a_text_call_stays_in_the_history() {
    let r = root("rewrite-prose");
    let model = fake(vec![text("Vou listar.\nlist_dir{path:<|\"|>.<|\"|>}"), text("Pronto.")]);
    let mut msgs = start();
    run(&model, &crate::toolkit::default_registry(), &r, &mut msgs, &AutoApprover).unwrap();
    assert_eq!(msgs[2]["content"], "Vou listar.");
}

#[test]
fn glued_text_calls_all_run() {
    let r = root("glued");
    fs::write(r.join("a.txt"), "um").unwrap();
    fs::write(r.join("b.txt"), "dois").unwrap();
    let both = text(r#"read_file{path:<|"|>a.txt<|"|>}read_file{path:<|"|>b.txt<|"|>}"#);
    let model = fake(vec![both, text("um e dois")]);
    let report = run(&model, &crate::toolkit::default_registry(), &r, &mut start(), &AutoApprover).unwrap();
    assert_eq!(report.actions.len(), 2);
    assert_eq!(report.text, "um e dois");
}
