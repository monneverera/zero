//! Client Chat Completions (OpenAI-compatible) dengan streaming.
use crate::{config::Profile, secrets, session::now_ms};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    future::Future,
    pin::Pin,
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};

/// Key yang sedang dipakai; naik kalau kena limit atau ditolak.
static KEY_TURN: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FunctionCall {
    pub name: String,
    pub arguments: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub function: FunctionCall,
    /// Data tambahan milik provider, harus dikirim balik apa adanya.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra_content: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub role: String,
    pub content: Option<String>,
    /// Data URL gambar; diubah ke format `image_url` saat dikirim.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_calls: Vec<ToolCall>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
}

impl Message {
    pub fn new(role: &str, content: impl Into<String>) -> Self {
        Self {
            role: role.into(),
            content: Some(content.into()),
            images: vec![],
            tool_calls: vec![],
            tool_call_id: None,
        }
    }
    pub fn tool(id: &str, content: impl Into<String>) -> Self {
        Self { tool_call_id: Some(id.into()), ..Self::new("tool", content) }
    }
}

fn wire(m: &Message) -> Value {
    let mut v = serde_json::to_value(m).unwrap_or_default();
    if let Some(map) = v.as_object_mut() {
        map.remove("images");
    }
    if !m.images.is_empty() {
        let mut parts = vec![json!({"type": "text", "text": m.content.clone().unwrap_or_default()})];
        parts.extend(m.images.iter().map(|u| json!({"type": "image_url", "image_url": {"url": u}})));
        v["content"] = Value::Array(parts);
    }
    v
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Usage {
    pub input: u64,
    pub output: u64,
    /// Bagian input yang diambil dari prompt cache provider.
    pub cached: u64,
}

#[derive(Debug, Clone, Default)]
pub struct Completion {
    pub content: String,
    /// Chain of thought mentah dari provider (kosong kalau tidak ada).
    pub reasoning: String,
    pub tool_calls: Vec<ToolCall>,
    pub usage: Option<Usage>,
}

#[derive(Debug, Clone)]
pub struct LlmError {
    pub message: String,
    pub retryable: bool,
}

pub type BoxFut<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;
pub type OnText<'a> = &'a (dyn Fn(&str) + Send + Sync);

pub trait Llm: Send + Sync {
    fn chat<'a>(
        &'a self,
        name: &'a str,
        profile: &'a Profile,
        messages: &'a [Message],
        tools: &'a Value,
        on_text: OnText<'a>,
    ) -> BoxFut<'a, Result<Completion, LlmError>>;
}

#[derive(Default)]
struct Partial {
    index: Option<u64>,
    id: String,
    name: String,
    args: String,
    extra: Option<Value>,
}

/// Merakit potongan SSE jadi satu jawaban.
#[derive(Default)]
pub struct Accumulator {
    content: String,
    /// Chain of thought dari provider yang mengirimkannya (reasoning_content / reasoning).
    pub reasoning: String,
    calls: Vec<Partial>,
    usage: Option<Usage>,
    pub finished: bool,
}

fn parse_usage(v: &Value) -> Option<Usage> {
    let u = v.get("usage")?;
    Some(Usage {
        input: u.get("prompt_tokens")?.as_u64()?,
        output: u.get("completion_tokens")?.as_u64()?,
        cached: u["prompt_tokens_details"]["cached_tokens"].as_u64().unwrap_or(0),
    })
}

impl Accumulator {
    /// Mengembalikan potongan teks baru kalau ada.
    pub fn push_line(&mut self, line: &str) -> Result<Option<String>, String> {
        let Some(data) = line.trim_end().strip_prefix("data:") else { return Ok(None) };
        let data = data.trim();
        if data == "[DONE]" {
            self.finished = true;
            return Ok(None);
        }
        let v: Value = serde_json::from_str(data).map_err(|e| format!("chunk bukan JSON: {e}"))?;
        if let Some(err) = v.get("error").filter(|e| !e.is_null()) {
            return Err(err.to_string());
        }
        if let Some(u) = parse_usage(&v) {
            self.usage = Some(u);
        }
        let choice = &v["choices"][0];
        if choice["finish_reason"].is_string() {
            self.finished = true;
        }
        Ok(self.push_delta(&choice["delta"]))
    }

