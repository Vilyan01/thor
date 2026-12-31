use loco_rs::testing::prelude::*;
use serial_test::serial;
use thor::{app::App, models::agent_memories::Model};

#[tokio::test]
#[serial]
async fn record_and_list_oldest_first() {
    let boot = boot_test::<App>().await.unwrap();
    let db = &boot.app_context.db;

    Model::record(db, "trainer", "first").await.unwrap();
    Model::record(db, "nutritionist", "second").await.unwrap();

    let notes: Vec<_> = Model::list_oldest_first(db)
        .await
        .unwrap()
        .into_iter()
        .map(|memory| (memory.agent, memory.content))
        .collect();
    assert_eq!(
        notes,
        [
            ("trainer".to_string(), "first".to_string()),
            ("nutritionist".to_string(), "second".to_string()),
        ]
    );
}

#[tokio::test]
#[serial]
async fn rejects_empty_content() {
    let boot = boot_test::<App>().await.unwrap();

    let result = Model::record(&boot.app_context.db, "trainer", "   ").await;

    assert!(result.is_err());
}
