use loco_rs::prelude::*;

use crate::ai::{ChatProvider, ChatRequest, ChatResponse, Usage};

const NAME: &str = "stub";

/// Returns a fixed reply without a network call, like `mailer.stub`.
pub struct Stub {
    reply: String,
}

impl Stub {
    #[must_use]
    pub const fn new(reply: String) -> Self {
        Self { reply }
    }
}

#[async_trait]
impl ChatProvider for Stub {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn chat(&self, _request: &ChatRequest) -> Result<ChatResponse> {
        Ok(ChatResponse {
            content: self.reply.clone(),
            usage: Usage::default(),
        })
    }
}
