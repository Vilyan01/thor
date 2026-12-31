//! Tools an agent can call while it answers, see [`Agent::run`].
//!
//! [`Agent::run`]: super::agents::Agent::run

use std::ops::RangeInclusive;

use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::ToolSpec;
use crate::models::workouts::{self, Plan, Status};

const LIST_RECENT_WORKOUTS: &str = "list_recent_workouts";
const SAVE_WORKOUT_PLAN: &str = "save_workout_plan";
const SAVE_WORKOUT_REVIEW: &str = "save_workout_review";

const HISTORY_DAYS: RangeInclusive<u32> = 1..=30;
const FEEDBACK_CHARS: usize = 1200;

#[async_trait]
pub trait Toolbox: Send + Sync {
    fn specs(&self) -> Vec<ToolSpec>;

    /// Runs one tool and returns the text for the model. `Err` is only for
    /// infrastructure failures: bad arguments are an `Ok` result that lists the
    /// errors, so the model can correct them.
    async fn call(&self, ctx: &AppContext, name: &str, arguments: &str) -> Result<String>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkoutJob {
    Generate,
    Review,
}

/// The trainer's tools for one workout.
pub struct WorkoutTools {
    pub workout_id: i64,
    pub job: WorkoutJob,
}

#[derive(Deserialize)]
struct ListArguments {
    days: u32,
}

#[derive(Deserialize)]
struct ReviewArguments {
    feedback: String,
}

#[async_trait]
impl Toolbox for WorkoutTools {
    fn specs(&self) -> Vec<ToolSpec> {
        let save = match self.job {
            WorkoutJob::Generate => save_plan_spec(),
            WorkoutJob::Review => save_review_spec(),
        };
        vec![list_spec(), save]
    }

    async fn call(&self, ctx: &AppContext, name: &str, arguments: &str) -> Result<String> {
        let result = match (self.job, name) {
            (_, LIST_RECENT_WORKOUTS) => self.list_recent(ctx, arguments).await?,
            (WorkoutJob::Generate, SAVE_WORKOUT_PLAN) => self.save_plan(ctx, arguments).await?,
            (WorkoutJob::Review, SAVE_WORKOUT_REVIEW) => self.save_review(ctx, arguments).await?,
            _ => rejected(&[format!("unknown tool: {name}")]),
        };
        Ok(result.to_string())
    }
}

impl WorkoutTools {
    async fn list_recent(&self, ctx: &AppContext, arguments: &str) -> Result<Value> {
        let Some(days) = serde_json::from_str::<ListArguments>(arguments)
            .ok()
            .map(|arguments| arguments.days)
            .filter(|days| HISTORY_DAYS.contains(days))
        else {
            return Ok(rejected(&["days: must be between 1 and 30"]));
        };

        let workout = workouts::Model::find_by_id(&ctx.db, self.workout_id).await?;
        let recent = workouts::Model::list_before(&ctx.db, workout.scheduled_on, days).await?;
        Ok(recent
            .into_iter()
            .map(|workout| {
                json!({
                    "date": workout.scheduled_on,
                    "status": workout.status,
                    "plan": workout.plan,
                    "report": workout.report,
                    "feedback": workout.feedback,
                })
            })
            .collect())
    }

    async fn save_plan(&self, ctx: &AppContext, arguments: &str) -> Result<Value> {
        let plan = match Plan::parse(arguments) {
            Ok(plan) => plan,
            Err(errors) => return Ok(rejected(&errors)),
        };
        let workout = workouts::Model::find_by_id(&ctx.db, self.workout_id).await?;
        if workout.status() != Status::Generating {
            return Ok(rejected(&["this workout already has a plan"]));
        }
        workout
            .into_active_model()
            .save_plan(&ctx.db, &plan)
            .await?;
        Ok(accepted())
    }

