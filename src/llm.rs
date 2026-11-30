//! Clients for local embedding and chat servers (Ollama's native API and
//! OpenAI-compatible APIs), and the guard that keeps them on this machine.

use std::io::{BufRead, BufReader, Read};
use std::net::IpAddr;
use std::time::Duration;

use serde_json::{json, Value};

use crate::config::{Api, ChatConfig, EmbeddingsConfig};

/// Errors from talking to a model server.
#[derive(Debug, Clone, PartialEq)]
pub enum LlmError {
    /// The endpoint is not on this machine and remote hosts are not allowed.
    Remote { url: String, host: String },
    /// Connection failed or timed out.
    Unreachable { url: String, detail: String },
    /// The server answered with an error status.
    Status {
        url: String,
        status: u16,
        body: String,
    },
    /// The server answered with something we could not use.
    BadResponse { url: String, detail: String },
    /// `api_key_env` names a variable that is not set.
    MissingKey(String),
}

impl std::fmt::Display for LlmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LlmError::Remote { url, host } => write!(
                f,
                "{url} is not on this machine (host {host}); set allow_remote = true under [network] to use it"
            ),
            LlmError::Unreachable { url, detail } => write!(f, "cannot reach {url}: {detail}"),
            LlmError::Status { url, status, body } => {
                write!(f, "{url} answered HTTP {status}")?;
                if !body.is_empty() {
                    write!(f, ": {body}")?;
                }
                Ok(())
            }
            LlmError::BadResponse { url, detail } => write!(f, "unexpected answer from {url}: {detail}"),
            LlmError::MissingKey(var) => write!(f, "environment variable {var} is not set"),
        }
    }
}

/// Splits a URL into scheme and host. Only `http` and `https` are accepted.
pub fn parse_url(url: &str) -> Result<(String, String), String> {
    let (scheme, rest) = url
        .split_once("://")
        .ok_or_else(|| format!("{url:?} is not a URL (expected http://host:port)"))?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return Err(format!("{url:?} must start with http:// or https://"));
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let hostport = authority.rsplit('@').next().unwrap_or("");
    let host = if let Some(v6) = hostport.strip_prefix('[') {
        v6.split(']').next().unwrap_or("").to_string()
    } else {
        hostport.split(':').next().unwrap_or("").to_string()
    };
    if host.is_empty() {
        return Err(format!("{url:?} has no host"));
    }
    Ok((scheme, host.to_ascii_lowercase()))
}

/// Whether a host name or address refers to this machine. Only literal
/// loopback addresses and `localhost` count; names are not resolved, so a
/// DNS answer cannot redirect documents elsewhere.
pub fn is_loopback_host(host: &str) -> bool {
    if host == "localhost" || host.ends_with(".localhost") {
        return true;
    }
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(v4)) => v4.is_loopback(),
        Ok(IpAddr::V6(v6)) => {
            v6.is_loopback() || v6.to_ipv4_mapped().is_some_and(|v4| v4.is_loopback())
        }
        Err(_) => false,
    }
}

/// Refuses endpoints that are not on this machine unless `allow_remote`.
pub fn check_endpoint(url: &str, allow_remote: bool) -> Result<(), LlmError> {
    let (_, host) = parse_url(url).map_err(|detail| LlmError::BadResponse {
        url: url.to_string(),
        detail,
    })?;
    if allow_remote || is_loopback_host(&host) {
        Ok(())
    } else {
        Err(LlmError::Remote {
            url: url.to_string(),
            host,
        })
    }
}

fn join(base: &str, path: &str) -> String {
    format!(
        "{}/{}",
        base.trim_end_matches('/'),
        path.trim_start_matches('/')
    )
}

fn agent(timeout_secs: u64) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout_read(Duration::from_secs(timeout_secs.max(1)))
        .user_agent(concat!("askdir/", env!("CARGO_PKG_VERSION")))
        .build()
}

