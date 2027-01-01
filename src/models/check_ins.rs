use std::ops::RangeInclusive;

use chrono::{Days, NaiveDate};
use loco_rs::prelude::*;
use sea_orm::{QuerySelect, SqlErr};
use serde::Deserialize;

pub use super::_entities::check_ins::{ActiveModel, Column, Entity, Model};
use super::workouts;
pub type CheckIns = Entity;

/// A check-in is asked for once the last one is this old.
pub const DUE_AFTER_DAYS: u64 = 7;
/// Reported workouts in this many days before a check-in set its activity factor.
pub const ACTIVITY_WINDOW_DAYS: u32 = 7;
pub const NOTES_CHARS: usize = 2000;
pub const LB_TO_KG: f64 = 0.453_592_37;
pub const IN_TO_CM: f64 = 2.54;

const WEIGHT_LB: RangeInclusive<f64> = 50.0..=700.0;
const WAIST_IN: RangeInclusive<f64> = 20.0..=80.0;
const SLEEP_HOURS: RangeInclusive<f64> = 0.0..=16.0;
const RATING: RangeInclusive<i32> = 1..=5;
const HEIGHT_FT: RangeInclusive<i32> = 3..=8;
const HEIGHT_IN: RangeInclusive<i32> = 0..=11;
const AGE_YEARS: RangeInclusive<u32> = 13..=100;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sex {
    Male,
    Female,
}

impl Sex {
    /// Value stored in `check_ins.sex`.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Male => "male",
            Self::Female => "female",
        }
    }

    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        [Self::Male, Self::Female]
            .into_iter()
            .find(|sex| sex.key() == key)
    }
}

/// The form as entered. Height is split in feet and inches.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct CheckInParams {
    pub weight_lb: String,
    pub waist_in: String,
    pub sleep_hours: String,
    pub energy: String,
    pub soreness: String,
    pub hunger: String,
    pub notes: String,
    pub height_ft: String,
    pub height_in: String,
    pub sex: String,
    pub born_on: String,
}

/// A valid check-in.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub sex: Sex,
    pub born_on: NaiveDate,
    /// Whole height in inches.
    pub height_in: i32,
    pub weight_lb: f64,
    pub waist_in: Option<f64>,
    pub sleep_hours: f64,
    pub energy: i32,
    pub soreness: i32,
    pub hunger: i32,
    pub notes: Option<String>,
}

impl Entry {
    /// Builds an entry from the form input.
    ///
    /// # Errors
    ///
    /// The names of the invalid fields, in form order
    pub fn parse(
        params: &CheckInParams,
        today: NaiveDate,
    ) -> std::result::Result<Self, Vec<&'static str>> {
        let weight_lb = decimal(&params.weight_lb, &WEIGHT_LB);
        let waist_in = if params.waist_in.trim().is_empty() {
            Some(None)
        } else {
            decimal(&params.waist_in, &WAIST_IN).map(Some)
        };
        let sleep_hours = decimal(&params.sleep_hours, &SLEEP_HOURS);
        let energy = integer(&params.energy, &RATING);
        let soreness = integer(&params.soreness, &RATING);
        let hunger = integer(&params.hunger, &RATING);
        let feet = integer(&params.height_ft, &HEIGHT_FT);
        let inches = integer(&params.height_in, &HEIGHT_IN);
        let sex = Sex::from_key(params.sex.trim());
        let born_on = NaiveDate::parse_from_str(params.born_on.trim(), "%Y-%m-%d")
            .ok()
            .filter(|born_on| {
                today
                    .years_since(*born_on)
                    .is_some_and(|age| AGE_YEARS.contains(&age))
            });

        let (
            Some(weight_lb),
            Some(waist_in),
            Some(sleep_hours),
            Some(energy),
            Some(soreness),
            Some(hunger),
            Some(feet),
            Some(inches),
            Some(sex),
            Some(born_on),
        ) = (
            weight_lb,
            waist_in,
            sleep_hours,
            energy,
            soreness,
            hunger,
            feet,
            inches,
            sex,
            born_on,
        )
        else {
            return Err([
                ("weight_lb", weight_lb.is_some()),
                ("waist_in", waist_in.is_some()),
                ("sleep_hours", sleep_hours.is_some()),
                ("energy", energy.is_some()),
                ("soreness", soreness.is_some()),
                ("hunger", hunger.is_some()),
                ("height_ft", feet.is_some()),
                ("height_in", inches.is_some()),
                ("sex", sex.is_some()),
                ("born_on", born_on.is_some()),
            ]
            .into_iter()
            .filter_map(|(name, valid)| (!valid).then_some(name))
            .collect());
        };

        let notes: String = params.notes.trim().chars().take(NOTES_CHARS).collect();
        Ok(Self {
            sex,
            born_on,
            height_in: feet * 12 + inches,
            weight_lb,
            waist_in,
            sleep_hours,
            energy,
            soreness,
            hunger,
            notes: Some(notes).filter(|notes| !notes.is_empty()),
        })
    }
}

/// A number in `range`, which also rules out `NaN` and infinity, to one decimal.
fn decimal(value: &str, range: &RangeInclusive<f64>) -> Option<f64> {
    let value = value.trim().parse().ok()?;
    range.contains(&value).then(|| round_to(value, 10.0))
}

fn integer(value: &str, range: &RangeInclusive<i32>) -> Option<i32> {
    let value = value.trim().parse().ok()?;
    range.contains(&value).then_some(value)
}