    async fn save_review(&self, ctx: &AppContext, arguments: &str) -> Result<Value> {
        let arguments: ReviewArguments = match serde_json::from_str(arguments) {
            Ok(arguments) => arguments,
            Err(err) => return Ok(rejected(&[format!("invalid arguments: {err}")])),
        };
        let feedback = arguments.feedback.trim();
        if !(1..=FEEDBACK_CHARS).contains(&feedback.chars().count()) {
            return Ok(rejected(&["feedback: must be 1 to 1200 characters"]));
        }
        let workout = workouts::Model::find_by_id(&ctx.db, self.workout_id).await?;
        if workout.status() != Status::Reviewing {
            return Ok(rejected(&["this workout is not waiting for a review"]));
        }
        workout
            .into_active_model()
            .save_feedback(&ctx.db, feedback)
            .await?;
        Ok(accepted())
    }
}

fn accepted() -> Value {
    json!({ "ok": true })
}

fn rejected<T: Serialize>(errors: &[T]) -> Value {
    json!({ "ok": false, "errors": errors })
}

fn list_spec() -> ToolSpec {
    ToolSpec {
        name: LIST_RECENT_WORKOUTS,
        description: "List the workouts before this one, oldest first: the plan, what the \
                      operator reported, and your feedback.",
        parameters: json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["days"],
            "properties": {
                "days": integer(&HISTORY_DAYS, "How many days to look back."),
            },
        }),
    }
}

fn save_plan_spec() -> ToolSpec {
    ToolSpec {
        name: SAVE_WORKOUT_PLAN,
        description: "Save today's workout. Validates the format; on errors fix them and call \
                      again. Use only the listed equipment. On a recovery day prescribe light \
                      active recovery (an easy walk or mobility work), never zero exercises.",
        parameters: json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["title", "summary", "estimated_minutes", "exercises"],
            "properties": {
                "title": text(workouts::TITLE_CHARS, "Name of the session."),
                "summary": text(
                    workouts::SUMMARY_CHARS,
                    "Goal of the session in plain text, no Markdown.",
                ),
                "estimated_minutes": integer(
                    &workouts::ESTIMATED_MINUTES,
                    "Length of the whole session.",
                ),
                "exercises": {
                    "type": "array",
                    "minItems": workouts::EXERCISES.start(),
                    "maxItems": workouts::EXERCISES.end(),
                    "description": "1 to 12 exercises in the order to do them.",
                    "items": exercise_schema(),
                },
            },
        }),
    }
}

fn exercise_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["name", "equipment", "sets", "unit", "target", "rest_seconds"],
        "properties": {
            "name": text(workouts::NAME_CHARS, "Name of the exercise."),
            "equipment": {
                "type": "string",
                "enum": [
                    "bodyweight", "dumbbells", "barbell",
                    "ez_curl_bar", "rowing_machine", "outdoors",
                ],
                "description": "What the exercise needs.",
            },
            "sets": integer(&workouts::SETS, "Number of sets."),
            "unit": {
                "type": "string",
                "enum": ["reps", "seconds", "minutes"],
                "description": "What `target` counts and what the operator reports per set.",
            },
            "target": {
                "type": "integer",
                "minimum": 1,
                "maximum": 600,
                "description": "Amount per set in `unit`. \
                                reps: 1 to 100, seconds: 5 to 600, minutes: 1 to 120.",
            },
            "load": optional_text(
                workouts::LOAD_CHARS,
                "Weight with its unit, such as \"20 lb per hand\". Null when there is none.",
            ),
            "rest_seconds": integer(&workouts::REST_SECONDS, "Rest between sets."),
            "notes": optional_text(
                workouts::EXERCISE_NOTES_CHARS,
                "One technique cue. Null when there is none.",
            ),
        },
    })
}

fn save_review_spec() -> ToolSpec {
    ToolSpec {
        name: SAVE_WORKOUT_REVIEW,
        description: "Save your feedback on the reported workout: what went well and what \
                      changes next time. Plain text, no Markdown, 1 to 1200 characters.",
        parameters: json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["feedback"],
            "properties": {
                "feedback": text(FEEDBACK_CHARS, "Feedback for the operator."),
            },
        }),
    }
}

fn text(max: usize, description: &str) -> Value {
    json!({
        "type": "string",
        "description": format!("{description} 1 to {max} characters."),
    })
}

fn optional_text(max: usize, description: &str) -> Value {
    json!({
        "type": ["string", "null"],
        "description": format!("{description} 1 to {max} characters."),
    })
}

fn integer(range: &RangeInclusive<u32>, description: &str) -> Value {
    let (min, max) = (range.start(), range.end());
    json!({
        "type": "integer",
        "minimum": min,
        "maximum": max,
        "description": format!("{description} {min} to {max}."),
    })
}
