//! Prompt assembly. The part order is the caching contract: most stable first,
//! so providers can reuse the longest possible prefix.

use std::fmt::Write;

use chrono::NaiveDate;

use super::{agents::Agent, ChatRequest, Message, Part};
use crate::models::{
    agent_memories,
    workouts::{Plan, Report},
};

pub const MEMORY_HEADER: &str =
    "## Shared memory\n\nNotes recorded by the trainer and the nutritionist, oldest first.\n";
pub const MEMORY_PREFIX: &str = "REMEMBER:";

const SHARED: &str = include_str!("prompts/shared.md");
const WORKOUT_GENERATE: &str = include_str!("prompts/workout_generate.md");
const WORKOUT_REVIEW: &str = include_str!("prompts/workout_review.md");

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
            Message::system(vec![stable(SHARED.trim_end().to_owned())]),
            Message::user(vec![
                stable(render_memories(memories)),
                stable(agent.persona().trim_end().to_owned()),
                Part::volatile(format!("## Request from the operator\n\n{}", prompt.trim())),
            ]),
        ],
        tools: Vec::new(),
    }
}

const fn stable(text: String) -> Part {
    Part {
        text,
        cacheable: true,
    }
}

/// The request that has the trainer plan the workout for `date`.
#[must_use]
pub fn workout_generation(date: NaiveDate) -> String {
    with_date(WORKOUT_GENERATE, date)
}

/// The request that has the trainer review a reported workout.
#[allow(clippy::literal_string_with_formatting_args)] // template placeholders
#[must_use]
pub fn workout_review(date: NaiveDate, plan: &Plan, report: &Report) -> String {
    // Serializing these types to JSON cannot fail.
    with_date(WORKOUT_REVIEW, date)
        .replace("{plan}", &serde_json::to_string(plan).unwrap_or_default())
        .replace(
            "{report}",
            &serde_json::to_string(report).unwrap_or_default(),
        )
}

#[allow(clippy::literal_string_with_formatting_args)] // template placeholders
fn with_date(template: &str, date: NaiveDate) -> String {
    template
        .replace("{date}", &date.to_string())
        .replace("{weekday}", &date.format("%A").to_string())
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
