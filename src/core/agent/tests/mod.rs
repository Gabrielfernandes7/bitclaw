use super::guard::*;
use super::*;
use crate::core::context::{self, ContextManager};
use crate::core::tool::{Approver, Outcome, Registry, ToolContext, ToolSpec};
use serde_json::{json, Value};
use std::path::Path;
use crate::core::tool::{AutoApprover, Preview, Tool};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::fs;

// Modelo falso com respostas roteirizadas. Não usa rede.
struct FakeModel {
    replies: RefCell<VecDeque<Value>>,
}

impl ChatModel for FakeModel {
    fn complete(&self, _messages: &[Value], _tools: &[ToolSpec]) -> Result<Reply, crate::core::error::Error> {
        let message = self.replies.borrow_mut().pop_front().ok_or_else(|| crate::core::error::Error::Model("roteiro esgotado".into()))?;
        Ok(Reply { message, prompt_tokens: None, output_tokens: None })
    }
}

fn fake(replies: Vec<Value>) -> FakeModel {
    FakeModel { replies: RefCell::new(replies.into()) }
}

fn ctx() -> ContextManager {
    ContextManager::new(8192, 1024)
}

struct Refuse;

impl Approver for Refuse {
    fn approve(&self, _preview: &Preview) -> bool {
        false
    }
}

// Ferramenta de teste: prova que uma ferramenta nova funciona sem editar o loop.
struct Echo;

impl Tool for Echo {
    fn name(&self) -> &'static str {
        "echo"
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec::new("echo", "ecoa", json!({"type": "object", "properties": {}}))
    }

    fn annotations(&self) -> crate::core::tool::Annotations {
        crate::core::tool::Annotations { read_only: true, destructive: false, idempotent: false }
    }

    fn run(&self, _ctx: &ToolContext, args: &Value) -> Outcome {
        Outcome::Done(args.get("texto").and_then(Value::as_str).unwrap_or("").to_string())
    }
}

fn text(s: &str) -> Value {
    json!({"role": "assistant", "content": s})
}

fn call(name: &str, args: Value) -> Value {
    json!({"role": "assistant", "content": "", "tool_calls": [{"function": {"name": name, "arguments": args}}]})
}

fn start() -> Vec<Value> {
    vec![json!({"role": "system", "content": "sistema"}), json!({"role": "user", "content": "tarefa"})]
}

fn root(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("brickbot-agent-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

fn run(model: &dyn ChatModel, registry: &Registry, r: &Path, msgs: &mut Vec<Value>, approver: &dyn Approver) -> Result<TurnReport, crate::core::error::Error> {
    run_turn(model, registry, r, msgs, approver, &mut ctx(), &Silent)
}

mod changes;
mod limits;
mod long_history;
mod progress;
mod claims;
mod text_calls;
mod repeated_reads;
mod final_answer;
mod verification;
mod stats;
mod dedup;

struct Recording {
    replies: RefCell<VecDeque<Value>>,
    seen: RefCell<Vec<Vec<Value>>>,
}

impl ChatModel for Recording {
    fn complete(&self, messages: &[Value], _tools: &[ToolSpec]) -> Result<Reply, crate::core::error::Error> {
        self.seen.borrow_mut().push(messages.to_vec());
        let message = self.replies.borrow_mut().pop_front().ok_or_else(|| crate::core::error::Error::Model("roteiro esgotado".into()))?;
        Ok(Reply { message, prompt_tokens: None, output_tokens: None })
    }
}

struct Peek;

impl Tool for Peek {
    fn name(&self) -> &'static str {
        "peek"
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec::new("peek", "lê", json!({"type": "object", "properties": {}}))
    }

    fn annotations(&self) -> crate::core::tool::Annotations {
        crate::core::tool::Annotations { read_only: true, destructive: false, idempotent: true }
    }

    fn run(&self, _ctx: &ToolContext, _args: &Value) -> Outcome {
        Outcome::Done("ok".into())
    }
}

fn stuck_on_reads(filler: &str) -> (Recording, Vec<Value>) {
    let same = || call("peek", json!({}));
    let model = Recording {
        replies: RefCell::new(vec![same(), same(), same(), text("O projeto está vazio.")].into()),
        seen: RefCell::new(Vec::new()),
    };
    let msgs = vec![
        json!({"role": "system", "content": "sistema"}),
        json!({"role": "user", "content": "pedido antigo"}),
        json!({"role": "assistant", "content": filler}),
        json!({"role": "user", "content": "tarefa"}),
    ];
    (model, msgs)
}

fn tagged(name: &str, path: &str) -> Value {
    text(&format!("{name}{{path:<|\"|>{path}<|\"|>}}"))
}

fn limits(phased: bool, max_tool_output: usize) -> Limits {
    Limits { phased, max_tool_output, ..Limits::default() }
}

fn act(name: &str, args: Value, outcome: Outcome, mutates: bool) -> Action {
    Action { name: name.into(), args, outcome, mutates }
}

struct Counting(RefCell<VecDeque<(Value, u64, u64)>>);

impl ChatModel for Counting {
    fn complete(&self, _messages: &[Value], _tools: &[ToolSpec]) -> Result<Reply, crate::core::error::Error> {
        let (message, prompt, output) = self.0.borrow_mut().pop_front().ok_or(crate::core::error::Error::Model("roteiro esgotado".into()))?;
        Ok(Reply { message, prompt_tokens: Some(prompt), output_tokens: Some(output) })
    }
}
