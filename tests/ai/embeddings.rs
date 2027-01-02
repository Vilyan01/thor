use std::sync::Arc;

use loco_rs::prelude::*;
use serde_json::json;
use thor::ai::{
    embeddings::{build_body, parse_embeddings, Embedder, EmbeddingProvider, DIMENSIONS},
    settings::EmbeddingSettings,
};

/// Returns the same vectors for any input.
struct Fixed(Vec<Vec<f32>>);

#[async_trait]
impl EmbeddingProvider for Fixed {
    fn model(&self) -> &'static str {
        "fixed"
    }

    async fn embed(&self, _inputs: &[String]) -> Result<Vec<Vec<f32>>> {
        Ok(self.0.clone())
    }
}

fn inputs(texts: &[&str]) -> Vec<String> {
    texts.iter().map(ToString::to_string).collect()
}

#[test]
fn build_body_asks_for_plain_numbers() {
    assert_eq!(
        build_body("some/model", &inputs(&["a", "b"])),
        json!({ "model": "some/model", "input": ["a", "b"], "encoding_format": "float" })
    );
}

#[test]
fn parse_embeddings_restores_input_order() {
    let body = json!({ "data": [
        { "index": 1, "embedding": [0.0, 1.0] },
        { "index": 0, "embedding": [1.0, 0.0] },
    ] });

    assert_eq!(
        parse_embeddings(200, &body.to_string()).unwrap(),
        [[1.0, 0.0], [0.0, 1.0]]
    );
}

#[test]
fn parse_embeddings_reports_provider_errors() {
    let error = |status, body: &str| parse_embeddings(status, body).unwrap_err().to_string();

    let http_error = error(429, r#"{"error":{"message":"slow down"}}"#);
    assert!(
        http_error.contains("returned HTTP 429: slow down"),
        "{http_error}"
    );
    let unreadable = error(200, r#"{"error":{}}"#);
    assert!(
        unreadable.contains("returned an unreadable response"),
        "{unreadable}"
    );
}

#[tokio::test]
async fn embedder_rejects_vectors_the_schema_cannot_store() {
    let embed = |vectors, texts: &'static [&str]| async move {
        Embedder::new(Arc::new(Fixed(vectors)))
            .embed(&inputs(texts))
            .await
            .unwrap_err()
            .to_string()
    };

    assert_eq!(
        embed(vec![vec![0.0; 3]], &["a"]).await,
        "embedding model fixed returned 3 dimensions; the schema stores 1536"
    );
    assert_eq!(
        embed(vec![vec![0.0; DIMENSIONS]], &["a", "b"]).await,
        "embedding model fixed returned 1 vectors for 2 inputs"
    );
}

#[tokio::test]
async fn stub_embeds_equal_words_equally() {
    let embedder = Embedder::from_settings(&EmbeddingSettings::Stub).unwrap();

    let vectors = embedder
        .embed(&inputs(&["Chicken, raw", "chicken raw", "bread", ""]))
        .await
        .unwrap();

    assert_eq!(vectors[0], vectors[1]);
    assert_ne!(vectors[0], vectors[2]);
    assert!(vectors[3].iter().any(|x| *x != 0.0));
}
