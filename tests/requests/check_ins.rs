use chrono::{Days, NaiveDate};
use loco_rs::{app::AppContext, testing::prelude::*, TestServer};
use serial_test::serial;
use thor::{
    app::App,
    data::settings::Settings,
    models::{
        check_ins::{Entry, Model, Sex},
        users,
    },
};

use super::prepare_data;

const EMAIL: &str = "test@loco.com";
const TURBO_ACCEPT: &str = "text/vnd.turbo-stream.html, text/html, application/xhtml+xml";
const BANNER_LINK: &str = r#"href="/check-ins/new""#;
const VALID: &str = "weight_lb=220.0&waist_in=42&sleep_hours=6.5&energy=3&soreness=2&hunger=4\
    &notes=knees+ache&height_ft=5&height_in=10&sex=male&born_on=1990-06-15";

async fn sign_in_owner(request: &mut TestServer, ctx: &AppContext) {
    prepare_data::create_owner(ctx, "loco", EMAIL, "1234").await;
    let user = users::Model::find_by_email(&ctx.db, EMAIL).await.unwrap();
    sign_in(request, ctx, user.pid.to_string()).await.unwrap();
}

async fn count(ctx: &AppContext) -> usize {
    Model::list_oldest_first(&ctx.db).await.unwrap().len()
}

async fn record_days_ago(ctx: &AppContext, days: u64) {
    let today = Settings::from_config(&ctx.config).unwrap().today().unwrap();
    let entry = Entry {
        sex: Sex::Male,
        born_on: NaiveDate::from_ymd_opt(1990, 6, 15).unwrap(),
        height_in: 70,
        weight_lb: 220.0,
        waist_in: None,
        sleep_hours: 6.5,
        energy: 3,
        soreness: 2,
        hunger: 4,
        notes: None,
    };
    Model::record(&ctx.db, today - Days::new(days), &entry)
        .await
        .unwrap();
}

macro_rules! post_check_in {
    ($request:expr, $accept:expr, $body:expr) => {
        $request
            .post("/check-ins")
            .add_header("accept", $accept)
            .text($body)
            .content_type("application/x-www-form-urlencoded")
            .await
    };
}

#[tokio::test]
#[serial]
async fn signed_out_requests_do_nothing() {
    request::<App, _, _>(|request, ctx| async move {
        let res = request
            .get("/check-ins/new")
            .add_header("accept", "text/html")
            .await;
        assert_eq!(res.status_code(), 303);
        let location = res.header("location");
        assert!(
            location.to_str().unwrap().starts_with("/login"),
            "got: {location:?}"
        );

        post_check_in!(request, "text/html", VALID);
        assert_eq!(count(&ctx).await, 0);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn saves_the_first_check_in_once() {
    request::<App, _, _>(|mut request, ctx| async move {
        sign_in_owner(&mut request, &ctx).await;

        let home = request.get("/").await.text();
        assert!(home.contains(BANNER_LINK), "got: {home}");
        assert!(!home.contains(r#"id="check-in-summary""#), "got: {home}");
        let res = request.get("/check-ins/new").await;
        assert_eq!(res.status_code(), 200);
        assert!(res.text().contains(r#"id="check-in-form""#));

        let res = post_check_in!(request, TURBO_ACCEPT, VALID);
        assert_eq!(res.status_code(), 303);
        assert_eq!(res.header("location"), "/");
        assert_eq!(count(&ctx).await, 1);

        let home = request.get("/").await.text();
        assert!(!home.contains(BANNER_LINK), "got: {home}");
        for expected in ["220.0 lb", "31.6"] {
            assert!(home.contains(expected), "no {expected} in: {home}");
        }
        let res = request.get("/check-ins/new").await;
        assert_eq!(res.status_code(), 303);
        assert_eq!(res.header("location"), "/");

        let res = post_check_in!(request, TURBO_ACCEPT, VALID);
        assert_eq!(res.status_code(), 303);
        assert_eq!(count(&ctx).await, 1);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn rejects_invalid_numbers_and_keeps_the_input() {
    request::<App, _, _>(|mut request, ctx| async move {
        sign_in_owner(&mut request, &ctx).await;
        let invalid = VALID
            .replace("weight_lb=220.0", "weight_lb=abc")
            .replace("energy=3", "energy=9");

        for (accept, is_page) in [(TURBO_ACCEPT, false), ("text/html", true)] {
            let res = post_check_in!(request, accept, invalid.clone());

            assert_eq!(res.status_code(), 422);
            let body = res.text();
            assert_eq!(body.contains("<!doctype html>"), is_page, "got: {body}");
            assert_eq!(
                body.starts_with(r#"<turbo-stream action="replace" target="check-in-form">"#),
                !is_page,
                "got: {body}"
            );
            assert_eq!(body.matches(r#"aria-invalid="true""#).count(), 2);
            for expected in [
                r#"id="check-in-error""#,
                r#"value="abc""#,
                r#"value="9""#,
                r#"value="42""#,
                r#"value="6.5""#,
                r#"value="10""#,
                r#"value="male" selected"#,
                r#"value="1990-06-15""#,
                "knees ache",
            ] {
                assert!(body.contains(expected), "no {expected} in: {body}");
            }
            assert_eq!(count(&ctx).await, 0);
        }
    })
    .await;
}

#[tokio::test]
#[serial]
async fn asks_again_a_week_later_with_the_profile_filled_in() {
    request::<App, _, _>(|mut request, ctx| async move {
        sign_in_owner(&mut request, &ctx).await;
        record_days_ago(&ctx, 7).await;

        let home = request.get("/").await.text();
        for expected in [BANNER_LINK, "A week has passed", r#"id="check-in-summary""#] {
            assert!(home.contains(expected), "no {expected} in: {home}");
        }
        let form = request.get("/check-ins/new").await.text();
        for expected in [
            r#"value="5""#,
            r#"value="10""#,
            r#"value="male" selected"#,
            r#"value="1990-06-15""#,
        ] {
            assert!(form.contains(expected), "no {expected} in: {form}");
        }
        assert!(!form.contains("220"), "got: {form}");
    })
    .await;
}

#[tokio::test]
#[serial]
async fn does_not_ask_within_the_week() {
    request::<App, _, _>(|mut request, ctx| async move {
        sign_in_owner(&mut request, &ctx).await;
        record_days_ago(&ctx, 6).await;

        let home = request.get("/").await.text();
        assert!(!home.contains(BANNER_LINK), "got: {home}");
    })
    .await;
}
