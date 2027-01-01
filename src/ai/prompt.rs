//! Prompt assembly. The part order is the caching contract: most stable first,
//! so providers can reuse the longest possible prefix.

use std::fmt::Write;

use chrono::NaiveDate;

use super::{agents::Agent, ChatRequest, Message, Part};
use crate::models::{
    agent_memories, check_ins,
    workouts::{Plan, Report},
};

pub const CHECK_INS_HEADER: &str = "## Check-ins\n\nThe operator's weekly check-ins, oldest first. Ratings run from 1 (low) to 5 (high). Everything after the | is computed by the app: use those numbers exactly as given and never recompute them. The last line is the current state; its calorie and macro targets apply until the next check-in.\n";
pub const MEMORY_HEADER: &str =
    "## Shared memory\n\nNotes recorded by the trainer and the nutritionist, oldest first.\n";
pub const MEMORY_PREFIX: &str = "REMEMBER:";

const SHARED: &str = include_str!("prompts/shared.md");
const WORKOUT_GENERATE: &str = include_str!("prompts/workout_generate.md");
const WORKOUT_REVIEW: &str = include_str!("prompts/workout_review.md");

/// Renders the check-ins, one line each, so that a new row only ever appends
/// text: a line refers to earlier rows only. Like the memory, no placeholder
/// and no trailing text.
#[must_use]
pub fn render_check_ins(check_ins: &[check_ins::Model]) -> String {
    let mut text = CHECK_INS_HEADER.to_owned();
    for (index, check_in) in check_ins.iter().enumerate() {
        // Writing to a `String` cannot fail.
        let _ = write_check_in(&mut text, check_in, &check_ins[..index]);
    }
    text
}

fn write_check_in(
    text: &mut String,
    check_in: &check_ins::Model,
    earlier: &[check_ins::Model],
) -> std::fmt::Result {
    let metrics = check_in.metrics();
    write!(
        text,
        "\n- {}: {}, age {}, {} ft {} in, {:.1} lb",
        check_in.recorded_on,
        check_in.sex().key(),
        metrics.age_years,
        check_in.height_in / 12,
        check_in.height_in % 12,
        check_in.weight_lb
    )?;
    if let (Some(first), Some(previous)) = (earlier.first(), earlier.last()) {
        write!(
            text,
            " ({:+.1} lb vs previous, {:+.1} lb since first)",
            check_in.weight_change_lb(previous),
            check_in.weight_change_lb(first)
        )?;
    }
    if let Some(waist_in) = check_in.waist_in {
        write!(text, ", waist {waist_in:.1} in")?;
    }
    write!(
        text,
        ", sleep {:.1} h, energy {}/5, soreness {}/5, hunger {}/5, {} workouts reported in the prior 7 days",
        check_in.sleep_hours,
        check_in.energy,
        check_in.soreness,
        check_in.hunger,
        check_in.workouts_reported
    )?;
    if let Some(notes) = &check_in.notes {
        // One line per check-in, whatever the operator typed.
        let notes: Vec<_> = notes.split_whitespace().collect();
        write!(text, ". Note: {}", notes.join(" "))?;
    }
    write!(text, " | BMI {:.1}", metrics.bmi)?;
    if let Some(ratio) = metrics.waist_to_height {
        write!(text, ", waist-to-height {ratio:.2}")?;
    }
    write!(
        text,
        ", BMR {} kcal, TDEE {} kcal (activity x{}), target {} kcal: protein {} g, fat {} g, carbs {} g",
        metrics.bmr_kcal,
        metrics.tdee_kcal,
        metrics.activity_factor,
        metrics.calorie_target_kcal,
        metrics.protein_g,
        metrics.fat_g,
        metrics.carbs_g
    )
}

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
/// The preamble, the check-ins and the memory are byte-identical for both
/// agents; the persona follows them, so switching agents re-reads only the
/// persona and the request. Check-ins change weekly and the memory daily, hence
/// their order. Never put dates, counters or other per-request values before
/// the last part.
///
/// There are four cacheable parts, and Anthropic allows four cache breakpoints:
/// merge parts instead of adding a fifth.
#[must_use]
pub fn build(
    agent: Agent,
    check_ins: &[check_ins::Model],
    memories: &[agent_memories::Model],
    prompt: &str,
) -> ChatRequest {
    ChatRequest {
        messages: vec![
            Message::system(vec![stable(SHARED.trim_end().to_owned())]),
            Message::user(vec![
                stable(render_check_ins(check_ins)),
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
