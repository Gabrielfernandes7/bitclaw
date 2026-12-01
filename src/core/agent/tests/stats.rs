use super::*;

#[test]
fn stats_count_model_calls_tokens_and_tool_calls() {
    let r = root("stats");
    fs::write(r.join("a.txt"), "conteúdo\n").unwrap();
    let model = Counting(RefCell::new(
        vec![
            (call("read_file", json!({"path": "a.txt"})), 100, 10),
            (call("read_file", json!({"path": "a.txt"})), 180, 12),
            (text("pronto"), 150, 5),
        ]
        .into(),
    ));
    let report = run(&model, &crate::toolkit::default_registry(), &r, &mut start(), &AutoApprover).unwrap();
    let s = &report.stats;
    assert_eq!(s.model_calls, 3);
    assert_eq!((s.prompt_tokens, s.output_tokens, s.peak_prompt_tokens), (430, 27, 180));
    assert_eq!(s.tool_calls, 2, "a repetida também conta como pedida");
    assert_eq!(s.suppressed, 1, "a leitura repetida não rodou");
    assert_eq!(report.actions.len(), 1);
    assert_eq!(s.errors(), 0);
    assert!(s.elapsed >= s.model_time);
}

#[test]
fn stats_separate_argument_unknown_tool_and_tool_errors() {
    let r = root("stats-errors");
    let model = fake(vec![
        call("read_file", json!({"arquivo": "a.txt"})),
        call("make_file", json!({"path": "a.txt"})),
        call("read_file", json!({"path": "nao_existe.txt"})),
        text("ok"),
    ]);
    let report = run(&model, &crate::toolkit::default_registry(), &r, &mut start(), &AutoApprover).unwrap();
    let s = &report.stats;
    assert_eq!((s.arg_errors, s.unknown_tools, s.tool_errors), (1, 1, 1), "{s:?}");
    assert_eq!(s.errors(), 3);
}

#[test]
fn stats_count_calls_written_as_text_and_empty_retries() {
    let r = root("stats-text");
    let model = fake(vec![
        text(""),
        text(r#"{"name": "list_dir", "arguments": {"path": "."}}"#),
        text("ok"),
    ]);
    let report = run(&model, &crate::toolkit::default_registry(), &r, &mut start(), &AutoApprover).unwrap();
    assert_eq!(report.stats.empty_retries, 1);
    assert_eq!(report.stats.from_text, 1);
    assert_eq!(report.stats.model_calls, 3);
}

#[test]
fn stats_count_blocked_calls() {
    let r = root("stats-blocked");
    let create = || call("create_file", json!({"path": "a.txt", "content": "x"}));
    let model = fake(vec![create(), create(), text("ok")]);
    let report = run(&model, &crate::toolkit::default_registry(), &r, &mut start(), &AutoApprover).unwrap();
    assert_eq!(report.stats.blocked, 1);
}

#[test]
fn stats_line_is_stable_key_value() {
    let line = TurnStats { model_calls: 2, prompt_tokens: 300, tool_calls: 1, ..Default::default() }.line();
    assert!(line.starts_with("[métricas] modelo=2 tok_in=300 "), "{line}");
    assert!(line.contains(" ferramentas=1 ") && line.contains(" seg=0.0 "), "{line}");
    // Cada campo é chave=valor, sem espaço no valor: o eval.sh lê com awk.
    assert!(line.split_whitespace().skip(1).all(|kv| kv.split_once('=').is_some_and(|(k, v)| !k.is_empty() && !v.is_empty())), "{line}");
}
