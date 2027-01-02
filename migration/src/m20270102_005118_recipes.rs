use loco_rs::schema::*;
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        create_table(
            m,
            "recipes",
            &[
                ("id", ColType::PkAuto),
                ("source", ColType::String),
                ("url", ColType::StringUniq),
                ("title", ColType::String),
                ("description", ColType::TextNull),
                ("method", ColType::String),
                ("category", ColType::StringNull),
                ("servings", ColType::BigInteger),
                ("total_minutes", ColType::BigIntegerNull),
                ("ingredients", ColType::JsonBinary),
                ("instructions", ColType::JsonBinary),
                ("kcal", ColType::Double),
                ("protein_g", ColType::Double),
                ("fat_g", ColType::Double),
                ("carbs_g", ColType::Double),
                ("fiber_g", ColType::DoubleNull),
                ("sugar_g", ColType::DoubleNull),
                ("sodium_mg", ColType::DoubleNull),
            ],
            &[],
        )
        .await
    }

    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        drop_table(m, "recipes").await
    }
}
