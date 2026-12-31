use loco_rs::prelude::*;
use serde_json::{json, Value};

use super::{http_client, post_chat, tools_json, with_tool_fields};
use crate::ai::{
    settings::OpenRouterSettings, ChatProvider, ChatRequest, ChatResponse, Part, Role,
};

const NAME: &str = "openrouter";

pub struct OpenRouter {
    client: reqwest::Client,
    settings: OpenRouterSettings,
}

impl OpenRouter {
    /// # Errors
    ///
    /// When the HTTP client cannot be created
    pub fn new(settings: OpenRouterSettings) -> Result<Self> {
        Ok(Self {
            client: http_client(settings.timeout_secs)?,
            settings,
        })
    }
}

/// Marks each cacheable part as its own breakpoint. The top-level automatic
/// `cache_control` is not used: it caches at the end of the whole prompt, which
/// differs on every request.
#[must_use]
pub fn build_body(settings: &OpenRouterSettings, request: &ChatRequest) -> Value {
    let messages: Vec<Value> = request
        .messages
        .iter()
        .map(|message| {
            let content: Value = match message.role {
                Role::System | Role::User => message
                    .parts
                    .iter()
                    .map(|part| content_block(part, settings.cache_ttl.as_deref()))
                    .collect(),
                Role::Assistant | Role::Tool => message.text().into(),
            };
            let json = json!({ "role": message.role.as_str(), "content": content });
            with_tool_fields(json, message)
        })
        .collect();

    let mut body = json!({
        "model": settings.model,
        "max_tokens": settings.max_tokens,
        "stream": false,
        "messages": messages,
    });
    if !request.tools.is_empty() {
        body["tools"] = tools_json(&request.tools);
    }
    body
}

fn content_block(part: &Part, cache_ttl: Option<&str>) -> Value {
    let mut block = json!({ "type": "text", "text": part.text });
    if part.cacheable {
        block["cache_control"] = cache_ttl.map_or_else(
            || json!({ "type": "ephemeral" }),
            |ttl| json!({ "type": "ephemeral", "ttl": ttl }),
        );
    }
    block
}

#[async_trait]
impl ChatProvider for OpenRouter {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn chat(&self, request: &ChatRequest) -> Result<ChatResponse> {
        let body = build_body(&self.settings, request);
        post_chat(
            &self.client,
            NAME,
            &self.settings.base_url,
            Some(&self.settings.api_key),
            &body,
        )
        .await
    }
}
