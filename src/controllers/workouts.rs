#![allow(clippy::missing_errors_doc)]
#![allow(clippy::unused_async)]
use axum::http::StatusCode;
use axum_extra::extract::Form;
use chrono::Utc;
use loco_rs::{
    controller::turbo::{Broadcaster, TurboStream, TurboStreamRequest},
    prelude::*,
};
use serde::Deserialize;

use crate::{
    ai::tools::WorkoutJob,
    data::settings::Settings,
    models::{
        users,
        workouts::{self, Report, Status},
    },
    views::workouts::{Panel, PANEL_ID, PANEL_PARTIAL, STREAM},
    workers::workout_coach::{Worker, WorkerArgs},
};

#[derive(Debug, Deserialize)]
struct ReportParams {
    /// One entry per set, exercises in plan order.
    #[serde(default)]
    amounts: Vec<String>,
    #[serde(default)]
    notes: String,
}

/// Has the trainer build today's workout. A day that already has one keeps it.
#[debug_handler]
async fn create(
    CurrentUser(_user): CurrentUser<users::Model>,
    State(ctx): State<AppContext>,
    ViewEngine(v): ViewEngine<TeraView>,
    TurboStreamRequest(turbo): TurboStreamRequest,
) -> Result<Response> {
    let today = Settings::from_config(&ctx.config)?.today()?;
    match workouts::Model::start_generation(&ctx.db, today, Utc::now()).await {
        Ok(workout) => enqueue(&ctx, workout.id, WorkoutJob::Generate).await?,
        Err(ModelError::EntityAlreadyExists) => {}
        Err(err) => return Err(err.into()),
    }

    let workout = workouts::Model::find_by_date(&ctx.db, today).await?;
    show(&v, turbo, workout.as_ref())
}

/// Saves what the operator did and has the trainer review it.
///
/// A workout that is not waiting for a report shows its current state, so a
/// double submit is harmless.
#[debug_handler]
async fn report(
    CurrentUser(user): CurrentUser<users::Model>,
    Path(id): Path<i64>,
    State(ctx): State<AppContext>,
    ViewEngine(v): ViewEngine<TeraView>,
    TurboStreamRequest(turbo): TurboStreamRequest,
    Form(params): Form<ReportParams>,
) -> Result<Response> {
    let workout = workouts::Model::find_by_id(&ctx.db, id).await?;
    let plan = workout.plan().filter(|_| workout.status() == Status::Ready);
    let Some(plan) = plan else {
        return show(&v, turbo, Some(&workout));
    };

    let report = match Report::parse(&plan, &params.amounts, &params.notes) {
        Ok(report) => report,
        Err(invalid) => {
            let panel = Panel::rejected(&workout, plan, &params.amounts, params.notes, &invalid);
            return reject(&v, turbo, &user, &panel);
        }
    };
    workout
        .into_active_model()
        .submit_report(&ctx.db, &report)
        .await?;
    enqueue(&ctx, id, WorkoutJob::Review).await?;

    let workout = workouts::Model::find_by_id(&ctx.db, id).await?;
    show(&v, turbo, Some(&workout))
}

/// Asks for the review again after it failed or stalled.
#[debug_handler]
async fn review(
    CurrentUser(_user): CurrentUser<users::Model>,
    Path(id): Path<i64>,
    State(ctx): State<AppContext>,
    ViewEngine(v): ViewEngine<TeraView>,
    TurboStreamRequest(turbo): TurboStreamRequest,
) -> Result<Response> {
    let workout = workouts::Model::find_by_id(&ctx.db, id).await?;
    if workout.can_restart_review(Utc::now()) {
        workout.into_active_model().restart_review(&ctx.db).await?;
        enqueue(&ctx, id, WorkoutJob::Review).await?;
    }

    let workout = workouts::Model::find_by_id(&ctx.db, id).await?;
    show(&v, turbo, Some(&workout))
}

/// Panel updates pushed by the worker, as Server-Sent Events.
#[debug_handler]
async fn stream(
    CurrentUser(_user): CurrentUser<users::Model>,
    State(ctx): State<AppContext>,
) -> Result<Response> {
    Ok(Broadcaster::from_store(&ctx.shared_store)?
        .sse(STREAM)
        .into_response())
}

async fn enqueue(ctx: &AppContext, workout_id: i64, job: WorkoutJob) -> Result<()> {
    Worker::perform_later(ctx, WorkerArgs { workout_id, job }).await?;
    Ok(())
}

/// Answers with the workout's current panel, or the home page without Turbo.
/// Load `workout` after enqueueing: with inline workers the job is done by then.
fn show(v: &TeraView, turbo: bool, workout: Option<&workouts::Model>) -> Result<Response> {
    if !turbo {
        return format::redirect("/");
    }
    let panel = Panel::new(workout, Utc::now());
    Ok(replace_panel(v, &panel)?.into_response())
}

/// Answers `422` with the rejected report form.
fn reject(v: &TeraView, turbo: bool, user: &users::Model, panel: &Panel) -> Result<Response> {
    if turbo {
        let stream = replace_panel(v, panel)?;
        return Ok((StatusCode::UNPROCESSABLE_ENTITY, stream).into_response());
    }
    format::render()
        .status(StatusCode::UNPROCESSABLE_ENTITY)
        .view(
            v,
            "home/index.html",
            data!({ "name": user.name, "panel": panel }),
        )
}

fn replace_panel(v: &TeraView, panel: &Panel) -> Result<TurboStream> {
    TurboStream::replace(PANEL_ID, "").render(v, PANEL_PARTIAL, data!({ "panel": panel }))
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("workouts")
        .add("/", post(create))
        .add("/stream", get(stream))
        .add("/{id}/report", post(report))
        .add("/{id}/review", post(review))
}
