use std::ops::RangeInclusive;

use chrono::{DateTime, Days, Duration, NaiveDate, Utc};
use loco_rs::prelude::*;
use sea_orm::{QuerySelect, SqlErr};
use serde::{de::DeserializeOwned, Deserialize, Serialize};

pub use super::_entities::workouts::{ActiveModel, Column, Entity, Model};
pub type Workouts = Entity;

/// A job that has not reported back for this long is treated as dead.
pub const STALL_AFTER_MINUTES: i64 = 10;

pub const TITLE_CHARS: usize = 80;
pub const SUMMARY_CHARS: usize = 400;
pub const ESTIMATED_MINUTES: RangeInclusive<u32> = 5..=180;
pub const EXERCISES: RangeInclusive<usize> = 1..=12;
pub const NAME_CHARS: usize = 80;
pub const SETS: RangeInclusive<u32> = 1..=10;
pub const LOAD_CHARS: usize = 40;
pub const REST_SECONDS: RangeInclusive<u32> = 0..=600;
pub const EXERCISE_NOTES_CHARS: usize = 200;
pub const MAX_AMOUNT: u32 = 10_000;
pub const REPORT_NOTES_CHARS: usize = 2000;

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
pub enum Status {
    Generating,
    Ready,
    Failed,
    Reviewing,
    ReviewFailed,
    Reviewed,
}

impl Status {
    /// Value stored in `workouts.status`.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Generating => "generating",
            Self::Ready => "ready",
            Self::Failed => "failed",
            Self::Reviewing => "reviewing",
            Self::ReviewFailed => "review_failed",
            Self::Reviewed => "reviewed",
        }
    }

    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        [
            Self::Generating,
            Self::Ready,
            Self::Failed,
            Self::Reviewing,
            Self::ReviewFailed,
            Self::Reviewed,
        ]
        .into_iter()
        .find(|status| status.key() == key)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Equipment {
    Bodyweight,
    Dumbbells,
    Barbell,
    EzCurlBar,
    RowingMachine,
    Outdoors,
}

/// What `Exercise::target` counts, and what the operator reports per set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    Reps,
    Seconds,
    Minutes,
}

