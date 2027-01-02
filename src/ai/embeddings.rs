//! Text embeddings: the provider selected in `config/*.yaml` under
//! `settings.ai.embeddings`, shaped like the chat [`super::Gateway`].

use std::sync::Arc;

use loco_rs::prelude::*;
use serde::Deserialize;
use serde_json::{json, Value};

use super::{
    providers::{http_client, http_error},
    settings::EmbeddingSettings,
};

/// Length of every vector. The `vector(1536)` columns have to match.
pub const DIMENSIONS: usize = 1536;

const NAME: &str = "embeddings";

#[async_trait]
pub trait EmbeddingProvider: Send + Sync {
    /// Names the vector space; stored beside every vector.
    fn model(&self) -> &str;

    /// Returns one vector per input, in the same order.
    async fn embed(&self, inputs: &[String]) -> Result<Vec<Vec<f32>>>;
}

/// Handle to the configured provider, shared through `ctx.shared_store`.
#[derive(Clone)]
pub struct Embedder {
    provider: Arc<dyn EmbeddingProvider>,
}

impl Embedder {
    #[must_use]
    pub fn new(provider: Arc<dyn EmbeddingProvider>) -> Self {
        Self { provider }
    }

    /// Builds the provider named in the settings.
    ///
    /// # Errors
    ///
    /// When the provider's HTTP client cannot be created
    pub fn from_settings(settings: &EmbeddingSettings) -> Result<Self> {
        let provider: Arc<dyn EmbeddingProvider> = match settings {
            EmbeddingSettings::OpenAiCompatible {
                base_url,
                api_key,
                model,
                timeout_secs,
            } => Arc::new(OpenAiCompatible {
                client: http_client(*timeout_secs)?,
                url: format!("{}/embeddings", base_url.trim_end_matches('/')),
                api_key: api_key.clone(),
                model: model.clone(),
            }),
            EmbeddingSettings::Stub => Arc::new(Stub),
        };
        Ok(Self::new(provider))
    }

    /// Returns the embedder registered at boot.
    ///
    /// # Errors
    ///
    /// When no embedder was registered
    pub fn from_context(ctx: &AppContext) -> Result<Self> {
        ctx.shared_store
            .get::<Self>()
            .ok_or_else(|| Error::string("embedder is not registered"))
    }

    #[must_use]
    pub fn model(&self) -> &str {
        self.provider.model()
    }

    /// Embeds each input.
    ///
    /// # Errors
    ///
    /// When the request fails, or the provider does not return one vector of
    /// [`DIMENSIONS`] numbers per input
    pub async fn embed(&self, inputs: &[String]) -> Result<Vec<Vec<f32>>> {
        let vectors = self.provider.embed(inputs).await?;
        let model = self.model();
        if vectors.len() != inputs.len() {
            return Err(Error::string(&format!(
                "embedding model {model} returned {} vectors for {} inputs",
                vectors.len(),
                inputs.len()
            )));
        }
        if let Some(vector) = vectors.iter().find(|vector| vector.len() != DIMENSIONS) {
            return Err(Error::string(&format!(
                "embedding model {model} returned {} dimensions; the schema stores {DIMENSIONS}",
                vector.len()
            )));
        }
        Ok(vectors)
    }
}

struct OpenAiCompatible {
    client: reqwest::Client,
    url: String,
    api_key: Option<String>,
    model: String,
}

#[async_trait]
impl EmbeddingProvider for OpenAiCompatible {
    fn model(&self) -> &str {
        &self.model
    }

    async fn embed(&self, inputs: &[String]) -> Result<Vec<Vec<f32>>> {
        let mut request = self
            .client
            .post(&self.url)
            .json(&build_body(&self.model, inputs));
        if let Some(api_key) = &self.api_key {
            request = request.bearer_auth(api_key);
        }

        let response = request.send().await.or_err("embeddings request failed")?;
        let status = response.status().as_u16();
        let body = response.text().await.or_err("embeddings request failed")?;

        parse_embeddings(status, &body)
    }
}

#[must_use]
pub fn build_body(model: &str, inputs: &[String]) -> Value {
    json!({ "model": model, "input": inputs, "encoding_format": "float" })
}

#[derive(Deserialize)]
struct Reply {
    data: Vec<Item>,
}

#[derive(Deserialize)]
struct Item {
    index: usize,
    embedding: Vec<f32>,
}

/// Parses an OpenAI-compatible embeddings reply into input order.
///
/// # Errors
///
/// When the status is not 2xx or the body holds no embeddings
pub fn parse_embeddings(status: u16, body: &str) -> Result<Vec<Vec<f32>>> {
    if !(200..300).contains(&status) {
        return Err(http_error(NAME, status, body));
    }
    let mut reply: Reply =
        serde_json::from_str(body).or_err("embeddings returned an unreadable response")?;
    reply.data.sort_by_key(|item| item.index);
    Ok(reply.data.into_iter().map(|item| item.embedding).collect())
}

/// Embeds without a network call: a normalized count of hashed words, so texts
/// that share words are near each other.
struct Stub;

#[async_trait]
impl EmbeddingProvider for Stub {
    fn model(&self) -> &'static str {
        "stub"
    }

    async fn embed(&self, inputs: &[String]) -> Result<Vec<Vec<f32>>> {
        Ok(inputs.iter().map(|input| hash_words(input)).collect())
    }
}

fn hash_words(text: &str) -> Vec<f32> {
    let mut vector = vec![0.0_f32; DIMENSIONS];
    for word in text
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
    {
        let index = usize::try_from(fnv1a64(word) % DIMENSIONS as u64).unwrap_or_default();
        vector[index] += 1.0;
    }

    let norm = vector.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 0.0 {
        for x in &mut vector {
            *x /= norm;
        }
    } else {
        // Cosine distance is undefined for a zero vector.
        vector[0] = 1.0;
    }
    vector
}

/// Hand-written because std's hasher may change between releases, and the
/// vectors are stored.
fn fnv1a64(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}
