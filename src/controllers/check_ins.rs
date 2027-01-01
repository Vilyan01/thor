#![allow(clippy::missing_errors_doc)]
use axum::http::StatusCode;
use loco_rs::{
    controller::turbo::{TurboStream, TurboStreamRequest},
    prelude::*,
};

use crate::{
    data::settings::Settings,
    models::{
        check_ins::{self, CheckInParams, Entry},
        users,
    },
    views::check_ins::FormView,
};

/// The `id` of the form in `check_ins/_form.html`, which a rejected check-in replaces.
const FORM_ID: &str = "check-in-form";
const FORM_PARTIAL: &str = "check_ins/_form.html";
const PAGE: &str = "check_ins/new.html";

/// The check-in page. There is nothing to do here until a check-in is due.
#[debug_handler]
async fn new(
    CurrentUser(_user): CurrentUser<users::Model>,
    State(ctx): State<AppContext>,
    ViewEngine(v): ViewEngine<TeraView>,
) -> Result<Response> {
    let today = Settings::from_config(&ctx.config)?.today()?;
    let check_ins = check_ins::Model::list_oldest_first(&ctx.db).await?;
    let latest = check_ins.last();
    if !check_ins::Model::is_due(latest, today) {
        return format::redirect("/");
    }
    format::render().view(&v, PAGE, data!({ "form": FormView::blank(latest) }))
}

/// Saves the check-in. One that is not due changes nothing, so a double submit
/// is harmless.
#[debug_handler]
async fn create(
    CurrentUser(_user): CurrentUser<users::Model>,
    State(ctx): State<AppContext>,
    ViewEngine(v): ViewEngine<TeraView>,
    TurboStreamRequest(turbo): TurboStreamRequest,
    Form(params): Form<CheckInParams>,
) -> Result<Response> {
    let today = Settings::from_config(&ctx.config)?.today()?;
    let entry = match Entry::parse(&params, today) {
        Ok(entry) => entry,
        Err(invalid) => {
            let data = data!({ "form": FormView::rejected(params, &invalid) });
            if turbo {
                let stream = TurboStream::replace(FORM_ID, "").render(&v, FORM_PARTIAL, data)?;
                return Ok((StatusCode::UNPROCESSABLE_ENTITY, stream).into_response());
            }
            return format::render()
                .status(StatusCode::UNPROCESSABLE_ENTITY)
                .view(&v, PAGE, data);
        }
    };

    match check_ins::Model::record(&ctx.db, today, &entry).await {
        Ok(_) | Err(ModelError::EntityAlreadyExists) => format::redirect("/"),
        Err(err) => Err(err.into()),
    }
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("check-ins")
        .add("/new", get(new))
        .add("/", post(create))
}
