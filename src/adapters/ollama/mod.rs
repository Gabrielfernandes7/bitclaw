//! Adaptador do Ollama: traduz o núcleo (modelos, esforço, ferramentas) para a API `/api/chat`.
//! Tudo que é específico do Ollama fica aqui; o resto do BrickBot não sabe que ele existe.

mod constrained;
mod options;

pub use options::{NUM_CTX, OllamaSettings, Options, SharedOptions, TEMPERATURE, DEFAULT_URL};

use crate::core::error::Error;
use super::lines::{self, MAX_CALL};
use crate::core::agent::{ChatModel, Chunk, Reply};
use crate::core::tool::ToolSpec;
use crate::core::models::{Effort, ModelCapabilities, ModelCatalog, ModelInfo, Reasoning, SharedEffort};
use serde_json::{json, Value};
use std::time::Duration;

// Valor do campo `think` para este modelo e este esforço. `None` quando o modelo não raciocina:
// o campo é omitido em vez de enviado com um valor que o modelo não entende.
pub fn think_value(caps: &ModelCapabilities, effort: Effort) -> Option<Value> {
    match caps.reasoning {
        Reasoning::Unsupported => None,
        Reasoning::Toggle => Some(json!(!effort.is_off())),
        Reasoning::Levels(_) => Some(match effort {
            Effort::Low | Effort::Medium | Effort::High => json!(effort.as_str()),
            Effort::On => json!(true),
            Effort::Off => json!(false),
        }),
    }
}

// A ferramenta no formato que o Ollama espera: `{"type": "function", "function": {...}}`.
fn wrap_tool(spec: &ToolSpec) -> Value {
    json!({
        "type": "function",
        "function": {"name": spec.name, "description": spec.description, "parameters": spec.parameters}
    })
}

// Corpo da requisição `/api/chat`. Separado do envio para ser testável sem rede.
// Sem ferramentas (lista vazia) o campo `tools` não é enviado.
pub fn build_body(model: &str, messages: &[Value], tools: &[ToolSpec], options: &Options, think: Option<Value>) -> Value {
    let mut body = json!({
        "model": model,
        "messages": messages,
        "stream": false,
        "options": { "temperature": options.temperature, "num_ctx": options.num_ctx }
    });
    if !tools.is_empty() {
        body["tools"] = Value::Array(tools.iter().map(wrap_tool).collect());
    }
    if let Some(think) = think {
        body["think"] = think;
    }
    body
}

pub struct Client {
    http: reqwest::blocking::Client,
    base_url: String,
    pub model: String,
    pub options: SharedOptions,
    caps: ModelCapabilities,
    effort: SharedEffort,
    constrained: bool,
}

// Dados de exibição do modelo, pedidos ao `/api/show`. Campos ausentes ficam como `None`.
pub struct ModelDetails {
    pub parameter_size: Option<String>,
    pub quantization: Option<String>,
    // Janela máxima que o modelo suporta (não a que está em uso, que é `NUM_CTX`).
    pub context_length: Option<u64>,
}

// O núcleo depende da trait `ChatModel`; este adaptador é a implementação para o Ollama.
impl ChatModel for Client {
    fn complete(&self, messages: &[Value], tools: &[ToolSpec]) -> Result<Reply, Error> {
        self.chat(messages, tools)
    }

    fn complete_streaming(
        &self,
        messages: &[Value],
        tools: &[ToolSpec],
        on_chunk: &mut dyn FnMut(Chunk) -> bool,
    ) -> Result<Reply, Error> {
        self.chat_stream(messages, tools, on_chunk)
    }
}

// Causa completa de uma falha de rede: o texto do `reqwest` sozinho esconde o motivo (timeout,
// conexão recusada, conexão cortada).
fn describe(e: &reqwest::Error) -> String {
    let mut text = e.to_string();
    let mut source = std::error::Error::source(e);
    while let Some(s) = source {
        text.push_str(&format!(": {s}"));
        source = s.source();
    }
    if e.is_timeout() {
        text.push_str(" [tempo esgotado: o Ollama parou de responder]");
    } else if e.is_connect() {
        text.push_str(" [conexão recusada: o Ollama está rodando?]");
    }
    text
}

