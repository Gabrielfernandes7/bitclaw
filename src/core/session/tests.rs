use super::*;
use super::builder::PERSONA_HEADER;
use crate::core::agent::{ChatModel, Reply, Silent};
use crate::core::tool::{AutoApprover, ToolSpec};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::fs;
use std::rc::Rc;

struct Scripted(RefCell<VecDeque<Value>>);

impl ChatModel for Scripted {
    fn complete(&self, _m: &[Value], _t: &[ToolSpec]) -> Result<Reply, crate::core::error::Error> {
        let message = self.0.borrow_mut().pop_front().ok_or(crate::core::error::Error::Model("roteiro esgotado".into()))?;
        Ok(Reply { message, prompt_tokens: None, output_tokens: None })
    }
}

fn scripted(replies: Vec<Value>) -> Box<dyn ChatModel> {
    Box::new(Scripted(RefCell::new(replies.into())))
}

// Sessão de teste: ferramentas do toolkit pelos nomes da configuração, aprovação automática.
fn from_parts(cfg: &AgentConfig, model: Box<dyn ChatModel>, root: &Path) -> Result<Session, crate::core::error::Error> {
    let tools = crate::toolkit::registry_from_names(&cfg.tools)?;
    Session::builder(cfg).model(model).approver(Box::new(AutoApprover)).tools(tools).root(root).build()
}

fn config(extra_limits: &str) -> AgentConfig {
    let text = format!(
        r#"
name = "teste"
system_prompt = "sistema de teste"
tools = ["create_file", "read_file"]

[model]
name = "m"
url = "http://unused"

[limits]
{extra_limits}
"#
    );
    AgentConfig::from_toml(&text).unwrap()
}

fn tempdir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("brickbot-session-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn plan_mode_toggles_at_runtime_without_losing_tools() {
    let dir = tempdir("plan-toggle");
    let mut s = from_parts(&config(""), scripted(vec![]), &dir).unwrap();
    let all = s.registry.names();
    assert!(all.contains(&"create_file") && all.contains(&"read_file"));
    s.set_plan(true);
    assert!(s.plan());
    assert_eq!(s.registry.names(), vec!["read_file"]);
    let refused = s.registry.execute(&crate::core::tool::ToolContext::new(&dir, &AutoApprover), "create_file", &json!({"path": "x.txt", "content": "x"}));
    assert!(matches!(refused, crate::core::tool::Outcome::Error(Error::Session(ref e)) if e.to_string().contains("modo Plan")), "{refused:?}");
    assert!(!dir.join("x.txt").exists());
    s.set_plan(false);
    assert_eq!(s.registry.names(), all);
}

#[test]
fn persona_follows_the_system_prompt_and_is_capped() {
    let dir = tempdir("persona");
    let cfg = config("");
    let tools = crate::toolkit::registry_from_names(&cfg.tools).unwrap();
    let s = Session::builder(&cfg)
        .model(scripted(vec![]))
        .approver(Box::new(AutoApprover))
        .tools(tools)
        .root(&dir)
        .persona(format!("  Chame de Ana.\n{}", "x".repeat(MAX_PERSONA_CHARS * 2)))
        .build()
        .unwrap();
    let system = s.messages()[0]["content"].as_str().unwrap();
    assert!(system.starts_with("sistema de teste\n\nSOBRE A PESSOA"));
    assert!(system.contains("\nChame de Ana."));
    assert!(system.chars().count() <= "sistema de teste\n\n".len() + PERSONA_HEADER.chars().count() + 1 + MAX_PERSONA_CHARS);
    // Texto vazio não muda o prompt.
    let tools = crate::toolkit::registry_from_names(&cfg.tools).unwrap();
    let s = Session::builder(&cfg).model(scripted(vec![])).approver(Box::new(AutoApprover)).tools(tools).root(&dir).persona("  ").build().unwrap();
    assert_eq!(s.messages()[0]["content"], "sistema de teste");
}