    fn push_delta(&mut self, delta: &Value) -> Option<String> {
        // Provider menamai reasoning berbeda-beda; terima keduanya.
        for k in ["reasoning_content", "reasoning"] {
            if let Some(r) = delta[k].as_str().filter(|s| !s.is_empty()) {
                self.reasoning.push_str(r);
            }
        }
        for tc in delta["tool_calls"].as_array().into_iter().flatten() {
            let index = tc["index"].as_u64();
            let id = tc["id"].as_str().unwrap_or("");
            let found = match index {
                Some(i) => self.calls.iter().position(|c| c.index == Some(i)),
                None => match self.calls.last() {
                    Some(last) if id.is_empty() || last.id == id => Some(self.calls.len() - 1),
                    _ => None,
                },
            };
            let pos = found.unwrap_or_else(|| {
                self.calls.push(Partial { index, ..Partial::default() });
                self.calls.len() - 1
            });
            let call = &mut self.calls[pos];
            if !id.is_empty() {
                call.id = id.to_string();
            }
            if call.name.is_empty() {
                call.name = tc["function"]["name"].as_str().unwrap_or("").to_string();
            }
            match &tc["function"]["arguments"] {
                Value::String(s) => call.args.push_str(s),
                Value::Object(o) => call.args = Value::Object(o.clone()).to_string(),
                _ => {}
            }
            if let Some(extra) = tc.get("extra_content") {
                call.extra = Some(extra.clone());
            }
        }
        let text = delta["content"].as_str().filter(|s| !s.is_empty())?;
        self.content.push_str(text);
        Some(text.to_string())
    }

    pub fn finish(self) -> Completion {
        let tool_calls = self
            .calls
            .into_iter()
            .enumerate()
            .filter(|(_, c)| !c.name.is_empty())
            .map(|(i, c)| ToolCall {
                id: if c.id.is_empty() { format!("call_{}_{i}", now_ms()) } else { c.id },
                kind: "function".into(),
                function: FunctionCall { name: c.name, arguments: c.args },
                extra_content: c.extra,
            })
            .collect();
        Completion { content: self.content, reasoning: self.reasoning, tool_calls, usage: self.usage }
    }
}

pub struct HttpLlm {
    client: reqwest::Client,
    idle: Duration,
}

impl HttpLlm {
    pub fn new(timeout_secs: u64) -> anyhow::Result<Self> {
        let client = reqwest::Client::builder().connect_timeout(Duration::from_secs(30)).build()?;
        Ok(Self { client, idle: Duration::from_secs(timeout_secs.max(5)) })
    }

    async fn request(
        &self,
        name: &str,
        profile: &Profile,
        messages: &[Message],
        tools: &Value,
        on_text: OnText<'_>,
    ) -> Result<Completion, LlmError> {
        let retry = |m: String| LlmError { message: m, retryable: true };
        let fatal = |m: String| LlmError { message: m, retryable: false };

        let messages: Vec<Value> = messages.iter().map(wire).collect();
        let mut body = json!({ "model": profile.model, "messages": messages, "stream": true });
        if tools.as_array().is_some_and(|a| !a.is_empty()) {
            body["tools"] = tools.clone();
        }
        if let Some(t) = profile.temperature {
            body["temperature"] = json!(t);
        }
        if let Some(m) = profile.max_tokens {
            body["max_tokens"] = json!(m);
        }
        if profile.stream_usage {
            body["stream_options"] = json!({ "include_usage": true });
        }
        let url = format!("{}/chat/completions", profile.base_url.trim_end_matches('/'));
        let mut req = self.client.post(url).json(&body);
        let keys = secrets::keys(name);
        let turn = KEY_TURN.load(Ordering::Relaxed);
        if let Some(key) = keys.get(turn % keys.len().max(1)) {
            req = req.bearer_auth(key);
        }
        let mut resp = tokio::time::timeout(self.idle, req.send())
            .await
            .map_err(|_| retry("timeout menunggu respons".into()))?
            .map_err(|e| retry(format!("gagal terhubung: {e}")))?;

        let status = resp.status();
        if !status.is_success() {
            let text: String = resp.text().await.unwrap_or_default().chars().take(800).collect();
            let message = format!("HTTP {status}: {text}");
            let mut retryable = status.as_u16() == 429 || status.as_u16() == 408 || status.is_server_error();
            if keys.len() > 1 && matches!(status.as_u16(), 401 | 403 | 429) {
                KEY_TURN.fetch_add(1, Ordering::Relaxed);
                retryable = true;
            }
            return Err(LlmError { message, retryable });
        }

        let is_json = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.contains("application/json"));
        let mut acc = Accumulator::default();

