use async_trait::async_trait;
use loco_rs::{
    app::{AppContext, Hooks, Initializer},
    bgworker::{BackgroundWorker, Queue},
    boot::{create_app, BootResult, StartMode},
    config::Config,
    controller::{turbo::Broadcaster, AppRoutes},
    db::{self, truncate_table},
    environment::Environment,
    task::Tasks,
    Result,
};
use migration::Migrator;
use std::path::Path;

#[allow(unused_imports)]
use crate::{
    ai::{embeddings::Embedder, settings::AiSettings, Gateway},
    controllers,
    data::settings::Settings,
    initializers,
    models::_entities::{agent_memories, check_ins, foods, recipes, users, workouts},
    tasks,
    workers::{downloader::DownloadWorker, workout_coach},
};

pub struct App;
#[async_trait]
impl Hooks for App {
    fn app_name() -> &'static str {
        env!("CARGO_CRATE_NAME")
    }

    fn app_version() -> String {
        format!(
            "{} ({})",
            env!("CARGO_PKG_VERSION"),
            option_env!("BUILD_SHA")
                .or(option_env!("GITHUB_SHA"))
                .unwrap_or("dev")
        )
    }

    async fn boot(
        mode: StartMode,
        environment: &Environment,
        config: Config,
    ) -> Result<BootResult> {
        Box::pin(create_app::<Self, Migrator>(mode, environment, config)).await
    }

    async fn after_context(ctx: AppContext) -> Result<AppContext> {
        let settings = AiSettings::from_config(&ctx.config)?;
        ctx.shared_store.insert(Gateway::from_settings(&settings)?);
        ctx.shared_store
            .insert(Embedder::from_settings(&settings.embeddings)?);
        ctx.shared_store.insert(Broadcaster::default());
        // An unknown time zone should fail at boot, not on the first page view.
        Settings::from_config(&ctx.config)?.today()?;
        Ok(ctx)
    }

    async fn initializers(_ctx: &AppContext) -> Result<Vec<Box<dyn Initializer>>> {
        Ok(vec![Box::new(
            initializers::view_engine::ViewEngineInitializer,
        )])
    }

    fn routes(_ctx: &AppContext) -> AppRoutes {
        AppRoutes::with_default_routes() // controller routes below
            .add_route(controllers::check_ins::routes())
            .add_route(controllers::workouts::routes())
            .add_route(controllers::sessions::routes())
            .add_route(controllers::auth::routes())
            .add_route(controllers::page::routes())
    }
    async fn connect_workers(ctx: &AppContext, queue: &Queue) -> Result<()> {
        queue.register(workout_coach::Worker::build(ctx)).await?;
        queue.register(DownloadWorker::build(ctx)).await?;
        Ok(())
    }

    #[allow(unused_variables)]
    fn register_tasks(tasks: &mut Tasks) {
        tasks.register(tasks::user_bootstrap::UserBootstrap);
        tasks.register(tasks::foods_import::FoodsImport);
        tasks.register(tasks::recipes_import::RecipesImport);
        tasks.register(tasks::embeddings_backfill::EmbeddingsBackfill);
        // tasks-inject (do not remove)
        tasks.register(tasks::agent_ask::AgentAsk);
        tasks.register(tasks::user_create::UserCreate);
        tasks.register(tasks::user_delete::UserDelete);
    }
    async fn truncate(ctx: &AppContext) -> Result<()> {
        truncate_table(&ctx.db, agent_memories::Entity).await?;
        truncate_table(&ctx.db, check_ins::Entity).await?;
        truncate_table(&ctx.db, foods::Entity).await?;
        truncate_table(&ctx.db, recipes::Entity).await?;
        truncate_table(&ctx.db, workouts::Entity).await?;
        truncate_table(&ctx.db, users::Entity).await?;
        Ok(())
    }
    async fn seed(ctx: &AppContext, base: &Path) -> Result<()> {
        db::seed::<users::ActiveModel>(&ctx.db, &base.join("users.yaml").display().to_string())
            .await?;
        Ok(())
    }
}
