use loco_rs::{app::AppContext, boot::run_task, task, testing::prelude::*, Result};
use serial_test::serial;
use thor::{app::App, models::users};

async fn bootstrap(ctx: &AppContext, email: &str, password: &str) -> Result<()> {
    let vars = task::Vars::from_cli_args(vec![
        ("email".to_string(), email.to_string()),
        ("name".to_string(), "Test User".to_string()),
        ("password".to_string(), password.to_string()),
    ]);
    run_task::<App>(ctx, Some(&"user:bootstrap".to_string()), &vars).await
}

#[tokio::test]
#[serial]
async fn creates_a_verified_account_without_mail() {
    let boot = boot_test::<App>().await.unwrap();
    let ctx = &boot.app_context;

    bootstrap(ctx, "first@example.com", "securepassword")
        .await
        .unwrap();

    let user = users::Model::find_by_email(&ctx.db, "first@example.com")
        .await
        .unwrap();
    assert!(user.email_verified_at.is_some());
    assert!(user.email_verification_token.is_none());
    assert!(user.verify_password("securepassword"));
    assert_eq!(ctx.mailer.as_ref().unwrap().deliveries().count, 0);
}

#[tokio::test]
#[serial]
async fn keeps_the_existing_account() {
    let boot = boot_test::<App>().await.unwrap();
    let ctx = &boot.app_context;

    bootstrap(ctx, "first@example.com", "securepassword")
        .await
        .unwrap();
    bootstrap(ctx, "second@example.com", "otherpassword")
        .await
        .unwrap();

    assert!(users::Model::find_by_email(&ctx.db, "second@example.com")
        .await
        .is_err());
    let user = users::Model::find_by_email(&ctx.db, "first@example.com")
        .await
        .unwrap();
    assert!(user.verify_password("securepassword"));
}

#[tokio::test]
#[serial]
async fn rejects_a_blank_password() {
    let boot = boot_test::<App>().await.unwrap();
    let ctx = &boot.app_context;

    let err = bootstrap(ctx, "first@example.com", "  ").await.unwrap_err();

    assert_eq!(err.to_string(), "password is mandatory");
    assert!(users::Model::find_by_email(&ctx.db, "first@example.com")
        .await
        .is_err());
}
