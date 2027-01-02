use std::{
    fmt,
    io::{BufReader, Read},
};

use loco_rs::prelude::*;
use sea_orm::sea_query::OnConflict;
use serde::{
    de::{DeserializeSeed, IgnoredAny, MapAccess, SeqAccess, Visitor},
    Deserialize, Deserializer, Serialize,
};
use serde_json::json;

pub use super::_entities::foods::{ActiveModel, Column, Entity, Model};
use super::embeddings::Embeddable;
pub type Foods = Entity;

/// Rows per insert, to stay below Postgres' limit of 65,535 parameters.
const CHUNK: usize = 500;

/// `FoodData` Central nutrient ids. The first one a food has is used.
const KCAL: &[u32] = &[1008, 2048, 2047];
const PROTEIN: &[u32] = &[1003];
const FAT: &[u32] = &[1004, 1085];
const CARBS: &[u32] = &[1005];
const FIBER: &[u32] = &[1079];
const SUGAR: &[u32] = &[2000, 1063];
const SODIUM: &[u32] = &[1093];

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

/// A household measure, such as `1 cup, chopped`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Portion {
    pub label: String,
    pub grams: f64,
}

/// A food that is not stored yet. Amounts are per 100 g.
#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
    pub fdc_id: i64,
    pub data_type: String,
    pub description: String,
    pub category: Option<String>,
    pub kcal: f64,
    pub protein_g: f64,
    pub fat_g: f64,
    pub carbs_g: f64,
    pub fiber_g: Option<f64>,
    pub sugar_g: Option<f64>,
    pub sodium_mg: Option<f64>,
    pub portions: Vec<Portion>,
}

impl Draft {
    /// `None` when calories, protein, fat or carbs are missing.
    fn from_fdc(food: FdcFood) -> Option<Self> {
        Some(Self {
            kcal: food.nutrient(KCAL)?,
            protein_g: food.nutrient(PROTEIN)?,
            fat_g: food.nutrient(FAT)?,
            carbs_g: food.nutrient(CARBS)?,
            fiber_g: food.nutrient(FIBER),
            sugar_g: food.nutrient(SUGAR),
            sodium_mg: food.nutrient(SODIUM),
            portions: food
                .food_portions
                .iter()
                .filter_map(FdcPortion::to_portion)
                .collect(),
            fdc_id: food.fdc_id,
            data_type: food.data_type,
            description: food.description,
            category: food.food_category.map(|category| category.description),
        })
    }

    fn to_active_model(&self) -> ActiveModel {
        ActiveModel {
            fdc_id: ActiveValue::set(self.fdc_id),
            data_type: ActiveValue::set(self.data_type.clone()),
            description: ActiveValue::set(self.description.clone()),
            category: ActiveValue::set(self.category.clone()),
            kcal: ActiveValue::set(self.kcal),
            protein_g: ActiveValue::set(self.protein_g),
            fat_g: ActiveValue::set(self.fat_g),
            carbs_g: ActiveValue::set(self.carbs_g),
            fiber_g: ActiveValue::set(self.fiber_g),
            sugar_g: ActiveValue::set(self.sugar_g),
            sodium_mg: ActiveValue::set(self.sodium_mg),
            portions: ActiveValue::set(json!(self.portions)),
            ..Default::default()
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FdcFood {
    fdc_id: i64,
    data_type: String,
    description: String,
    food_category: Option<FdcCategory>,
    food_nutrients: Vec<FdcNutrient>,
    #[serde(default)]
    food_portions: Vec<FdcPortion>,
}

#[derive(Deserialize)]
struct FdcCategory {
    description: String,
}

#[derive(Deserialize)]
struct FdcNutrient {
    nutrient: FdcNutrientId,
    amount: Option<f64>,
}

#[derive(Deserialize)]
struct FdcNutrientId {
    id: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FdcPortion {
    amount: Option<f64>,
    measure_unit: Option<FdcUnit>,
    modifier: Option<String>,
    gram_weight: Option<f64>,
}

#[derive(Deserialize)]
struct FdcUnit {
    name: String,
}

impl FdcFood {
    fn nutrient(&self, ids: &[u32]) -> Option<f64> {
        ids.iter().find_map(|id| {
            self.food_nutrients
                .iter()
                .find(|entry| entry.nutrient.id == *id)?
                .amount
        })
    }
}

impl FdcPortion {
    fn to_portion(&self) -> Option<Portion> {
        let grams = self.gram_weight.filter(|grams| *grams > 0.0)?;
        // `Display` prints 1.0 as `1`.
        let amount = self.amount.map(|amount| amount.to_string());
        let unit = self
            .measure_unit
            .as_ref()
            .map(|unit| unit.name.as_str())
            .filter(|name| *name != "undetermined");
        let modifier = self.modifier.as_deref().filter(|text| !text.is_empty());
        let label: Vec<&str> = [amount.as_deref(), unit, modifier]
            .into_iter()
            .flatten()
            .collect();
        Some(Portion {
            label: label.join(" "),
            grams,
        })
    }
}

#[derive(Default)]
struct Collected {
    drafts: Vec<Draft>,
    skipped: usize,
}

/// The top level: an object with one list of foods per key.
struct FileVisitor<'a>(&'a mut Collected);

impl<'de> Visitor<'de> for FileVisitor<'_> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("an object with a list of foods")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> std::result::Result<(), A::Error> {
        while map.next_key::<IgnoredAny>()?.is_some() {
            map.next_value_seed(FoodList(&mut *self.0))?;
        }
        Ok(())
    }
}

/// Converts foods one at a time, so the file is never in memory as a whole.
struct FoodList<'a>(&'a mut Collected);

