use loco_rs::schema::*;
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        create_table(
            m,
            "workouts",
            &[
                ("id", ColType::PkAuto),
                ("scheduled_on", ColType::DateUniq),
                ("status", ColType::String),
                ("plan", ColType::JsonBinaryNull),
                ("report", ColType::JsonBinaryNull),
                ("feedback", ColType::TextNull),
            ],
            &[],
        )
        .await
    }

    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        drop_table(m, "workouts").await
    }
}