fn api_key(var: &Option<String>) -> Result<Option<String>, LlmError> {
    match var {
        None => Ok(None),
        Some(v) => std::env::var(v)
            .map(Some)
            .map_err(|_| LlmError::MissingKey(v.clone())),
    }
}

fn post(
    agent: &ureq::Agent,
    url: &str,
    key: Option<&str>,
    body: &Value,
) -> Result<ureq::Response, LlmError> {
    let mut req = agent.post(url).set("Content-Type", "application/json");
    if let Some(k) = key {
        req = req.set("Authorization", &format!("Bearer {k}"));
    }
    match req.send_string(&body.to_string()) {
        Ok(resp) => Ok(resp),
        Err(ureq::Error::Status(status, resp)) => {
            let mut body = String::new();
            let _ = resp.into_reader().take(2000).read_to_string(&mut body);
            let body = serde_json::from_str::<Value>(&body)
                .ok()
                .and_then(|v| error_message(&v))
                .unwrap_or_else(|| body.trim().chars().take(300).collect());
            Err(LlmError::Status {
                url: url.to_string(),
                status,
                body,
            })
        }
        Err(ureq::Error::Transport(t)) => Err(LlmError::Unreachable {
            url: url.to_string(),
            detail: t.to_string(),
        }),
    }
}

fn error_message(v: &Value) -> Option<String> {
    match v.get("error")? {
        Value::String(s) => Some(s.clone()),
        other => other
            .get("message")
            .and_then(Value::as_str)
            .map(str::to_string),
    }
}

/// Talks to an embedding endpoint.
pub struct Embedder {
    cfg: EmbeddingsConfig,
    agent: ureq::Agent,
    key: Option<String>,
}

impl Embedder {
    pub fn new(cfg: &EmbeddingsConfig, allow_remote: bool) -> Result<Embedder, LlmError> {
        check_endpoint(&cfg.url, allow_remote)?;
        Ok(Embedder {
            agent: agent(cfg.timeout_secs),
            key: api_key(&cfg.api_key_env)?,
            cfg: cfg.clone(),
        })
    }

    pub fn model(&self) -> &str {
        &self.cfg.model
    }

    pub fn batch_size(&self) -> usize {
        self.cfg.batch_size
    }

    pub fn endpoint(&self) -> String {
        match self.cfg.api {
            Api::Ollama => join(&self.cfg.url, "api/embed"),
            Api::Openai => join(&self.cfg.url, "embeddings"),
        }
    }

    /// Embeds several texts in one request.
    pub fn embed(&self, inputs: &[String]) -> Result<Vec<Vec<f32>>, LlmError> {
        let url = self.endpoint();
        let body = json!({ "model": self.cfg.model, "input": inputs });
        let resp = post(&self.agent, &url, self.key.as_deref(), &body)?;
        let v: Value = resp.into_json().map_err(|e| LlmError::BadResponse {
            url: url.clone(),
            detail: e.to_string(),
        })?;
        let bad = |detail: &str| LlmError::BadResponse {
            url: url.clone(),
            detail: detail.to_string(),
        };
        let vectors: Vec<Vec<f32>> = match self.cfg.api {
            Api::Ollama => v
                .get("embeddings")
                .and_then(Value::as_array)
                .ok_or_else(|| bad("no \"embeddings\" field"))?
                .iter()
                .map(to_vec)
                .collect::<Option<_>>()
                .ok_or_else(|| bad("an embedding is not a list of numbers"))?,
            Api::Openai => {
                let mut items: Vec<(usize, Vec<f32>)> = v
                    .get("data")
                    .and_then(Value::as_array)
                    .ok_or_else(|| bad("no \"data\" field"))?
                    .iter()
                    .enumerate()
                    .map(|(i, item)| {
                        let idx = item
                            .get("index")
                            .and_then(Value::as_u64)
                            .map(|n| n as usize)
                            .unwrap_or(i);
                        item.get("embedding").and_then(to_vec).map(|e| (idx, e))
                    })
                    .collect::<Option<_>>()
                    .ok_or_else(|| bad("an embedding is not a list of numbers"))?;
                items.sort_by_key(|(i, _)| *i);
                items.into_iter().map(|(_, e)| e).collect()
            }
        };
        if vectors.len() != inputs.len() {
            return Err(bad(&format!(
                "asked for {} embeddings, got {}",
                inputs.len(),
                vectors.len()
            )));
        }
        if vectors.iter().any(|v| v.is_empty()) {
            return Err(bad("empty embedding"));
        }
        Ok(vectors)
    }
}

