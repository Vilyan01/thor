use loco_rs::{app::AppContext, boot::run_task, task, testing::prelude::*};
use serial_test::serial;
use thor::{
    ai::embeddings::Embedder,
    app::App,
    models::{embeddings::Embeddable, foods, recipes},
};

const RECIPE: &str = include_str!("../fixtures/recipe_plain.html");

fn food(fdc_id: i64, description: &str) -> foods::Draft {
    foods::Draft {
        fdc_id,
        data_type: "SR Legacy".to_string(),
        description: description.to_string(),
        category: None,
        kcal: 100.0,
        protein_g: 10.0,
        fat_g: 1.0,
        carbs_g: 1.0,
        fiber_g: None,
        sugar_g: None,
        sodium_mg: None,
        portions: Vec::new(),
    }
}

async fn backfill(ctx: &AppContext) {
    run_task::<App>(
        ctx,
        Some(&"embeddings:backfill".to_string()),
        &task::Vars::default(),
    )
    .await
    .unwrap();
}

#[tokio::test]
#[serial]
async fn embeds_every_row_for_search() {
    let boot = boot_test::<App>().await.unwrap();
    let ctx = &boot.app_context;
    let db = &ctx.db;
    let drafts = [food(1, "Bread, white"), food(2, "Chicken, breast, raw")];
    foods::Model::upsert_all(db, &drafts).await.unwrap();
    let recipe =
        recipes::Draft::from_html(RECIPE, "test", "https://example.com", None, &[]).unwrap();
    recipes::Model::create(db, &recipe).await.unwrap();

    backfill(ctx).await;

    let query = Embedder::from_context(ctx)
        .unwrap()
        .embed(&["chicken breast".to_string()])
        .await
        .unwrap()
        .remove(0);
    let nearest = || async {
        foods::Model::nearest(db, "stub", &query, 1)
            .await
            .unwrap()
            .into_iter()
            .map(|food| food.description)
            .collect::<Vec<_>>()
    };
    assert_eq!(nearest().await, ["Chicken, breast, raw"]);
    let found = recipes::Model::nearest(db, "stub", &query, 5)
        .await
        .unwrap();
    assert_eq!(found.len(), 1);

    // Vectors of another model are neither searched nor counted as done.
    assert!(foods::Model::nearest(db, "other", &query, 1)
        .await
        .unwrap()
        .is_empty());
    let stale = foods::Model::without_embedding(db, "other", 10).await;
    assert_eq!(stale.unwrap().len(), 2);

    backfill(ctx).await;

    assert_eq!(nearest().await, ["Chicken, breast, raw"]);
    let missing = foods::Model::without_embedding(db, "stub", 10).await;
    assert!(missing.unwrap().is_empty());
}
