//! Chat providers and the OpenAI-compatible transport they share.

use std::time::Duration;

use loco_rs::prelude::*;
use serde_json::Value;

use super::{ChatResponse, Usage};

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

/// Parses an OpenAI-compatible chat completion.
///
/// # Errors
///
/// When the status is not 2xx, the body is not JSON, or it holds no content
pub fn parse_response(provider: &str, status: u16, body: &str) -> Result<ChatResponse> {
    let json = serde_json::from_str::<Value>(body);

    if !(200..300).contains(&status) {
        let message = json
            .ok()
            .and_then(|json| json.pointer("/error/message")?.as_str().map(str::to_owned))
            .unwrap_or_else(|| body.chars().take(MAX_ERROR_CHARS).collect());
        return Err(Error::string(&format!(
            "{provider} returned HTTP {status}: {message}"
        )));
    }

    let json =
        json.map_err(|_| Error::string(&format!("{provider} returned an unreadable response")))?;
    let content = json
        .pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .filter(|content| !content.trim().is_empty())
        .ok_or_else(|| Error::string(&format!("{provider} returned no message content")))?;
    let tokens = |pointer| json.pointer(pointer).and_then(Value::as_u64).unwrap_or(0);

    Ok(ChatResponse {
        content: content.to_owned(),
        usage: Usage {
            prompt_tokens: tokens("/usage/prompt_tokens"),
            cached_tokens: tokens("/usage/prompt_tokens_details/cached_tokens"),
            completion_tokens: tokens("/usage/completion_tokens"),
        },
    })
}
