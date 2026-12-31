use chrono::Utc;
use loco_rs::prelude::*;

use crate::{
    data::settings::Settings,
    models::{users, workouts},
    views::workouts::Panel,
};

/// The signed-in home page at `/`, with today's workout. Signed-out browsers are sent to `/login`.
#[debug_handler]
async fn index(
    CurrentUser(user): CurrentUser<users::Model>,
    ViewEngine(v): ViewEngine<TeraView>,
    State(ctx): State<AppContext>,
) -> Result<Response> {
    let today = Settings::from_config(&ctx.config)?.today()?;
    let workout = workouts::Model::find_by_date(&ctx.db, today).await?;
    let panel = Panel::new(workout.as_ref(), Utc::now());
    format::render().view(
        &v,
        "home/index.html",
        data!({ "name": user.name, "panel": panel }),
    )
}

pub fn routes() -> Routes {
    Routes::new().add("/", get(index))
}