#[test]
fn skills_join_the_prompt_as_catalog_and_load_skill_serves_the_body() {
    let dir = tempdir("skills");
    let skill_dir = dir.join("skills/demo");
    fs::create_dir_all(&skill_dir).unwrap();
    fs::write(skill_dir.join("SKILL.md"), "---\nname: demo\ndescription: faz demo\n---\n\nPasso secreto.\n").unwrap();
    let skills = crate::core::skill::load(&dir.join("skills")).unwrap();
    let model = scripted(vec![
        json!({"role": "assistant", "content": "", "tool_calls": [
            {"function": {"name": "load_skill", "arguments": {"name": "demo"}}}
        ]}),
        json!({"role": "assistant", "content": "Li a skill."}),
    ]);
    let mut s = from_parts(&config(""), model, &dir)
        .unwrap()
        .with_skills(skills, skills::new_disabled());
    let system = s.messages[0]["content"].as_str().unwrap().to_string();
    assert!(system.starts_with("sistema de teste"));
    assert!(system.contains("- demo: faz demo"));
    assert!(!system.contains("Passo secreto"), "o corpo não entra no prompt");
    let report = s.submit("use demo", &Silent).unwrap();
    assert!(report.text.contains("Li a skill"));
    assert!(s.messages.iter().any(|m| m["content"].as_str().is_some_and(|c| c.contains("Passo secreto"))));
}

#[test]
fn a_task_naming_a_skill_gets_its_body_without_load_skill() {
    let dir = tempdir("named");
    let skill_dir = dir.join("skills/demo");
    fs::create_dir_all(&skill_dir).unwrap();
    fs::write(skill_dir.join("SKILL.md"), "---\nname: demo\ndescription: faz demo\n---\n\nPasso secreto.\n").unwrap();
    let skills = crate::core::skill::load(&dir.join("skills")).unwrap();
    let model = scripted(vec![json!({"role": "assistant", "content": "Feito."})]);
    let mut s = from_parts(&config(""), model, &dir)
        .unwrap()
        .with_skills(skills, skills::new_disabled());
    s.submit("use a skill DEMO nesta tarefa", &Silent).unwrap();
    let user = s.messages.iter().find(|m| m["role"] == "user").unwrap()["content"].as_str().unwrap().to_string();
    assert!(user.contains("Passo secreto"), "o corpo da skill entra no turno");
}

#[test]
fn a_named_skill_with_files_says_they_are_read_with_load_skill() {
    let dir = tempdir("named-files");
    let skill_dir = dir.join("skills/demo");
    fs::create_dir_all(skill_dir.join("references")).unwrap();
    fs::write(skill_dir.join("SKILL.md"), "---\nname: demo\ndescription: faz demo\n---\n\nLeia references/x.md.\n").unwrap();
    fs::write(skill_dir.join("references/x.md"), "detalhe").unwrap();
    let skills = crate::core::skill::load(&dir.join("skills")).unwrap();
    let model = scripted(vec![json!({"role": "assistant", "content": "Feito."})]);
    let mut s = from_parts(&config(""), model, &dir).unwrap().with_skills(skills, skills::new_disabled());
    s.submit("use a skill demo", &Silent).unwrap();
    let user = s.messages.iter().find(|m| m["role"] == "user").unwrap()["content"].as_str().unwrap().to_string();
    assert!(user.contains("references/x.md. Não estão no projeto: leia com load_skill, name \"demo\" e file"), "{user}");
}

#[test]
fn disabled_skill_leaves_the_prompt_and_cannot_be_loaded() {
    let dir = tempdir("disabled");
    let skill_dir = dir.join("skills/demo");
    fs::create_dir_all(&skill_dir).unwrap();
    fs::write(skill_dir.join("SKILL.md"), "---\nname: demo\ndescription: faz demo\n---\n\nPasso secreto.\n").unwrap();
    let skills = crate::core::skill::load(&dir.join("skills")).unwrap();
    let off = crate::core::skill::new_disabled();
    let mut s = from_parts(&config(""), scripted(vec![]), &dir)
        .unwrap()
        .with_skills(skills, Arc::clone(&off));
    assert!(s.messages[0]["content"].as_str().unwrap().contains("- demo:"));
    off.lock().unwrap().insert("demo".into());
    s.apply_skills();
    let system = s.messages[0]["content"].as_str().unwrap();
    assert!(!system.contains("demo"), "a skill desligada sai do catálogo");
    s.submit("use demo", &Silent).ok();
    assert!(!s.messages.iter().any(|m| m["content"].as_str().is_some_and(|c| c.contains("Passo secreto"))));
    off.lock().unwrap().clear();
    s.apply_skills();
    assert!(s.messages[0]["content"].as_str().unwrap().contains("- demo:"), "ligar de novo volta ao catálogo");
}

