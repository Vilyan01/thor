#![allow(elided_lifetimes_in_paths)]
#![allow(clippy::wildcard_imports)]
pub use sea_orm_migration::prelude::*;
mod m20220101_000001_users;

mod m20261231_170001_agent_memories;
mod m20261231_211325_workouts;
mod m20270101_180935_check_ins;
mod m20270102_004622_foods;
mod m20270102_005118_recipes;
mod m20270102_005616_embeddings;
pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(m20220101_000001_users::Migration),
            Box::new(m20261231_170001_agent_memories::Migration),
            Box::new(m20261231_211325_workouts::Migration),
            Box::new(m20270101_180935_check_ins::Migration),
            Box::new(m20270102_004622_foods::Migration),
            Box::new(m20270102_005118_recipes::Migration),
            Box::new(m20270102_005616_embeddings::Migration),
            // inject-above (do not remove this comment)
        ]
    }
}
