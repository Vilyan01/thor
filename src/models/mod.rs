// sea-orm writes `pub enum Relation {}` for tables with no relations, and
// `cargo loco db entities` rewrites these files, so the allow lives here.
// `unknown_lints` keeps toolchains older than the `empty_enums` lint quiet.
#[allow(unknown_lints, clippy::empty_enums)]
pub mod _entities;
pub mod agent_memories;
pub mod check_ins;
pub mod embeddings;
pub mod foods;
pub mod recipes;
pub mod users;
pub mod workouts;
