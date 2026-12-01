use super::*;

#[test]
fn repeated_read_is_not_run_again_and_the_model_gets_a_hint() {
    let r = root("repeat-read");
    let model = fake(vec![call("list_dir", json!({"path": "."})), call("list_dir", json!({"path": "."})), text("Está vazio.")]);
    let mut msgs = start();
    let report = run(&model, &crate::toolkit::default_registry(), &r, &mut msgs, &AutoApprover).unwrap();
    assert_eq!(report.actions.len(), 1, "a repetição não conta como ação nova");
    assert_eq!(report.text, "Está vazio.");
    assert!(report.error.is_none());
    let hints = msgs.iter().filter(|m| m["content"].as_str().is_some_and(|c| c.contains("já fez esta chamada"))).count();
    assert_eq!(hints, 1);
}

#[test]
fn repeated_read_between_other_calls_is_also_caught() {
    let r = root("repeat-read-gap");
    fs::create_dir(r.join("src")).unwrap();
    let model = fake(vec![
        call("list_dir", json!({"path": "src"})),
        call("list_dir", json!({"path": "."})),
        call("list_dir", json!({"path": "src"})),
        text("ok"),
    ]);
    let report = run(&model, &crate::toolkit::default_registry(), &r, &mut start(), &AutoApprover).unwrap();
    assert_eq!(report.actions.len(), 2);
    assert_eq!(report.text, "ok");
}

#[test]
fn a_model_that_keeps_repeating_reads_is_asked_for_an_answer_without_tools() {
    let r = root("repeat-finalize");
    let same = || call("list_dir", json!({"path": "."}));
    let model = fake(vec![same(), same(), same(), text("O projeto está vazio.")]);
    let mut msgs = start();
    let report = run(&model, &crate::toolkit::default_registry(), &r, &mut msgs, &AutoApprover).unwrap();
    assert_eq!(report.text, "O projeto está vazio.");
    assert!(report.error.is_none(), "{:?}", report.error);
    assert_eq!(report.actions.len(), 1);
    assert_eq!(msgs.last().unwrap()["content"], "O projeto está vazio.");
    assert!(
        !msgs.iter().any(|m| m["content"].as_str().is_some_and(|c| c.contains("sem chamar mais ferramentas"))),
        "o pedido final não fica no histórico"
    );
}

// Modelo falso que guarda o que recebeu em cada chamada.
// Leitura mínima e idempotente: esquema curto, para o pedido final pesar mais que o que a falta de esquemas libera.
