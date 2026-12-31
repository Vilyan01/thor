use loco_rs::testing::prelude::*;
use serial_test::serial;
use thor::{app::App, models::users};

use super::prepare_data;

const EMAIL: &str = "test@loco.com";
const PASSWORD: &str = "1234";
const TURBO_ACCEPT: &str = "text/vnd.turbo-stream.html, text/html, application/xhtml+xml";

fn credentials(password: &str) -> serde_json::Value {
    serde_json::json!({ "email": EMAIL, "password": password })
}

#[tokio::test]
#[serial]
async fn can_render_sign_in_page() {
    request::<App, _, _>(|request, _ctx| async move {
        let res = request.get("/login").await;

        assert_eq!(res.status_code(), 200);
        let body = res.text();
        assert!(body.contains(r#"id="sign-in-form""#), "got: {body}");
        assert!(body.contains("Pick up where you left off."), "got: {body}");
        assert!(!body.contains(r#"id="sign-in-error""#), "got: {body}");
    })
    .await;
}

#[tokio::test]
#[serial]
async fn can_sign_in() {
    request::<App, _, _>(|request, ctx| async move {
        prepare_data::create_owner(&ctx, "loco", EMAIL, PASSWORD).await;

        let res = request.post("/login").form(&credentials(PASSWORD)).await;

        assert_eq!(res.status_code(), 303);
        assert_eq!(res.header("location"), "/");
        assert!(res.maybe_cookie("loco_session").is_some());
    })
    .await;
}

#[tokio::test]
#[serial]
async fn rejects_wrong_password_with_the_page() {
    request::<App, _, _>(|request, ctx| async move {
        prepare_data::create_owner(&ctx, "loco", EMAIL, PASSWORD).await;

        let res = request.post("/login").form(&credentials("nope")).await;

        assert_eq!(res.status_code(), 422);
        assert!(res.maybe_cookie("loco_session").is_none());
        let body = res.text();
        assert!(body.contains("<!doctype html>"), "got: {body}");
        assert!(body.contains(r#"id="sign-in-error""#), "got: {body}");
        assert!(body.contains(r#"value="test@loco.com""#), "got: {body}");
    })
    .await;
}

#[tokio::test]
#[serial]
async fn rejects_wrong_password_with_a_turbo_stream() {
    request::<App, _, _>(|request, ctx| async move {
        prepare_data::create_owner(&ctx, "loco", EMAIL, PASSWORD).await;

        let res = request
            .post("/login")
            .add_header("accept", TURBO_ACCEPT)
            .form(&credentials("nope"))
            .await;

        assert_eq!(res.status_code(), 422);
        let content_type = res.header("content-type");
        assert!(
            content_type
                .to_str()
                .unwrap()
                .starts_with("text/vnd.turbo-stream.html"),
            "got: {content_type:?}"
        );
        let body = res.text();
        assert!(
            body.contains(r#"<turbo-stream action="replace" target="sign-in-form">"#),
            "got: {body}"
        );
        assert!(body.contains(r#"id="sign-in-error""#), "got: {body}");
        assert!(!body.contains("<!doctype html>"), "got: {body}");
    })
    .await;
}

#[tokio::test]
#[serial]
async fn signed_in_user_skips_the_sign_in_page() {
    request::<App, _, _>(|mut request, ctx| async move {
        prepare_data::create_owner(&ctx, "loco", EMAIL, PASSWORD).await;
        let user = users::Model::find_by_email(&ctx.db, EMAIL).await.unwrap();
        sign_in(&mut request, &ctx, user.pid.to_string())
            .await
            .unwrap();

        let res = request.get("/login").await;

        assert_eq!(res.status_code(), 303);
        assert_eq!(res.header("location"), "/");
    })
    .await;
}

#[tokio::test]
#[serial]
async fn can_sign_out() {
    request::<App, _, _>(|mut request, ctx| async move {
        prepare_data::create_owner(&ctx, "loco", EMAIL, PASSWORD).await;
        let user = users::Model::find_by_email(&ctx.db, EMAIL).await.unwrap();
        sign_in(&mut request, &ctx, user.pid.to_string())
            .await
            .unwrap();

        let res = request.post("/logout").await;

        assert_eq!(res.status_code(), 303);
        assert_eq!(res.header("location"), "/login");
    })
    .await;
}
