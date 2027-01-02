//! Typed `settings.ai` config. These types do not derive `Debug`, so the API
//! key cannot reach the logs.

use std::collections::BTreeMap;

use loco_rs::{config::Config, Result};
use serde::Deserialize;

#[derive(Deserialize)]
struct Root {
    ai: AiSettings,
}

#[derive(Clone, Deserialize)]
pub struct AiSettings {
    pub provider: ProviderSettings,
    pub embeddings: EmbeddingSettings,
}

impl AiSettings {
    /// Reads `settings.ai` from the app config.
    ///
    /// # Errors
    ///
    /// When the block is missing or does not match a known provider
    pub fn from_config(config: &Config) -> Result<Self> {
        Ok(config.settings::<Root>()?.ai)
    }
}

#[derive(Clone, Deserialize)]
#[serde(tag = "kind")]
pub enum ProviderSettings {
    #[serde(rename = "llama_cpp")]
    LlamaCpp(LlamaCppSettings),
    #[serde(rename = "openrouter")]
    OpenRouter(OpenRouterSettings),
    #[serde(rename = "stub")]
    Stub(StubSettings),
}

#[derive(Clone, Deserialize)]
#[serde(tag = "kind")]
pub enum EmbeddingSettings {
    #[serde(rename = "openai_compatible")]
    OpenAiCompatible {
        base_url: String,
        #[serde(default)]
        api_key: Option<String>,
        model: String,
        timeout_secs: u64,
    },
    #[serde(rename = "stub")]
    Stub,
}

#[derive(Clone, Deserialize)]
pub struct LlamaCppSettings {
    pub base_url: String,
    pub model: String,
    pub max_tokens: u32,
    pub timeout_secs: u64,
}

#[derive(Clone, Deserialize)]
pub struct OpenRouterSettings {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
    pub max_tokens: u32,
    pub timeout_secs: u64,
    /// Cache lifetime such as `1h`. Omitted, the provider's default applies.
    #[serde(default)]
    pub cache_ttl: Option<String>,
}

#[derive(Clone, Deserialize)]
pub struct StubSettings {
    pub reply: String,
    /// Arguments the stub sends, by tool name.
    #[serde(default)]
    pub tool_calls: BTreeMap<String, serde_json::Value>,
}
