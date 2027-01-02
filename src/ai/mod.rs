//! AI gateway: provider-neutral chat types and the provider selected in
//! `config/*.yaml` under `settings.ai.provider`.
//!
//! To add a provider: implement [`ChatProvider`] in `src/ai/providers/`, add a
//! [`ProviderSettings`] variant, and add an arm in [`Gateway::from_settings`].

use std::{ops::AddAssign, sync::Arc};

use loco_rs::prelude::*;

pub mod agents;
pub mod embeddings;
pub mod prompt;
pub mod providers;
pub mod settings;
pub mod tools;

use providers::{llama_cpp::LlamaCpp, openrouter::OpenRouter, stub::Stub};
use settings::{AiSettings, ProviderSettings};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    System,
    User,
    Assistant,
    /// The result of a [`ToolCall`].
    Tool,
}

impl Role {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::User => "user",
            Self::Assistant => "assistant",
            Self::Tool => "tool",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub text: String,
    /// The prompt up to and including this part is stable across requests.
    pub cacheable: bool,
}

impl Part {
    #[must_use]
    pub const fn volatile(text: String) -> Self {
        Self {
            text,
            cacheable: false,
        }
    }
}

/// A tool the model may call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    /// JSON Schema of the arguments.
    pub parameters: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    /// JSON text as the model wrote it, not validated.
    pub arguments: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub role: Role,
    pub parts: Vec<Part>,
    /// Tools an assistant message asks for.
    pub tool_calls: Vec<ToolCall>,
    /// The call a tool message answers.
    pub tool_call_id: Option<String>,
}

impl Message {
    #[must_use]
    pub const fn system(parts: Vec<Part>) -> Self {
        Self::new(Role::System, parts)
    }

    #[must_use]
    pub const fn user(parts: Vec<Part>) -> Self {
        Self::new(Role::User, parts)
    }

    #[must_use]
    pub fn assistant(content: String, tool_calls: Vec<ToolCall>) -> Self {
        let parts = if content.is_empty() {
            Vec::new()
        } else {
            vec![Part::volatile(content)]
        };
        Self {
            tool_calls,
            ..Self::new(Role::Assistant, parts)
        }
    }

    #[must_use]
    pub fn tool(call_id: String, content: String) -> Self {
        Self {
            tool_call_id: Some(call_id),
            ..Self::new(Role::Tool, vec![Part::volatile(content)])
        }
    }

    const fn new(role: Role, parts: Vec<Part>) -> Self {
        Self {
            role,
            parts,
            tool_calls: Vec::new(),
            tool_call_id: None,
        }
    }

    /// The parts as one string, for providers without content blocks.
    #[must_use]
    pub fn text(&self) -> String {
        let parts: Vec<&str> = self.parts.iter().map(|part| part.text.as_str()).collect();
        parts.join("\n\n")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatRequest {
    pub messages: Vec<Message>,
    pub tools: Vec<ToolSpec>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Usage {
    pub prompt_tokens: u64,
    pub cached_tokens: u64,
    pub completion_tokens: u64,
}

impl AddAssign for Usage {
    fn add_assign(&mut self, other: Self) {
        self.prompt_tokens += other.prompt_tokens;
        self.cached_tokens += other.cached_tokens;
        self.completion_tokens += other.completion_tokens;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatResponse {
    pub content: String,
    pub tool_calls: Vec<ToolCall>,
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
    #[must_use]
    pub fn new(provider: Arc<dyn ChatProvider>) -> Self {
        Self { provider }
    }

    /// Builds the provider named in the settings.
    ///
    /// # Errors
    ///
    /// When the provider's HTTP client cannot be created
    pub fn from_settings(settings: &AiSettings) -> Result<Self> {
        let provider: Arc<dyn ChatProvider> = match &settings.provider {
            ProviderSettings::LlamaCpp(settings) => Arc::new(LlamaCpp::new(settings.clone())?),
            ProviderSettings::OpenRouter(settings) => Arc::new(OpenRouter::new(settings.clone())?),
            ProviderSettings::Stub(settings) => Arc::new(Stub::new(
                settings.reply.clone(),
                settings.tool_calls.clone(),
            )),
        };
        Ok(Self::new(provider))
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
