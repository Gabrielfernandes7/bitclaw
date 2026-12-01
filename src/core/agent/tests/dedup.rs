use super::*;

fn dedup() -> Limits {
    Limits { dedup_results: true, ..Limits::default() }
}

// Dois turnos seguidos que leem o mesmo arquivo; entre eles, `between` pode mexer no disco.
fn read_twice(name: &str, limits: Limits, between: impl FnOnce(&Path)) -> (TurnReport, Vec<Value>) {
    let r = root(name);
    fs::write(r.join("a.txt"), "linha de conteúdo\n".repeat(20)).unwrap();
    let registry = crate::toolkit::default_registry();
    let mut msgs = start();
    let first = fake(vec![call("read_file", json!({"path": "a.txt"})), text("li")]);
    run_turn_with(&first, &registry, &r, &mut msgs, &AutoApprover, &mut ctx(), &Silent, limits, None).unwrap();
    between(&r);
    msgs.push(json!({"role": "user", "content": "leia de novo"}));
    let second = fake(vec![call("read_file", json!({"path": "a.txt"})), text("li de novo")]);
    let report = run_turn_with(&second, &registry, &r, &mut msgs, &AutoApprover, &mut ctx(), &Silent, limits, None).unwrap();
    (report, msgs)
}

#[test]
fn an_identical_result_already_in_history_becomes_a_reference() {
    let (report, msgs) = read_twice("dedup", dedup(), |_| {});
    assert_eq!(report.stats.deduplicated, 1);
    assert_eq!(report.actions.len(), 1, "a leitura rodou de verdade");
    let results: Vec<&str> = msgs.iter().filter(|m| m["role"] == "tool").filter_map(|m| m["content"].as_str()).collect();
    assert_eq!(results.len(), 2);
    assert!(results[0].starts_with("linha de conteúdo"));
    assert!(results[1].contains("resultado idêntico"), "{}", results[1]);
    assert!(matches!(&report.actions[0].outcome, Outcome::Done(t) if t.starts_with("linha")), "o relatório guarda o resultado inteiro");
}

#[test]
fn a_changed_file_is_sent_again_in_full() {
    let (report, msgs) = read_twice("dedup-changed", dedup(), |r| fs::write(r.join("a.txt"), "outro conteúdo\n".repeat(20)).unwrap());
    assert_eq!(report.stats.deduplicated, 0);
    assert!(msgs.iter().any(|m| m["content"].as_str().is_some_and(|c| c.starts_with("outro conteúdo"))));
}

#[test]
fn without_dedup_the_result_is_repeated() {
    let (report, msgs) = read_twice("dedup-off", Limits::default(), |_| {});
    assert_eq!(report.stats.deduplicated, 0);
    assert_eq!(msgs.iter().filter(|m| m["content"].as_str().is_some_and(|c| c.starts_with("linha de conteúdo"))).count(), 2);
}

#[test]
fn short_results_are_never_replaced() {
    let r = root("dedup-short");
    fs::write(r.join("a.txt"), "curto").unwrap();
    let registry = crate::toolkit::default_registry();
    let mut msgs = start();
    for _ in 0..2 {
        let model = fake(vec![call("read_file", json!({"path": "a.txt"})), text("ok")]);
        let report = run_turn_with(&model, &registry, &r, &mut msgs, &AutoApprover, &mut ctx(), &Silent, dedup(), None).unwrap();
        assert_eq!(report.stats.deduplicated, 0);
        msgs.push(json!({"role": "user", "content": "de novo"}));
    }
}

#[test]
fn a_repaired_read_runs_with_the_fixed_path_and_says_so() {
    let r = root("repair-loop");
    fs::create_dir_all(r.join("src/ui")).unwrap();
    fs::write(r.join("src/ui/theme.rs"), "pub const ACCENT: u8 = 1;\n").unwrap();
    let model = fake(vec![call("read_file", json!({"path": "theme.rs"})), text("li")]);
    let mut msgs = start();
    let report = run(&model, &crate::toolkit::default_registry(), &r, &mut msgs, &AutoApprover).unwrap();
    assert_eq!(report.stats.repaired, 1);
    assert_eq!(report.actions[0].args["path"], "src/ui/theme.rs", "o relatório guarda a chamada que rodou");
    assert!(matches!(&report.actions[0].outcome, Outcome::Done(t) if t.contains("ACCENT")));
    let result = msgs.iter().find(|m| m["role"] == "tool").unwrap()["content"].as_str().unwrap();
    assert!(result.starts_with("['theme.rs' não existe; li 'src/ui/theme.rs'") && result.contains("ACCENT"), "{result}");
}
