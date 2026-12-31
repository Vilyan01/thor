use loco_rs::prelude::*;

use crate::models::users;

/// The signed-in home page at `/`. Signed-out browsers are sent to `/login`.
#[debug_handler]
async fn index(
    CurrentUser(user): CurrentUser<users::Model>,
    ViewEngine(v): ViewEngine<TeraView>,
    State(_ctx): State<AppContext>,
) -> Result<Response> {
    format::render().view(&v, "home/index.html", data!({ "name": user.name }))
}

pub fn routes() -> Routes {
    Routes::new().add("/", get(index))
}
