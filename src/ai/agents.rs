use loco_rs::prelude::*;

use super::{prompt, Gateway, Usage};
use crate::models::agent_memories;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Agent {
    Trainer,
    Nutritionist,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentReply {
    pub provider: &'static str,
    pub content: String,
    pub remembered: Vec<String>,
    pub usage: Usage,
}

impl Agent {
    /// Identifier used on the command line and in `agent_memories.agent`.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Trainer => "trainer",
            Self::Nutritionist => "nutritionist",
        }
    }

    #[must_use]
    pub const fn persona(self) -> &'static str {
        match self {
            Self::Trainer => include_str!("prompts/trainer.md"),
            Self::Nutritionist => include_str!("prompts/nutritionist.md"),
        }
    }

    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        [Self::Trainer, Self::Nutritionist]
            .into_iter()
            .find(|agent| agent.key() == key)
    }

    /// Sends one prompt to the agent and records the notes in its reply.
    ///
    /// # Errors
    ///
    /// When the memory cannot be read or written, or the provider fails
    pub async fn ask(self, ctx: &AppContext, prompt: &str) -> Result<AgentReply> {
        let memories = agent_memories::Model::list_oldest_first(&ctx.db).await?;
        let request = prompt::build(self, &memories, prompt);

        let gateway = Gateway::from_context(ctx)?;
        let response = gateway.chat(&request).await?;

        let (content, remembered) = prompt::extract_memories(&response.content);
        for note in &remembered {
            agent_memories::Model::record(&ctx.db, self.key(), note).await?;
        }

        Ok(AgentReply {
            provider: gateway.provider_name(),
            content,
            remembered,
            usage: response.usage,
        })
    }
}
