//! Lightweight AI coding agent status parser for Claude Code, Codex, and local webhook events.

use serde::{Deserialize, Serialize};

/// Normalized status event emitted by an AI coding agent watcher or loopback hook.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentEvent {
    pub agent_name: String,
    pub summary: String,
    #[serde(default)]
    pub waiting_approval: bool,
    #[serde(default)]
    pub finished: bool,
}

/// Attempts to infer an [`AgentEvent`] from a single JSONL transcript line produced by
/// Claude Code (`~/.claude/projects/**/*.jsonl`) or Codex (`~/.codex/sessions/**/*.jsonl`).
#[must_use]
pub fn parse_agent_jsonl_line(agent_name: &str, line: &str) -> Option<AgentEvent> {
    let trimmed = line.trim();
    if !trimmed.starts_with('{') {
        return None;
    }
    let val: serde_json::Value = serde_json::from_str(trimmed).ok()?;
    let kind = val
        .get("type")
        .or_else(|| val.get("event"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");

    let lower_kind = kind.to_ascii_lowercase();
    if lower_kind.contains("permission") || lower_kind.contains("approval") {
        return Some(AgentEvent {
            agent_name: agent_name.to_owned(),
            summary: "Waiting for approval".into(),
            waiting_approval: true,
            finished: false,
        });
    }

    if lower_kind == "tool_use" || lower_kind.contains("function_call") {
        let tool = val
            .get("name")
            .or_else(|| val.pointer("/payload/name"))
            .and_then(serde_json::Value::as_str)
            .unwrap_or("tool");
        return Some(AgentEvent {
            agent_name: agent_name.to_owned(),
            summary: format!("Running {tool}"),
            waiting_approval: false,
            finished: false,
        });
    }

    if lower_kind == "assistant" {
        if let Some(content) = val
            .pointer("/message/content")
            .and_then(serde_json::Value::as_array)
        {
            for item in content {
                if item.get("type").and_then(serde_json::Value::as_str) == Some("tool_use") {
                    let tool = item
                        .get("name")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("tool");
                    return Some(AgentEvent {
                        agent_name: agent_name.to_owned(),
                        summary: format!("Running {tool}"),
                        waiting_approval: false,
                        finished: false,
                    });
                }
            }
        }
        return Some(AgentEvent {
            agent_name: agent_name.to_owned(),
            summary: "Responding…".into(),
            waiting_approval: false,
            finished: false,
        });
    }

    if lower_kind == "result" || lower_kind == "turn_completed" || lower_kind == "task_complete" {
        return Some(AgentEvent {
            agent_name: agent_name.to_owned(),
            summary: "Completed".into(),
            waiting_approval: false,
            finished: true,
        });
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_claude_and_codex_jsonl_events() {
        let claude_tool =
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Bash"}]}}"#;
        let ev = parse_agent_jsonl_line("Claude Code", claude_tool);
        assert_eq!(
            ev,
            Some(AgentEvent {
                agent_name: "Claude Code".into(),
                summary: "Running Bash".into(),
                waiting_approval: false,
                finished: false,
            })
        );

        let codex_done = r#"{"type":"turn_completed"}"#;
        let done = parse_agent_jsonl_line("Codex", codex_done);
        assert!(done.is_some_and(|e| e.finished));
    }
}
