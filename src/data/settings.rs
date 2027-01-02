//! Typed app settings from the `settings:` block in `config/*.yaml`. The `ai`
//! block has its own type in `src/ai/settings.rs`.

use chrono::{NaiveDate, Utc};
use chrono_tz::Tz;
use loco_rs::{config::Config, Error, Result};
use serde::Deserialize;

use crate::models::recipes::Method;

#[derive(Clone, Deserialize)]
pub struct Settings {
    pub time_zone: String,
}

impl Settings {
    /// Reads `settings` from the app config.
    ///
    /// # Errors
    ///
    /// When a required setting is missing
    pub fn from_config(config: &Config) -> Result<Self> {
        config.settings::<Self>()
    }

    /// The current date in the configured time zone.
    ///
    /// # Errors
    ///
    /// When `time_zone` is not an IANA name
    pub fn today(&self) -> Result<NaiveDate> {
        let zone: Tz = self
            .time_zone
            .parse()
            .map_err(|_| Error::string("settings.time_zone is not an IANA time zone"))?;
        Ok(Utc::now().with_timezone(&zone).date_naive())
    }
}

#[derive(Deserialize)]
struct Root {
    nutrition: NutritionSettings,
}

/// Sources of the `foods:import` and `recipes:import` tasks.
#[derive(Clone, Deserialize)]
pub struct NutritionSettings {
    /// `<product>/<version> (<comment>)`, sent with every request.
    pub user_agent: String,
    pub foods: FoodSettings,
    pub recipes: RecipeSettings,
}

impl NutritionSettings {
    /// Reads `settings.nutrition` from the app config.
    ///
    /// # Errors
    ///
    /// When the block is missing or incomplete
    pub fn from_config(config: &Config) -> Result<Self> {
        Ok(config.settings::<Root>()?.nutrition)
    }
}

#[derive(Clone, Deserialize)]
pub struct FoodSettings {
    /// URLs of `FoodData` Central JSON downloads.
    pub datasets: Vec<String>,
}

#[derive(Clone, Deserialize)]
pub struct RecipeSettings {
    /// Pause before every request.
    pub delay_ms: u64,
    pub max_listing_pages: u32,
    pub sources: Vec<RecipeSource>,
}

/// A recipe site. Its URLs come from a sitemap, from listings, or from both.
#[derive(Clone, Deserialize)]
pub struct RecipeSource {
    /// Value stored in `recipes.source`.
    pub key: String,
    #[serde(default)]
    pub sitemap: Option<SitemapSource>,
    #[serde(default)]
    pub listings: Vec<Listing>,
    /// Finds recipe links in a listing; the first group is the URL.
    #[serde(default)]
    pub link_pattern: Option<String>,
    /// Only these recipe categories are imported. Empty means all.
    #[serde(default)]
    pub categories: Vec<String>,
}

#[derive(Clone, Deserialize)]
pub struct SitemapSource {
    pub url: String,
    /// Which of its URLs are recipes.
    pub pattern: String,
}

/// A page that lists recipes, continued at `<url>page/<N>/`.
#[derive(Clone, Deserialize)]
pub struct Listing {
    pub url: String,
    pub method: Method,
}
