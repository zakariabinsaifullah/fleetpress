//! The Anthropic API provider: the Messages API with tool use, with a key the user pasted
//! (kept in the OS keychain). Raw HTTP, because there is no official Anthropic SDK for Rust.

use std::time::Duration;

use serde_json::{Value, json};

use crate::error::{AppError, AppResult, code};

const URL: &str = "https://api.anthropic.com/v1/messages";
const API_VERSION: &str = "2026-10-21";
/// Server-side refusal fallbacks: on a policy decline the API retries on a suitable model.
const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";
const MAX_TOKENS: u32 = 16_000;
const TIMEOUT: Duration = Duration::from_secs(300);

/// Models offered in Settings (exact IDs; never date-suffixed).
pub const MODELS: [&str; 4] = [
    "claude-opus-5-5",
    "claude-sonnet-5-5",
    "claude-haiku-5-5",
    "claude-fable-5-2",
];
pub const DEFAULT_MODEL: &str = "claude-opus-5-5";

/// Models that accept `fallbacks: "default"`.
fn has_server_fallback(model: &str) -> bool {
    matches!(
        model,
        "claude-opus-5-5" | "claude-sonnet-5-5" | "claude-fable-5-2"
    )
}

/// One request body. Thinking is adaptive (always on for these models) and effort is set
/// explicitly, because the default differs between models.
pub fn request_body(model: &str, system: &str, tools: &[Value], messages: &[Value]) -> Value {
    let mut body = json!({
        "model": model,
        "max_tokens": MAX_TOKENS,
        "system": system,
        "tools": tools,
        "messages": messages,
        "thinking": { "type": "adaptive" },
        "output_config": { "effort": "medium" },
    });
    if has_server_fallback(model) {
        body["fallbacks"] = json!("default");
    }
    body
}

/// A tool in the API's format, with strict schema checking.
pub fn tool(name: &str, description: &str, schema: &Value) -> Value {
    json!({
        "name": name,
        "description": description,
        "input_schema": schema,
        "strict": true,
    })
}

fn failed(message: &str, detail: String) -> AppError {
    AppError::Site {
        code: code::AI_PROVIDER_FAILED,
        message: message.to_owned(),
        hint: Some(
            "Check the API key in Settings → AI, and your internet connection, then try again.",
        ),
        detail: Some(detail),
    }
}

/// Sends one request. Retries a few times when the API is busy (429, 529, 5xx).
pub async fn send(api_key: &str, body: &Value) -> AppResult<Value> {
    let client = reqwest::Client::builder()
        .timeout(TIMEOUT)
        .build()
        .map_err(|error| AppError::Internal(error.to_string()))?;
    let mut wait = Duration::from_secs(2);
    for attempt in 0..4 {
        let mut request = client
            .post(URL)
            .header("x-api-key", api_key)
            .header("anthropic-version", API_VERSION)
            .header("content-type", "application/json");
        if body.get("fallbacks").is_some() {
            request = request.header("anthropic-beta", FALLBACK_BETA);
        }
        let response = match request.json(body).send().await {
            Ok(response) => response,
            Err(error) if attempt < 3 => {
                tracing::warn!(%error, "the Anthropic API did not answer; retrying");
                tokio::time::sleep(wait).await;
                wait *= 2;
                continue;
            }
            Err(error) => return Err(failed("Claude could not be reached.", error.to_string())),
        };
        let status = response.status().as_u16();
        let text = response.text().await.unwrap_or_default();
        match status {
            200 => {
                return serde_json::from_str(&text).map_err(|error| {
                    failed("Claude sent an unexpected answer.", error.to_string())
                });
            }
            401 | 403 => {
                return Err(failed(
                    "The Anthropic API key was not accepted.",
                    format!("HTTP {status}"),
                ));
            }
            429 | 500..=599 if attempt < 3 => {
                tokio::time::sleep(wait).await;
                wait *= 2;
            }
            _ => {
                // The API's error text never contains the key.
                return Err(failed(
                    "Claude could not handle the request.",
                    format!(
                        "HTTP {status}: {}",
                        text.chars().take(2000).collect::<String>()
                    ),
                ));
            }
        }
    }
    Err(failed(
        "Claude is busy right now.",
        "too many retries".into(),
    ))
}

/// The `tool_use` blocks of a response: (id, name, input).
pub fn tool_uses(response: &Value) -> Vec<(String, String, Value)> {
    response["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|block| block["type"] == "tool_use")
        .filter_map(|block| {
            Some((
                block["id"].as_str()?.to_owned(),
                block["name"].as_str()?.to_owned(),
                block.get("input").cloned().unwrap_or(json!({})),
            ))
        })
        .collect()
}

/// The visible text of a response.
pub fn texts(response: &Value) -> Vec<String> {
    response["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|block| block["type"] == "text")
        .filter_map(|block| block["text"].as_str())
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_use_adaptive_thinking_explicit_effort_and_fallbacks_where_supported() {
        let tools = [tool("site_info", "x", &json!({"type": "object"}))];
        let body = request_body(
            "claude-opus-5-5",
            "sys",
            &tools,
            &[json!({"role": "user", "content": "hi"})],
        );
        assert_eq!(body["thinking"], json!({ "type": "adaptive" }));
        assert_eq!(body["output_config"]["effort"], "medium");
        assert_eq!(body["fallbacks"], "default");
        assert!(
            body.get("temperature").is_none(),
            "sampling settings are not sent"
        );
        assert_eq!(body["tools"][0]["strict"], true);
        let haiku = request_body("claude-haiku-5-5", "sys", &tools, &[]);
        assert!(
            haiku.get("fallbacks").is_none(),
            "no server-side fallback for Haiku"
        );
    }

    #[test]
    fn tool_calls_and_text_are_read_from_a_response() {
        let response = json!({
            "stop_reason": "tool_use",
            "content": [
                { "type": "thinking", "thinking": "", "signature": "x" },
                { "type": "text", "text": "Checking the speed." },
                { "type": "tool_use", "id": "toolu_1", "name": "pagespeed", "input": { "url": "https://a.example", "strategy": "mobile" } }
            ]
        });
        assert_eq!(texts(&response), ["Checking the speed."]);
        let calls = tool_uses(&response);
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].1, "pagespeed");
    }
}
