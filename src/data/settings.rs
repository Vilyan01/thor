//! Typed app settings from the `settings:` block in `config/*.yaml`. The `ai`
//! block has its own type in `src/ai/settings.rs`.

use chrono::{NaiveDate, Utc};
use chrono_tz::Tz;
use loco_rs::{config::Config, Error, Result};
use serde::Deserialize;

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
