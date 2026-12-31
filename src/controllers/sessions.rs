#![allow(clippy::missing_errors_doc)]
#![allow(clippy::unused_async)]
use axum::http::StatusCode;
use loco_rs::{
    controller::turbo::{TurboStream, TurboStreamRequest},
    prelude::*,
};

use crate::models::users::{self, LoginParams};

/// The `id` of the form in `sessions/_form.html`, which a failed sign-in replaces.
const FORM_ID: &str = "sign-in-form";

/// The sign-in page. A signed-in visitor has nothing to do here.
#[debug_handler]
async fn new(
    MaybeCurrentUser(user): MaybeCurrentUser<users::Model>,
    ViewEngine(v): ViewEngine<TeraView>,
    State(_ctx): State<AppContext>,
) -> Result<Response> {
    if user.is_some() {
        return format::redirect("/");
    }
    format::render().view(
        &v,
        "sessions/new.html",
        data!({ "email": "", "error": false }),
    )
}

/// Signs in with email and password and starts a session.
///
/// On failure the form comes back with the email kept, as a Turbo Stream when
/// the browser accepts one and as the full page otherwise. The answer is the
/// same for an unknown email and a wrong password.
#[debug_handler]
async fn create(
    State(ctx): State<AppContext>,
    ViewEngine(v): ViewEngine<TeraView>,
    TurboStreamRequest(turbo): TurboStreamRequest,
    session: Session,
    Form(params): Form<LoginParams>,
) -> Result<Response> {
    let user = users::Model::find_by_email(&ctx.db, &params.email)
        .await
        .ok()
        .filter(|user| user.verify_password(&params.password));

    let Some(user) = user else {
        let form = data!({ "email": params.email, "error": true });
        if turbo {
            let stream =
                TurboStream::replace(FORM_ID, "").render(&v, "sessions/_form.html", form)?;
            return Ok((StatusCode::UNPROCESSABLE_ENTITY, stream).into_response());
        }
        return format::render()
            .status(StatusCode::UNPROCESSABLE_ENTITY)
            .view(&v, "sessions/new.html", form);
    };

    let session = session.renew().set_user_id(user.pid.to_string());
    Ok((session, format::redirect("/")?).into_response())
}

/// Signs out.
#[debug_handler]
async fn destroy(session: Session, State(_ctx): State<AppContext>) -> Result<Response> {
    Ok((session.clear(), format::redirect("/login")?).into_response())
}

pub fn routes() -> Routes {
    Routes::new()
        .add("/login", get(new))
        .add("/login", post(create))
        .add("/logout", post(destroy))
}