fn to_vec(v: &Value) -> Option<Vec<f32>> {
    v.as_array()?
        .iter()
        .map(|x| x.as_f64().map(|f| f as f32))
        .collect()
}

/// Cosine similarity; 0 for vectors of different length or zero length.
pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let (mut dot, mut na, mut nb) = (0.0f32, 0.0f32, 0.0f32);
    for (x, y) in a.iter().zip(b) {
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    if na == 0.0 || nb == 0.0 {
        0.0
    } else {
        dot / (na.sqrt() * nb.sqrt())
    }
}

/// One chat message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub role: &'static str,
    pub content: String,
}

impl Message {
    pub fn system(c: impl Into<String>) -> Self {
        Message {
            role: "system",
            content: c.into(),
        }
    }
    pub fn user(c: impl Into<String>) -> Self {
        Message {
            role: "user",
            content: c.into(),
        }
    }
    pub fn assistant(c: impl Into<String>) -> Self {
        Message {
            role: "assistant",
            content: c.into(),
        }
    }
}

/// Talks to a chat endpoint and streams the answer.
pub struct Chat {
    cfg: ChatConfig,
    agent: ureq::Agent,
    key: Option<String>,
}

impl Chat {
    pub fn new(cfg: &ChatConfig, allow_remote: bool) -> Result<Chat, LlmError> {
        check_endpoint(&cfg.url, allow_remote)?;
        Ok(Chat {
            agent: agent(cfg.timeout_secs),
            key: api_key(&cfg.api_key_env)?,
            cfg: cfg.clone(),
        })
    }

    pub fn model(&self) -> &str {
        &self.cfg.model
    }

    pub fn endpoint(&self) -> String {
        match self.cfg.api {
            Api::Ollama => join(&self.cfg.url, "api/chat"),
            Api::Openai => join(&self.cfg.url, "chat/completions"),
        }
    }