// Junta as linhas do streaming do `/api/chat` numa resposta só, entregando cada pedaço de texto a
// `on_chunk`. Se ele devolve `false`, para de ler e fica com o que juntou até ali. Um item `None`
// significa "ainda não chegou nada": vira `Chunk::Idle`, para o sink poder cancelar a espera.
fn fold_stream(
    lines: impl Iterator<Item = Result<Option<String>, Error>>,
    on_chunk: &mut dyn FnMut(Chunk) -> bool,
) -> Result<Reply, Error> {
    let mut content = String::new();
    let mut thinking = String::new();
    let mut calls: Vec<Value> = Vec::new();
    let (mut prompt_tokens, mut output_tokens) = (None, None);
    for line in lines {
        let Some(line) = line? else {
            if !on_chunk(Chunk::Idle) {
                break;
            }
            continue;
        };
        if line.trim().is_empty() {
            continue;
        }
        let v: Value = serde_json::from_str(&line).map_err(|e| Error::Model(format!("resposta inválida do Ollama: {e}")))?;
        if let Some(err) = v.get("error").and_then(Value::as_str) {
            return Err(Error::Model(format!("Ollama: {err}")));
        }
        let message = v.get("message");
        let text_of = |key: &str| message.and_then(|m| m.get(key)).and_then(Value::as_str).filter(|t| !t.is_empty());
        if let Some(t) = text_of("thinking") {
            thinking.push_str(t);
            if !on_chunk(Chunk::Thinking(t)) {
                break;
            }
        }
        if let Some(c) = text_of("content") {
            content.push_str(c);
            if !on_chunk(Chunk::Content(c)) {
                break;
            }
        }
        if let Some(found) = message.and_then(|m| m.get("tool_calls")).and_then(Value::as_array) {
            calls.extend(found.iter().cloned());
        }
        if v.get("done").and_then(Value::as_bool) == Some(true) {
            prompt_tokens = v.get("prompt_eval_count").and_then(Value::as_u64);
            output_tokens = v.get("eval_count").and_then(Value::as_u64);
            break;
        }
    }
    let mut message = json!({"role": "assistant", "content": content});
    if !thinking.is_empty() {
        message["thinking"] = json!(thinking);
    }
    if !calls.is_empty() {
        message["tool_calls"] = json!(calls);
    }
    Ok(Reply { message, prompt_tokens, output_tokens })
}

impl Client {
    pub fn new(
        base_url: String,
        model: String,
        options: SharedOptions,
        caps: ModelCapabilities,
        effort: SharedEffort,
    ) -> Result<Self, Error> {
        let http = reqwest::blocking::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            // Teto de uma chamada inteira. O travamento é detectado antes, em `chat_stream`.
            .timeout(MAX_CALL)
            .build()
            .map_err(|e| Error::Model(e.to_string()))?;
        Ok(Self { http, base_url, model, options, caps, effort, constrained: false })
    }

    /// Liga a decodificação restrita: as ferramentas vão como JSON Schema em `format`.
    pub fn constrained(mut self, on: bool) -> Self {
        self.constrained = on;
        self
    }

    // Corpo da requisição para o esforço de raciocínio de agora.
    fn chat_body(&self, messages: &[Value], tools: &[ToolSpec]) -> Value {
        let effort = *self.effort.lock().unwrap_or_else(|e| e.into_inner());
        let think = think_value(&self.caps, effort);
        // Modelo sem ferramentas recebe a conversa sem o catálogo: não tenta chamar nada.
        let tools = if self.caps.tool_calling { tools } else { &[] };
        let options = *self.options.lock().unwrap_or_else(|e| e.into_inner());
        if self.constrained && !tools.is_empty() {
            let plain = constrained::plain_messages(messages, tools);
            let mut body = build_body(&self.model, &plain, &[], &options, think);
            body["format"] = constrained::schema(tools);
            return body;
        }
        build_body(&self.model, messages, tools, &options, think)
    }

