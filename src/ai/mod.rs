//! AI gateway: provider-neutral chat types and the provider selected in
//! `config/*.yaml` under `settings.ai.provider`.
//!
//! To add a provider: implement [`ChatProvider`] in `src/ai/providers/`, add a
//! [`ProviderSettings`] variant, and add an arm in [`Gateway::from_settings`].

use std::sync::Arc;

use loco_rs::prelude::*;

pub mod agents;
pub mod prompt;
pub mod providers;
pub mod settings;

use providers::{llama_cpp::LlamaCpp, openrouter::OpenRouter, stub::Stub};
use settings::{AiSettings, ProviderSettings};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    System,
    User,
}

impl Role {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::User => "user",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub text: String,
    /// The prompt up to and including this part is stable across requests.
    pub cacheable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub role: Role,
    pub parts: Vec<Part>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatRequest {
    pub messages: Vec<Message>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Usage {
    pub prompt_tokens: u64,
    pub cached_tokens: u64,
    pub completion_tokens: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatResponse {
    pub content: String,
    pub usage: Usage,
}

#[async_trait]
pub trait ChatProvider: Send + Sync {
    fn name(&self) -> &'static str;

    async fn chat(&self, request: &ChatRequest) -> Result<ChatResponse>;
}

/// Handle to the configured provider, shared through `ctx.shared_store`.
#[derive(Clone)]
pub struct Gateway {
    provider: Arc<dyn ChatProvider>,
}

impl Gateway {
    /// Builds the provider named in the settings.
    ///
    /// # Errors
    ///
    /// When the provider's HTTP client cannot be created
    pub fn from_settings(settings: &AiSettings) -> Result<Self> {
        let provider: Arc<dyn ChatProvider> = match &settings.provider {
            ProviderSettings::LlamaCpp(settings) => Arc::new(LlamaCpp::new(settings.clone())?),
            ProviderSettings::OpenRouter(settings) => Arc::new(OpenRouter::new(settings.clone())?),
            ProviderSettings::Stub(settings) => Arc::new(Stub::new(settings.reply.clone())),
        };
        Ok(Self { provider })
    }

    /// Returns the gateway registered at boot.
    ///
    /// # Errors
    ///
    /// When no gateway was registered
    pub fn from_context(ctx: &AppContext) -> Result<Self> {
        ctx.shared_store
            .get::<Self>()
            .ok_or_else(|| Error::string("AI gateway is not registered"))
    }

    #[must_use]
    pub fn provider_name(&self) -> &'static str {
        self.provider.name()
    }

    /// Sends one chat request to the configured provider.
    ///
    /// # Errors
    ///
    /// When the request fails or the provider returns no usable reply
    pub async fn chat(&self, request: &ChatRequest) -> Result<ChatResponse> {
        self.provider.chat(request).await
    }
}
