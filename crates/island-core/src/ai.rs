//! Zero-unsafe OpenAI-compatible BYOK SSE streaming client (OpenAI, OpenRouter, Groq, DeepSeek,
//! Ollama, LM Studio, or any custom `/chat/completions` base URL).

use std::fmt;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{IslandError, Result};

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
    Done,
}

#[derive(Deserialize)]
struct OpenAiStreamChunk {
    choices: Option<Vec<OpenAiStreamChoice>>,
}

#[derive(Deserialize)]
struct OpenAiStreamChoice {
    delta: Option<OpenAiStreamDelta>,
}

#[derive(Deserialize)]
struct OpenAiStreamDelta {
    content: Option<String>,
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
    let text = parsed
        .choices?
        .into_iter()
        .next()?
        .delta?
        .content
        .filter(|s| !s.is_empty())?;
    Some(SseChunk::Token(text))
}

/// Normalizes a user-provided provider base URL into a `/chat/completions` URL.
///
/// # Errors
///
/// Returns [`IslandError::InvalidInput`] if the URL scheme is not `http://` or `https://`.
pub fn resolve_chat_completions_url(base_url: &str) -> Result<String> {
    let trimmed = base_url.trim().trim_end_matches('/');
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://")) {
        return Err(IslandError::InvalidInput(
            "AI base URL must start with http:// or https://".into(),
        ));
    }
    if lower.ends_with("/chat/completions") {
        Ok(trimmed.to_owned())
    } else {
        Ok(format!("{trimmed}/chat/completions"))
    }
}

/// Streams a chat completion from any OpenAI-compatible endpoint, invoking `on_token` for every
/// incremental text delta and returning the full accumulated assistant reply.
///
/// # Errors
///
/// Returns [`IslandError::InvalidInput`] or [`IslandError::Network`] on HTTP/stream failure.
pub async fn stream_openai_chat<F>(
    base_url: &str,
    model: &str,
    api_key: Option<&str>,
    messages: &[ChatRequestMessage],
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

    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(120))
        .user_agent("WindowsDynamicIsland/0.5")
        .build()
        .map_err(|e| IslandError::Network(e.to_string()))?;

    let body = serde_json::json!({
        "model": clean_model,
        "messages": messages,
        "stream": true
    });

    let mut req = client.post(&endpoint).json(&body);
    if let Some(key) = api_key.map(str::trim).filter(|k| !k.is_empty()) {
        req = req.bearer_auth(key);
    }

    let mut resp = req
        .send()
        .await
        .map_err(|e| IslandError::Network(format!("AI request failed: {e}")))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let err_body = resp.text().await.unwrap_or_default();
        let snippet: String = err_body.trim().chars().take(180).collect();
        return Err(IslandError::Network(format!(
            "AI provider returned HTTP {status}: {snippet}"
        )));
    }

    let mut full_reply = String::new();
    let mut line_buf = String::new();

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| IslandError::Network(format!("AI stream read error: {e}")))?
    {
        let piece = String::from_utf8_lossy(&chunk);
        line_buf.push_str(&piece);

        while let Some(nl) = line_buf.find('\n') {
            let line = line_buf[..nl].to_owned();
            line_buf.drain(..=nl);
            if let Some(ev) = parse_sse_data_line(&line) {
                match ev {
                    SseChunk::Token(tok) => {
                        full_reply.push_str(&tok);
                        on_token(&tok);
                    }
                    SseChunk::Done => return Ok(full_reply),
                }
            }
        }
    }

    if !line_buf.trim().is_empty()
        && let Some(SseChunk::Token(tok)) = parse_sse_data_line(&line_buf)
    {
        full_reply.push_str(&tok);
        on_token(&tok);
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

        assert_eq!(parse_sse_data_line("data: [DONE]"), Some(SseChunk::Done));
        assert_eq!(parse_sse_data_line(": keep-alive"), None);
    }

    #[test]
    fn normalizes_urls_and_redacts_secret_in_debug() -> Result<()> {
        assert_eq!(
            resolve_chat_completions_url("http://localhost:11434/v1/")?,
            "http://localhost:11434/v1/chat/completions"
        );
        assert!(resolve_chat_completions_url("file:///etc/passwd").is_err());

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
