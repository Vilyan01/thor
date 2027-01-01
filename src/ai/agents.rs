use loco_rs::prelude::*;

use super::{prompt, tools::Toolbox, Gateway, Message, Usage};
use crate::models::{agent_memories, check_ins};

/// Requests one run may send before it is stopped.
pub const MAX_TOOL_ROUNDS: usize = 8;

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
        self.run(ctx, prompt, None).await
    }

    /// Like [`Self::ask`], but the agent may call tools before it replies. Only
    /// the closing reply is searched for notes.
    ///
    /// # Errors
    ///
    /// When the memory cannot be read or written, the provider or a tool fails,
    /// or the agent is still calling tools after [`MAX_TOOL_ROUNDS`] requests
    pub async fn run(
        self,
        ctx: &AppContext,
        prompt: &str,
        tools: Option<&dyn Toolbox>,
    ) -> Result<AgentReply> {
        let check_ins = check_ins::Model::list_oldest_first(&ctx.db).await?;
        let memories = agent_memories::Model::list_oldest_first(&ctx.db).await?;
        let mut request = prompt::build(self, &check_ins, &memories, prompt);
        if let Some(tools) = tools {
            request.tools = tools.specs();
        }

        let gateway = Gateway::from_context(ctx)?;
        let mut usage = Usage::default();
        for _ in 0..MAX_TOOL_ROUNDS {
            let response = gateway.chat(&request).await?;
            usage += response.usage;

            let Some(tools) = tools.filter(|_| !response.tool_calls.is_empty()) else {
                let (content, remembered) = prompt::extract_memories(&response.content);
                for note in &remembered {
                    agent_memories::Model::record(&ctx.db, self.key(), note).await?;
                }
                return Ok(AgentReply {
                    provider: gateway.provider_name(),
                    content,
                    remembered,
                    usage,
                });
            };

            request.messages.push(Message::assistant(
                response.content,
                response.tool_calls.clone(),
            ));
            for call in response.tool_calls {
                let result = tools.call(ctx, &call.name, &call.arguments).await?;
                request.messages.push(Message::tool(call.id, result));
            }
        }

        Err(Error::string(&format!(
            "agent did not finish within {MAX_TOOL_ROUNDS} tool rounds"
        )))
    }
}
