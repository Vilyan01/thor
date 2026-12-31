use chrono::{NaiveDate, Utc};
use loco_rs::{
    app::AppContext, bgworker::BackgroundWorker, prelude::IntoActiveModel, testing::prelude::*,
};
use serial_test::serial;
use thor::{
    ai::tools::WorkoutJob,
    app::App,
    models::workouts::{Model, Report, Status},
    workers::workout_coach::{Worker, WorkerArgs},
};

use crate::ai::scripted::{says, Scripted};

async fn start(ctx: &AppContext) -> Model {
    let date = NaiveDate::from_ymd_opt(2026, 1, 15).unwrap();
    Model::start_generation(&ctx.db, date, Utc::now())
        .await
        .unwrap()
}

/// Runs the job inline and returns the workout it leaves behind.
async fn run(ctx: &AppContext, workout_id: i64, job: WorkoutJob) -> Model {
    Worker::perform_later(ctx, WorkerArgs { workout_id, job })
        .await
        .unwrap();
    Model::find_by_id(&ctx.db, workout_id).await.unwrap()
}

async fn report(ctx: &AppContext, workout: Model) -> Model {
    let report = Report {
        sets: vec![vec![10, 10, 8], vec![10]],
        notes: None,
    };
    workout
        .into_active_model()
        .submit_report(&ctx.db, &report)
        .await
        .unwrap()
}

#[tokio::test]
#[serial]
async fn generates_and_reviews_a_workout() {
    let boot = boot_test::<App>().await.unwrap();
    let ctx = &boot.app_context;

    let workout = run(ctx, start(ctx).await.id, WorkoutJob::Generate).await;
    assert_eq!(workout.status(), Status::Ready);
    assert_eq!(workout.plan().unwrap().title, "Stub full-body starter");

    let workout = report(ctx, workout).await;
    let workout = run(ctx, workout.id, WorkoutJob::Review).await;
    assert_eq!(workout.status(), Status::Reviewed);
    assert_eq!(
        workout.feedback.as_deref(),
        Some("Stub review: solid work. Same plan next time.")
    );
}

#[tokio::test]
#[serial]
async fn records_a_failure_when_the_agent_saves_nothing() {
    let boot = boot_test::<App>().await.unwrap();
    let ctx = &boot.app_context;
    let ready = run(ctx, start(ctx).await.id, WorkoutJob::Generate).await;
    let reviewing = report(ctx, ready).await;

    // One reply without a tool call; a second request makes the provider fail.
    Scripted::install(ctx, vec![says("Looks good.")]);
    let workout = run(ctx, reviewing.id, WorkoutJob::Review).await;
    assert_eq!(workout.status(), Status::ReviewFailed);

    let date = NaiveDate::from_ymd_opt(2026, 1, 16).unwrap();
    let next = Model::start_generation(&ctx.db, date, Utc::now())
        .await
        .unwrap();
    let workout = run(ctx, next.id, WorkoutJob::Generate).await;
    assert_eq!(workout.status(), Status::Failed);
}