    // Na resposta do modo restrito o conteúdo é JSON: vira mensagem com `tool_calls` ou texto.
    fn finish(&self, mut reply: Reply, tools: &[ToolSpec]) -> Reply {
        if self.constrained && !tools.is_empty() {
            let content = reply.message.get("content").and_then(Value::as_str).unwrap_or("").to_string();
            let mut message = constrained::into_message(&content, tools);
            if let Some(t) = reply.message.get("thinking") {
                message["thinking"] = t.clone();
            }
            reply.message = message;
        }
        reply
    }

    // Envia o corpo ao `/api/chat` e devolve a resposta HTTP, já checada.
    fn send_chat(&self, body: &Value) -> Result<reqwest::blocking::Response, Error> {
        let resp = self
            .http
            .post(format!("{}/api/chat", self.base_url))
            .json(body)
            .send()
            .map_err(|e| Error::Model(format!("falha ao falar com o Ollama ({}): {}", self.base_url, describe(&e))))?;
        let status = resp.status();
        if !status.is_success() {
            // O corpo traz a causa real (ex.: "model not found"), então não é descartado.
            let detail = resp.text().unwrap_or_default();
            return Err(Error::Model(format!("Ollama respondeu HTTP {status}: {}", detail.trim())));
        }
        Ok(resp)
    }

    /// Como `chat`, mas lê a resposta aos poucos e entrega cada pedaço de texto a `on_chunk`.
    pub fn chat_stream(
        &self,
        messages: &[Value],
        tools: &[ToolSpec],
        on_chunk: &mut dyn FnMut(Chunk) -> bool,
    ) -> Result<Reply, Error> {
        let mut body = self.chat_body(messages, tools);
        body["stream"] = json!(true);
        let resp = self.send_chat(&body)?;
        let lines = lines::stream(resp, "Ollama");
        if !(self.constrained && !tools.is_empty()) {
            return fold_stream(lines, on_chunk);
        }
        // O conteúdo bruto é JSON: não se mostra. Só o raciocínio e o "ainda esperando" passam.
        let reply = fold_stream(lines, &mut |chunk| match chunk {
            Chunk::Content(_) => on_chunk(Chunk::Idle),
            other => on_chunk(other),
        })?;
        let reply = self.finish(reply, tools);
        if let Some(text) = reply.message.get("content").and_then(Value::as_str).filter(|t| !t.is_empty()) {
            on_chunk(Chunk::Content(text));
        }
        Ok(reply)
    }

    /// Envia o histórico e as ferramentas; devolve a mensagem do assistente.
    pub fn chat(&self, messages: &[Value], tools: &[ToolSpec]) -> Result<Reply, Error> {
        let body = self.chat_body(messages, tools);
        let resp = self.send_chat(&body)?;
        let v: Value = resp.json().map_err(|e| Error::Model(e.to_string()))?;
        let reply = Reply {
            message: v.get("message").cloned().unwrap_or(Value::Null),
            prompt_tokens: v.get("prompt_eval_count").and_then(Value::as_u64),
            output_tokens: v.get("eval_count").and_then(Value::as_u64),
        };
        Ok(self.finish(reply, tools))
    }

    /// Detalhes do modelo para mostrar ao usuário. Campos ausentes ficam como `None`.
    pub fn model_details(&self) -> Result<ModelDetails, Error> {
        let resp = self
            .http
            .post(format!("{}/api/show", self.base_url))
            .json(&json!({ "model": self.model }))
            .send()
            .map_err(|e| Error::Model(format!("falha ao conectar no Ollama ({}): {e}", self.base_url)))?;
        if !resp.status().is_success() {
            return Err(Error::Model(format!("Ollama respondeu HTTP {}", resp.status())));
        }
        let v: Value = resp.json().map_err(|e| Error::Model(e.to_string()))?;
        let details = v.get("details");
        let context_length = v
            .get("model_info")
            .and_then(Value::as_object)
            .and_then(|m| m.iter().find(|(k, _)| k.ends_with(".context_length")).and_then(|(_, v)| v.as_u64()));
        Ok(ModelDetails {
            parameter_size: details.and_then(|d| d.get("parameter_size")).and_then(Value::as_str).map(String::from),
            quantization: details.and_then(|d| d.get("quantization_level")).and_then(Value::as_str).map(String::from),
            context_length,
        })
    }

