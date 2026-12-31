use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

use loco_rs::prelude::*;
use thor::ai::{ChatProvider, ChatRequest, ChatResponse, Gateway, ToolCall, Usage};

/// A provider that answers with prepared replies and records every request.
pub struct Scripted {
    replies: Mutex<VecDeque<ChatResponse>>,
    pub requests: Mutex<Vec<ChatRequest>>,
}

impl Scripted {
    /// Makes a scripted provider the app's gateway.
    pub fn install(ctx: &AppContext, replies: Vec<ChatResponse>) -> Arc<Self> {
        let provider = Arc::new(Self {
            replies: Mutex::new(replies.into()),
            requests: Mutex::default(),
        });
        ctx.shared_store.insert(Gateway::new(provider.clone()));
        provider
    }
}

#[async_trait]
impl ChatProvider for Scripted {
    fn name(&self) -> &'static str {
        "scripted"
    }

    async fn chat(&self, request: &ChatRequest) -> Result<ChatResponse> {
        self.requests.lock().unwrap().push(request.clone());
        self.replies
            .lock()
            .unwrap()
            .pop_front()
            .ok_or_else(|| Error::string("the script has no more replies"))
    }
}

pub fn says(content: &str) -> ChatResponse {
    ChatResponse {
        content: content.to_string(),
        tool_calls: Vec::new(),
        usage: Usage {
            prompt_tokens: 10,
            cached_tokens: 5,
            completion_tokens: 1,
        },
    }
}

pub fn calls(name: &str, arguments: &serde_json::Value) -> ChatResponse {
    ChatResponse {
        tool_calls: vec![ToolCall {
            id: "call".to_string(),
            name: name.to_string(),
            arguments: arguments.to_string(),
        }],
        ..says("")
    }
}