        // Sebagian provider mengabaikan stream=true.
        if is_json {
            let v: Value = resp.json().await.map_err(|e| retry(e.to_string()))?;
            let message = &v["choices"][0]["message"];
            if message.is_null() {
                return Err(fatal(format!("respons tidak dikenal: {v}")));
            }
            if let Some(t) = acc.push_delta(message) {
                on_text(&t);
            }
            acc.usage = parse_usage(&v);
            return Ok(acc.finish());
        }

        let mut buf: Vec<u8> = Vec::new();
        loop {
            let chunk = tokio::time::timeout(self.idle, resp.chunk())
                .await
                .map_err(|_| retry("stream diam terlalu lama".into()))?
                .map_err(|e| retry(e.to_string()))?;
            let Some(chunk) = chunk else { break };
            buf.extend_from_slice(&chunk);
            while let Some(pos) = buf.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = buf.drain(..=pos).collect();
                if let Some(t) = acc.push_line(&String::from_utf8_lossy(&line)).map_err(fatal)? {
                    on_text(&t);
                }
            }
        }
        if let Some(t) = acc.push_line(&String::from_utf8_lossy(&buf)).map_err(fatal)? {
            on_text(&t);
        }
        if !acc.finished {
            return Err(retry("stream terputus sebelum selesai".into()));
        }
        Ok(acc.finish())
    }
}

impl Llm for HttpLlm {
    fn chat<'a>(
        &'a self,
        name: &'a str,
        profile: &'a Profile,
        messages: &'a [Message],
        tools: &'a Value,
        on_text: OnText<'a>,
    ) -> BoxFut<'a, Result<Completion, LlmError>> {
        Box::pin(self.request(name, profile, messages, tools, on_text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assembles_split_tool_call() {
        let mut a = Accumulator::default();
        let lines = [
            r#"data: {"choices":[{"delta":{"content":"ok"}}]}"#,
            r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c1","function":{"name":"read_file","arguments":"{\"pa"}}]}}]}"#,
            r#"data:{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"th\":\"a\"}"}}]},"finish_reason":"tool_calls"}]}"#,
            "data: [DONE]",
        ];
        for l in lines {
            a.push_line(l).unwrap();
        }
        assert!(a.finished);
        let c = a.finish();
        assert_eq!(c.content, "ok");
        assert_eq!(c.tool_calls[0].function.arguments, r#"{"path":"a"}"#);
    }

    #[test]
    fn collects_reasoning_from_either_field() {
        let mut a = Accumulator::default();
        let lines = [
            r#"data: {"choices":[{"delta":{"reasoning_content":"pikir "}}]}"#,
            r#"data: {"choices":[{"delta":{"reasoning":"lagi"}}]}"#,
            r#"data: {"choices":[{"delta":{"content":"jawab"}}]}"#,
            "data: [DONE]",
        ];
        for l in lines {
            a.push_line(l).unwrap();
        }
        let c = a.finish();
        // Reasoning diakumulasi terpisah dari jawaban, jadi tidak bocor ke content.
        assert_eq!(c.reasoning, "pikir lagi");
        assert_eq!(c.content, "jawab");
    }
}

/// Ambil daftar model dari endpoint profil (`GET {base_url}/models`, format OpenAI).
pub async fn list_models(name: &str, profile: &Profile) -> Result<Vec<String>, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;
    let url = format!("{}/models", profile.base_url.trim_end_matches('/'));
    let mut req = client.get(url);
    if let Some(key) = secrets::keys(name).first() {
        req = req.bearer_auth(key);
    }
    let resp = req.send().await.map_err(|e| format!("gagal terhubung: {e}"))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| format!("gagal membaca respons: {e}"))?;
    if !status.is_success() {
        let short: String = text.chars().take(120).collect();
        return Err(format!("HTTP {status}: {short}"));
    }
    parse_models(&text)
}

