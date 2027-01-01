use axum::http::StatusCode;
use chrono::Utc;
use loco_rs::prelude::*;

use crate::{
    data::settings::Settings,
    models::{check_ins, users, workouts},
    views::{check_ins::Card, workouts::Panel},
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
    render_home(&v, &ctx, &user, &panel, StatusCode::OK).await
}

/// Renders the home page around a workout panel.
///
/// # Errors
///
/// When the check-ins cannot be read or the page cannot be rendered
pub async fn render_home(
    v: &TeraView,
    ctx: &AppContext,
    user: &users::Model,
    panel: &Panel,
    status: StatusCode,
) -> Result<Response> {
    let today = Settings::from_config(&ctx.config)?.today()?;
    let check_ins = check_ins::Model::list_oldest_first(&ctx.db).await?;
    format::render().status(status).view(
        v,
        "home/index.html",
        data!({ "name": user.name, "panel": panel, "check_in": Card::new(&check_ins, today) }),
    )
}

pub fn routes() -> Routes {
    Routes::new().add("/", get(index))
}
