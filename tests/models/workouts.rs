use chrono::{Duration, NaiveDate, Utc};
use loco_rs::{model::ModelError, prelude::IntoActiveModel, testing::prelude::*};
use sea_orm::EntityTrait;
use serde_json::{json, Value};
use serial_test::serial;
use thor::{
    app::App,
    models::workouts::{Entity, Model, Plan, Report, Status, STALL_AFTER_MINUTES},
};

fn plan_json() -> Value {
    json!({
        "title": "Starter",
        "summary": "Two easy moves.",
        "estimated_minutes": 25,
        "exercises": [
            { "name": "Squat", "equipment": "dumbbells", "sets": 3, "unit": "reps", "target": 10,
              "load": "20 lb", "rest_seconds": 60, "notes": null },
            { "name": "Row", "equipment": "rowing_machine", "sets": 1, "unit": "minutes",
              "target": 10, "rest_seconds": 0 },
        ],
    })
}

fn plan() -> Plan {
    Plan::parse(&plan_json().to_string()).unwrap()
}

fn amounts(values: &[&str]) -> Vec<String> {
    values.iter().map(ToString::to_string).collect()
}

fn date() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 1, 15).unwrap()
}

/// The `Workouts` entity matches the table its migration created.
#[tokio::test]
#[serial]
async fn can_query_workouts() {
    let boot = boot_test::<App>().await.unwrap();

    Entity::find()
        .all(&boot.app_context.db)
        .await
        .expect("`workouts` should be queryable: entity and migration must agree");
}

#[test]
fn plan_parse_reports_every_broken_rule_with_its_path() {
    let mut broken = plan_json();
    broken["title"] = json!("  ");
    broken["exercises"][0]["sets"] = json!(0);
    broken["exercises"][1]["target"] = json!(500);

    assert_eq!(
        Plan::parse(&broken.to_string()).unwrap_err(),
        [
            "title: must be 1 to 80 characters",
            "exercises[0].sets: must be between 1 and 10",
            "exercises[1].target: must be between 1 and 120",
        ]
    );

    let mut empty = plan_json();
    empty["exercises"] = json!([]);
    assert_eq!(
        Plan::parse(&empty.to_string()).unwrap_err(),
        ["exercises: must list 1 to 12 exercises"]
    );
}

#[test]
fn plan_parse_rejects_unknown_values_and_fields() {
    let mut equipment = plan_json();
    equipment["exercises"][0]["equipment"] = json!("kettlebell");
    let errors = Plan::parse(&equipment.to_string()).unwrap_err();
    assert_eq!(errors.len(), 1);
    assert!(
        errors[0].starts_with("invalid arguments: unknown variant `kettlebell`"),
        "{errors:?}"
    );

    let mut field = plan_json();
    field["exercises"][0]["tempo"] = json!("slow");
    let errors = Plan::parse(&field.to_string()).unwrap_err();
    assert!(
        errors[0].starts_with("invalid arguments: unknown field `tempo`"),
        "{errors:?}"
    );
}

#[test]
fn report_parse_groups_amounts_by_exercise() {
    assert_eq!(
        Report::parse(&plan(), &amounts(&["10", " 9 ", "0", "10000"]), "  fine  "),
        Ok(Report {
            sets: vec![vec![10, 9, 0], vec![10_000]],
            notes: Some("fine".to_string()),
        })
    );
}

#[test]
fn report_parse_names_the_invalid_amounts() {
    let parse = |values: &[&str]| Report::parse(&plan(), &amounts(values), "");

    assert_eq!(parse(&["", "10", "abc", "-1"]), Err(vec![0, 2, 3]));
    assert_eq!(parse(&["10", "10", "10", "10001"]), Err(vec![3]));
    assert_eq!(parse(&["10", "10", "10"]), Err(vec![0, 1, 2, 3]));
    assert_eq!(parse(&["10", "10", "10", "10"]).unwrap().notes, None);
}

#[tokio::test]
#[serial]
async fn a_date_can_be_claimed_again_only_after_a_failure_or_a_stall() {
    let boot = boot_test::<App>().await.unwrap();
    let db = &boot.app_context.db;
    let now = Utc::now();
    let is_taken = |result| matches!(result, Err(ModelError::EntityAlreadyExists));

    let workout = Model::start_generation(db, date(), now).await.unwrap();
    assert!(is_taken(Model::start_generation(db, date(), now).await));

    workout
        .into_active_model()
        .fail_generation(db)
        .await
        .unwrap();
    let restarted = Model::start_generation(db, date(), now).await.unwrap();
    assert_eq!(restarted.status(), Status::Generating);
    assert!(is_taken(Model::start_generation(db, date(), now).await));

    let later = now + Duration::minutes(STALL_AFTER_MINUTES + 1);
    let restarted = Model::start_generation(db, date(), later).await.unwrap();

    restarted
        .into_active_model()
        .save_plan(db, &plan())
        .await
        .unwrap();
    assert!(is_taken(Model::start_generation(db, date(), later).await));
}

#[tokio::test]
#[serial]
async fn keeps_plan_report_and_feedback() {
    let boot = boot_test::<App>().await.unwrap();
    let db = &boot.app_context.db;
    let report = Report::parse(&plan(), &amounts(&["10", "10", "8", "10"]), "ok").unwrap();

    let workout = Model::start_generation(db, date(), Utc::now())
        .await
        .unwrap();
    let workout = workout
        .into_active_model()
        .save_plan(db, &plan())
        .await
        .unwrap();
    assert_eq!(workout.status(), Status::Ready);
    let workout = workout
        .into_active_model()
        .submit_report(db, &report)
        .await
        .unwrap();
    assert_eq!(workout.status(), Status::Reviewing);
    workout
        .into_active_model()
        .save_feedback(db, "Good.")
        .await
        .unwrap();

    let saved = Model::find_by_date(db, date()).await.unwrap().unwrap();
    assert_eq!(saved.status(), Status::Reviewed);
    assert_eq!(saved.plan(), Some(plan()));
    assert_eq!(saved.report(), Some(report));
    assert_eq!(saved.feedback.as_deref(), Some("Good."));
}

#[tokio::test]
#[serial]
async fn list_before_covers_the_window_and_skips_unplanned_days() {
    let boot = boot_test::<App>().await.unwrap();
    let db = &boot.app_context.db;
    let day = |days| date() - Duration::days(days);
    for days in [0, 1, 3, 4] {
        let workout = Model::start_generation(db, day(days), Utc::now())
            .await
            .unwrap();
        workout
            .into_active_model()
            .save_plan(db, &plan())
            .await
            .unwrap();
    }
    Model::start_generation(db, day(2), Utc::now())
        .await
        .unwrap();

    let dates: Vec<_> = Model::list_before(db, date(), 3)
        .await
        .unwrap()
        .into_iter()
        .map(|workout| workout.scheduled_on)
        .collect();

    assert_eq!(dates, [day(3), day(1)]);
}
