use std::{borrow::Cow, collections::HashSet, sync::LazyLock};

use loco_rs::prelude::*;
use regex::{Captures, Regex};
use serde::Deserialize;
use serde_json::{json, Value};

pub use super::_entities::recipes::{ActiveModel, Column, Entity, Model};
use super::embeddings::Embeddable;
pub type Recipes = Entity;

/// Most calories per serving to believe. Some sites publish the numbers of a
/// whole batch, or of fat that is drained off, as one serving.
pub const MAX_KCAL: f64 = 1200.0;

/// Keeps the text below the input limit of embedding models.
const EMBEDDING_CHARS: usize = 6000;

#[async_trait::async_trait]
impl ActiveModelBehavior for ActiveModel {
    async fn before_save<C>(self, _db: &C, insert: bool) -> std::result::Result<Self, DbErr>
    where
        C: ConnectionTrait,
    {
        if !insert && self.updated_at.is_unchanged() {
            let mut this = self;
            this.updated_at = sea_orm::ActiveValue::Set(chrono::Utc::now().into());
            Ok(this)
        } else {
            Ok(self)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    SlowCooker,
    OnePot,
}

impl Method {
    /// Value stored in `recipes.method`.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::SlowCooker => "slow_cooker",
            Self::OnePot => "one_pot",
        }
    }

    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        [Self::SlowCooker, Self::OnePot]
            .into_iter()
            .find(|method| method.key() == key)
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::SlowCooker => "slow cooker",
            Self::OnePot => "one pot",
        }
    }

    /// `head` is the title, keywords and category; `steps` the instructions.
    fn detect(head: &str, steps: &str) -> Option<Self> {
        if SLOW_COOKER.is_match(head) || SLOW_COOKER.is_match(steps) {
            return Some(Self::SlowCooker);
        }
        if ONE_POT.is_match(head) {
            return Some(Self::OnePot);
        }
        // One kind of vessel in all the steps means one thing to wash.
        let mut used = VESSELS
            .iter()
            .filter(|(vessel, _)| vessel.is_match(steps))
            .map(|(_, one_pot)| *one_pot);
        match (used.next(), used.next()) {
            (Some(true), None) => Some(Self::OnePot),
            _ => None,
        }
    }
}

/// Why a page was not imported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skip {
    NoRecipe,
    Category,
    Method,
    Nutrition,
    Calories,
    Servings,
    Incomplete,
}

impl Skip {
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::NoRecipe => "no_recipe_data",
            Self::Category => "category",
            Self::Method => "method",
            Self::Nutrition => "nutrition",
            Self::Calories => "calories",
            Self::Servings => "servings",
            Self::Incomplete => "incomplete",
        }
    }
}

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("the pattern is valid")
}

