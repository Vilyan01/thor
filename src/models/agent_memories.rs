use loco_rs::prelude::*;
use serde::Deserialize;

pub use super::_entities::agent_memories::{ActiveModel, Column, Entity, Model};
pub type AgentMemories = Entity;

#[derive(Debug, Validate, Deserialize)]
pub struct Validator {
    #[validate(length(min = 1, message = "Content must not be empty."))]
    pub content: String,
}

impl Validatable for ActiveModel {
    fn validator(&self) -> Box<dyn Validate> {
        Box::new(Validator {
            content: self.content.as_ref().to_owned(),
        })
    }
}

#[async_trait::async_trait]
impl ActiveModelBehavior for ActiveModel {
    async fn before_save<C>(self, _db: &C, insert: bool) -> std::result::Result<Self, DbErr>
    where
        C: ConnectionTrait,
    {
        self.validate()?;
        if !insert && self.updated_at.is_unchanged() {
            let mut this = self;
            this.updated_at = sea_orm::ActiveValue::Set(chrono::Utc::now().into());
            Ok(this)
        } else {
            Ok(self)
        }
    }
}

/// Notes the agents share. Rows are only ever appended: the rendered memory is
/// a cached prompt prefix, so changing an old row would invalidate the cache.
impl Model {
    /// Records a note for both agents.
    ///
    /// # Errors
    ///
    /// When the note is blank or could not be saved
    pub async fn record(db: &DatabaseConnection, agent: &str, content: &str) -> ModelResult<Self> {
        Ok(ActiveModel {
            agent: ActiveValue::set(agent.to_owned()),
            content: ActiveValue::set(content.trim().to_owned()),
            ..Default::default()
        }
        .insert(db)
        .await?)
    }

    /// Lists every note, oldest first.
    ///
    /// # Errors
    ///
    /// When the query fails
    pub async fn list_oldest_first(db: &DatabaseConnection) -> ModelResult<Vec<Self>> {
        Ok(Entity::find().order_by_asc(Column::Id).all(db).await?)
    }
}
