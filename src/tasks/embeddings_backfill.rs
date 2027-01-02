use loco_rs::prelude::*;

use crate::{
    ai::embeddings::Embedder,
    models::{embeddings::Embeddable, foods, recipes},
};

const BATCH: i64 = 64;

pub struct EmbeddingsBackfill;
#[async_trait]
impl Task for EmbeddingsBackfill {
    fn task(&self) -> TaskInfo {
        TaskInfo {
            name: "embeddings:backfill".to_string(),
            detail: "Embed the foods and recipes that have no vector from the configured model. Safe to run again after a failure.\nUsage:\ncargo loco task embeddings:backfill".to_string(),
        }
    }
    async fn run(&self, app_context: &AppContext, _vars: &task::Vars) -> Result<()> {
        let embedder = Embedder::from_context(app_context)?;
        let foods = backfill::<foods::Model>(&app_context.db, &embedder).await?;
        let recipes = backfill::<recipes::Model>(&app_context.db, &embedder).await?;
        println!(
            "embedded {foods} foods and {recipes} recipes with {}",
            embedder.model()
        );
        Ok(())
    }
}

async fn backfill<M: Embeddable>(db: &DatabaseConnection, embedder: &Embedder) -> Result<usize> {
    let mut count = 0;
    loop {
        let rows = M::without_embedding(db, embedder.model(), BATCH).await?;
        if rows.is_empty() {
            return Ok(count);
        }
        let texts: Vec<String> = rows.iter().map(M::embedding_text).collect();
        let vectors = embedder.embed(&texts).await?;
        for (row, vector) in rows.iter().zip(&vectors) {
            row.save_embedding(db, embedder.model(), vector).await?;
        }
        count += rows.len();
    }
}
