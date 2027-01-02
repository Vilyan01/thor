use loco_rs::testing::prelude::*;
use serial_test::serial;
use thor::{
    app::App,
    models::recipes::{Draft, Method, Model, Skip},
};

const PLAIN: &str = include_str!("../fixtures/recipe_plain.html");
const GRAPH: &str = include_str!("../fixtures/recipe_graph.html");
const URL: &str = "https://example.com/recipe";

fn parse(html: &str) -> Result<Draft, Skip> {
    Draft::from_html(html, "test", URL, None, &[])
}

#[test]
fn from_html_reads_a_top_level_recipe() {
    let draft = parse(PLAIN).unwrap();

    assert_eq!(
        draft,
        Draft {
            source: "test".to_string(),
            url: URL.to_string(),
            title: "Turkey Chili".to_string(),
            description: None,
            method: Method::SlowCooker,
            category: Some("Main dish".to_string()),
            servings: 6,
            total_minutes: None,
            ingredients: vec![
                "1 pound ground turkey".to_string(),
                "2 cans kidney beans".to_string(),
            ],
            instructions: vec![
                "Brown the turkey in a skillet.".to_string(),
                "Move everything to a slow cooker and cook on low for 6 hours.".to_string(),
            ],
            kcal: 310.0,
            protein_g: 27.5,
            fat_g: 9.0,
            carbs_g: 31.0,
            fiber_g: None,
            sugar_g: None,
            sodium_mg: Some(1045.0),
        }
    );
}

#[test]
fn from_html_reads_a_recipe_in_a_graph() {
    let draft = Draft::from_html(GRAPH, "test", URL, Some(Method::OnePot), &[]).unwrap();

    assert_eq!(draft.title, "Mac & Cheese");
    assert_eq!(draft.description.as_deref(), Some("It's a one pot dinner."));
    assert_eq!(draft.method, Method::OnePot);
    assert_eq!(draft.category.as_deref(), Some("Dinner"));
    assert_eq!(draft.servings, 4);
    assert_eq!(draft.total_minutes, Some(210));
    assert_eq!(
        draft.ingredients,
        [
            "8 oz. macaroni",
            "2 cups milk",
            "1 cup cheese",
            "salt (optional)"
        ]
    );
    assert_eq!(
        draft.instructions,
        ["Boil the macaroni in the milk.", "Stir in the cheese."]
    );
}

#[test]
fn from_html_derives_the_method_from_the_vessels() {
    let with_steps = |steps: &str| {
        let html = PLAIN
            .replace("Brown the turkey in a skillet.", steps)
            .replace("Move everything to a slow cooker and cook", "Cook");
        parse(&html).map(|draft| draft.method)
    };

    assert_eq!(with_steps("Simmer in a large pot."), Ok(Method::OnePot));
    assert_eq!(
        with_steps("Simmer in a stock pot, stir the pot."),
        Ok(Method::OnePot)
    );
    assert_eq!(
        with_steps("Brown in a skillet, then fill a baking dish."),
        Err(Skip::Method)
    );
    assert_eq!(with_steps("Cook on the grill."), Err(Skip::Method));
}

#[test]
fn from_html_reports_why_a_page_is_skipped() {
    let skip = |from: &str, to: &str| {
        assert!(PLAIN.contains(from), "{from}");
        parse(&PLAIN.replace(from, to)).unwrap_err()
    };

    assert_eq!(parse("<html></html>"), Err(Skip::NoRecipe));
    assert_eq!(skip(r#""Recipe""#, r#""Article""#), Skip::NoRecipe);
    assert_eq!(
        Draft::from_html(PLAIN, "test", URL, None, &["Dessert".to_string()]),
        Err(Skip::Category)
    );
    assert!(Draft::from_html(PLAIN, "test", URL, None, &["main DISH".to_string()]).is_ok());
    // A skillet and a grill are two vessels.
    assert_eq!(skip("slow cooker", "grill"), Skip::Method);
    assert_eq!(skip("proteinContent", "protein"), Skip::Nutrition);
    assert_eq!(skip("310 calories", "1,201 calories"), Skip::Calories);
    assert!(parse(&PLAIN.replace("310 calories", "1,200 calories")).is_ok());
    assert_eq!(skip("6 servings", "a crowd"), Skip::Servings);
    assert_eq!(skip("recipeIngredient", "ingredients"), Skip::Incomplete);
}

#[test]
fn from_html_adds_up_prep_and_cook_time() {
    let html = PLAIN.replace(
        r#""recipeYield""#,
        r#""prepTime": "PT15M", "cookTime": "P0DT1H30M", "recipeYield""#,
    );

    assert_eq!(parse(&html).unwrap().total_minutes, Some(105));
}

#[tokio::test]
#[serial]
async fn create_stores_each_url_once() {
    let boot = boot_test::<App>().await.unwrap();
    let db = &boot.app_context.db;
    let draft = parse(PLAIN).unwrap();

    let recipe = Model::create(db, &draft).await.unwrap();

    assert_eq!(recipe.method(), Some(Method::SlowCooker));
    assert_eq!(recipe.ingredients(), draft.ingredients);
    assert!(Model::create(db, &draft).await.is_err());
    assert_eq!(
        Model::known_urls(db, "test").await.unwrap(),
        [URL.to_string()].into()
    );
    assert!(Model::known_urls(db, "other").await.unwrap().is_empty());
}
