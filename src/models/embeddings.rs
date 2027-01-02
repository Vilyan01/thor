//! Vector storage and search. Raw SQL, because the `*_embeddings` tables are
//! not entities: see `package.metadata.db.entity` in `Cargo.toml`.

use std::fmt::Write;

use loco_rs::prelude::*;
use sea_orm::{DbBackend, FromQueryResult, Statement, Value};

/// A model whose rows have a vector in a table of their own.
#[async_trait]
pub trait Embeddable: FromQueryResult + Sized + Send + Sync {
    /// Table of the model, such as `foods`.
    const TABLE: &'static str;
    /// Table of its vectors, such as `food_embeddings`.
    const EMBEDDINGS: &'static str;
    /// Primary key of [`Self::EMBEDDINGS`], which references [`Self::TABLE`].
    const KEY: &'static str;

    fn id(&self) -> i64;

    /// The text the vector is computed from.
    fn embedding_text(&self) -> String;

    /// Lists rows without a vector from `model`, including rows that have one
    /// from another model.
    ///
    /// # Errors
    ///
    /// When the query fails
    async fn without_embedding(
        db: &DatabaseConnection,
        model: &str,
        limit: i64,
    ) -> ModelResult<Vec<Self>> {
        let sql = format!(
            "SELECT t.* FROM {table} t \
             LEFT JOIN {embeddings} e ON e.{key} = t.id AND e.model = $1 \
             WHERE e.{key} IS NULL ORDER BY t.id LIMIT $2",
            table = Self::TABLE,
            embeddings = Self::EMBEDDINGS,
            key = Self::KEY,
        );
        Ok(
            Self::find_by_statement(statement(sql, [model.into(), limit.into()]))
                .all(db)
                .await?,
        )
    }

    /// Stores the vector of this row, replacing an earlier one.
    ///
    /// # Errors
    ///
    /// When the query fails
    async fn save_embedding(
        &self,
        db: &DatabaseConnection,
        model: &str,
        embedding: &[f32],
    ) -> ModelResult<()> {
        let sql = format!(
            "INSERT INTO {embeddings} ({key}, model, embedding) VALUES ($1, $2, $3::vector) \
             ON CONFLICT ({key}) DO UPDATE \
             SET model = EXCLUDED.model, embedding = EXCLUDED.embedding",
            embeddings = Self::EMBEDDINGS,
            key = Self::KEY,
        );
        let values = [self.id().into(), model.into(), literal(embedding).into()];
        db.execute_raw(statement(sql, values)).await?;
        Ok(())
    }

    /// Lists the rows nearest to `embedding` by cosine distance, nearest
    /// first. Only vectors from `model` are compared.
    ///
    /// # Errors
    ///
    /// When the query fails
    async fn nearest(
        db: &DatabaseConnection,
        model: &str,
        embedding: &[f32],
        limit: i64,
    ) -> ModelResult<Vec<Self>> {
        let sql = format!(
            "SELECT t.* FROM {table} t JOIN {embeddings} e ON e.{key} = t.id \
             WHERE e.model = $1 ORDER BY e.embedding <=> $2::vector LIMIT $3",
            table = Self::TABLE,
            embeddings = Self::EMBEDDINGS,
            key = Self::KEY,
        );
        let values = [model.into(), literal(embedding).into(), limit.into()];
        Ok(Self::find_by_statement(statement(sql, values))
            .all(db)
            .await?)
    }
}

fn statement<const N: usize>(sql: String, values: [Value; N]) -> Statement {
    Statement::from_sql_and_values(DbBackend::Postgres, sql, values)
}

/// pgvector's text form: `[0.5,0,1]`.
fn literal(embedding: &[f32]) -> String {
    let mut text = String::with_capacity(embedding.len() * 12);
    text.push('[');
    for (index, value) in embedding.iter().enumerate() {
        if index > 0 {
            text.push(',');
        }
        let _ = write!(text, "{value}");
    }
    text.push(']');
    text
}
