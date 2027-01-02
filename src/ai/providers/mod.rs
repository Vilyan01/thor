//! Chat providers and the OpenAI-compatible transport they share.

use std::time::Duration;

use loco_rs::prelude::*;
use serde_json::{json, Value};

use super::{ChatResponse, Message, ToolCall, ToolSpec, Usage};

pub mod llama_cpp;
pub mod openrouter;
pub mod stub;

const MAX_ERROR_CHARS: usize = 500;

pub(crate) fn http_client(timeout_secs: u64) -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .or_err("could not create the AI HTTP client")
}

pub(crate) async fn post_chat(
    client: &reqwest::Client,
    provider: &'static str,
    base_url: &str,
    api_key: Option<&str>,
    body: &Value,
) -> Result<ChatResponse> {
    let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
    let mut request = client.post(url).json(body);
    if let Some(api_key) = api_key {
        request = request.bearer_auth(api_key);
    }

    let response = request
        .send()
        .await
        .or_err_with(|| format!("{provider} request failed"))?;
    let status = response.status().as_u16();
    let body = response
        .text()
        .await
        .or_err_with(|| format!("{provider} request failed"))?;

    parse_response(provider, status, &body)
}

/// The `tools` field of an OpenAI-compatible request.
pub(crate) fn tools_json(tools: &[ToolSpec]) -> Value {
    tools
        .iter()
        .map(|tool| {
            json!({
                "type": "function",
                "function": {
                    "name": tool.name,
                    "description": tool.description,
                    "parameters": tool.parameters,
                },
            })
        })
        .collect()
}

/// Adds the tool fields of `message` to its serialized form.
pub(crate) fn with_tool_fields(mut json: Value, message: &Message) -> Value {
    if !message.tool_calls.is_empty() {
        json["tool_calls"] = message
            .tool_calls
            .iter()
            .map(|call| {
                json!({
                    "id": call.id,
                    "type": "function",
                    "function": { "name": call.name, "arguments": call.arguments },
                })
            })
            .collect();
        if message.parts.is_empty() {
            json["content"] = Value::Null;
        }
    }
    if let Some(call_id) = &message.tool_call_id {
        json["tool_call_id"] = json!(call_id);
    }
    json
}

/// The error for a non-2xx reply: the message in the body, or its start.
pub(crate) fn http_error(provider: &str, status: u16, body: &str) -> Error {
    let message = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|json| json.pointer("/error/message")?.as_str().map(str::to_owned))
        .unwrap_or_else(|| body.chars().take(MAX_ERROR_CHARS).collect());
    Error::string(&format!("{provider} returned HTTP {status}: {message}"))
}

/// Parses an OpenAI-compatible chat completion.
///
/// # Errors
///
/// When the status is not 2xx, the body is not JSON, or it holds neither
/// content nor tool calls
pub fn parse_response(provider: &str, status: u16, body: &str) -> Result<ChatResponse> {
    if !(200..300).contains(&status) {
        return Err(http_error(provider, status, body));
    }

    let json = serde_json::from_str::<Value>(body)
        .map_err(|_| Error::string(&format!("{provider} returned an unreadable response")))?;
    let content = json
        .pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let tool_calls = parse_tool_calls(&json);
    if content.trim().is_empty() && tool_calls.is_empty() {
        return Err(Error::string(&format!(
            "{provider} returned no message content"
        )));
    }
    let tokens = |pointer| json.pointer(pointer).and_then(Value::as_u64).unwrap_or(0);

    Ok(ChatResponse {
        content: content.to_owned(),
        tool_calls,
        usage: Usage {
            prompt_tokens: tokens("/usage/prompt_tokens"),
            cached_tokens: tokens("/usage/prompt_tokens_details/cached_tokens"),
            completion_tokens: tokens("/usage/completion_tokens"),
        },
    })
}

fn parse_tool_calls(json: &Value) -> Vec<ToolCall> {
    json.pointer("/choices/0/message/tool_calls")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
        .map(|(index, call)| {
            let text = |pointer| call.pointer(pointer).and_then(Value::as_str);
            ToolCall {
                id: text("/id").map_or_else(|| format!("call-{index}"), str::to_owned),
                name: text("/function/name").unwrap_or_default().to_owned(),
                // Some servers send the arguments as an object instead of text.
                arguments: match call.pointer("/function/arguments") {
                    Some(Value::String(arguments)) => arguments.clone(),
                    Some(arguments) => arguments.to_string(),
                    None => String::new(),
                },
            }
        })
        .collect()
}