fn memory_config(note: bool) -> AgentConfig {
    let mut cfg = config("");
    cfg.memory.note = note;
    cfg
}

fn last_user(s: &Session) -> String {
    s.messages.iter().rev().find(|m| m["role"] == "user").unwrap()["content"].as_str().unwrap().to_string()
}

#[test]
fn memory_records_every_turn_but_says_nothing_when_off() {
    let dir = tempdir("memory-off");
    fs::write(dir.join("a.txt"), "x").unwrap();
    let model = scripted(vec![
        json!({"role": "assistant", "content": "", "tool_calls": [{"function": {"name": "read_file", "arguments": {"path": "a.txt"}}}]}),
        json!({"role": "assistant", "content": "li"}),
        json!({"role": "assistant", "content": "ok"}),
    ]);
    let mut s = from_parts(&memory_config(false), model, &dir).unwrap();
    s.submit("leia a.txt", &Silent).unwrap();
    s.clear_history_for_test();
    let report = s.submit("e agora?", &Silent).unwrap();
    assert!(s.memory().summary().contains("a.txt: lido com read_file no turno 1"), "{}", s.memory().summary());
    assert_eq!(report.stats.memory_chars, 0);
    assert!(!last_user(&s).contains("Memória da sessão"));
}

#[test]
fn after_a_failed_turn_the_note_says_what_already_ran() {
    let dir = tempdir("memory-failed");
    // O modelo cria o arquivo e o provedor cai na chamada seguinte: a conversa volta, o disco não.
    let model = scripted(vec![json!({"role": "assistant", "content": "", "tool_calls": [
        {"function": {"name": "create_file", "arguments": {"path": "a.txt", "content": "oi"}}}
    ]})]);
    let mut s = from_parts(&memory_config(true), model, &dir).unwrap();
    assert!(s.submit("crie a.txt", &Silent).is_err());
    assert_eq!(s.messages().len(), 1, "a conversa voltou atrás");
    assert!(dir.join("a.txt").exists(), "o arquivo foi criado");
    s.set_model(scripted(vec![json!({"role": "assistant", "content": "ok"})]));
    let report = s.submit("terminou?", &Silent).unwrap();
    let user = last_user(&s);
    assert!(user.starts_with("terminou?\n\n[Memória da sessão"), "{user}");
    assert!(user.contains("alterado: a.txt com create_file (turno 1)"), "{user}");
    assert!(user.contains("o turno 1 parou antes da resposta final: roteiro esgotado"), "{user}");
    assert!(report.stats.memory_chars > 0);
}

#[test]
fn the_note_covers_results_that_left_the_context() {
    let dir = tempdir("memory-trim");
    fs::write(dir.join("big.txt"), "conteúdo grande\n".repeat(300)).unwrap();
    let model = scripted(vec![
        json!({"role": "assistant", "content": "", "tool_calls": [{"function": {"name": "read_file", "arguments": {"path": "big.txt"}}}]}),
        json!({"role": "assistant", "content": "li"}),
        json!({"role": "assistant", "content": "ok"}),
    ]);
    let mut s = from_parts(&memory_config(true), model, &dir).unwrap();
    s.submit("leia big.txt", &Silent).unwrap();
    // Janela que não cabe o histórico inteiro com a próxima tarefa: o resultado grande sai.
    let specs = context::value_size(&specs_value(&s.registry.specs()));
    let target = context::size(&s.messages) - 2_000;
    s.set_context_window((target + specs) / 3 + 2048 + 1).unwrap();
    let report = s.submit("e agora?", &Silent).unwrap();
    assert!(!report.trims.is_empty(), "o histórico foi ajustado");
    let user = last_user(&s);
    assert!(user.contains("lido: big.txt com read_file (turno 1)"), "{user}");
    assert!(report.stats.memory_chars > 0);
}