impl<'de> DeserializeSeed<'de> for FoodList<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(
        self,
        deserializer: D,
    ) -> std::result::Result<(), D::Error> {
        deserializer.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for FoodList<'_> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a list of foods")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> std::result::Result<(), A::Error> {
        while let Some(food) = seq.next_element::<FdcFood>()? {
            match Draft::from_fdc(food) {
                Some(draft) => self.0.drafts.push(draft),
                None => self.0.skipped += 1,
            }
        }
        Ok(())
    }
}

/// Reads a `FoodData` Central JSON download. Returns the foods with complete
/// macros, and how many were skipped without them.
///
/// # Errors
///
/// When the data is not in the `FoodData` Central format
pub fn read_fdc(reader: impl Read) -> Result<(Vec<Draft>, usize)> {
    let mut collected = Collected::default();
    serde_json::Deserializer::from_reader(BufReader::new(reader))
        .deserialize_map(FileVisitor(&mut collected))
        .or_err("could not read the FoodData Central file")?;
    Ok((collected.drafts, collected.skipped))
}

impl Model {
    /// Inserts the foods, and updates those whose `fdc_id` is already stored.
    /// Returns the number of rows written.
    ///
    /// # Errors
    ///
    /// When a query fails
    pub async fn upsert_all(db: &DatabaseConnection, drafts: &[Draft]) -> ModelResult<u64> {
        let mut written = 0;
        for chunk in drafts.chunks(CHUNK) {
            // `updated_at` is not set, so the proposed row has its default: now.
            let on_conflict = OnConflict::column(Column::FdcId)
                .update_columns([
                    Column::DataType,
                    Column::Description,
                    Column::Category,
                    Column::Kcal,
                    Column::ProteinG,
                    Column::FatG,
                    Column::CarbsG,
                    Column::FiberG,
                    Column::SugarG,
                    Column::SodiumMg,
                    Column::Portions,
                    Column::UpdatedAt,
                ])
                .to_owned();
            written += Entity::insert_many(chunk.iter().map(Draft::to_active_model))
                .on_conflict(on_conflict)
                .exec_without_returning(db)
                .await?;
        }
        Ok(written)
    }

    #[must_use]
    pub fn portions(&self) -> Vec<Portion> {
        Vec::deserialize(&self.portions).unwrap_or_default()
    }
}

impl Embeddable for Model {
    const TABLE: &'static str = "foods";
    const EMBEDDINGS: &'static str = "food_embeddings";
    const KEY: &'static str = "food_id";

    fn id(&self) -> i64 {
        self.id
    }

    fn embedding_text(&self) -> String {
        self.category.as_ref().map_or_else(
            || format!("{}.", self.description),
            |category| format!("{}. Category: {category}.", self.description),
        )
    }
}