impl Unit {
    #[must_use]
    pub const fn target_range(self) -> RangeInclusive<u32> {
        match self {
            Self::Reps => 1..=100,
            Self::Seconds => 5..=600,
            Self::Minutes => 1..=120,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Exercise {
    pub name: String,
    pub equipment: Equipment,
    pub sets: u32,
    pub unit: Unit,
    /// Amount per set, in `unit`.
    pub target: u32,
    pub load: Option<String>,
    pub rest_seconds: u32,
    pub notes: Option<String>,
}

/// The workout format the trainer has to produce.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub title: String,
    pub summary: String,
    pub estimated_minutes: u32,
    pub exercises: Vec<Exercise>,
}

impl Plan {
    /// Parses and validates the arguments of a tool call.
    ///
    /// # Errors
    ///
    /// Every violated rule as `"<path>: <message>"`, to send back to the model
    pub fn parse(arguments: &str) -> std::result::Result<Self, Vec<String>> {
        let plan: Self = serde_json::from_str(arguments)
            .map_err(|err| vec![format!("invalid arguments: {err}")])?;
        let errors = plan.validate();
        if errors.is_empty() {
            Ok(plan)
        } else {
            Err(errors)
        }
    }

    /// Lists every violated rule as `"<path>: <message>"`.
    #[must_use]
    pub fn validate(&self) -> Vec<String> {
        let mut errors = Vec::new();
        check_text(&mut errors, "title", &self.title, TITLE_CHARS);
        check_text(&mut errors, "summary", &self.summary, SUMMARY_CHARS);
        check_number(
            &mut errors,
            "estimated_minutes",
            self.estimated_minutes,
            &ESTIMATED_MINUTES,
        );
        if !EXERCISES.contains(&self.exercises.len()) {
            errors.push(format!(
                "exercises: must list {} to {} exercises",
                EXERCISES.start(),
                EXERCISES.end()
            ));
        }
        for (index, exercise) in self.exercises.iter().enumerate() {
            let path = |field: &str| format!("exercises[{index}].{field}");
            check_text(&mut errors, &path("name"), &exercise.name, NAME_CHARS);
            check_number(&mut errors, &path("sets"), exercise.sets, &SETS);
            check_number(
                &mut errors,
                &path("target"),
                exercise.target,
                &exercise.unit.target_range(),
            );
            if let Some(load) = &exercise.load {
                check_text(&mut errors, &path("load"), load, LOAD_CHARS);
            }
            check_number(
                &mut errors,
                &path("rest_seconds"),
                exercise.rest_seconds,
                &REST_SECONDS,
            );
            if let Some(notes) = &exercise.notes {
                check_text(&mut errors, &path("notes"), notes, EXERCISE_NOTES_CHARS);
            }
        }
        errors
    }

    #[must_use]
    pub fn total_sets(&self) -> usize {
        self.exercises
            .iter()
            .map(|exercise| exercise.sets as usize)
            .sum()
    }
}

fn check_text(errors: &mut Vec<String>, path: &str, value: &str, max: usize) {
    if !(1..=max).contains(&value.trim().chars().count()) {
        errors.push(format!("{path}: must be 1 to {max} characters"));
    }
}

fn check_number(errors: &mut Vec<String>, path: &str, value: u32, range: &RangeInclusive<u32>) {
    if !range.contains(&value) {
        errors.push(format!(
            "{path}: must be between {} and {}",
            range.start(),
            range.end()
        ));
    }
}

/// What the operator did. `sets[i][j]` is the amount done in set `j` of
/// exercise `i`, in that exercise's unit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    pub sets: Vec<Vec<u32>>,
    pub notes: Option<String>,
}

impl Report {
    /// Builds a report from the form input: `amounts` lists every set, exercises
    /// in plan order.
    ///
    /// # Errors
    ///
    /// The indexes into `amounts` that are not whole numbers in range
    pub fn parse(
        plan: &Plan,
        amounts: &[String],
        notes: &str,
    ) -> std::result::Result<Self, Vec<usize>> {
        let expected = plan.total_sets();
        if amounts.len() != expected {
            return Err((0..expected).collect());
        }

        let mut done = Vec::with_capacity(expected);
        let mut invalid = Vec::new();
        for (index, amount) in amounts.iter().enumerate() {
            match amount.trim().parse::<u32>() {
                Ok(amount) if amount <= MAX_AMOUNT => done.push(amount),
                _ => invalid.push(index),
            }
        }
        if !invalid.is_empty() {
            return Err(invalid);
        }

        let mut done = done.into_iter();
        let sets = plan
            .exercises
            .iter()
            .map(|exercise| done.by_ref().take(exercise.sets as usize).collect())
            .collect();
        let notes: String = notes.trim().chars().take(REPORT_NOTES_CHARS).collect();
        Ok(Self {
            sets,
            notes: Some(notes).filter(|notes| !notes.is_empty()),
        })
    }
}

impl Model {
    /// Finds a workout by its id.
    ///
    /// # Errors
    ///
    /// When there is no such workout or the query fails
    pub async fn find_by_id(db: &DatabaseConnection, id: i64) -> ModelResult<Self> {
        Entity::find_by_id(id)
            .one(db)
            .await?
            .ok_or(ModelError::EntityNotFound)
    }

    /// Finds the workout for one date.
    ///
    /// # Errors
    ///
    /// When the query fails
    pub async fn find_by_date(
        db: &DatabaseConnection,
        date: NaiveDate,
    ) -> ModelResult<Option<Self>> {
        Ok(Entity::find()
            .filter(Column::ScheduledOn.eq(date))
            .one(db)
            .await?)
    }

    /// Lists the planned workouts in the `days` days before `date`, oldest first.
    ///
    /// # Errors
    ///
    /// When the query fails
    pub async fn list_before(
        db: &DatabaseConnection,
        date: NaiveDate,
        days: u32,
    ) -> ModelResult<Vec<Self>> {
        Ok(Entity::find()
            .filter(Column::Plan.is_not_null())
            .filter(Column::ScheduledOn.gte(date - Days::new(u64::from(days))))
            .filter(Column::ScheduledOn.lt(date))
            .order_by_asc(Column::ScheduledOn)
            .all(db)
            .await?)
    }

    /// Counts the reported workouts in the `days` days before `date`.
    ///
    /// # Errors
    ///
    /// When the query fails
    pub async fn count_reported_before(
        db: &DatabaseConnection,
        date: NaiveDate,
        days: u32,
    ) -> ModelResult<u64> {
        Ok(Entity::find()
            .filter(Column::Report.is_not_null())
            .filter(Column::ScheduledOn.gte(date - Days::new(u64::from(days))))
            .filter(Column::ScheduledOn.lt(date))
            .count(db)
            .await?)
    }