#[test]
fn with_the_whole_history_visible_the_note_adds_nothing() {
    let dir = tempdir("memory-visible");
    fs::write(dir.join("a.txt"), "x").unwrap();
    let model = scripted(vec![
        json!({"role": "assistant", "content": "", "tool_calls": [{"function": {"name": "read_file", "arguments": {"path": "a.txt"}}}]}),
        json!({"role": "assistant", "content": "li"}),
        json!({"role": "assistant", "content": "ok"}),
    ]);
    let mut s = from_parts(&memory_config(true), model, &dir).unwrap();
    s.submit("leia a.txt", &Silent).unwrap();
    let report = s.submit("e agora?", &Silent).unwrap();
    assert_eq!(report.stats.memory_chars, 0);
    assert_eq!(last_user(&s), "e agora?");
}

#[test]
fn clear_also_forgets_the_memory() {
    let dir = tempdir("memory-clear");
    let model = scripted(vec![json!({"role": "assistant", "content": "", "tool_calls": [
        {"function": {"name": "create_file", "arguments": {"path": "a.txt", "content": "oi"}}}
    ]})]);
    let mut s = from_parts(&memory_config(true), model, &dir).unwrap();
    s.submit("crie", &Silent).ok();
    assert!(!s.memory().is_empty());
    s.clear();
    assert!(s.memory().is_empty());
}

#[test]
fn submit_runs_a_turn_with_the_configured_tools() {
    let dir = tempdir("submit");
    let model = scripted(vec![
        json!({"role": "assistant", "content": "", "tool_calls": [
            {"function": {"name": "create_file", "arguments": {"path": "a.txt", "content": "oi"}}}
        ]}),
        json!({"role": "assistant", "content": "Pronto."}),
    ]);
    let mut s = from_parts(&config(""), model, &dir).unwrap();
    let report = s.submit("crie a.txt", &Silent).unwrap();
    assert!(report.changed());
    assert_eq!(fs::read_to_string(s.root().join("a.txt")).unwrap(), "oi");
}

// Modelo que anota o tamanho do histórico que recebe, para provar que a conversa seguiu com ele.
struct Recording {
    replies: RefCell<VecDeque<Value>>,
    seen: Rc<RefCell<Vec<Vec<String>>>>,
}

impl ChatModel for Recording {
    fn complete(&self, messages: &[Value], _t: &[ToolSpec]) -> Result<Reply, crate::core::error::Error> {
        let roles: Vec<String> = messages
            .iter()
            .map(|m| m.get("content").and_then(Value::as_str).unwrap_or("").to_string())
            .collect();
        self.seen.borrow_mut().push(roles);
        let message = self.replies.borrow_mut().pop_front().ok_or(crate::core::error::Error::Model("roteiro esgotado".into()))?;
        Ok(Reply { message, prompt_tokens: None, output_tokens: None })
    }
}

#[test]
fn switching_model_mid_conversation_keeps_history_and_tools() {
    let dir = tempdir("switch");
    let first = scripted(vec![json!({"role": "assistant", "content": "primeira resposta"})]);
    let mut s = from_parts(&config(""), first, &dir).unwrap();
    s.submit("primeira tarefa", &Silent).unwrap();

    let seen = Rc::new(RefCell::new(Vec::new()));
    s.set_model(Box::new(Recording {
        replies: RefCell::new(
            vec![
                json!({"role": "assistant", "content": "", "tool_calls": [
                    {"function": {"name": "create_file", "arguments": {"path": "b.txt", "content": "depois"}}}
                ]}),
                json!({"role": "assistant", "content": "Pronto."}),
            ]
            .into(),
        ),
        seen: Rc::clone(&seen),
    }));
    let report = s.submit("segunda tarefa", &Silent).unwrap();

    // O novo modelo recebeu a primeira troca da conversa antes da nova tarefa.
    let first_call = &seen.borrow()[0];
    assert!(first_call.contains(&"primeira tarefa".to_string()), "{first_call:?}");
    assert!(first_call.contains(&"primeira resposta".to_string()), "{first_call:?}");
    // E as ferramentas continuam funcionando depois da troca.
    assert!(report.changed());
    assert_eq!(fs::read_to_string(s.root().join("b.txt")).unwrap(), "depois");
}

