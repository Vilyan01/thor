use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        // Raw SQL: the schema helpers have no `vector` type. 1536 is
        // `thor::ai::embeddings::DIMENSIONS`. There is no index, because an
        // exact scan is fast enough for a few thousand rows.
        m.get_connection()
            .execute_unprepared(
                "CREATE EXTENSION IF NOT EXISTS vector;
                 CREATE TABLE food_embeddings (
                     food_id BIGINT PRIMARY KEY REFERENCES foods(id) ON DELETE CASCADE,
                     model TEXT NOT NULL,
                     embedding vector(1536) NOT NULL
                 );
                 CREATE TABLE recipe_embeddings (
                     recipe_id BIGINT PRIMARY KEY REFERENCES recipes(id) ON DELETE CASCADE,
                     model TEXT NOT NULL,
                     embedding vector(1536) NOT NULL
                 );",
            )
            .await?;
        Ok(())
    }

    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        // The extension stays: creating it may take a superuser.
        m.get_connection()
            .execute_unprepared("DROP TABLE recipe_embeddings; DROP TABLE food_embeddings;")
            .await?;
        Ok(())
    }
}
