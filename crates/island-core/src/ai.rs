//! Zero-unsafe OpenAI-compatible BYOK SSE streaming client (Gemini, OpenAI, OpenRouter, Groq,
//! DeepSeek, Ollama, LM Studio, or any custom `/chat/completions` base URL).

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{IslandError, Result};
use crate::http::shared_http_client;

/// Public provider configuration safe to serialize to the UI (never includes raw API key).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiProviderConfig {
    pub base_url: String,
    pub model: String,
    pub system_prompt: String,
    pub has_api_key: bool,
}

impl Default for AiProviderConfig {
    fn default() -> Self {
        Self {
            base_url: "http://localhost:11434/v1".into(),
            model: "llama3.2".into(),
            system_prompt:
                "You are a concise, helpful desktop assistant inside Windows Dynamic Island.".into(),
            has_api_key: false,
        }
    }
}

/// Stored configuration record in SQLite; `encrypted_api_key` holds DPAPI ciphertext and is
/// redacted in `Debug` output so credentials can never leak into logs.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredAiConfig {
    pub base_url: String,
    pub model: String,
    pub system_prompt: String,
    pub encrypted_api_key: Option<String>,
}

impl fmt::Debug for StoredAiConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StoredAiConfig")
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field(
                "encrypted_api_key",
                &self.encrypted_api_key.as_ref().map(|_| "[REDACTED]"),
            )
            .finish()
    }
}

impl Default for StoredAiConfig {
    fn default() -> Self {
        let def = AiProviderConfig::default();
        Self {
            base_url: def.base_url,
            model: def.model,
            system_prompt: def.system_prompt,
            encrypted_api_key: None,
        }
    }
}

impl StoredAiConfig {
    #[must_use]
    pub fn to_public(&self) -> AiProviderConfig {
        AiProviderConfig {
            base_url: self.base_url.clone(),
            model: self.model.clone(),
            system_prompt: self.system_prompt.clone(),
            has_api_key: self
                .encrypted_api_key
                .as_ref()
                .is_some_and(|s| !s.is_empty()),
        }
    }
}

/// Minimal chat message sent to an OpenAI-compatible `/chat/completions` endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatRequestMessage {
    pub role: String,
    pub content: String,
}

/// Stream event emitted to the UI as tokens arrive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiStreamEvent {
    pub thread_id: i64,
    pub delta: String,
    pub done: bool,
    pub error: Option<String>,
}

/// Parsed single SSE `data:` line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SseChunk {
    Token(String),
    Error(String),
    Done,
}

#[derive(Deserialize)]
struct OpenAiStreamChunk {
    choices: Option<Vec<OpenAiStreamChoice>>,
    error: Option<OpenAiApiError>,
}

#[derive(Deserialize)]
struct OpenAiStreamChoice {
    delta: Option<OpenAiStreamDelta>,
    message: Option<OpenAiStreamDelta>,
}

#[derive(Deserialize)]
struct OpenAiStreamDelta {
    content: Option<String>,
}

#[derive(Deserialize)]
struct OpenAiApiError {
    message: Option<String>,
}

/// Parses a single Server-Sent Events line (`data: ...`) from OpenAI-compatible streams.
#[must_use]
pub fn parse_sse_data_line(line: &str) -> Option<SseChunk> {
    let trimmed = line.trim();
    let payload = trimmed.strip_prefix("data:")?.trim();
    if payload.is_empty() {
        return None;
    }
    if payload == "[DONE]" {
        return Some(SseChunk::Done);
    }
    let parsed: OpenAiStreamChunk = serde_json::from_str(payload).ok()?;
    if let Some(msg) = parsed.error.and_then(|e| e.message) {
        return Some(SseChunk::Error(msg));
    }
    let choice = parsed.choices?.into_iter().next()?;
    let text = choice
        .delta
        .and_then(|d| d.content)
        .or_else(|| choice.message.and_then(|m| m.content))
        .filter(|s| !s.is_empty())?;
    Some(SseChunk::Token(text))
}

