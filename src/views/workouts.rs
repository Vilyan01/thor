//! The workout panel on the home page.

use chrono::{DateTime, Utc};
use loco_rs::{
    controller::turbo::{Broadcaster, TurboStream},
    prelude::*,
};
use serde::Serialize;

use crate::{
    data::settings::Settings,
    models::workouts::{self, Exercise, Plan, Status, Unit},
};

/// The `id` of the element in `workouts/_panel.html`.
pub const PANEL_ID: &str = "workout-panel";
pub const PANEL_PARTIAL: &str = "workouts/_panel.html";
/// The broadcast stream the home page subscribes to.
pub const STREAM: &str = "workouts";

#[derive(Serialize)]
pub struct Panel {
    /// Selects the branch in the template.
    pub state: &'static str,
    pub id: Option<i64>,
    pub plan: Option<PlanView>,
    pub notes: String,
    pub feedback: Option<String>,
    /// The report form was rejected.
    pub error: bool,
}

#[derive(Serialize)]
pub struct PlanView {
    pub title: String,
    pub summary: String,
    pub estimated_minutes: u32,
    pub exercises: Vec<ExerciseView>,
}

#[derive(Serialize)]
pub struct ExerciseView {
    pub name: String,
    pub target: u32,
    /// Fluent key of the unit.
    pub unit_key: &'static str,
    pub load: Option<String>,
    pub rest_seconds: u32,
    pub notes: Option<String>,
    pub sets: Vec<SetView>,
}

#[derive(Serialize)]
pub struct SetView {
    pub number: usize,
    pub field_id: String,
    pub value: String,
    pub invalid: bool,
}

impl Panel {
    /// The panel for a day's workout, or the empty panel without one.
    #[must_use]
    pub fn new(workout: Option<&workouts::Model>, now: DateTime<Utc>) -> Self {
        let Some(workout) = workout else {
            return Self {
                state: "empty",
                id: None,
                plan: None,
                notes: String::new(),
                feedback: None,
                error: false,
            };
        };

        let state = match workout.status() {
            Status::Generating if workout.is_stalled(now) => Status::Failed,
            Status::Reviewing if workout.is_stalled(now) => Status::ReviewFailed,
            status => status,
        };
        let (amounts, notes) = workout.report().map_or_else(Default::default, |report| {
            let amounts: Vec<String> = report
                .sets
                .iter()
                .flatten()
                .map(ToString::to_string)
                .collect();
            (amounts, report.notes.unwrap_or_default())
        });
        Self {
            state: state.key(),
            id: Some(workout.id),
            plan: workout.plan().map(|plan| plan_view(plan, &amounts, &[])),
            notes,
            feedback: workout.feedback.clone(),
            error: false,
        }
    }

    /// The report form with the entered values and the `invalid` ones marked.
    #[must_use]
    pub fn rejected(
        workout: &workouts::Model,
        plan: Plan,
        amounts: &[String],
        notes: String,
        invalid: &[usize],
    ) -> Self {
        Self {
            state: Status::Ready.key(),
            id: Some(workout.id),
            plan: Some(plan_view(plan, amounts, invalid)),
            notes,
            feedback: None,
            error: true,
        }
    }
}

/// `amounts` and `invalid` count sets across all exercises, in plan order.
fn plan_view(plan: Plan, amounts: &[String], invalid: &[usize]) -> PlanView {
    let mut first_set = 0;
    let exercises = plan
        .exercises
        .into_iter()
        .enumerate()
        .map(|(index, exercise)| {
            let count = exercise.sets as usize;
            let sets = (0..count)
                .map(|set| SetView {
                    number: set + 1,
                    field_id: format!("set-{index}-{set}"),
                    value: amounts.get(first_set + set).cloned().unwrap_or_default(),
                    invalid: invalid.contains(&(first_set + set)),
                })
                .collect();
            first_set += count;
            exercise_view(exercise, sets)
        })
        .collect();
    PlanView {
        title: plan.title,
        summary: plan.summary,
        estimated_minutes: plan.estimated_minutes,
        exercises,
    }
}

fn exercise_view(exercise: Exercise, sets: Vec<SetView>) -> ExerciseView {
    ExerciseView {
        name: exercise.name,
        target: exercise.target,
        unit_key: match exercise.unit {
            Unit::Reps => "workout-unit-reps",
            Unit::Seconds => "workout-unit-seconds",
            Unit::Minutes => "workout-unit-minutes",
        },
        load: exercise.load,
        rest_seconds: exercise.rest_seconds,
        notes: exercise.notes,
        sets,
    }
}

/// Pushes the workout's panel to the open home pages.
///
/// Does nothing for a workout of another day, which no page shows, and in a
/// process without a view engine, which has no browsers connected.
///
/// # Errors
///
/// When the panel cannot be rendered
pub fn broadcast(ctx: &AppContext, workout: &workouts::Model) -> Result<()> {
    if workout.scheduled_on != Settings::from_config(&ctx.config)?.today()? {
        return Ok(());
    }
    let Some(view) = ctx.shared_store.get::<TeraView>() else {
        return Ok(());
    };
    let stream = TurboStream::replace(PANEL_ID, "").render(
        &view,
        PANEL_PARTIAL,
        data!({ "panel": Panel::new(Some(workout), Utc::now()) }),
    )?;
    Broadcaster::from_store(&ctx.shared_store)?.broadcast(STREAM, stream);
    Ok(())
}
