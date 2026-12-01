use super::*;

#[test]
fn create_then_answer_reports_change() {
    let r = root("create");
    let model = fake(vec![
        call("create_file", json!({"path": "fib.py", "content": "print(1)\n"})),
        text("Pronto."),
    ]);
    let report = run(&model, &crate::toolkit::default_registry(), &r, &mut start(), &AutoApprover).unwrap();
    assert!(report.changed());
    assert_eq!(report.text, "Pronto.");
    assert!(crate::toolkit::claims::warnings(&report).is_empty());
    assert_eq!(fs::read_to_string(r.join("fib.py")).unwrap(), "print(1)\n");
}

#[test]
fn false_success_claim_is_visible_in_report() {
    let r = root("false-claim");
    let model = fake(vec![
        call("edit_file", json!({"path": "fib.py", "old": "a", "new": "b"})),
        text("Arquivo criado com sucesso."),
    ]);
    let mut msgs = start();
    let report = run(&model, &crate::toolkit::default_registry(), &r, &mut msgs, &AutoApprover).unwrap();
    assert!(report.attempted_changes());
    assert!(!report.changed());
    assert!(matches!(report.actions[0].outcome, Outcome::Error(_)));
    assert!(!r.join("fib.py").exists());
    assert!(msgs.iter().any(|m| m["content"].as_str().is_some_and(|c| c.starts_with("ERRO:"))));
    assert!(crate::toolkit::claims::warnings(&report).iter().any(|w| w.contains("nenhuma alteração")));
}

#[test]
fn claim_of_removal_without_any_action_is_flagged() {
    // Caso real: o modelo disse "foi removido" sem chamar nenhuma ferramenta.
    let r = root("claim-no-action");
    let model = fake(vec![text("O arquivo mean.cpp foi removido.")]);
    let report = run(&model, &crate::toolkit::default_registry(), &r, &mut start(), &AutoApprover).unwrap();
    assert!(report.actions.is_empty());
    let w = crate::toolkit::claims::warnings(&report);
    assert!(w.iter().any(|x| x.contains("nenhuma alteração")), "{w:?}");
    assert!(w.iter().any(|x| x.contains("nenhum arquivo foi removido")), "{w:?}");
}

#[test]
fn removal_claim_after_only_an_edit_is_flagged() {
    // Caso real: o arquivo foi só esvaziado por edição, mas o texto diz "removido".
    let r = root("claim-edit");
    fs::write(r.join("a.md"), "# nota\n").unwrap();
    let model = fake(vec![
        call("edit_file", json!({"path": "a.md", "old": "# nota", "new": ""})),
        text("Arquivo a.md removido."),
    ]);
    let report = run(&model, &crate::toolkit::default_registry(), &r, &mut start(), &AutoApprover).unwrap();
    assert!(report.changed());
    assert!(crate::toolkit::claims::warnings(&report).iter().any(|x| x.contains("nenhum arquivo foi removido")));
}

#[test]
fn delete_then_claim_has_no_warning() {
    let r = root("delete-ok");
    fs::write(r.join("a.md"), "# nota\n").unwrap();
    let model = fake(vec![
        call("delete_file", json!({"path": "a.md"})),
        text("Arquivo a.md removido."),
    ]);
    let report = run(&model, &crate::toolkit::default_registry(), &r, &mut start(), &AutoApprover).unwrap();
    assert!(crate::toolkit::claims::deleted(&report));
    assert!(crate::toolkit::claims::warnings(&report).is_empty(), "{:?}", crate::toolkit::claims::warnings(&report));
    assert!(!r.join("a.md").exists());
}

#[test]
fn question_answered_in_text_has_no_warning() {
    let r = root("question");
    let model = fake(vec![text("No diretório há duas funções de cálculo.")]);
    let report = run(&model, &crate::toolkit::default_registry(), &r, &mut start(), &AutoApprover).unwrap();
    assert!(crate::toolkit::claims::warnings(&report).is_empty());
}

#[test]
fn unknown_tool_in_text_is_reported_not_dropped() {
    let r = root("unknown");
    let model = fake(vec![
        text(r#"{"name": "make_file", "arguments": {"path": "a.py"}}"#),
        text("ok"),
    ]);
    let report = run(&model, &crate::toolkit::default_registry(), &r, &mut start(), &AutoApprover).unwrap();
    assert_eq!(report.actions.len(), 1);
    assert!(matches!(&report.actions[0].outcome, Outcome::Error(e) if e.to_string().contains("ferramenta desconhecida: make_file")));
    assert!(!report.attempted_changes());
    assert!(!report.changed());
}

#[test]
fn refusal_ends_the_turn_without_more_attempts() {
    let r = root("refuse-stops");
    fs::write(r.join("a.py"), "x = 1\n").unwrap();
    let model = fake(vec![
        call("edit_file", json!({"path": "a.py", "old": "x = 1", "new": "x = 2"})),
        call("create_file", json!({"path": "b.py", "content": "y"})),
        text("insisti"),
    ]);
    let report = run(&model, &crate::toolkit::default_registry(), &r, &mut start(), &Refuse).unwrap();
    assert_eq!(report.actions.len(), 1, "nenhuma nova tentativa depois da recusa");
    assert!(report.error.as_deref().unwrap_or("").contains("recusada"));
    assert!(!r.join("b.py").exists());
}

#[test]
fn refused_change_is_not_reported_as_done() {
    let r = root("refuse");
    fs::write(r.join("a.py"), "x = 1\n").unwrap();
    let model = fake(vec![
        call("edit_file", json!({"path": "a.py", "old": "x = 1", "new": "x = 2"})),
        text("Pronto."),
    ]);
    let report = run(&model, &crate::toolkit::default_registry(), &r, &mut start(), &Refuse).unwrap();
    assert!(matches!(report.actions[0].outcome, Outcome::Refused(_)));
    assert!(!report.changed());
    assert!(report.attempted_changes());
    assert_eq!(fs::read_to_string(r.join("a.py")).unwrap(), "x = 1\n");
}

#[test]
fn new_tool_works_without_editing_the_loop() {
    let r = root("echo");
    let registry = Registry::new(vec![Box::new(Echo)]);
    let model = fake(vec![call("echo", json!({"texto": "oi"})), text("ok")]);
    let report = run(&model, &registry, &r, &mut start(), &AutoApprover).unwrap();
    assert_eq!(report.actions[0].outcome, Outcome::Done("oi".into()));
    assert!(!report.attempted_changes());
}

#[test]
fn same_change_is_not_applied_twice_in_one_turn() {
    let r = root("dedupe");
    let create = || call("create_file", json!({"path": "a.txt", "content": "x"}));
    let model = fake(vec![create(), create(), text("ok")]);
    let report = run(&model, &crate::toolkit::default_registry(), &r, &mut start(), &AutoApprover).unwrap();
    assert_eq!(report.actions.len(), 1);
    assert!(report.changed());
}
