use super::*;

#[test]
fn a_cancel_while_waiting_for_the_first_chunk_stops_the_call() {
    use std::cell::Cell;
    // Um modelo que ainda está carregando: só acorda o sink, nunca entrega texto.
    struct Loading(Cell<usize>);
    impl ChatModel for Loading {
        fn complete(&self, _m: &[Value], _t: &[ToolSpec]) -> Result<Reply, crate::core::error::Error> {
            Err(crate::core::error::Error::Model("só o streaming é usado".into()))
        }
        fn complete_streaming(&self, _m: &[Value], _t: &[ToolSpec], on_chunk: &mut dyn FnMut(Chunk) -> bool) -> Result<Reply, crate::core::error::Error> {
            for _ in 0..1000 {
                self.0.set(self.0.get() + 1);
                if !on_chunk(Chunk::Idle) {
                    break;
                }
            }
            Ok(Reply { message: json!({"role": "assistant", "content": ""}), prompt_tokens: None, output_tokens: None })
        }
    }
    // O usuário aperta Esc na terceira conferência.
    struct EscOnThird<'a>(&'a Cell<usize>);
    impl Progress for EscOnThird<'_> {
        fn model_waiting(&self, _waiting: bool) {}
        fn cancelled(&self) -> bool {
            self.0.get() >= 3
        }
    }
    let r = root("idle");
    let model = Loading(Cell::new(0));
    let progress = EscOnThird(&model.0);
    let report = run_turn(&model, &crate::toolkit::default_registry(), &r, &mut start(), &AutoApprover, &mut ctx(), &progress).unwrap();
    assert_eq!(report.error.as_deref(), Some(INTERRUPTED));
    assert!(model.0.get() <= 4, "parou logo depois do Esc, sem esperar texto: {} conferências", model.0.get());
}

#[test]
fn a_looping_model_is_cut_off_early_with_a_clear_reason() {
    use std::cell::Cell;
    struct Stuck(Cell<usize>);
    impl ChatModel for Stuck {
        fn complete(&self, _m: &[Value], _t: &[ToolSpec]) -> Result<Reply, crate::core::error::Error> {
            Err(crate::core::error::Error::Model("só o streaming é usado".into()))
        }
        fn complete_streaming(&self, _m: &[Value], _t: &[ToolSpec], on_chunk: &mut dyn FnMut(Chunk) -> bool) -> Result<Reply, crate::core::error::Error> {
            let mut said = String::new();
            for _ in 0..500 {
                let piece = "Taxa: 144 máquina-dias produzem 800 apostilas.\n";
                self.0.set(self.0.get() + 1);
                said.push_str(piece);
                if !on_chunk(Chunk::Thinking(piece)) {
                    break;
                }
            }
            Ok(Reply { message: json!({"role": "assistant", "content": "", "thinking": said}), prompt_tokens: None, output_tokens: None })
        }
    }
    let r = root("looping");
    let stuck = Stuck(Cell::new(0));
    let report = run_turn(&stuck, &crate::toolkit::default_registry(), &r, &mut start(), &AutoApprover, &mut ctx(), &Silent).unwrap();
    assert_eq!(report.error.as_deref(), Some(LOOPING));
    assert!(stuck.0.get() < 20, "parou cedo: {} pedaços de 500", stuck.0.get());
}

#[test]
fn the_reasoning_of_each_call_reaches_the_progress() {
    use std::cell::RefCell;
    struct Thinker;
    impl ChatModel for Thinker {
        fn complete(&self, _m: &[Value], _t: &[ToolSpec]) -> Result<Reply, crate::core::error::Error> {
            let message = json!({"role": "assistant", "content": "ok", "thinking": "300 / 8 = 37,5; 720 / 37,5 = 19,2"});
            Ok(Reply { message, prompt_tokens: None, output_tokens: None })
        }
    }
    struct Recorder(RefCell<Vec<String>>);
    impl Progress for Recorder {
        fn model_waiting(&self, _waiting: bool) {}
        fn model_reasoning(&self, text: &str) {
            self.0.borrow_mut().push(text.to_string());
        }
    }
    let r = root("reasoning");
    let rec = Recorder(RefCell::new(Vec::new()));
    run_turn(&Thinker, &crate::toolkit::default_registry(), &r, &mut start(), &AutoApprover, &mut ctx(), &rec).unwrap();
    assert_eq!(rec.0.borrow().as_slice(), ["300 / 8 = 37,5; 720 / 37,5 = 19,2"]);
}

#[test]
fn each_tool_reports_its_outcome_as_it_finishes() {
    use std::cell::RefCell;
    struct Log(RefCell<Vec<String>>);
    impl Progress for Log {
        fn model_waiting(&self, _waiting: bool) {}
        fn tool_done(&self, name: &str, _args: &Value, outcome: &Outcome) {
            self.0.borrow_mut().push(format!("{name}:{}", outcome.label()));
        }
    }
    let r = root("tool-done");
    let registry = Registry::new(vec![Box::new(Echo)]);
    let model = fake(vec![call("echo", json!({"texto": "oi"})), text("pronto")]);
    let p = Log(RefCell::new(Vec::new()));
    run_turn(&model, &registry, &r, &mut start(), &AutoApprover, &mut ctx(), &p).unwrap();
    assert_eq!(*p.0.borrow(), vec!["echo:ok".to_string()]);
}

#[test]
fn progress_is_signalled_around_each_model_call() {
    use std::cell::Cell;
    struct Counter(Cell<u32>, Cell<bool>);
    impl Progress for Counter {
        fn model_waiting(&self, waiting: bool) {
            // Cada chamada deve abrir e fechar a espera, nessa ordem.
            assert_ne!(self.1.get(), waiting, "sinal repetido");
            self.1.set(waiting);
            if waiting {
                self.0.set(self.0.get() + 1);
            }
        }
    }
    let r = root("progress");
    let model = fake(vec![text("oi")]);
    let p = Counter(Cell::new(0), Cell::new(false));
    run_turn(&model, &crate::toolkit::default_registry(), &r, &mut start(), &AutoApprover, &mut ctx(), &p).unwrap();
    assert_eq!(p.0.get(), 1);
    assert!(!p.1.get(), "a espera deve terminar");
}

// Progresso que pede interrupção logo após a primeira espera pelo modelo.
struct CancelAfterFirstReply(std::cell::Cell<usize>);

impl Progress for CancelAfterFirstReply {
    fn model_waiting(&self, waiting: bool) {
        if !waiting {
            self.0.set(self.0.get() + 1);
        }
    }
    fn cancelled(&self) -> bool {
        self.0.get() >= 1
    }
}

#[test]
fn cancelling_stops_the_turn_without_dangling_tool_calls() {
    let dir = std::env::temp_dir().join(format!("brickbot-cancel-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let model = fake(vec![json!({"role": "assistant", "content": "", "tool_calls": [
        {"function": {"name": "echo", "arguments": {"text": "oi"}}}
    ]})]);
    let registry = Registry::new(vec![Box::new(Echo)]);
    let mut messages = vec![json!({"role": "user", "content": "x"})];
    let report = run_turn_with(
        &model, &registry, &dir, &mut messages, &AutoApprover, &mut ctx(),
        &CancelAfterFirstReply(std::cell::Cell::new(0)), Limits::default(), None,
    )
    .unwrap();
    assert_eq!(report.error.as_deref(), Some(INTERRUPTED));
    assert!(report.actions.is_empty());
    assert_eq!(messages.len(), 1, "a resposta descartada não entra no histórico");
}