/// Parses a non-streaming JSON chat completion response (fallback when servers ignore `stream: true`).
#[must_use]
pub fn parse_non_streaming_json(body: &str) -> Option<std::result::Result<String, String>> {
    let parsed: OpenAiStreamChunk = serde_json::from_str(body.trim()).ok()?;
    if let Some(msg) = parsed.error.and_then(|e| e.message) {
        return Some(Err(msg));
    }
    let text = parsed
        .choices?
        .into_iter()
        .next()?
        .message?
        .content
        .filter(|s| !s.is_empty())?;
    Some(Ok(text))
}

/// Returns `true` if the endpoint is a known cloud host that always requires a Bearer API key.
#[must_use]
pub fn provider_requires_api_key(base_url: &str) -> bool {
    let lower = base_url.trim().to_ascii_lowercase();
    lower.contains("api.openai.com")
        || lower.contains("openrouter.ai")
        || lower.contains("api.groq.com")
        || lower.contains("api.deepseek.com")
        || lower.contains("generativelanguage.googleapis.com")
        || lower.contains("api.anthropic.com")
}

/// Returns `true` strictly when `url` is an `http://` URL pointing to local loopback
/// (`localhost`, `127.0.0.1`, or `[::1]`) so local Ollama / LM Studio work without TLS while
/// preventing cleartext API key transmission to remote hosts.
#[must_use]
pub fn is_loopback_http_url(url: &str) -> bool {
    let trimmed = url.trim();
    let Some(rest) = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("HTTP://"))
    else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.contains('@') {
        return false;
    }
    let lower = authority.to_ascii_lowercase();
    lower == "localhost"
        || lower == "127.0.0.1"
        || lower == "[::1]"
        || lower.starts_with("localhost:")
        || lower.starts_with("127.0.0.1:")
        || lower.starts_with("[::1]:")
}

