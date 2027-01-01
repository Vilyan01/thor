//! The check-in form, and the check-in parts of the home page.

use chrono::NaiveDate;
use serde::Serialize;

use crate::models::check_ins::{self, CheckInParams};

#[derive(Default, Serialize)]
pub struct Field {
    pub value: String,
    pub invalid: bool,
}

impl Field {
    const fn filled(value: String) -> Self {
        Self {
            value,
            invalid: false,
        }
    }
}

/// One field per entry of [`CheckInParams`].
#[derive(Default, Serialize)]
pub struct FormView {
    pub weight_lb: Field,
    pub waist_in: Field,
    pub sleep_hours: Field,
    pub energy: Field,
    pub soreness: Field,
    pub hunger: Field,
    pub notes: Field,
    pub height_ft: Field,
    pub height_in: Field,
    pub sex: Field,
    pub born_on: Field,
    /// The form was rejected.
    pub error: bool,
}

impl FormView {
    /// A new form, with what rarely changes taken from the last check-in.
    #[must_use]
    pub fn blank(latest: Option<&check_ins::Model>) -> Self {
        latest.map_or_else(Self::default, |latest| Self {
            height_ft: Field::filled((latest.height_in / 12).to_string()),
            height_in: Field::filled((latest.height_in % 12).to_string()),
            sex: Field::filled(latest.sex.clone()),
            born_on: Field::filled(latest.born_on.to_string()),
            ..Self::default()
        })
    }

    /// The form with the entered values and the `invalid` ones marked.
    #[must_use]
    pub fn rejected(params: CheckInParams, invalid: &[&str]) -> Self {
        let field = |name: &str, value: String| Field {
            value,
            invalid: invalid.contains(&name),
        };
        Self {
            weight_lb: field("weight_lb", params.weight_lb),
            waist_in: field("waist_in", params.waist_in),
            sleep_hours: field("sleep_hours", params.sleep_hours),
            energy: field("energy", params.energy),
            soreness: field("soreness", params.soreness),
            hunger: field("hunger", params.hunger),
            notes: field("notes", params.notes),
            height_ft: field("height_ft", params.height_ft),
            height_in: field("height_in", params.height_in),
            sex: field("sex", params.sex),
            born_on: field("born_on", params.born_on),
            error: true,
        }
    }
}

/// What the home page shows about check-ins.
#[derive(Serialize)]
pub struct Card {
    /// Ask for a check-in.
    pub due: bool,
    /// There is no check-in yet.
    pub first: bool,
    pub summary: Option<Summary>,
}

/// The latest check-in. The changes are absent while it is the only one.
#[derive(Serialize)]
pub struct Summary {
    pub recorded_on: String,
    pub weight_lb: String,
    pub change_previous: Option<String>,
    pub change_first: Option<String>,
    pub bmi: String,
    pub calorie_target_kcal: u32,
    pub protein_g: u32,
    pub fat_g: u32,
    pub carbs_g: u32,
}

impl Card {
    /// `check_ins` lists every check-in, oldest first.
    #[must_use]
    pub fn new(check_ins: &[check_ins::Model], today: NaiveDate) -> Self {
        Self {
            due: check_ins::Model::is_due(check_ins.last(), today),
            first: check_ins.is_empty(),
            summary: check_ins
                .split_last()
                .map(|(latest, earlier)| Summary::new(latest, earlier)),
        }
    }
}

impl Summary {
    fn new(latest: &check_ins::Model, earlier: &[check_ins::Model]) -> Self {
        let change = |since: &check_ins::Model| format!("{:+.1}", latest.weight_change_lb(since));
        let metrics = latest.metrics();
        Self {
            recorded_on: latest.recorded_on.format("%b %-d").to_string(),
            weight_lb: format!("{:.1}", latest.weight_lb),
            change_previous: earlier.last().map(change),
            change_first: earlier.first().map(change),
            bmi: format!("{:.1}", metrics.bmi),
            calorie_target_kcal: metrics.calorie_target_kcal,
            protein_g: metrics.protein_g,
            fat_g: metrics.fat_g,
            carbs_g: metrics.carbs_g,
        }
    }
}
