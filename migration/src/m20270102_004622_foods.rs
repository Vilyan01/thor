use loco_rs::schema::*;
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        create_table(
            m,
            "foods",
            &[
                ("id", ColType::PkAuto),
                ("fdc_id", ColType::BigIntegerUniq),
                ("data_type", ColType::String),
                ("description", ColType::String),
                ("category", ColType::StringNull),
                ("kcal", ColType::Double),
                ("protein_g", ColType::Double),
                ("fat_g", ColType::Double),
                ("carbs_g", ColType::Double),
                ("fiber_g", ColType::DoubleNull),
                ("sugar_g", ColType::DoubleNull),
                ("sodium_mg", ColType::DoubleNull),
                ("portions", ColType::JsonBinary),
            ],
            &[],
        )
        .await
    }

    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        drop_table(m, "foods").await
    }
}
