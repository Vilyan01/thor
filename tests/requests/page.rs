use loco_rs::testing::prelude::*;
use serial_test::serial;
use thor::{app::App, models::users};

use super::prepare_data;

/// A signed-out browser is sent to the sign-in page.
#[tokio::test]
#[serial]
async fn redirects_signed_out_browsers_to_sign_in() {
    request::<App, _, _>(|request, _ctx| async move {
        let res = request.get("/").add_header("accept", "text/html").await;

        assert_eq!(res.status_code(), 303);
        let location = res.header("location");
        assert!(
            location.to_str().unwrap().starts_with("/login"),
            "got: {location:?}"
        );
    })
    .await;
}

/// The whole server-side path for a signed-in user: session, route,
/// `ViewEngine`, Tera lookup, layout and i18n.
#[tokio::test]
#[serial]
async fn shows_home_when_signed_in() {
    request::<App, _, _>(|mut request, ctx| async move {
        prepare_data::create_owner(&ctx, "loco", "test@loco.com", "1234").await;
        let user = users::Model::find_by_email(&ctx.db, "test@loco.com")
            .await
            .unwrap();
        sign_in(&mut request, &ctx, user.pid.to_string())
            .await
            .unwrap();

        let res = request.get("/").await;

        assert_eq!(res.status_code(), 200);
        assert!(
            res.text().contains("Signed in as loco"),
            "expected the rendered view, got: {}",
            res.text()
        );
        for expected in [
            "Generate workout",
            r#"<turbo-stream-source src="/workouts/stream">"#,
        ] {
            assert!(res.text().contains(expected), "no {expected}");
        }

        request.post("/workouts").await;
        let body = request.get("/").await.text();
        assert!(body.contains("Finish workout"), "got: {body}");
        assert!(!body.contains("Generate workout"), "got: {body}");
    })
    .await;
}