static JSON_LD: LazyLock<Regex> = LazyLock::new(|| {
    regex(r#"(?is)<script[^>]*type\s*=\s*["']application/ld\+json["'][^>]*>(.*?)</script>"#)
});
static SLOW_COOKER: LazyLock<Regex> = LazyLock::new(|| regex(r"(?i)slow[ -]cooker|crock[ -]?pot"));
static ONE_POT: LazyLock<Regex> =
    LazyLock::new(|| regex(r"(?i)one[ -](pot|pan|dish|skillet)|sheet[ -]pan|skillet"));
/// Kinds of cooking vessel, and whether one alone makes a one-pot dinner.
static VESSELS: LazyLock<[(Regex, bool); 7]> = LazyLock::new(|| {
    [
        (r"skillet|frying pan|fry pan|saut[eé] pan", true),
        (r"\bwok\b", true),
        (
            r"\b(stock ?pot|soup pot|sauce ?pan|dutch oven|pot)\b",
            true,
        ),
        (
            r"baking (dish|pan|sheet)|casserole dish|sheet pan|cookie sheet|roasting pan|loaf pan|muffin (tin|pan)|pie (plate|pan)",
            true,
        ),
        (r"\bgrill\b", false),
        (r"microwave", false),
        (r"blender|food processor", false),
    ]
    .map(|(pattern, one_pot)| (regex(&format!("(?i){pattern}")), one_pot))
});
/// Accepts a thousands separator: `1,045 mg`.
static NUMBER: LazyLock<Regex> = LazyLock::new(|| regex(r"\d[\d,]*(\.\d+)?"));
static INTEGER: LazyLock<Regex> = LazyLock::new(|| regex(r"\d+"));
/// Budget Bytes ends each ingredient with its price, often with a footnote:
/// `($0.45)`, `($0.04**)`, `($6.25, see notes)`.
static PRICE: LazyLock<Regex> = LazyLock::new(|| regex(r"\s*\(\$\d[^()]*\)\s*$"));
static DURATION: LazyLock<Regex> =
    LazyLock::new(|| regex(r"^P(?:(\d+)D)?T?(?:(\d+)H)?(?:(\d+)M)?"));
static ENTITY: LazyLock<Regex> =
    LazyLock::new(|| regex(r"&(?:#(\d+)|#[xX]([0-9a-fA-F]+)|(amp|quot|apos|lt|gt|nbsp));"));

/// A recipe that is not stored yet. Amounts are per serving.
#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
    pub source: String,
    pub url: String,
    pub title: String,
    pub description: Option<String>,
    pub method: Method,
    pub category: Option<String>,
    pub servings: i64,
    pub total_minutes: Option<i64>,
    pub ingredients: Vec<String>,
    pub instructions: Vec<String>,
    pub kcal: f64,
    pub protein_g: f64,
    pub fat_g: f64,
    pub carbs_g: f64,
    pub fiber_g: Option<f64>,
    pub sugar_g: Option<f64>,
    pub sodium_mg: Option<f64>,
}

impl Draft {
    /// Reads the schema.org `Recipe` that a page publishes as JSON-LD. Without
    /// a `method`, it is derived from the text. A non-empty `categories` lists
    /// the only ones to accept.
    ///
    /// # Errors
    ///
    /// The first reason not to import the page
    pub fn from_html(
        html: &str,
        source: &str,
        url: &str,
        method: Option<Method>,
        categories: &[String],
    ) -> std::result::Result<Self, Skip> {
        let recipe = find_recipe(html).ok_or(Skip::NoRecipe)?;

        let category = strings(&recipe["recipeCategory"]).next().map(clean);
        if !categories.is_empty()
            && !category.as_ref().is_some_and(|category| {
                categories
                    .iter()
                    .any(|accepted| accepted.to_lowercase() == category.to_lowercase())
            })
        {
            return Err(Skip::Category);
        }

        let title = strings(&recipe["name"])
            .next()
            .map_or_else(String::new, clean);
        let mut instructions = Vec::new();
        collect_steps(&recipe["recipeInstructions"], &mut instructions);
        let method = method
            .or_else(|| {
                let mut head = vec![title.as_str()];
                head.extend(strings(&recipe["keywords"]));
                head.extend(category.as_deref());
                Method::detect(&head.join("\n"), &instructions.join("\n"))
            })
            .ok_or(Skip::Method)?;

        let nutrition = |field: &str| first_number(&recipe["nutrition"][field]);
        let kcal = nutrition("calories").ok_or(Skip::Nutrition)?;
        let protein_g = nutrition("proteinContent").ok_or(Skip::Nutrition)?;
        let fat_g = nutrition("fatContent").ok_or(Skip::Nutrition)?;
        let carbs_g = nutrition("carbohydrateContent").ok_or(Skip::Nutrition)?;
        if kcal > MAX_KCAL {
            return Err(Skip::Calories);
        }

        let servings = servings(&recipe["recipeYield"]).ok_or(Skip::Servings)?;
        let description = strings(&recipe["description"])
            .next()
            .map(clean)
            .filter(|description| !description.is_empty());

        let ingredients: Vec<String> = strings(&recipe["recipeIngredient"])
            .map(|ingredient| clean(&PRICE.replace(ingredient, "")))
            .filter(|ingredient| !ingredient.is_empty())
            .collect();
        if title.is_empty() || ingredients.is_empty() || instructions.is_empty() {
            return Err(Skip::Incomplete);
        }

        Ok(Self {
            source: source.to_owned(),
            url: url.to_owned(),
            title,
            description,
            method,
            category,
            servings,
            total_minutes: total_minutes(&recipe),
            ingredients,
            instructions,
            kcal,
            protein_g,
            fat_g,
            carbs_g,
            fiber_g: nutrition("fiberContent"),
            sugar_g: nutrition("sugarContent"),
            sodium_mg: nutrition("sodiumContent"),
        })
    }
}