#[test]
fn configured_tool_list_is_enforced() {
    // `delete_file` não está na configuração: o modelo não pode usá-la.
    let dir = tempdir("enforced");
    fs::write(dir.join("a.txt"), "x").unwrap();
    let model = scripted(vec![
        json!({"role": "assistant", "content": "", "tool_calls": [
            {"function": {"name": "delete_file", "arguments": {"path": "a.txt"}}}
        ]}),
        json!({"role": "assistant", "content": "ok"}),
    ]);
    let mut s = from_parts(&config(""), model, &dir).unwrap();
    let report = s.submit("apague", &Silent).unwrap();
    assert!(!crate::toolkit::claims::deleted(&report));
    assert!(dir.join("a.txt").exists());
}

#[test]
fn configured_step_limit_is_applied() {
    let dir = tempdir("steps");
    for i in 0..5 {
        fs::write(dir.join(format!("n{i}.txt")), "x").unwrap();
    }
    let replies: Vec<Value> = (0..5)
        .map(|i| json!({"role": "assistant", "content": "", "tool_calls": [
            {"function": {"name": "read_file", "arguments": {"path": format!("n{i}.txt")}}}
        ]}))
        .collect();
    let mut s = from_parts(&config("max_steps = 2"), scripted(replies), &dir).unwrap();
    let report = s.submit("leia", &Silent).unwrap();
    assert_eq!(report.actions.len(), 2);
    assert!(report.error.is_some());
}

// Modelo que falha na primeira chamada e responde nas seguintes.
struct FailsOnce(RefCell<bool>);

impl ChatModel for FailsOnce {
    fn complete(&self, _m: &[Value], _t: &[ToolSpec]) -> Result<Reply, crate::core::error::Error> {
        let mut failed = self.0.borrow_mut();
        if !*failed {
            *failed = true;
            return Err(crate::core::error::Error::Model("falha ao conectar no Ollama".into()));
        }
        Ok(Reply { message: json!({"role": "assistant", "content": "ok"}), prompt_tokens: None, output_tokens: None })
    }
}

#[test]
fn failed_turn_is_rolled_back_from_history() {
    let dir = tempdir("rollback");
    let mut s = from_parts(&config(""), Box::new(FailsOnce(RefCell::new(false))), &dir).unwrap();
    let before = s.messages().len();
    assert!(s.submit("tarefa que falhou", &Silent).is_err());
    assert_eq!(s.messages().len(), before, "o histórico deve voltar ao estado anterior");
    assert!(!s.messages().iter().any(|m| m["content"] == "tarefa que falhou"));

    // A próxima tarefa é enviada sozinha: a que falhou não volta junto.
    let report = s.submit("nova", &Silent).unwrap();
    assert_eq!(report.text, "ok");
    assert!(!s.messages().iter().any(|m| m["content"] == "tarefa que falhou"));
}

#[test]
fn thinking_from_earlier_turns_is_dropped_but_the_answer_stays() {
    let dir = tempdir("thinking");
    let model = scripted(vec![
        json!({"role": "assistant", "content": "primeira", "thinking": "raciocínio longo do primeiro turno"}),
        json!({"role": "assistant", "content": "segunda", "thinking": "raciocínio do segundo turno"}),
    ]);
    let mut s = from_parts(&config(""), model, &dir).unwrap();
    s.submit("um", &Silent).unwrap();
    assert!(s.messages().iter().any(|m| m.get("thinking").is_some()), "o do turno atual fica");
    s.submit("dois", &Silent).unwrap();
    let thinking: Vec<_> = s.messages().iter().filter_map(|m| m.get("thinking")).collect();
    assert_eq!(thinking.len(), 1, "só o do turno mais recente");
    assert_eq!(thinking[0], "raciocínio do segundo turno");
    assert!(s.messages().iter().any(|m| m["content"] == "primeira"));
}

#[test]
fn clear_keeps_only_the_system_prompt() {
    let dir = tempdir("clear");
    let mut s = from_parts(&config(""), scripted(vec![json!({"role": "assistant", "content": "ok"})]), &dir).unwrap();
    s.submit("oi", &Silent).unwrap();
    assert!(s.messages().len() > 1);
    s.clear();
    assert_eq!(s.messages().len(), 1);
    assert_eq!(s.messages()[0]["content"], "sistema de teste");
}

#[test]
fn invalid_config_is_rejected_before_building() {
    let dir = tempdir("invalid");
    let mut cfg = config("");
    cfg.tools = vec!["nao_existe".into()];
    assert!(from_parts(&cfg, scripted(vec![]), &dir).is_err());
}

