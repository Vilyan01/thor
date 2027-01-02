use loco_rs::{boot::run_task, task, testing::prelude::*};
use sea_orm::{EntityTrait, PaginatorTrait};
use serial_test::serial;
use thor::{app::App, models::foods};

#[tokio::test]
#[serial]
async fn imports_foods_from_a_file() {
    let boot = boot_test::<App>().await.unwrap();
    let ctx = &boot.app_context;
    let vars = task::Vars::from_cli_args(vec![(
        "file".to_string(),
        "tests/fixtures/fdc_foods.json".to_string(),
    )]);

    run_task::<App>(ctx, Some(&"foods:import".to_string()), &vars)
        .await
        .unwrap();

    assert_eq!(foods::Entity::find().count(&ctx.db).await.unwrap(), 2);
}
