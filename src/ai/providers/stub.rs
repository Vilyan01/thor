use std::collections::BTreeMap;

use loco_rs::prelude::*;
use serde_json::Value;

use crate::ai::{ChatProvider, ChatRequest, ChatResponse, Role, ToolCall, Usage};

const NAME: &str = "stub";

/// Answers without a network call, like `mailer.stub`: first a call to every
/// offered tool that has arguments configured, then a fixed reply.
pub struct Stub {
    reply: String,
    tool_calls: BTreeMap<String, Value>,
}

impl Stub {
    #[must_use]
    pub const fn new(reply: String, tool_calls: BTreeMap<String, Value>) -> Self {
        Self { reply, tool_calls }
    }

    fn calls_for(&self, request: &ChatRequest) -> Vec<ToolCall> {
        if request
            .messages
            .iter()
            .any(|message| message.role == Role::Tool)
        {
            return Vec::new();
        }
        request
            .tools
            .iter()
            .filter_map(|tool| Some((tool.name, self.tool_calls.get(tool.name)?)))
            .enumerate()
            .map(|(index, (name, arguments))| ToolCall {
                id: format!("stub-{index}"),
                name: name.to_owned(),
                arguments: arguments.to_string(),
            })
            .collect()
    }
}

#[async_trait]
impl ChatProvider for Stub {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn chat(&self, request: &ChatRequest) -> Result<ChatResponse> {
        let tool_calls = self.calls_for(request);
        let content = if tool_calls.is_empty() {
            self.reply.clone()
        } else {
            String::new()
        };
        Ok(ChatResponse {
            content,
            tool_calls,
            usage: Usage::default(),
        })
    }
}