// O critério de sucesso: um agente novo traz a própria ferramenta, sem editar o core.
struct Shout;

impl crate::core::tool::Tool for Shout {
    fn name(&self) -> &'static str {
        "shout"
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec::new("shout", "grita o texto", json!({"type": "object", "properties": {}}))
    }

    fn run(&self, _ctx: &crate::core::tool::ToolContext, args: &Value) -> crate::core::tool::Outcome {
        crate::core::tool::Outcome::Done(args["text"].as_str().unwrap_or("").to_uppercase())
    }
}

#[test]
fn a_custom_tool_runs_without_touching_the_core() {
    let dir = tempdir("custom-tool");
    let model = scripted(vec![
        json!({"role": "assistant", "content": "", "tool_calls": [
            {"function": {"name": "shout", "arguments": {"text": "oi"}}}
        ]}),
        json!({"role": "assistant", "content": "feito"}),
    ]);
    let tools = crate::toolkit::registry_from_names(&["read_file"]).unwrap().with_tool(Box::new(Shout));
    let mut s = Session::builder(&config(""))
        .model(model)
        .approver(Box::new(AutoApprover))
        .tools(tools)
        .root(&dir)
        .build()
        .unwrap();
    let report = s.submit("grite", &Silent).unwrap();
    assert_eq!(report.actions[0].outcome, crate::core::tool::Outcome::Done("OI".into()));
}

#[test]
fn the_builder_names_what_is_missing() {
    let err = Session::builder(&config("")).build().err().unwrap();
    assert!(err.to_string().contains("modelo"), "{err}");
    let err = Session::builder(&config("")).model(scripted(vec![])).approver(Box::new(AutoApprover)).build().err().unwrap();
    assert!(err.to_string().contains("ferramentas"), "{err}");
}

struct Flag;

impl TurnHook for Flag {
    fn after_turn(&self, report: &TurnReport) -> Vec<String> {
        vec![format!("gancho viu: {}", report.text)]
    }
}

#[test]
fn hook_warnings_land_in_the_report() {
    let dir = tempdir("hook");
    let model = scripted(vec![json!({"role": "assistant", "content": "oi"})]);
    let tools = crate::toolkit::registry_from_names(&["read_file"]).unwrap();
    let mut s = Session::builder(&config(""))
        .model(model)
        .approver(Box::new(AutoApprover))
        .tools(tools)
        .hook(Box::new(Flag))
        .root(&dir)
        .build()
        .unwrap();
    let report = s.submit("x", &Silent).unwrap();
    assert_eq!(report.warnings, vec!["gancho viu: oi"]);
}

// O texto diz que criou um arquivo sem nenhuma ação: o gancho pede correção, o modelo cria de fato, e o
// relatório junta as duas rodadas.
#[test]
fn a_false_claim_is_corrected_once_and_the_report_joins_both_rounds() {
    let dir = tempdir("correcao");
    let model = scripted(vec![
        json!({"role": "assistant", "content": "Pronto, criei o arquivo que você pediu."}),
        json!({"role": "assistant", "content": "", "tool_calls": [{"function": {"name": "create_file", "arguments": {"path": "nota.txt", "content": "oi"}}}]}),
        json!({"role": "assistant", "content": "Criei nota.txt de verdade."}),
    ]);
    let tools = crate::toolkit::registry_from_names(&["create_file"]).unwrap();
    let mut s = Session::builder(&config(""))
        .model(model)
        .approver(Box::new(AutoApprover))
        .tools(tools)
        .hook(Box::new(crate::toolkit::claims::FileClaims))
        .root(&dir)
        .build()
        .unwrap();
    let report = s.submit("crie nota.txt", &Silent).unwrap();
    assert!(dir.join("nota.txt").exists(), "a correção fez o modelo criar o arquivo");
    assert_eq!(report.stats.corrections, 1, "uma correção por tarefa");
    assert_eq!(report.actions.iter().filter(|a| a.name == "create_file").count(), 1, "a ação da rodada corrigida entra no relatório");
    assert!(report.warnings.is_empty(), "depois da correção, nada a avisar: {:?}", report.warnings);
    assert_eq!(report.text, "Criei nota.txt de verdade.");
}
