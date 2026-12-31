use chrono::{NaiveDate, Utc};
use loco_rs::{app::AppContext, prelude::IntoActiveModel, testing::prelude::*};
use serde_json::{json, Value};
use serial_test::serial;
use thor::{
    ai::{
        agents::Agent,
        tools::{Toolbox, WorkoutJob, WorkoutTools},
        Role,
    },
    app::App,
    models::{
        agent_memories,
        workouts::{self, Plan, Report, Status},
    },
};

use super::scripted::{calls, says, Scripted};

fn plan_json(sets: u32) -> Value {
    json!({
        "title": "Starter",
        "summary": "One easy move.",
        "estimated_minutes": 10,
        "exercises": [
            { "name": "Squat", "equipment": "bodyweight", "sets": sets, "unit": "reps",
              "target": 10, "load": null, "rest_seconds": 60, "notes": null },
        ],
    })
}

fn date(day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 1, day).unwrap()
}

async fn start(ctx: &AppContext, day: u32) -> workouts::Model {
    workouts::Model::start_generation(&ctx.db, date(day), Utc::now())
        .await
        .unwrap()
}

#[tokio::test]
#[serial]
async fn trainer_corrects_a_rejected_plan() {
    let boot = boot_test::<App>().await.unwrap();
    let ctx = &boot.app_context;
    let script = Scripted::install(
        ctx,
        vec![
            calls("save_workout_plan", &plan_json(0)),
            calls("save_workout_plan", &plan_json(3)),
            says("Done.\nREMEMBER: started at 20 lb squats"),
        ],
    );
    let workout = start(ctx, 15).await;
    let tools = WorkoutTools {
        workout_id: workout.id,
        job: WorkoutJob::Generate,
    };

    let reply = Agent::Trainer.run(ctx, "plan", Some(&tools)).await.unwrap();

    assert_eq!(reply.content, "Done.");
    assert_eq!(reply.usage.prompt_tokens, 30);
    let workout = workouts::Model::find_by_id(&ctx.db, workout.id)
        .await
        .unwrap();
    assert_eq!(workout.status(), Status::Ready);
    assert_eq!(workout.plan(), Plan::parse(&plan_json(3).to_string()).ok());

    let requests = script.requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 3);
    let last = requests[1].messages.last().unwrap();
    assert_eq!(last.role, Role::Tool);
    assert!(last.text().contains(r#""ok":false"#), "{}", last.text());
    assert!(last.text().contains("exercises[0].sets"), "{}", last.text());
    // Tool rounds only append, so the provider can reuse the prompt prefix.
    assert!(requests[2].messages.starts_with(&requests[0].messages));

    let notes = agent_memories::Model::list_oldest_first(&ctx.db)
        .await
        .unwrap();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].content, "started at 20 lb squats");
}

#[tokio::test]
#[serial]
async fn stops_an_agent_that_never_replies() {
    let boot = boot_test::<App>().await.unwrap();
    let ctx = &boot.app_context;
    let mut replies = vec![calls("list_recent_workouts", &json!({ "days": 7 })); 8];
    replies.push(says("Too late."));
    Scripted::install(ctx, replies);
    let tools = WorkoutTools {
        workout_id: start(ctx, 15).await.id,
        job: WorkoutJob::Generate,
    };

    let error = Agent::Trainer
        .run(ctx, "plan", Some(&tools))
        .await
        .unwrap_err()
        .to_string();

    assert!(
        error.contains("did not finish within 8 tool rounds"),
        "{error}"
    );
}

#[tokio::test]
#[serial]
async fn workout_tools_answer_bad_calls_with_errors() {
    let boot = boot_test::<App>().await.unwrap();
    let ctx = &boot.app_context;
    let workout = start(ctx, 15).await;
    let tools = |job| WorkoutTools {
        workout_id: workout.id,
        job,
    };
    let generate = tools(WorkoutJob::Generate);
    let review = tools(WorkoutJob::Review);
    let long = json!({ "feedback": "a".repeat(1201) }).to_string();
    let plan = plan_json(3).to_string();

    for (tools, name, arguments, error) in [
        (
            &generate,
            "list_recent_workouts",
            "{}",
            "days: must be between 1 and 30",
        ),
        (
            &generate,
            "list_recent_workouts",
            r#"{"days":31}"#,
            "days: must be between 1 and 30",
        ),
        (
            &generate,
            "save_workout_review",
            "{}",
            "unknown tool: save_workout_review",
        ),
        (
            &review,
            "save_workout_plan",
            &plan,
            "unknown tool: save_workout_plan",
        ),
        (
            &review,
            "save_workout_review",
            &long,
            "feedback: must be 1 to 1200 characters",
        ),
        (
            &review,
            "save_workout_review",
            r#"{"feedback":"ok"}"#,
            "this workout is not waiting for a review",
        ),
    ] {
        let result = tools.call(ctx, name, arguments).await.unwrap();
        let result: Value = serde_json::from_str(&result).unwrap();
        assert_eq!(result, json!({ "ok": false, "errors": [error] }));
    }

    let saved = generate
        .call(ctx, "save_workout_plan", &plan)
        .await
        .unwrap();
    assert_eq!(saved, r#"{"ok":true}"#);
    let again = generate
        .call(ctx, "save_workout_plan", &plan)
        .await
        .unwrap();
    assert!(again.contains("this workout already has a plan"), "{again}");
}

#[tokio::test]
#[serial]
async fn trainer_can_read_earlier_results() {
    let boot = boot_test::<App>().await.unwrap();
    let ctx = &boot.app_context;
    let plan = Plan::parse(&plan_json(1).to_string()).unwrap();
    let report = Report::parse(&plan, &["9".to_string()], "tired").unwrap();
    let earlier = start(ctx, 14).await.into_active_model();
    let earlier = earlier.save_plan(&ctx.db, &plan).await.unwrap();
    earlier
        .into_active_model()
        .submit_report(&ctx.db, &report)
        .await
        .unwrap();
    let tools = WorkoutTools {
        workout_id: start(ctx, 15).await.id,
        job: WorkoutJob::Generate,
    };

    let result = tools
        .call(ctx, "list_recent_workouts", r#"{"days":7}"#)
        .await
        .unwrap();

    assert_eq!(
        serde_json::from_str::<Value>(&result).unwrap(),
        json!([{
            "date": "2026-01-14",
            "status": "reviewing",
            "plan": plan_json(1),
            "report": { "sets": [[9]], "notes": "tired" },
            "feedback": null,
        }])
    );
}
