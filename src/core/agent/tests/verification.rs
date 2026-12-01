use super::*;

#[test]
fn a_destructive_call_before_looking_is_refused_when_phased() {
    let r = root("phased");
    fs::write(r.join("a.txt"), "x").unwrap();
    let model = fake(vec![call("delete_file", json!({"path": "a.txt"})), text("ok")]);
    let mut msgs = start();
    let report = run_turn_with(
        &model, &crate::toolkit::default_registry(), &r, &mut msgs, &AutoApprover, &mut ctx(), &Silent, limits(true, 0), None,
    )
    .unwrap();
    assert!(r.join("a.txt").exists(), "o arquivo não pode ter sido removido");
    assert!(report.actions.is_empty());
    assert!(msgs.iter().any(|m| m["content"].as_str().is_some_and(|c| c.contains("ainda não está disponível"))));
}

#[test]
fn clip_marks_what_was_left_out_and_zero_means_no_cap() {
    let long = "a".repeat(50);
    assert_eq!(super::turn::clip(long.clone(), 0), long);
    let cut = super::turn::clip(long, 10);
    assert!(cut.starts_with("aaaaaaaaaa\n[… 40 caracteres omitidos"), "{cut}");
}

struct Once(RefCell<bool>);

impl Verifier for Once {
    fn verify(&self, _root: &Path, _actions: &[Action]) -> Option<String> {
        let first = !*self.0.borrow();
        *self.0.borrow_mut() = true;
        first.then(|| "error: não compila".to_string())
    }
}

#[test]
fn a_failed_verification_goes_back_to_the_model_once() {
    let r = root("verify");
    let model = fake(vec![
        call("create_file", json!({"path": "a.txt", "content": "x"})),
        text("Pronto."),
        text("Corrigido."),
    ]);
    let mut msgs = start();
    let report = run_turn_with(
        &model, &crate::toolkit::default_registry(), &r, &mut msgs, &AutoApprover, &mut ctx(), &Silent, Limits::default(),
        Some(&Once(RefCell::new(false))),
    )
    .unwrap();
    assert_eq!(report.text, "Corrigido.");
    assert!(msgs.iter().any(|m| m["content"].as_str().is_some_and(|c| c.contains("verificação automática"))));
}

// ---- Avisos que não podem ser falsos positivos ----

#[test]
fn a_refusal_does_not_also_warn_that_nothing_changed() {
    let report = TurnReport {
        actions: vec![act("create_file", json!({"path": "a"}), Outcome::Refused("recusado".into()), true)],
        ..Default::default()
    };
    assert!(crate::toolkit::claims::warnings(&report).is_empty());
    let failed = TurnReport {
        actions: vec![act("create_file", json!({"path": "a"}), Outcome::Error(crate::core::error::Error::Tool("x".into())), true)],
        ..Default::default()
    };
    assert!(!crate::toolkit::claims::warnings(&failed).is_empty(), "erro sem recusa continua avisando");
}

#[test]
fn saying_a_file_is_missing_after_reading_it_is_flagged() {
    let read = act("read_file", json!({"path": ".gitignore"}), Outcome::Done("target/".into()), false);
    let report = TurnReport { text: "Não encontrei o arquivo .gitignore no projeto.".into(), actions: vec![read], ..Default::default() };
    let w = crate::toolkit::claims::warnings(&report);
    assert!(w.iter().any(|x| x.contains(".gitignore") && x.contains("leu com sucesso")), "{w:?}");
}

#[test]
fn saying_something_else_is_missing_is_not_flagged() {
    let read = act("read_file", json!({"path": ".gitignore"}), Outcome::Done("target/".into()), false);
    let report = TurnReport { text: "Não encontrei o Dockerfile.".into(), actions: vec![read], ..Default::default() };
    assert!(crate::toolkit::claims::warnings(&report).is_empty());
}

#[test]
fn an_invented_parameter_is_refused_before_the_tool_runs() {
    let r = root("args-check");
    let registry = crate::toolkit::default_registry();
    let out = registry.execute(&ToolContext::new(&r, &AutoApprover), "run_script", &json!({"arquivo": "x.sh"}));
    let Outcome::Error(msg) = out else { panic!("deveria recusar: {out:?}") };
    assert!(msg.to_string().contains("faltam path") && msg.to_string().contains("arquivo"), "{msg}");
    assert!(!r.join("x.sh").exists());
}

// Modelo falso que informa tokens, como o Ollama faz em cada resposta.