    /// Sends the conversation and calls `on_token` for every piece of the
    /// answer as it arrives. Returns the whole answer.
    pub fn stream(
        &self,
        messages: &[Message],
        on_token: &mut dyn FnMut(&str),
    ) -> Result<String, LlmError> {
        let url = self.endpoint();
        let msgs: Vec<Value> = messages
            .iter()
            .map(|m| json!({ "role": m.role, "content": m.content }))
            .collect();
        let body = match self.cfg.api {
            Api::Ollama => json!({
                "model": self.cfg.model,
                "messages": msgs,
                "stream": true,
                "options": { "temperature": self.cfg.temperature },
            }),
            Api::Openai => json!({
                "model": self.cfg.model,
                "messages": msgs,
                "stream": true,
                "temperature": self.cfg.temperature,
            }),
        };
        let resp = post(&self.agent, &url, self.key.as_deref(), &body)?;
        let content_type = resp.content_type().to_string();
        let reader = BufReader::new(resp.into_reader());
        let bad = |detail: String| LlmError::BadResponse {
            url: url.clone(),
            detail,
        };
        let mut answer = String::new();
        let mut emit = |piece: &str, answer: &mut String| {
            if !piece.is_empty() {
                answer.push_str(piece);
                on_token(piece);
            }
        };

        // Some servers ignore "stream": true and send one JSON document.
        if content_type == "application/json" && self.cfg.api == Api::Openai {
            let v: Value = serde_json::from_reader(reader).map_err(|e| bad(e.to_string()))?;
            if let Some(msg) = error_message(&v) {
                return Err(bad(msg));
            }
            let text = v["choices"][0]["message"]["content"]
                .as_str()
                .ok_or_else(|| bad("no choices[0].message.content".into()))?;
            emit(text, &mut answer);
            return Ok(answer);
        }

        for line in reader.lines() {
            let line = line.map_err(|e| LlmError::Unreachable {
                url: url.clone(),
                detail: e.to_string(),
            })?;
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            match self.cfg.api {
                Api::Ollama => {
                    let v: Value =
                        serde_json::from_str(line).map_err(|e| bad(format!("{e} in {line:?}")))?;
                    if let Some(msg) = error_message(&v) {
                        return Err(bad(msg));
                    }
                    if let Some(piece) = v["message"]["content"].as_str() {
                        emit(piece, &mut answer);
                    }
                    if v["done"].as_bool() == Some(true) {
                        break;
                    }
                }
                Api::Openai => {
                    let Some(data) = line.strip_prefix("data:") else {
                        continue;
                    };
                    let data = data.trim();
                    if data == "[DONE]" {
                        break;
                    }
                    let v: Value =
                        serde_json::from_str(data).map_err(|e| bad(format!("{e} in {data:?}")))?;
                    if let Some(msg) = error_message(&v) {
                        return Err(bad(msg));
                    }
                    if let Some(piece) = v["choices"][0]["delta"]["content"].as_str() {
                        emit(piece, &mut answer);
                    }
                }
            }
        }
        Ok(answer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_hosts_are_recognised() {
        for host in [
            "localhost",
            "127.0.0.1",
            "127.1.2.3",
            "::1",
            "::ffff:127.0.0.1",
            "api.localhost",
        ] {
            assert!(is_loopback_host(host), "{host}");
        }
        for host in [
            "10.0.0.5",
            "192.168.1.2",
            "example.com",
            "localhost.example.com",
            "0.0.0.0",
            "::",
        ] {
            assert!(!is_loopback_host(host), "{host}");
        }
    }

    #[test]
    fn urls_are_parsed_for_the_guard() {
        assert_eq!(parse_url("http://127.0.0.1:11434").unwrap().1, "127.0.0.1");
        assert_eq!(parse_url("http://[::1]:8080/v1").unwrap().1, "::1");
        assert_eq!(
            parse_url("https://user:pw@LocalHost:1/x").unwrap().1,
            "localhost"
        );
        assert!(parse_url("127.0.0.1:11434").is_err());
        assert!(parse_url("file:///etc").is_err());
        assert!(parse_url("http:///nohost").is_err());
    }

    #[test]
    fn remote_endpoints_need_explicit_permission() {
        assert!(check_endpoint("http://127.0.0.1:11434", false).is_ok());
        let err = check_endpoint("https://api.example.com/v1", false).unwrap_err();
        assert!(matches!(err, LlmError::Remote { ref host, .. } if host == "api.example.com"));
        assert!(check_endpoint("https://api.example.com/v1", true).is_ok());
        // Credentials in the URL do not fool the guard.
        assert!(check_endpoint("http://127.0.0.1@evil.example:80/", false).is_err());
    }

    #[test]
    fn cosine_similarity() {
        assert!((cosine(&[1.0, 0.0], &[1.0, 0.0]) - 1.0).abs() < 1e-6);
        assert!(cosine(&[1.0, 0.0], &[0.0, 1.0]).abs() < 1e-6);
        assert_eq!(cosine(&[1.0], &[1.0, 2.0]), 0.0);
        assert_eq!(cosine(&[0.0, 0.0], &[1.0, 2.0]), 0.0);
    }
}
