use loco_rs::{app::AppContext, boot::run_task, task, testing::prelude::*, Result};
use serial_test::serial;
use thor::{app::App, models::agent_memories};

async fn ask(ctx: &AppContext, args: &[(&str, &str)]) -> Result<()> {
    let vars = task::Vars::from_cli_args(
        args.iter()
            .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
            .collect(),
    );
    run_task::<App>(ctx, Some(&"agent:ask".to_string()), &vars).await
}

#[tokio::test]
#[serial]
async fn can_ask_agent_and_record_memories() {
    let boot = boot_test::<App>().await.unwrap();
    let ctx = &boot.app_context;

    ask(ctx, &[("agent", "trainer"), ("prompt", "hello")])
        .await
        .unwrap();

    // The notes come from the stub reply in `config/test.yaml`.
    let notes: Vec<_> = agent_memories::Model::list_oldest_first(&ctx.db)
        .await
        .unwrap()
        .into_iter()
        .map(|memory| (memory.agent, memory.content))
        .collect();
    assert_eq!(
        notes,
        [
            ("trainer".to_string(), "stub note one".to_string()),
            ("trainer".to_string(), "stub note two".to_string()),
        ]
    );
}

#[tokio::test]
#[serial]
async fn rejects_unknown_agent() {
    let boot = boot_test::<App>().await.unwrap();
    let ctx = &boot.app_context;

    let err = ask(ctx, &[("agent", "chef"), ("prompt", "hello")])
        .await
        .unwrap_err();

    assert_eq!(
        err.to_string(),
        "unknown agent: use trainer or nutritionist"
    );
    assert!(agent_memories::Model::list_oldest_first(&ctx.db)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
#[serial]
async fn rejects_missing_arguments() {
    let boot = boot_test::<App>().await.unwrap();
    let ctx = &boot.app_context;

    let no_agent = ask(ctx, &[("prompt", "hello")]).await.unwrap_err();
    assert_eq!(
        no_agent.to_string(),
        "agent is mandatory: trainer or nutritionist"
    );

    for args in [
        &[("agent", "trainer")][..],
        &[("agent", "trainer"), ("prompt", "  ")][..],
    ] {
        let err = ask(ctx, args).await.unwrap_err();
        assert_eq!(err.to_string(), "prompt is mandatory");
    }
}