fn find_recipe(html: &str) -> Option<Value> {
    JSON_LD
        .captures_iter(html)
        .find_map(|block| match serde_json::from_str(&block[1]).ok()? {
            Value::Array(items) => items.into_iter().find_map(recipe_in),
            value => recipe_in(value),
        })
}

/// The value itself, or the recipe in its `@graph`.
fn recipe_in(mut value: Value) -> Option<Value> {
    if strings(&value["@type"]).any(|kind| kind == "Recipe") {
        return Some(value);
    }
    match value.get_mut("@graph")?.take() {
        Value::Array(items) => items.into_iter().find_map(recipe_in),
        _ => None,
    }
}

/// The value if it is a string, or the strings in it if it is an array.
fn strings(value: &Value) -> impl Iterator<Item = &str> {
    values(value).iter().filter_map(Value::as_str)
}

fn values(value: &Value) -> &[Value] {
    match value {
        Value::Array(items) => items,
        value => std::slice::from_ref(value),
    }
}

/// Flattens plain text, `HowToStep` and `HowToSection` into lines.
fn collect_steps(value: &Value, steps: &mut Vec<String>) {
    match value {
        Value::String(text) => {
            steps.extend(text.lines().map(clean).filter(|step| !step.is_empty()));
        }
        Value::Array(items) => {
            for item in items {
                collect_steps(item, steps);
            }
        }
        Value::Object(step) => {
            if let Some(value) = step.get("itemListElement").or_else(|| step.get("text")) {
                collect_steps(value, steps);
            }
        }
        _ => {}
    }
}

/// A string or a number as text.
fn text(value: &Value) -> Option<Cow<'_, str>> {
    match value {
        Value::String(text) => Some(text.into()),
        Value::Number(number) => Some(number.to_string().into()),
        _ => None,
    }
}

fn first_number(value: &Value) -> Option<f64> {
    let text = text(value)?;
    NUMBER.find(&text)?.as_str().replace(',', "").parse().ok()
}

fn servings(value: &Value) -> Option<i64> {
    values(value).iter().filter_map(text).find_map(|text| {
        INTEGER
            .find_iter(&text)
            .filter_map(|number| number.as_str().parse().ok())
            .find(|servings| *servings >= 1)
    })
}

fn total_minutes(recipe: &Value) -> Option<i64> {
    let minutes = |field: &str| recipe[field].as_str().and_then(duration_minutes);
    minutes("totalTime")
        .filter(|total| *total > 0)
        .or_else(|| {
            Some(minutes("prepTime").unwrap_or_default() + minutes("cookTime").unwrap_or_default())
        })
        .filter(|total| *total > 0)
}

/// Minutes in an ISO 8601 duration such as `PT1H30M`.
fn duration_minutes(duration: &str) -> Option<i64> {
    let parts = DURATION.captures(duration.trim())?;
    let part = |index| {
        parts
            .get(index)
            .and_then(|part| part.as_str().parse::<i32>().ok())
            .map_or(0, i64::from)
    };
    Some((part(1) * 24 + part(2)) * 60 + part(3))
}

