use loco_rs::schema::*;
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        create_table(
            m,
            "check_ins",
            &[
                ("id", ColType::PkAuto),
                ("recorded_on", ColType::DateUniq),
                ("sex", ColType::String),
                ("born_on", ColType::Date),
                ("height_in", ColType::Integer),
                ("weight_lb", ColType::Double),
                ("waist_in", ColType::DoubleNull),
                ("sleep_hours", ColType::Double),
                ("energy", ColType::Integer),
                ("soreness", ColType::Integer),
                ("hunger", ColType::Integer),
                ("workouts_reported", ColType::Integer),
                ("notes", ColType::TextNull),
            ],
            &[],
        )
        .await
    }

    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        drop_table(m, "check_ins").await
    }
}