/// Extracts normalized `scheme://host[:port]` origin for verifying that a stored DPAPI key is
/// only reused against the exact saved provider origin.
#[must_use]
pub fn extract_url_origin(url: &str) -> Option<String> {
    let trimmed = url.trim();
    let (scheme, rest) = trimmed.split_once("://")?;
    let scheme_lower = scheme.to_ascii_lowercase();
    if scheme_lower != "http" && scheme_lower != "https" {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    Some(format!(
        "{scheme_lower}://{}",
        authority.to_ascii_lowercase()
    ))
}

/// Normalizes a user-provided provider base URL into a `/chat/completions` URL.
///
/// Enforces `https://` for all non-loopback endpoints so API keys are never transmitted in cleartext.
///
/// # Errors
///
/// Returns [`IslandError::InvalidInput`] if the URL scheme is invalid or uses cleartext `http://`
/// for a remote host.
pub fn resolve_chat_completions_url(base_url: &str) -> Result<String> {
    let trimmed = base_url.trim().trim_end_matches('/');
    let lower = trimmed.to_ascii_lowercase();
    if trimmed.chars().any(char::is_control) {
        return Err(IslandError::InvalidInput(
            "AI base URL contains invalid control characters".into(),
        ));
    }
    if lower.starts_with("https://") {
        // Valid TLS remote or local endpoint.
    } else if lower.starts_with("http://") {
        if !is_loopback_http_url(trimmed) {
            return Err(IslandError::InvalidInput(
                "Remote AI endpoints must use https:// (http:// is allowed only for localhost / 127.0.0.1)".into(),
            ));
        }
    } else {
        return Err(IslandError::InvalidInput(
            "AI base URL must start with https:// (or http://localhost for local models)".into(),
        ));
    }
    if lower.ends_with("/chat/completions") {
        Ok(trimmed.to_owned())
    } else {
        Ok(format!("{trimmed}/chat/completions"))
    }
}

fn format_friendly_connect_error(base_url: &str, err: &reqwest::Error) -> String {
    let lower = base_url.to_ascii_lowercase();
    if err.is_connect() {
        if lower.contains("localhost:11434") || lower.contains("127.0.0.1:11434") {
            return "Cannot reach Ollama at localhost:11434 — start Ollama or click Configure (⚙) to pick Gemini, OpenAI, Groq, or OpenRouter.".into();
        }
        if lower.contains("localhost") || lower.contains("127.0.0.1") {
            return format!(
                "Cannot reach local AI server at {base_url} — verify it is running or switch to a cloud provider in Configure (⚙)."
            );
        }
        return format!(
            "Could not connect to {base_url} — check your internet connection or Base URL."
        );
    }
    if err.is_timeout() {
        return format!("Timed out waiting for {base_url} — the model may still be loading.");
    }
    format!("AI request failed: {err}")
}

fn format_friendly_http_error(status: reqwest::StatusCode, raw_body: &str, model: &str) -> String {
    let parsed_msg = serde_json::from_str::<OpenAiStreamChunk>(raw_body)
        .ok()
        .and_then(|c| c.error)
        .and_then(|e| e.message);
    let detail: String = parsed_msg
        .unwrap_or_else(|| raw_body.trim().to_owned())
        .chars()
        .take(180)
        .collect();

    match status.as_u16() {
        401 | 403 => format!(
            "Authentication failed (HTTP {status}) — check your API key in Configure (⚙). {detail}"
        ),
        404 => format!(
            "Model \"{model}\" or endpoint not found (HTTP 404) — verify Model ID & Base URL. {detail}"
        ),
        429 => format!(
            "Rate limit or quota reached (HTTP 429) — wait a moment or switch models. {detail}"
        ),
        _ => format!("AI provider error (HTTP {status}): {detail}"),
    }
}

/// Tests connectivity and credentials against the configured OpenAI-compatible provider.
///
/// # Errors
///
/// Returns an actionable [`IslandError`] if unreachable, unauthorized, or misconfigured.
pub async fn test_openai_connection(
    base_url: &str,
    model: &str,
    api_key: Option<&str>,
) -> Result<String> {
    let endpoint = resolve_chat_completions_url(base_url)?;
    let clean_model = model.trim();
    if clean_model.is_empty() {
        return Err(IslandError::InvalidInput("Model ID cannot be empty".into()));
    }
    let clean_key = api_key.map(str::trim).filter(|k| !k.is_empty());
    if provider_requires_api_key(base_url) && clean_key.is_none() {
        return Err(IslandError::InvalidInput(
            "This cloud provider requires an API key (saved encrypted with Windows DPAPI).".into(),
        ));
    }

    let client = shared_http_client()?;
    let body = serde_json::json!({
        "model": clean_model,
        "messages": [{ "role": "user", "content": "Reply with OK" }],
        "max_tokens": 8,
        "stream": false
    });

    let mut req = client
        .post(&endpoint)
        .timeout(Duration::from_secs(20))
        .json(&body);
    if let Some(key) = clean_key {
        req = req.bearer_auth(key);
    }
    if base_url.to_ascii_lowercase().contains("openrouter.ai") {
        req = req
            .header(
                "HTTP-Referer",
                "https://github.com/thimira20011/windows-dynamic-island",
            )
            .header("X-Title", "Windows Dynamic Island");
    }

    let resp = req
        .send()
        .await
        .map_err(|e| IslandError::Network(format_friendly_connect_error(base_url, &e)))?;

    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(IslandError::Network(format_friendly_http_error(
            status,
            &text,
            clean_model,
        )));
    }

    if let Some(Err(api_err)) = parse_non_streaming_json(&text) {
        return Err(IslandError::Network(api_err));
    }

    Ok(format!("Connected to {clean_model}"))
}

