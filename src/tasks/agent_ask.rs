use loco_rs::prelude::*;

use crate::ai::agents::Agent;

pub struct AgentAsk;
#[async_trait]
impl Task for AgentAsk {
    fn task(&self) -> TaskInfo {
        TaskInfo {
            name: "agent:ask".to_string(),
            detail: "Send one prompt to an agent and print the reply.\nUsage:\ncargo loco task agent:ask agent:trainer prompt:\"How should I start?\"".to_string(),
        }
    }
    async fn run(&self, app_context: &AppContext, vars: &task::Vars) -> Result<()> {
        let agent = vars
            .cli_arg("agent")
            .map_err(|_| Error::string("agent is mandatory: trainer or nutritionist"))?;
        let agent = Agent::from_key(agent)
            .ok_or_else(|| Error::string("unknown agent: use trainer or nutritionist"))?;
        let prompt = vars
            .cli_arg("prompt")
            .ok()
            .filter(|prompt| !prompt.trim().is_empty())
            .ok_or_else(|| Error::string("prompt is mandatory"))?;

        let reply = agent.ask(app_context, prompt).await?;

        println!("{}", reply.content);
        for note in &reply.remembered {
            println!("remembered: {note}");
        }
        println!(
            "[{}] prompt_tokens={} cached_tokens={} completion_tokens={}",
            reply.provider,
            reply.usage.prompt_tokens,
            reply.usage.cached_tokens,
            reply.usage.completion_tokens
        );

        Ok(())
    }
}