/// Everything the app derives from one check-in. Agents and pages use these
/// numbers; nothing else computes them.
#[derive(Debug, Clone, PartialEq)]
pub struct Metrics {
    pub age_years: u32,
    pub bmi: f64,
    pub waist_to_height: Option<f64>,
    pub bmr_kcal: u32,
    pub activity_factor: f64,
    pub tdee_kcal: u32,
    pub calorie_target_kcal: u32,
    pub protein_g: u32,
    pub fat_g: u32,
    pub carbs_g: u32,
}

/// Rows are never updated or deleted: agents read them as a cached prompt prefix.
impl Model {
    /// Lists every check-in, oldest first.
    ///
    /// # Errors
    ///
    /// When the query fails
    pub async fn list_oldest_first(db: &DatabaseConnection) -> ModelResult<Vec<Self>> {
        Ok(Entity::find()
            .order_by_asc(Column::RecordedOn)
            .all(db)
            .await?)
    }

    /// Whether the operator should check in, given the newest check-in.
    #[must_use]
    pub fn is_due(latest: Option<&Self>, today: NaiveDate) -> bool {
        latest.is_none_or(|check_in| check_in.recorded_on + Days::new(DUE_AFTER_DAYS) <= today)
    }

    /// Saves the check-in for `today`.
    ///
    /// # Errors
    ///
    /// `EntityAlreadyExists` when no check-in is due, or when a query fails
    pub async fn record(
        db: &DatabaseConnection,
        today: NaiveDate,
        entry: &Entry,
    ) -> ModelResult<Self> {
        let workouts_reported =
            workouts::Model::count_reported_before(db, today, ACTIVITY_WINDOW_DAYS).await?;
        let workouts_reported =
            i32::try_from(workouts_reported).map_err(|err| ModelError::Any(err.into()))?;

        let txn = db.begin().await?;

        let latest = Entity::find()
            .order_by_desc(Column::RecordedOn)
            .lock_exclusive()
            .one(&txn)
            .await?;
        if !Self::is_due(latest.as_ref(), today) {
            return Err(ModelError::EntityAlreadyExists);
        }

        let check_in = ActiveModel {
            recorded_on: ActiveValue::set(today),
            sex: ActiveValue::set(entry.sex.key().to_owned()),
            born_on: ActiveValue::set(entry.born_on),
            height_in: ActiveValue::set(entry.height_in),
            weight_lb: ActiveValue::set(entry.weight_lb),
            waist_in: ActiveValue::set(entry.waist_in),
            sleep_hours: ActiveValue::set(entry.sleep_hours),
            energy: ActiveValue::set(entry.energy),
            soreness: ActiveValue::set(entry.soreness),
            hunger: ActiveValue::set(entry.hunger),
            workouts_reported: ActiveValue::set(workouts_reported),
            notes: ActiveValue::set(entry.notes.clone()),
            ..Default::default()
        }
        .insert(&txn)
        .await
        // A concurrent submit for the same day.
        .map_err(|err| match err.sql_err() {
            Some(SqlErr::UniqueConstraintViolation(_)) => ModelError::EntityAlreadyExists,
            _ => err.into(),
        })?;

        txn.commit().await?;

        Ok(check_in)
    }

    #[must_use]
    pub fn sex(&self) -> Sex {
        Sex::from_key(&self.sex).unwrap_or(Sex::Male)
    }

    /// Derives every number from this row alone. BMR is Mifflin-St Jeor; the
    /// target is a 20% deficit that never goes below BMR; protein is 2 g per kg
    /// of body weight, capped at the weight of a BMI of 25.
    #[allow(clippy::suboptimal_flops)] // keep the published formulas readable
    #[must_use]
    pub fn metrics(&self) -> Metrics {
        let kg = self.weight_lb * LB_TO_KG;
        let cm = f64::from(self.height_in) * IN_TO_CM;
        let square_meters = (cm / 100.0).powi(2);
        let age_years = self.recorded_on.years_since(self.born_on).unwrap_or(0);

        let sex_offset = match self.sex() {
            Sex::Male => 5.0,
            Sex::Female => -161.0,
        };
        let bmr = 10.0 * kg + 6.25 * cm - 5.0 * f64::from(age_years) + sex_offset;
        let activity_factor = match self.workouts_reported {
            ..=1 => 1.2,
            2..=3 => 1.375,
            4..=5 => 1.55,
            _ => 1.725,
        };
        let tdee = bmr * activity_factor;

        // The macros use the rounded values, so they add up to the target.
        let calorie_target_kcal = whole((tdee * 0.80).max(bmr));
        let protein_g = whole(2.0 * kg.min(25.0 * square_meters));
        let fat_g = whole(0.25 * f64::from(calorie_target_kcal) / 9.0);
        let carbs_kcal = calorie_target_kcal.saturating_sub(4 * protein_g + 9 * fat_g);

        Metrics {
            age_years,
            bmi: round_to(kg / square_meters, 10.0),
            waist_to_height: self
                .waist_in
                .map(|waist_in| round_to(waist_in / f64::from(self.height_in), 100.0)),
            bmr_kcal: whole(bmr),
            activity_factor,
            tdee_kcal: whole(tdee),
            calorie_target_kcal,
            protein_g,
            fat_g,
            carbs_g: whole(f64::from(carbs_kcal) / 4.0),
        }
    }

    #[must_use]
    pub fn weight_change_lb(&self, earlier: &Self) -> f64 {
        // Adding zero turns -0.0 into 0.0, which prints without a minus.
        round_to(self.weight_lb - earlier.weight_lb, 10.0) + 0.0
    }
}

/// Rounds to `1 / steps`, half away from zero.
fn round_to(value: f64, steps: f64) -> f64 {
    (value * steps).round() / steps
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // small and positive
const fn whole(value: f64) -> u32 {
    value.round() as u32
}