    /// Verifica se o modelo configurado está instalado no Ollama.
    pub fn has_model(&self) -> Result<bool, Error> {
        let resp = self
            .http
            .get(format!("{}/api/tags", self.base_url))
            .send()
            .map_err(|e| Error::Model(format!("falha ao conectar no Ollama ({}): {e}", self.base_url)))?;
        if !resp.status().is_success() {
            return Err(Error::Model(format!("Ollama respondeu HTTP {}", resp.status())));
        }
        let v: Value = resp.json().map_err(|e| Error::Model(e.to_string()))?;
        // Sem tag, o Ollama usa `:latest`.
        let wanted = [self.model.clone(), format!("{}:latest", self.model)];
        Ok(v.get("models")
            .and_then(Value::as_array)
            .is_some_and(|ms| {
                ms.iter()
                    .filter_map(|m| m.get("name").and_then(Value::as_str))
                    .any(|n| wanted.iter().any(|w| w == n))
            }))
    }
}

// Catálogo dos modelos instalados no Ollama, lido de `/api/tags`.
pub struct OllamaCatalog {
    base_url: String,
}

impl OllamaCatalog {
    pub fn new(base_url: String) -> Self {
        Self { base_url }
    }
}

impl ModelCatalog for OllamaCatalog {
    fn list(&self) -> Result<Vec<ModelInfo>, Error> {
        let http = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|e| Error::Model(e.to_string()))?;
        let resp = http
            .get(format!("{}/api/tags", self.base_url))
            .send()
            .map_err(|e| Error::Model(format!("falha ao conectar no Ollama ({}): {e}", self.base_url)))?;
        if !resp.status().is_success() {
            return Err(Error::Model(format!("Ollama respondeu HTTP {}", resp.status())));
        }
        let v: Value = resp.json().map_err(|e| Error::Model(e.to_string()))?;
        let models = v.get("models").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
        Ok(models.iter().filter_map(model_from_tags).collect())
    }
}

