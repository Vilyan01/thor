use loco_rs::prelude::*;
use serde_json::{json, Value};

use super::{http_client, post_chat, tools_json, with_tool_fields};
use crate::ai::{settings::LlamaCppSettings, ChatProvider, ChatRequest, ChatResponse};

const NAME: &str = "llama_cpp";

pub struct LlamaCpp {
    client: reqwest::Client,
    settings: LlamaCppSettings,
}

impl LlamaCpp {
    /// # Errors
    ///
    /// When the HTTP client cannot be created
    pub fn new(settings: LlamaCppSettings) -> Result<Self> {
        Ok(Self {
            client: http_client(settings.timeout_secs)?,
            settings,
        })
    }
}

/// `Part::cacheable` is ignored: llama.cpp reuses the longest common token
/// prefix on its own.
#[must_use]
pub fn build_body(settings: &LlamaCppSettings, request: &ChatRequest) -> Value {
    let messages: Vec<Value> = request
        .messages
        .iter()
        .map(|message| {
            let json = json!({ "role": message.role.as_str(), "content": message.text() });
            with_tool_fields(json, message)
        })
        .collect();

    let mut body = json!({
        "model": settings.model,
        "max_tokens": settings.max_tokens,
        "stream": false,
        "cache_prompt": true,
        "messages": messages,
    });
    if !request.tools.is_empty() {
        body["tools"] = tools_json(&request.tools);
    }
    body
}

#[async_trait]
impl ChatProvider for LlamaCpp {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn chat(&self, request: &ChatRequest) -> Result<ChatResponse> {
        let body = build_body(&self.settings, request);
        post_chat(&self.client, NAME, &self.settings.base_url, None, &body).await
    }
}
