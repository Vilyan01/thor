use loco_rs::testing::prelude::*;
use sea_orm::{EntityTrait, QueryOrder};
use serial_test::serial;
use thor::{
    app::App,
    models::foods::{read_fdc, Column, Draft, Entity, Model, Portion},
};

const FDC: &str = include_str!("../fixtures/fdc_foods.json");

fn portion(label: &str, grams: f64) -> Portion {
    Portion {
        label: label.to_string(),
        grams,
    }
}

#[test]
fn read_fdc_keeps_foods_with_complete_macros() {
    let (drafts, skipped) = read_fdc(FDC.as_bytes()).unwrap();

    assert_eq!(skipped, 1);
    assert_eq!(
        drafts,
        [
            Draft {
                fdc_id: 170_000,
                data_type: "SR Legacy".to_string(),
                description: "Onions, raw".to_string(),
                category: Some("Vegetables and Vegetable Products".to_string()),
                kcal: 40.0,
                protein_g: 1.1,
                fat_g: 0.1,
                carbs_g: 9.34,
                fiber_g: Some(1.7),
                sugar_g: Some(4.24),
                sodium_mg: Some(4.0),
                portions: vec![portion("1 cup, chopped", 160.0)],
            },
            // Energy and fat come from the fallback nutrients.
            Draft {
                fdc_id: 321_358,
                data_type: "Foundation".to_string(),
                description: "Hummus, commercial".to_string(),
                category: None,
                kcal: 229.0,
                protein_g: 7.35,
                fat_g: 17.1,
                carbs_g: 14.9,
                fiber_g: None,
                sugar_g: None,
                sodium_mg: None,
                portions: vec![portion("2 tablespoon", 33.9)],
            },
        ]
    );
}

#[test]
fn read_fdc_rejects_other_files() {
    assert!(read_fdc(&b"<html>"[..]).is_err());
    assert!(read_fdc(&FDC.as_bytes()[..FDC.len() / 2]).is_err());
}

#[tokio::test]
#[serial]
async fn upsert_all_updates_stored_foods() {
    let boot = boot_test::<App>().await.unwrap();
    let db = &boot.app_context.db;
    let (mut drafts, _) = read_fdc(FDC.as_bytes()).unwrap();

    Model::upsert_all(db, &drafts).await.unwrap();
    let before = all(db).await;
    drafts[0].kcal = 41.5;
    Model::upsert_all(db, &drafts).await.unwrap();
    let after = all(db).await;

    assert_eq!(after.len(), 2);
    assert_eq!(after[0].id, before[0].id);
    assert!((after[0].kcal - 41.5).abs() < f64::EPSILON);
    assert!(after[0].updated_at > before[0].updated_at);
    assert_eq!(after[0].portions(), [portion("1 cup, chopped", 160.0)]);
}

async fn all(db: &sea_orm::DatabaseConnection) -> Vec<Model> {
    Entity::find()
        .order_by_asc(Column::FdcId)
        .all(db)
        .await
        .unwrap()
}