// Converte uma entrada de `/api/tags`. Sem o campo `capabilities` (Ollama antigo), nada é presumido
// sobre raciocínio, e ferramentas são assumidas: é o que o agente precisa.
pub fn model_from_tags(entry: &Value) -> Option<ModelInfo> {
    let id = entry.get("name")?.as_str()?.to_string();
    let reported: Option<Vec<&str>> =
        entry.get("capabilities").and_then(Value::as_array).map(|c| c.iter().filter_map(Value::as_str).collect());
    let has = |cap: &str| reported.as_ref().is_some_and(|c| c.contains(&cap));
    let reasoning = if !has("thinking") {
        Reasoning::Unsupported
    } else if id.contains("gpt-oss") {
        // Esta família aceita níveis de esforço em vez de só liga/desliga.
        Reasoning::Levels(vec![Effort::Low, Effort::Medium, Effort::High])
    } else {
        Reasoning::Toggle
    };
    let context_window = entry
        .get("details")
        .and_then(|d| d.get("context_length"))
        .and_then(Value::as_u64)
        .map(|n| n as usize);
    Some(ModelInfo {
        id,
        provider: "ollama".into(),
        capabilities: ModelCapabilities {
            tool_calling: reported.is_none() || has("tools"),
            reasoning,
            context_window,
        },
    })
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    // Linhas de um streaming, como o Ollama as manda.
    fn stream(lines: &[Value]) -> impl Iterator<Item = Result<Option<String>, Error>> + '_ {
        lines.iter().map(|v| Ok(Some(v.to_string())))
    }

    #[test]
    fn options_changed_while_running_reach_the_next_request() {
        let options: SharedOptions = Arc::new(Mutex::new(Options::default()));
        let caps = ModelCapabilities { tool_calling: true, reasoning: Reasoning::Unsupported, context_window: None };
        let effort: SharedEffort = Arc::new(Mutex::new(Effort::Off));
        let client = Client::new("http://x".into(), "m".into(), Arc::clone(&options), caps, effort).unwrap();
        assert_eq!(client.chat_body(&[], &[])["options"]["num_ctx"], NUM_CTX);
        {
            let mut o = options.lock().unwrap();
            o.num_ctx = 32768;
            o.temperature = 0.3;
        }
        let body = client.chat_body(&[], &[]);
        assert_eq!(body["options"]["num_ctx"], 32768);
        assert_eq!(body["options"]["temperature"], json!(0.3_f32));
    }

    #[test]
    fn the_stream_is_folded_into_one_reply_and_each_piece_is_delivered() {
        let lines = [
            json!({"message": {"role": "assistant", "content": "", "thinking": "12 máquinas"}, "done": false}),
            json!({"message": {"role": "assistant", "content": "", "thinking": " e 8 dias"}, "done": false}),
            json!({"message": {"role": "assistant", "content": "18", "tool_calls": [{"function": {"name": "read_file", "arguments": {}}}]}, "done": false}),
            json!({"message": {"role": "assistant", "content": " dias"}, "done": true, "prompt_eval_count": 40, "eval_count": 9}),
        ];
        let mut seen: Vec<String> = Vec::new();
        let reply = fold_stream(stream(&lines), &mut |c| {
            seen.push(format!("{c:?}"));
            true
        })
        .unwrap();
        assert_eq!(seen, ["Thinking(\"12 máquinas\")", "Thinking(\" e 8 dias\")", "Content(\"18\")", "Content(\" dias\")"]);
        assert_eq!(reply.message["content"], "18 dias");
        assert_eq!(reply.message["thinking"], "12 máquinas e 8 dias");
        assert_eq!(reply.message["tool_calls"].as_array().unwrap().len(), 1);
        assert_eq!((reply.prompt_tokens, reply.output_tokens), (Some(40), Some(9)));
    }

    #[test]
    fn a_sink_that_says_stop_ends_the_stream_early() {
        let lines = [
            json!({"message": {"content": "um"}, "done": false}),
            json!({"message": {"content": " dois"}, "done": false}),
        ];
        let reply = fold_stream(stream(&lines), &mut |_| false).unwrap();
        assert_eq!(reply.message["content"], "um", "só o que chegou antes de parar");
    }

    #[test]
    fn a_sink_can_stop_the_wait_before_any_text_arrives() {
        use std::cell::Cell;
        let late = json!({"message": {"content": "tarde demais"}, "done": true});
        let read = Cell::new(0);
        // Dois acordes sem texto e só depois a linha. O sink manda parar no segundo.
        let items = (0..3).map(|i| {
            read.set(read.get() + 1);
            if i < 2 { Ok(None) } else { Ok(Some(late.to_string())) }
        });
        let mut idles = 0;
        let reply = fold_stream(items, &mut |c| {
            assert_eq!(c, Chunk::Idle, "antes do primeiro texto, só há acordes");
            idles += 1;
            idles < 2
        })
        .unwrap();
        assert_eq!(idles, 2);
        assert_eq!(read.get(), 2, "não leu a linha que chegaria depois do cancelamento");
        assert_eq!(reply.message["content"], "");
    }

    #[test]
    fn an_idle_tick_is_not_text_and_does_not_end_the_stream() {
        let items = vec![
            Ok(None),
            Ok(Some(json!({"message": {"content": "oi"}, "done": false}).to_string())),
            Ok(None),
            Ok(Some(json!({"message": {"content": "!"}, "done": true, "eval_count": 2}).to_string())),
        ];
        let mut seen = Vec::new();
        let reply = fold_stream(items.into_iter(), &mut |c| {
            seen.push(format!("{c:?}"));
            true
        })
        .unwrap();
        assert_eq!(seen, ["Idle", "Content(\"oi\")", "Idle", "Content(\"!\")"]);
        assert_eq!(reply.message["content"], "oi!");
    }

    #[test]
    fn an_error_line_from_ollama_fails_the_call() {
        let lines = [json!({"error": "model not found"})];
        let Err(err) = fold_stream(stream(&lines), &mut |_| true) else { panic!("deveria falhar") };
        assert!(err.to_string().contains("model not found"), "{err}");
    }

    use super::*;

    fn levels() -> ModelCapabilities {
        ModelCapabilities {
            tool_calling: true,
            reasoning: Reasoning::Levels(vec![Effort::Low, Effort::Medium, Effort::High]),
            context_window: None,
        }
    }

    fn toggle() -> ModelCapabilities {
        ModelCapabilities { tool_calling: true, reasoning: Reasoning::Toggle, context_window: None }
    }

    fn plain() -> ModelCapabilities {
        ModelCapabilities::unknown()
    }

    #[test]
    fn request_sets_explicit_context_window() {
        let body = build_body("m", &[], &[], &Options::default(), None);
        assert_eq!(body["options"]["num_ctx"], NUM_CTX);
        assert_eq!(body["stream"], false);
        assert_eq!(body["model"], "m");
    }

    #[test]
    fn think_field_follows_the_model_and_the_effort() {
        assert_eq!(think_value(&plain(), Effort::Off), None, "sem raciocínio, o campo não existe");
        assert_eq!(think_value(&toggle(), Effort::Off), Some(json!(false)));
        assert_eq!(think_value(&toggle(), Effort::On), Some(json!(true)));
        assert_eq!(think_value(&levels(), Effort::High), Some(json!("high")));
        assert_eq!(think_value(&levels(), Effort::Off), Some(json!(false)));
    }

    #[test]
    fn tools_are_sent_only_when_there_are_some() {
        let body = build_body("m", &[], &[], &Options::default(), None);
        assert!(body.get("tools").is_none());
        let with = build_body("m", &[], &[ToolSpec::new("x", "y", json!({}))], &Options::default(), None);
        assert_eq!(
            with["tools"],
            json!([{"type": "function", "function": {"name": "x", "description": "y", "parameters": {}}}]),
            "o adaptador embrulha a ferramenta neutra no formato do Ollama"
        );
    }

    #[test]
    fn think_is_omitted_when_the_model_cannot_reason() {
        let body = build_body("m", &[], &[], &Options::default(), think_value(&plain(), Effort::Off));
        assert!(body.get("think").is_none());
    }

    #[test]
    fn catalog_reads_capabilities_reported_by_ollama() {
        let thinker = json!({"name": "nemotron:4b", "capabilities": ["completion", "tools", "thinking"]});
        let info = model_from_tags(&thinker).unwrap();
        assert_eq!(info.capabilities.reasoning, Reasoning::Toggle);
        assert!(info.capabilities.tool_calling);

        let coder = json!({
            "name": "qwen2.5-coder:3b",
            "capabilities": ["completion", "tools", "insert"],
            "details": {"context_length": 32768}
        });
        let info = model_from_tags(&coder).unwrap();
        assert_eq!(info.capabilities.reasoning, Reasoning::Unsupported);
        assert_eq!(info.capabilities.context_window, Some(32768));

        let gpt = json!({"name": "gpt-oss:20b", "capabilities": ["completion", "tools", "thinking"]});
        assert_eq!(model_from_tags(&gpt).unwrap().capabilities.reasoning, Reasoning::Levels(vec![Effort::Low, Effort::Medium, Effort::High]));
    }

    #[test]
    fn model_without_tool_support_is_marked_as_such() {
        let chat_only = json!({"name": "tiny", "capabilities": ["completion"]});
        assert!(!model_from_tags(&chat_only).unwrap().capabilities.tool_calling);
    }

    #[test]
    fn old_ollama_without_capabilities_is_treated_conservatively() {
        let old = json!({"name": "antigo:1b"});
        let caps = model_from_tags(&old).unwrap().capabilities;
        assert_eq!(caps, ModelCapabilities::unknown());
    }
}
