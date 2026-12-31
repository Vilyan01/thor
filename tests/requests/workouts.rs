use loco_rs::{app::AppContext, testing::prelude::*, TestServer};
use sea_orm::EntityTrait;
use serial_test::serial;
use thor::{
    app::App,
    models::{
        users,
        workouts::{Entity, Model, Status},
    },
};

use super::prepare_data;
use crate::ai::scripted::Scripted;

const EMAIL: &str = "test@loco.com";
const TURBO_ACCEPT: &str = "text/vnd.turbo-stream.html, text/html, application/xhtml+xml";

async fn sign_in_owner(request: &mut TestServer, ctx: &AppContext) {
    prepare_data::create_owner(ctx, "loco", EMAIL, "1234").await;
    let user = users::Model::find_by_email(&ctx.db, EMAIL).await.unwrap();
    sign_in(request, ctx, user.pid.to_string()).await.unwrap();
}

/// The only workout in the database.
async fn only_workout(ctx: &AppContext) -> Model {
    let mut workouts = Entity::find().all(&ctx.db).await.unwrap();
    assert_eq!(workouts.len(), 1);
    workouts.remove(0)
}

fn report_body(amounts: [&str; 4]) -> String {
    let amounts: String = amounts.map(|amount| format!("amounts={amount}&")).concat();
    format!("{amounts}notes=felt+fine")
}

macro_rules! post_report {
    ($request:expr, $id:expr, $accept:expr, $amounts:expr) => {
        $request
            .post(&format!("/workouts/{}/report", $id))
            .add_header("accept", $accept)
            .text(report_body($amounts))
            .content_type("application/x-www-form-urlencoded")
            .await
    };
}

// Never GET the stream signed in here: it does not end.
#[tokio::test]
#[serial]
async fn signed_out_requests_do_nothing() {
    request::<App, _, _>(|request, ctx| async move {
        let res = request.post("/workouts").await;
        assert_ne!(res.status_code(), 200);
        assert!(Entity::find().all(&ctx.db).await.unwrap().is_empty());

        let res = request
            .get("/workouts/stream")
            .add_header("accept", "text/event-stream")
            .await;
        assert_eq!(res.status_code(), 401);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn generates_one_workout_per_day() {
    request::<App, _, _>(|mut request, ctx| async move {
        sign_in_owner(&mut request, &ctx).await;

        for _ in 0..2 {
            let res = request
                .post("/workouts")
                .add_header("accept", TURBO_ACCEPT)
                .await;

            assert_eq!(res.status_code(), 200);
            let content_type = res.header("content-type");
            assert!(
                content_type
                    .to_str()
                    .unwrap()
                    .starts_with("text/vnd.turbo-stream.html"),
                "got: {content_type:?}"
            );
            let body = res.text();
            for expected in [
                r#"<turbo-stream action="replace" target="workout-panel">"#,
                "Stub full-body starter",
                r#"name="amounts""#,
            ] {
                assert!(body.contains(expected), "no {expected} in: {body}");
            }
            assert!(!body.contains("Generate workout"), "got: {body}");
            assert_eq!(only_workout(&ctx).await.status(), Status::Ready);
        }

        let res = request.post("/workouts").await;
        assert_eq!(res.status_code(), 303);
        assert_eq!(res.header("location"), "/");
    })
    .await;
}

#[tokio::test]
#[serial]
async fn reviews_a_submitted_report() {
    request::<App, _, _>(|mut request, ctx| async move {
        sign_in_owner(&mut request, &ctx).await;
        request.post("/workouts").await;
        let id = only_workout(&ctx).await.id;

        let res = post_report!(request, id, TURBO_ACCEPT, ["10", "10", "8", "10"]);

        assert_eq!(res.status_code(), 200);
        let body = res.text();
        assert!(body.contains("Stub review: solid work."), "got: {body}");
        assert!(
            !body.contains(r#"<form id="workout-report-form""#),
            "got: {body}"
        );
        let workout = only_workout(&ctx).await;
        assert_eq!(workout.status(), Status::Reviewed);
        let report = workout.report().unwrap();
        assert_eq!(report.sets, [vec![10, 10, 8], vec![10]]);
        assert_eq!(report.notes.as_deref(), Some("felt fine"));

        // A second submit does not overwrite the report.
        let res = post_report!(request, id, TURBO_ACCEPT, ["1", "1", "1", "1"]);
        assert_eq!(res.status_code(), 200);
        assert_eq!(only_workout(&ctx).await.report(), Some(report));

        let res = post_report!(request, id + 1, TURBO_ACCEPT, ["1", "1", "1", "1"]);
        assert_eq!(res.status_code(), 404);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn rejects_an_incomplete_report_and_keeps_the_input() {
    request::<App, _, _>(|mut request, ctx| async move {
        sign_in_owner(&mut request, &ctx).await;
        request.post("/workouts").await;
        let id = only_workout(&ctx).await.id;

        for (accept, is_page) in [(TURBO_ACCEPT, false), ("text/html", true)] {
            let res = post_report!(request, id, accept, ["10", "", "8", "10"]);

            assert_eq!(res.status_code(), 422);
            let body = res.text();
            assert_eq!(body.contains("<!doctype html>"), is_page, "got: {body}");
            assert_eq!(body.matches(r#"aria-invalid="true""#).count(), 1);
            for expected in [
                r#"id="workout-report-error""#,
                r#"value="10""#,
                r#"value="8""#,
                "felt fine",
            ] {
                assert!(body.contains(expected), "no {expected} in: {body}");
            }
            assert_eq!(only_workout(&ctx).await.status(), Status::Ready);
        }
    })
    .await;
}

#[tokio::test]
#[serial]
async fn retries_a_failed_review() {
    request::<App, _, _>(|mut request, ctx| async move {
        sign_in_owner(&mut request, &ctx).await;
        request.post("/workouts").await;
        let id = only_workout(&ctx).await.id;
        let stub = thor::ai::Gateway::from_context(&ctx).unwrap();
        Scripted::install(&ctx, Vec::new());

        let res = post_report!(request, id, TURBO_ACCEPT, ["10", "10", "8", "10"]);
        assert_eq!(res.status_code(), 200);
        let retry = format!(r#"<form action="/workouts/{id}/review" method="post">"#);
        assert!(res.text().contains(&retry), "got: {}", res.text());

        ctx.shared_store.insert(stub);
        let res = request
            .post(&format!("/workouts/{id}/review"))
            .add_header("accept", TURBO_ACCEPT)
            .await;
        assert_eq!(res.status_code(), 200);
        assert!(res.text().contains("Stub review"), "got: {}", res.text());
        assert_eq!(only_workout(&ctx).await.status(), Status::Reviewed);
    })
    .await;
}