/// Streams a chat completion from any OpenAI-compatible endpoint with UTF-8 boundary safety,
/// non-SSE JSON fallback, and cooperative `cancel` support.
///
/// # Errors
///
/// Returns [`IslandError::InvalidInput`] or [`IslandError::Network`] on HTTP/stream failure.
pub async fn stream_openai_chat<F>(
    base_url: &str,
    model: &str,
    api_key: Option<&str>,
    messages: &[ChatRequestMessage],
    cancel: &AtomicBool,
    mut on_token: F,
) -> Result<String>
where
    F: FnMut(&str),
{
    let endpoint = resolve_chat_completions_url(base_url)?;
    let clean_model = model.trim();
    if clean_model.is_empty() {
        return Err(IslandError::InvalidInput(
            "AI model name cannot be empty".into(),
        ));
    }
    let clean_key = api_key.map(str::trim).filter(|k| !k.is_empty());
    if provider_requires_api_key(base_url) && clean_key.is_none() {
        return Err(IslandError::InvalidInput(
            "This cloud provider requires an API key — click Configure (⚙) to add one.".into(),
        ));
    }

    let client = shared_http_client()?;
    let body = serde_json::json!({
        "model": clean_model,
        "messages": messages,
        "stream": true
    });

    let mut req = client
        .post(&endpoint)
        .timeout(Duration::from_secs(120))
        .header("Accept", "text/event-stream, application/json")
        .json(&body);
    if let Some(key) = clean_key {
        req = req.bearer_auth(key);
    }
    if base_url.to_ascii_lowercase().contains("openrouter.ai") {
        req = req
            .header(
                "HTTP-Referer",
                "https://github.com/thimira20011/windows-dynamic-island",
            )
            .header("X-Title", "Windows Dynamic Island");
    }

    let mut resp = req
        .send()
        .await
        .map_err(|e| IslandError::Network(format_friendly_connect_error(base_url, &e)))?;

    let status = resp.status();
    if !status.is_success() {
        let err_body = resp.text().await.unwrap_or_default();
        return Err(IslandError::Network(format_friendly_http_error(
            status,
            &err_body,
            clean_model,
        )));
    }

    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();

    // Non-streaming JSON fallback (for servers/models that return full JSON instead of SSE).
    if content_type.contains("application/json") {
        let raw = resp
            .text()
            .await
            .map_err(|e| IslandError::Network(format!("AI response read error: {e}")))?;
        return match parse_non_streaming_json(&raw) {
            Some(Ok(reply)) => {
                on_token(&reply);
                Ok(reply)
            }
            Some(Err(api_err)) => Err(IslandError::Network(api_err)),
            None => Err(IslandError::Network(
                "AI provider returned an unexpected empty JSON response".into(),
            )),
        };
    }

    let mut full_reply = String::new();
    let mut raw_buf: Vec<u8> = Vec::with_capacity(2048);

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| IslandError::Network(format!("AI stream read error: {e}")))?
    {
        if cancel.load(Ordering::Acquire) {
            break;
        }
        raw_buf.extend_from_slice(&chunk);

        while let Some(nl_idx) = raw_buf.iter().position(|&b| b == b'\n') {
            let line_bytes: Vec<u8> = raw_buf.drain(..=nl_idx).collect();
            let line = String::from_utf8_lossy(&line_bytes);
            if let Some(ev) = parse_sse_data_line(&line) {
                match ev {
                    SseChunk::Token(tok) => {
                        full_reply.push_str(&tok);
                        on_token(&tok);
                    }
                    SseChunk::Error(err_msg) => {
                        return Err(IslandError::Network(err_msg));
                    }
                    SseChunk::Done => return Ok(full_reply),
                }
            }
        }
    }

    if !raw_buf.is_empty() {
        let trailing = String::from_utf8_lossy(&raw_buf);
        if let Some(ev) = parse_sse_data_line(&trailing) {
            match ev {
                SseChunk::Token(tok) => {
                    full_reply.push_str(&tok);
                    on_token(&tok);
                }
                SseChunk::Error(err_msg) => return Err(IslandError::Network(err_msg)),
                SseChunk::Done => {}
            }
        } else if full_reply.is_empty()
            && let Some(res) = parse_non_streaming_json(&trailing)
        {
            match res {
                Ok(reply) => {
                    full_reply.push_str(&reply);
                    on_token(&reply);
                }
                Err(api_err) => return Err(IslandError::Network(api_err)),
            }
        }
    }

    if full_reply.is_empty() && !cancel.load(Ordering::Acquire) {
        return Err(IslandError::Network(
            "AI provider returned an empty response — check Model ID and provider settings.".into(),
        ));
    }

    Ok(full_reply)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_openai_sse_chunks_and_done_sentinel() {
        let tok =
            parse_sse_data_line(r#"data: {"id":"1","choices":[{"delta":{"content":"Hello "}}]}"#);
        assert_eq!(tok, Some(SseChunk::Token("Hello ".into())));

        let empty_role =
            parse_sse_data_line(r#"data: {"id":"1","choices":[{"delta":{"role":"assistant"}}]}"#);
        assert_eq!(empty_role, None);

        let err_line = parse_sse_data_line(r#"data: {"error":{"message":"Quota exceeded"}}"#);
        assert_eq!(err_line, Some(SseChunk::Error("Quota exceeded".into())));

        assert_eq!(parse_sse_data_line("data: [DONE]"), Some(SseChunk::Done));
        assert_eq!(parse_sse_data_line(": keep-alive"), None);
    }

    #[test]
    fn parses_non_streaming_json_and_validates_cloud_key_requirement() {
        let ok_body = r#"{"choices":[{"message":{"role":"assistant","content":"Hi there!"}}]}"#;
        assert_eq!(
            parse_non_streaming_json(ok_body),
            Some(Ok("Hi there!".into()))
        );

        let err_body = r#"{"error":{"message":"Invalid API key"}}"#;
        assert_eq!(
            parse_non_streaming_json(err_body),
            Some(Err("Invalid API key".into()))
        );

        assert!(provider_requires_api_key("https://api.openai.com/v1"));
        assert!(provider_requires_api_key(
            "https://generativelanguage.googleapis.com/v1beta/openai"
        ));
        assert!(!provider_requires_api_key("http://localhost:11434/v1"));
    }

    #[test]
    fn normalizes_urls_and_redacts_secret_in_debug() -> Result<()> {
        assert_eq!(
            resolve_chat_completions_url("http://localhost:11434/v1/")?,
            "http://localhost:11434/v1/chat/completions"
        );
        assert_eq!(
            resolve_chat_completions_url("http://127.0.0.1:1234/v1")?,
            "http://127.0.0.1:1234/v1/chat/completions"
        );
        assert!(resolve_chat_completions_url("file:///etc/passwd").is_err());
        assert!(resolve_chat_completions_url("http://api.openai.com/v1").is_err());
        assert!(resolve_chat_completions_url("http://localhost.evil.example/v1").is_err());
        assert_eq!(
            extract_url_origin("https://API.OpenAI.com/v1/chat"),
            Some("https://api.openai.com".into())
        );
        assert_ne!(
            extract_url_origin("https://api.openai.com/v1"),
            extract_url_origin("https://evil.example/v1")
        );

        let stored = StoredAiConfig {
            base_url: "https://api.openai.com/v1".into(),
            model: "gpt-4o-mini".into(),
            system_prompt: "hi".into(),
            encrypted_api_key: Some("SUPER_SECRET_CIPHERTEXT".into()),
        };
        let dbg = format!("{stored:?}");
        assert!(!dbg.contains("SUPER_SECRET_CIPHERTEXT"));
        assert!(dbg.contains("[REDACTED]"));
        Ok(())
    }
}