    /// Claims `date` for a generation job: creates the row, or restarts one
    /// whose generation failed or stalled.
    ///
    /// # Errors
    ///
    /// `EntityAlreadyExists` when the date has a workout or a running job, or
    /// when a query fails
    pub async fn start_generation(
        db: &DatabaseConnection,
        date: NaiveDate,
        now: DateTime<Utc>,
    ) -> ModelResult<Self> {
        let txn = db.begin().await?;

        // The lock makes a concurrent retry wait and then see `generating`.
        let existing = Entity::find()
            .filter(Column::ScheduledOn.eq(date))
            .lock_exclusive()
            .one(&txn)
            .await?;

        let status = ActiveValue::set(Status::Generating.key().to_owned());
        let workout = match existing {
            None => ActiveModel {
                scheduled_on: ActiveValue::set(date),
                status,
                ..Default::default()
            }
            .insert(&txn)
            .await
            .map_err(|err| match err.sql_err() {
                Some(SqlErr::UniqueConstraintViolation(_)) => ModelError::EntityAlreadyExists,
                _ => err.into(),
            })?,
            Some(workout) if workout.can_restart_generation(now) => {
                let mut workout = workout.into_active_model();
                workout.status = status;
                workout.update(&txn).await?
            }
            Some(_) => return Err(ModelError::EntityAlreadyExists),
        };

        txn.commit().await?;

        Ok(workout)
    }

    #[must_use]
    pub fn status(&self) -> Status {
        Status::from_key(&self.status).unwrap_or(Status::Failed)
    }

    #[must_use]
    pub fn plan(&self) -> Option<Plan> {
        read_json(self.plan.as_ref())
    }

    #[must_use]
    pub fn report(&self) -> Option<Report> {
        read_json(self.report.as_ref())
    }

    /// A job is marked as running but stopped reporting back.
    #[must_use]
    pub fn is_stalled(&self, now: DateTime<Utc>) -> bool {
        matches!(self.status(), Status::Generating | Status::Reviewing)
            && self.updated_at.to_utc() < now - Duration::minutes(STALL_AFTER_MINUTES)
    }

    #[must_use]
    pub fn can_restart_review(&self, now: DateTime<Utc>) -> bool {
        match self.status() {
            Status::ReviewFailed => true,
            Status::Reviewing => self.is_stalled(now),
            _ => false,
        }
    }

    fn can_restart_generation(&self, now: DateTime<Utc>) -> bool {
        match self.status() {
            Status::Failed => true,
            Status::Generating => self.is_stalled(now),
            _ => false,
        }
    }
}

fn read_json<T: DeserializeOwned>(json: Option<&serde_json::Value>) -> Option<T> {
    T::deserialize(json?).ok()
}

/// State transitions. They do not check the current status; callers do.
impl ActiveModel {
    /// Stores the generated plan.
    ///
    /// # Errors
    ///
    /// When the update fails
    pub async fn save_plan(mut self, db: &DatabaseConnection, plan: &Plan) -> ModelResult<Model> {
        self.plan = ActiveValue::set(Some(to_json(plan)?));
        self.transition(db, Status::Ready).await
    }

    /// Records that no plan was produced.
    ///
    /// # Errors
    ///
    /// When the update fails
    pub async fn fail_generation(self, db: &DatabaseConnection) -> ModelResult<Model> {
        self.transition(db, Status::Failed).await
    }

    /// Stores what the operator did and waits for the review.
    ///
    /// # Errors
    ///
    /// When the update fails
    pub async fn submit_report(
        mut self,
        db: &DatabaseConnection,
        report: &Report,
    ) -> ModelResult<Model> {
        self.report = ActiveValue::set(Some(to_json(report)?));
        self.transition(db, Status::Reviewing).await
    }

    /// Waits for the review again after a failed one.
    ///
    /// # Errors
    ///
    /// When the update fails
    pub async fn restart_review(self, db: &DatabaseConnection) -> ModelResult<Model> {
        self.transition(db, Status::Reviewing).await
    }

    /// Stores the trainer's feedback.
    ///
    /// # Errors
    ///
    /// When the update fails
    pub async fn save_feedback(
        mut self,
        db: &DatabaseConnection,
        feedback: &str,
    ) -> ModelResult<Model> {
        self.feedback = ActiveValue::set(Some(feedback.to_owned()));
        self.transition(db, Status::Reviewed).await
    }

    /// Records that no feedback was produced.
    ///
    /// # Errors
    ///
    /// When the update fails
    pub async fn fail_review(self, db: &DatabaseConnection) -> ModelResult<Model> {
        self.transition(db, Status::ReviewFailed).await
    }

    async fn transition(mut self, db: &DatabaseConnection, status: Status) -> ModelResult<Model> {
        self.status = ActiveValue::set(status.key().to_owned());
        Ok(self.update(db).await?)
    }
}

fn to_json(value: &impl Serialize) -> ModelResult<serde_json::Value> {
    serde_json::to_value(value).map_err(|err| ModelError::Any(err.into()))
}
