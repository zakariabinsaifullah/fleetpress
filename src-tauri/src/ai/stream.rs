//! Turns the Claude Code CLI's `--output-format stream-json` lines into the events the
//! app shows. Unknown lines and fields are ignored, so a newer CLI does not break this.

use serde::Serialize;
use serde_json::Value;

/// The MCP server name FleetPress registers; its tools reach the CLI as `mcp__fleetpress__<tool>`.
pub const MCP_SERVER: &str = "fleetpress";

/// What happened in an AI session, in order. Sent to the screen as `ai:event`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum AiEvent {
    Started {
        model: String,
    },
    Text {
        text: String,
    },
    ToolCall {
        id: String,
        name: String,
        input: Value,
    },
    ToolResult {
        id: String,
        ok: bool,
        text: String,
    },
    Finished {
        ok: bool,
        error: Option<String>,
        cost_usd: Option<f64>,
    },
}

/// The FleetPress tool name inside an MCP tool name; other tools keep their name.
pub fn tool_name(raw: &str) -> String {
    raw.strip_prefix(&format!("mcp__{MCP_SERVER}__"))
        .unwrap_or(raw)
        .to_owned()
}

fn text_of(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|part| part.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// The events in one line of output. Most lines give one event; an assistant message with
/// text and tool calls gives several. Lines that are not JSON give none.
pub fn parse_line(line: &str) -> Vec<AiEvent> {
    let Ok(value) = serde_json::from_str::<Value>(line.trim()) else {
        return Vec::new();
    };
    let kind = value
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let blocks = || {
        value
            .pointer("/message/content")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    match kind {
        "system" if value.get("subtype").and_then(Value::as_str) == Some("init") => {
            vec![AiEvent::Started {
                model: value
                    .get("model")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
            }]
        }
        "assistant" => blocks()
            .iter()
            .filter_map(|block| match block.get("type").and_then(Value::as_str)? {
                "text" => {
                    let text = block.get("text").and_then(Value::as_str)?.trim();
                    (!text.is_empty()).then(|| AiEvent::Text {
                        text: text.to_owned(),
                    })
                }
                "tool_use" => Some(AiEvent::ToolCall {
                    id: block.get("id").and_then(Value::as_str)?.to_owned(),
                    name: tool_name(block.get("name").and_then(Value::as_str)?),
                    input: block.get("input").cloned().unwrap_or(Value::Null),
                }),
                _ => None,
            })
            .collect(),
        "user" => blocks()
            .iter()
            .filter(|block| block.get("type").and_then(Value::as_str) == Some("tool_result"))
            .filter_map(|block| {
                Some(AiEvent::ToolResult {
                    id: block.get("tool_use_id").and_then(Value::as_str)?.to_owned(),
                    ok: !block
                        .get("is_error")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    text: text_of(block.get("content").unwrap_or(&Value::Null)),
                })
            })
            .collect(),
        "result" => {
            let ok = value.get("subtype").and_then(Value::as_str) == Some("success")
                && !value
                    .get("is_error")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
            vec![AiEvent::Finished {
                ok,
                error: (!ok).then(|| {
                    value
                        .get("result")
                        .and_then(Value::as_str)
                        .or_else(|| value.get("subtype").and_then(Value::as_str))
                        .unwrap_or("The AI session ended with an error.")
                        .to_owned()
                }),
                cost_usd: value.get("total_cost_usd").and_then(Value::as_f64),
            }]
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Recorded from Claude Code 2.1.332 (`claude -p ... --output-format stream-json --verbose`),
    /// with ids and paths replaced.
    const RECORDED: &str = include_str!("fixtures/cli-no-tools.jsonl");

    #[test]
    fn a_recorded_no_tool_session_gives_start_text_and_a_successful_finish() {
        let events: Vec<AiEvent> = RECORDED.lines().flat_map(parse_line).collect();
        assert_eq!(events.len(), 3, "{events:?}");
        assert_eq!(
            events[0],
            AiEvent::Started {
                model: "claude-opus-5-5".into()
            }
        );
        assert_eq!(events[1], AiEvent::Text { text: "ok".into() });
        assert!(matches!(
            events[2],
            AiEvent::Finished {
                ok: true,
                error: None,
                cost_usd: Some(_)
            }
        ));
    }

    #[test]
    fn tool_calls_and_results_are_read_and_fleetpress_tool_names_are_shortened() {
        let call = r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Looking."},{"type":"tool_use","id":"toolu_1","name":"mcp__fleetpress__site_info","input":{}}]}}"#;
        assert_eq!(
            parse_line(call),
            [
                AiEvent::Text {
                    text: "Looking.".into()
                },
                AiEvent::ToolCall {
                    id: "toolu_1".into(),
                    name: "site_info".into(),
                    input: serde_json::json!({})
                }
            ]
        );
        let result = r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"toolu_1","content":[{"type":"text","text":"WordPress 6.8"}],"is_error":false}]}}"#;
        assert_eq!(
            parse_line(result),
            [AiEvent::ToolResult {
                id: "toolu_1".into(),
                ok: true,
                text: "WordPress 6.8".into()
            }]
        );
    }

    #[test]
    fn errors_and_noise_are_handled() {
        let failed = r#"{"type":"result","subtype":"error_max_turns","is_error":true}"#;
        assert!(matches!(
            &parse_line(failed)[0],
            AiEvent::Finished { ok: false, error: Some(error), .. } if error == "error_max_turns"
        ));
        assert!(parse_line("not json").is_empty());
        assert!(parse_line(r#"{"type":"rate_limit_event"}"#).is_empty());
    }
}
