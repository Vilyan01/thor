use chrono::{Days, NaiveDate, Utc};
use loco_rs::{model::ModelError, prelude::IntoActiveModel, testing::prelude::*};
use sea_orm::DatabaseConnection;
use serde_json::json;
use serial_test::serial;
use thor::{
    app::App,
    models::{
        check_ins::{CheckInParams, Entry, Metrics, Model, Sex},
        workouts::{self, Plan, Report},
    },
};

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).unwrap()
}

fn check_in(workouts_reported: i32) -> Model {
    Model {
        created_at: Utc::now().into(),
        updated_at: Utc::now().into(),
        id: 1,
        recorded_on: date(2027, 1, 1),
        sex: "male".to_string(),
        born_on: date(1990, 6, 15),
        height_in: 70,
        weight_lb: 220.0,
        waist_in: Some(42.0),
        sleep_hours: 6.5,
        energy: 3,
        soreness: 2,
        hunger: 4,
        workouts_reported,
        notes: None,
    }
}

fn params() -> CheckInParams {
    CheckInParams {
        weight_lb: " 220.04 ".to_string(),
        waist_in: " ".to_string(),
        sleep_hours: "6.5".to_string(),
        energy: "3".to_string(),
        soreness: "2".to_string(),
        hunger: "4".to_string(),
        notes: "  knees ache\n".to_string(),
        height_ft: "5".to_string(),
        height_in: "10".to_string(),
        sex: "male".to_string(),
        born_on: "1990-06-15".to_string(),
    }
}

#[test]
fn metrics_follow_the_formulas() {
    let expected = Metrics {
        age_years: 36,
        bmi: 31.6,
        waist_to_height: Some(0.6),
        bmr_kcal: 1934,
        activity_factor: 1.375,
        tdee_kcal: 2659,
        calorie_target_kcal: 2128,
        protein_g: 158,
        fat_g: 59,
        carbs_g: 241,
    };
    assert_eq!(check_in(3).metrics(), expected);

    // The target does not go below BMR.
    assert_eq!(
        check_in(0).metrics(),
        Metrics {
            activity_factor: 1.2,
            tdee_kcal: 2321,
            calorie_target_kcal: 1934,
            fat_g: 54,
            carbs_g: 204,
            ..expected
        }
    );

    let woman = Model {
        sex: "female".to_string(),
        born_on: date(1997, 1, 1),
        height_in: 64,
        weight_lb: 150.0,
        waist_in: None,
        ..check_in(0)
    };
    assert_eq!(
        woman.metrics(),
        Metrics {
            age_years: 30,
            bmi: 25.7,
            waist_to_height: None,
            bmr_kcal: 1385,
            activity_factor: 1.2,
            tdee_kcal: 1662,
            calorie_target_kcal: 1385,
            protein_g: 132,
            fat_g: 38,
            carbs_g: 129,
        }
    );
}

#[test]
fn entry_parse_normalizes_the_form() {
    assert_eq!(
        Entry::parse(&params(), date(2027, 1, 1)),
        Ok(Entry {
            sex: Sex::Male,
            born_on: date(1990, 6, 15),
            height_in: 70,
            weight_lb: 220.0,
            waist_in: None,
            sleep_hours: 6.5,
            energy: 3,
            soreness: 2,
            hunger: 4,
            notes: Some("knees ache".to_string()),
        })
    );
}

#[test]
fn entry_parse_names_the_invalid_fields() {
    let broken = CheckInParams {
        weight_lb: "abc".to_string(),
        sleep_hours: "NaN".to_string(),
        energy: "9".to_string(),
        sex: "other".to_string(),
        born_on: "2027-01-01".to_string(),
        ..params()
    };
    assert_eq!(
        Entry::parse(&broken, date(2027, 1, 1)),
        Err(vec!["weight_lb", "sleep_hours", "energy", "sex", "born_on"])
    );
}

#[test]
fn is_due_after_seven_days() {
    let latest = check_in(0);

    assert!(Model::is_due(None, date(2027, 1, 1)));
    assert!(!Model::is_due(Some(&latest), date(2027, 1, 7)));
    assert!(Model::is_due(Some(&latest), date(2027, 1, 8)));
}

async fn plan_workout(db: &DatabaseConnection, date: NaiveDate, reported: bool) {
    let plan = json!({
        "title": "Row",
        "summary": "Easy.",
        "estimated_minutes": 10,
        "exercises": [
            { "name": "Row", "equipment": "rowing_machine", "sets": 1, "unit": "minutes",
              "target": 10, "rest_seconds": 0 },
        ],
    });
    let plan = Plan::parse(&plan.to_string()).unwrap();
    let workout = workouts::Model::start_generation(db, date, Utc::now())
        .await
        .unwrap()
        .into_active_model()
        .save_plan(db, &plan)
        .await
        .unwrap();
    if reported {
        let report = Report::parse(&plan, &["10".to_string()], "").unwrap();
        workout
            .into_active_model()
            .submit_report(db, &report)
            .await
            .unwrap();
    }
}

#[tokio::test]
#[serial]
async fn record_needs_a_due_check_in_and_counts_the_reported_workouts() {
    let boot = boot_test::<App>().await.unwrap();
    let db = &boot.app_context.db;
    let first_day = date(2027, 1, 1);
    let second_day = first_day + Days::new(7);
    let entry = Entry::parse(&params(), first_day).unwrap();
    // One day too old, both ends of the window, and the day of the check-in.
    plan_workout(db, date(2026, 12, 31), true).await;
    plan_workout(db, first_day, true).await;
    plan_workout(db, date(2027, 1, 4), false).await;
    plan_workout(db, date(2027, 1, 7), true).await;
    plan_workout(db, second_day, true).await;

    Model::record(db, first_day, &entry).await.unwrap();
    assert!(matches!(
        Model::record(db, first_day + Days::new(6), &entry).await,
        Err(ModelError::EntityAlreadyExists)
    ));
    Model::record(db, second_day, &entry).await.unwrap();

    let saved = Model::list_oldest_first(db).await.unwrap();
    let saved: Vec<_> = saved
        .iter()
        .map(|check_in| (check_in.recorded_on, check_in.workouts_reported))
        .collect();
    assert_eq!(saved, [(first_day, 1), (second_day, 2)]);
}
