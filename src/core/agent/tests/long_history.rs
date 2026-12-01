use super::*;

#[test]
fn long_history_is_trimmed_before_calling_the_model() {
    let r = root("trim");
    let mut msgs = vec![json!({"role": "system", "content": "sistema"})];
    for i in 0..6 {
        msgs.push(json!({"role": "user", "content": format!("antiga {i}")}));
        msgs.push(json!({"role": "assistant", "content": "y".repeat(2_000)}));
    }
    msgs.push(json!({"role": "user", "content": "atual"}));
    // A janela é calculada a partir do schema real das ferramentas (3 caracteres por token, o padrão): sobram
    // cerca de mil tokens para o histórico, pequenos para as seis rodadas antigas.
    let tools = crate::core::tool::specs_value(&crate::toolkit::default_registry().specs());
    let tool_tokens = crate::core::context::value_size(&tools) / 3 + 1;
    let mut small = ContextManager::new(tool_tokens + 1_000, 0);
    assert!(small.budget_chars(&tools) > 0, "a janela precisa sobrar além das ferramentas");
    let model = fake(vec![text("ok")]);
    let report = run_turn(&model, &crate::toolkit::default_registry(), &r, &mut msgs, &AutoApprover, &mut small, &Silent).unwrap();
    assert!(!report.trims.is_empty(), "deveria ter descartado turnos");
    assert_eq!(msgs[0]["content"], "sistema");
    assert!(msgs.iter().any(|m| m["content"] == "atual"));
}

#[test]
fn oversized_current_turn_stops_with_error() {
    let r = root("oversized");
    let mut msgs = vec![json!({"role": "system", "content": "sistema"}), json!({"role": "user", "content": "z".repeat(10_000)})];
    let mut small = ContextManager::new(1_800, 0);
    let model = fake(vec![text("ok")]);
    let result = run_turn(&model, &crate::toolkit::default_registry(), &r, &mut msgs, &AutoApprover, &mut small, &Silent);
    assert!(result.is_err());
}

#[test]
fn calibration_uses_prompt_tokens_from_provider() {
    struct Counted;
    impl ChatModel for Counted {
        fn complete(&self, _m: &[Value], _t: &[ToolSpec]) -> Result<Reply, crate::core::error::Error> {
            Ok(Reply { message: json!({"role": "assistant", "content": "ok"}), prompt_tokens: Some(500), output_tokens: None })
        }
    }
    let r = root("calib");
    let mut c = ctx();
    run_turn(&Counted, &crate::toolkit::default_registry(), &r, &mut start(), &AutoApprover, &mut c, &Silent).unwrap();
    assert_ne!(c.chars_per_token(), 3.0, "a calibração deveria ter mudado a estimativa");
}

#[test]
fn repetition_is_detected_but_ordinary_text_is_not() {
    let think = LOOP_REPEATS_THINKING;
    assert!(!is_looping("", think));
    assert!(!is_looping("Taxa por máquina por dia = 800 / 144.\nTotal de máquina-dias = 12 * 12 = 144.\nLogo, 16,2 dias.", think));
    let same_line = "Taxa: 144 máquina-dias produzem 800 apostilas.\n".repeat(3);
    assert!(is_looping(&same_line, think), "a mesma linha longa três vezes");
    assert!(!is_looping(&"Taxa: 144 máquina-dias produzem 800 apostilas.\n".repeat(2), think), "repetir o enunciado uma vez é normal");
    let block = "Então calculamos de novo o total de dias, passo a passo, sem pressa alguma, e comparamos com o resultado anterior para conferir. ";
    assert!(is_looping(&block.repeat(6), think), "um bloco inteiro se repetindo, mesmo sem quebra de linha");
    assert!(!is_looping(&"curto\n".repeat(50), think), "linhas curtas repetidas não contam");
}

#[test]
fn separators_and_repeated_code_in_an_answer_are_not_a_loop() {
    let content = LOOP_REPEATS_CONTENT;
    let table = "| item | valor |\n| --- | --- | --- | --- | --- |\n| a | 1 |\n| --- | --- | --- | --- | --- |\n| b | 2 |\n| --- | --- | --- | --- | --- |\n";
    assert!(!is_looping(table, LOOP_REPEATS_THINKING), "separador sem letras não conta, nem no raciocínio");
    assert!(!is_looping(&"echo \"==============================\"\n".repeat(10), content), "régua de sinais não conta");
    let prose = "Cada máquina imprime a mesma quantidade de apostilas por dia.\n";
    assert!(!is_looping(&prose.repeat(3), content), "na resposta final, 3 linhas iguais são aceitáveis");
    assert!(is_looping(&prose.repeat(5), content), "mas 5 já é repetição");
}

#[test]
fn the_real_loop_is_scattered_so_consecutive_repeats_would_miss_it() {
    // Reproduz o formato do laço medido: as mesmas linhas voltam entre outras, nunca em sequência.
    let round = "12 máquinas imprimem 800 em 12 dias.\nVamos conferir de outro jeito, com calma.\nPortanto, a resposta é 16.2 dias.\nMas talvez o problema espere um número inteiro de dias?\n";
    let mut text = String::new();
    for n in 0..3 {
        text.push_str(&round.replace("jeito", &format!("jeito {n}")));
    }
    assert!(is_looping(&text, LOOP_REPEATS_THINKING), "linhas repetidas espalhadas são laço");
}
