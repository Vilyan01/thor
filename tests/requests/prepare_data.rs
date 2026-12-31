use axum::http::{HeaderName, HeaderValue};
use loco_rs::{app::AppContext, boot::run_task, task, TestServer};
use thor::{app::App, models::users, views::auth::LoginResponse};

const USER_EMAIL: &str = "test@loco.com";
const USER_PASSWORD: &str = "1234";

pub struct LoggedInUser {
    pub user: users::Model,
    pub token: String,
}

/// Creates the account the way the operator does, welcome mail included.
pub async fn create_owner(ctx: &AppContext, name: &str, email: &str, password: &str) {
    let vars = task::Vars::from_cli_args(vec![
        ("email".to_string(), email.to_string()),
        ("name".to_string(), name.to_string()),
        ("password".to_string(), password.to_string()),
    ]);
    run_task::<App>(ctx, Some(&"user:create".to_string()), &vars)
        .await
        .expect("user:create should create the account");
}

pub async fn init_user_login(request: &TestServer, ctx: &AppContext) -> LoggedInUser {
    create_owner(ctx, "loco", USER_EMAIL, USER_PASSWORD).await;
    let user = users::Model::find_by_email(&ctx.db, USER_EMAIL)
        .await
        .unwrap();

    let verification_token = user
        .email_verification_token
        .expect("user:create should issue an email verification token");
    request
        .get(&format!("/api/auth/verify/{verification_token}"))
        .await
        .assert_status_ok();

    let response = request
        .post("/api/auth/login")
        .json(&serde_json::json!({
            "email": USER_EMAIL,
            "password": USER_PASSWORD
        }))
        .await;

    let login_response: LoginResponse = serde_json::from_str(&response.text()).unwrap();

    LoggedInUser {
        user: users::Model::find_by_email(&ctx.db, USER_EMAIL)
            .await
            .unwrap(),
        token: login_response.token,
    }
}

pub fn auth_header(token: &str) -> (HeaderName, HeaderValue) {
    let auth_header_value = HeaderValue::from_str(&format!("Bearer {token}")).unwrap();

    (HeaderName::from_static("authorization"), auth_header_value)
}