/// Terima `{"data":[{"id":..}]}`, `{"models":[..]}`, atau array langsung.
pub fn parse_models(text: &str) -> Result<Vec<String>, String> {
    let v: Value = serde_json::from_str(text).map_err(|_| "respons /models bukan JSON".to_string())?;
    let items = v["data"].as_array().or_else(|| v["models"].as_array()).or_else(|| v.as_array());
    let Some(items) = items else { return Err("format /models tidak dikenali".into()) };
    let mut ids: Vec<String> = items
        .iter()
        .filter_map(|m| {
            m.as_str()
                .or_else(|| m["id"].as_str())
                .or_else(|| m["name"].as_str())
                .or_else(|| m["model"].as_str())
                .map(|s| s.trim().to_string())
        })
        .filter(|s| !s.is_empty())
        .collect();
    ids.sort();
    ids.dedup();
    if ids.is_empty() {
        return Err("endpoint tidak mengembalikan model".into());
    }
    Ok(ids)
}

/// Sembunyikan model yang bukan untuk chat (embedding, suara, gambar, moderasi) dari popup.
pub fn chat_only(ids: &[String]) -> Vec<String> {
    const SKIP: &[&str] = &["embed", "whisper", "tts", "moderation", "dall-e", "rerank", "transcribe"];
    ids.iter()
        .filter(|id| {
            let l = id.to_lowercase();
            !SKIP.iter().any(|s| l.contains(s))
        })
        .cloned()
        .collect()
}

#[cfg(test)]
mod model_list_tests {
    use super::*;

    #[test]
    fn parses_common_shapes() {
        let openai = r#"{"object":"list","data":[{"id":"gpt-4o"},{"id":"gpt-4o-mini"},{"id":"gpt-4o"}]}"#;
        assert_eq!(parse_models(openai).unwrap(), vec!["gpt-4o", "gpt-4o-mini"]);
        let ollama = r#"{"models":[{"name":"llama3:8b"},{"model":"qwen2.5:7b"}]}"#;
        assert_eq!(parse_models(ollama).unwrap(), vec!["llama3:8b", "qwen2.5:7b"]);
        assert_eq!(parse_models(r#"["b","a"]"#).unwrap(), vec!["a", "b"]);
        assert!(parse_models("<html>").is_err());
        assert!(parse_models(r#"{"data":[]}"#).is_err());
        assert!(parse_models(r#"{"x":1}"#).is_err());
    }

    #[tokio::test]
    async fn fetches_from_endpoint_over_http() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 4096];
            let n = sock.read(&mut buf).await.unwrap();
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            let body = r#"{"data":[{"id":"zeta-1"},{"id":"alpha-2"}]}"#;
            let resp = format!("HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
            sock.write_all(resp.as_bytes()).await.unwrap();
            req
        });
        let profile: Profile = toml::from_str(&format!("base_url = \"http://127.0.0.1:{port}/v1/\"\nmodel = \"m\"")).unwrap();
        let ids = list_models("zero-test-tanpa-kunci", &profile).await.unwrap();
        assert_eq!(ids, vec!["alpha-2", "zeta-1"]);
        let req = server.await.unwrap();
        assert!(req.starts_with("GET /v1/models "), "{req}");

        let dead: Profile = toml::from_str("base_url = \"http://127.0.0.1:1\"\nmodel = \"m\"").unwrap();
        assert!(list_models("zero-test-tanpa-kunci", &dead).await.unwrap_err().contains("gagal terhubung"));
    }

    #[test]
    fn hides_non_chat_models() {
        let all: Vec<String> = ["gpt-4o", "text-embedding-3-small", "whisper-1", "tts-1", "o3-mini"].map(String::from).to_vec();
        assert_eq!(chat_only(&all), vec!["gpt-4o", "o3-mini"]);
    }
}