/// Decodes HTML entities and trims.
fn clean(text: &str) -> String {
    ENTITY
        .replace_all(text, |entity: &Captures<'_>| {
            let code = match (entity.get(1), entity.get(2)) {
                (Some(decimal), _) => decimal.as_str().parse().ok(),
                (_, Some(hex)) => u32::from_str_radix(hex.as_str(), 16).ok(),
                _ => {
                    return match &entity[3] {
                        "amp" => "&",
                        "quot" => "\"",
                        "apos" => "'",
                        "lt" => "<",
                        "gt" => ">",
                        _ => " ",
                    }
                    .to_owned()
                }
            };
            // An invalid code point stays as it was written.
            code.and_then(char::from_u32)
                .map_or_else(|| entity[0].to_owned(), String::from)
        })
        .trim()
        .to_owned()
}

impl Model {
    /// Lists the URLs stored for one source.
    ///
    /// # Errors
    ///
    /// When the query fails
    pub async fn known_urls(db: &DatabaseConnection, source: &str) -> ModelResult<HashSet<String>> {
        let urls: Vec<String> = Entity::find()
            .select_only()
            .column(Column::Url)
            .filter(Column::Source.eq(source))
            .into_tuple()
            .all(db)
            .await?;
        Ok(urls.into_iter().collect())
    }

    /// Stores a recipe.
    ///
    /// # Errors
    ///
    /// When its URL is already stored or the query fails
    pub async fn create(db: &DatabaseConnection, draft: &Draft) -> ModelResult<Self> {
        Ok(ActiveModel {
            source: ActiveValue::set(draft.source.clone()),
            url: ActiveValue::set(draft.url.clone()),
            title: ActiveValue::set(draft.title.clone()),
            description: ActiveValue::set(draft.description.clone()),
            method: ActiveValue::set(draft.method.key().to_owned()),
            category: ActiveValue::set(draft.category.clone()),
            servings: ActiveValue::set(draft.servings),
            total_minutes: ActiveValue::set(draft.total_minutes),
            ingredients: ActiveValue::set(json!(draft.ingredients)),
            instructions: ActiveValue::set(json!(draft.instructions)),
            kcal: ActiveValue::set(draft.kcal),
            protein_g: ActiveValue::set(draft.protein_g),
            fat_g: ActiveValue::set(draft.fat_g),
            carbs_g: ActiveValue::set(draft.carbs_g),
            fiber_g: ActiveValue::set(draft.fiber_g),
            sugar_g: ActiveValue::set(draft.sugar_g),
            sodium_mg: ActiveValue::set(draft.sodium_mg),
            ..Default::default()
        }
        .insert(db)
        .await?)
    }

    #[must_use]
    pub fn method(&self) -> Option<Method> {
        Method::from_key(&self.method)
    }

    #[must_use]
    pub fn ingredients(&self) -> Vec<String> {
        Vec::deserialize(&self.ingredients).unwrap_or_default()
    }
}

impl Embeddable for Model {
    const TABLE: &'static str = "recipes";
    const EMBEDDINGS: &'static str = "recipe_embeddings";
    const KEY: &'static str = "recipe_id";

    fn id(&self) -> i64 {
        self.id
    }

    fn embedding_text(&self) -> String {
        let mut text = format!("{}.", self.title);
        if let Some(description) = &self.description {
            text.push(' ');
            text.push_str(description);
        }
        if let Some(method) = self.method() {
            text.push_str(" Method: ");
            text.push_str(method.label());
            text.push('.');
        }
        text.push_str(" Ingredients: ");
        text.push_str(&self.ingredients().join("; "));
        if let Some((end, _)) = text.char_indices().nth(EMBEDDING_CHARS) {
            text.truncate(end);
        }
        text
    }
}
