//! Prompt assembly. The part order is the caching contract: most stable first,
//! so providers can reuse the longest possible prefix.

use std::fmt::Write;

use super::{agents::Agent, ChatRequest, Message, Part, Role};
use crate::models::agent_memories;

pub const MEMORY_HEADER: &str =
    "## Shared memory\n\nNotes recorded by the trainer and the nutritionist, oldest first.\n";
pub const MEMORY_PREFIX: &str = "REMEMBER:";

const SHARED: &str = include_str!("prompts/shared.md");

/// Renders the shared memory so that a new row only ever appends text. There is
/// deliberately no placeholder for an empty memory and no trailing text.
#[must_use]
pub fn render_memories(memories: &[agent_memories::Model]) -> String {
    let mut text = MEMORY_HEADER.to_owned();
    for memory in memories {
        // Writing to a `String` cannot fail.
        let _ = write!(
            text,
            "\n- #{} {} {}: {}",
            memory.id,
            memory.created_at.to_utc().format("%Y-%m-%d"),
            memory.agent,
            memory.content
        );
    }
    text
}

/// Builds the request for one agent.
///
/// The preamble and the memory are byte-identical for both agents; the persona
/// follows them, so switching agents re-reads only the persona and the request.
/// Never put dates, counters or other per-request values before the last part.
#[must_use]
pub fn build(agent: Agent, memories: &[agent_memories::Model], prompt: &str) -> ChatRequest {
    ChatRequest {
        messages: vec![
            Message {
                role: Role::System,
                parts: vec![stable(SHARED.trim_end().to_owned())],
            },
            Message {
                role: Role::User,
                parts: vec![
                    stable(render_memories(memories)),
                    stable(agent.persona().trim_end().to_owned()),
                    Part {
                        text: format!("## Request from the operator\n\n{}", prompt.trim()),
                        cacheable: false,
                    },
                ],
            },
        ],
    }
}

const fn stable(text: String) -> Part {
    Part {
        text,
        cacheable: true,
    }
}

/// Splits a reply into the text for the operator and the notes to record.
#[must_use]
pub fn extract_memories(reply: &str) -> (String, Vec<String>) {
    let mut content = Vec::new();
    let mut notes = Vec::new();
    for line in reply.lines() {
        match line.trim_start().strip_prefix(MEMORY_PREFIX) {
            Some(note) => {
                let note = note.trim();
                if !note.is_empty() {
                    notes.push(note.to_owned());
                }
            }
            None => content.push(line),
        }
    }
    (content.join("\n").trim().to_owned(), notes)
}
