use chrono::Utc;
use fluent_templates::{ArcLoader, FluentLoader};
use loco_rs::controller::views::{engines, ViewRenderer};
use thor::{
    models::workouts,
    views::workouts::{Panel, PANEL_PARTIAL},
};

/// The view engine the app builds at boot, with the i18n `t()` function.
fn view_engine() -> engines::TeraView {
    let loader = std::sync::Arc::new(
        ArcLoader::builder("assets/i18n", unic_langid::langid!("en-US"))
            .shared_resources(Some(&["assets/shared.ftl".into()]))
            .customize(|bundle| bundle.set_use_isolating(false))
            .build()
            .expect("locales should load"),
    );
    engines::TeraView::build_with_post_process(move |tera| {
        tera.register_function("t", FluentLoader::new(loader.clone()));
        Ok(())
    })
    .expect("view engine should build")
}

/// Renders the sign-in page through the same view engine the app builds at
/// boot, including the i18n `t()` function the template calls.
///
/// This covers the whole server-side rendering path end to end: registering a
/// custom function, loading templates that use it, and resolving locales. The
/// template engine validates function references when templates are loaded, so
/// a registration-ordering mistake fails here rather than at runtime.
#[test]
fn renders_sign_in_view_with_i18n() {
    let rendered = view_engine()
        .render(
            "sessions/new.html",
            serde_json::json!({ "email": "", "error": false }),
        )
        .expect("sign-in view should render");

    assert!(
        rendered.contains("Pick up where you left off."),
        "expected the i18n key to resolve, got: {rendered}"
    );
}

fn render_panel(panel: &Panel) -> String {
    view_engine()
        .render(PANEL_PARTIAL, serde_json::json!({ "panel": panel }))
        .expect("panel should render")
}

fn workout(status: &str) -> workouts::Model {
    workouts::Model {
        created_at: Utc::now().into(),
        updated_at: Utc::now().into(),
        id: 7,
        scheduled_on: Utc::now().date_naive(),
        status: status.to_string(),
        plan: Some(serde_json::json!({
            "title": "Starter",
            "summary": "Two easy moves.",
            "estimated_minutes": 25,
            "exercises": [
                { "name": "Squat", "equipment": "dumbbells", "sets": 3, "unit": "reps",
                  "target": 10, "load": "20 lb", "rest_seconds": 60, "notes": "<b>Chest up</b>" },
                { "name": "Row", "equipment": "rowing_machine", "sets": 1, "unit": "minutes",
                  "target": 10, "load": null, "rest_seconds": 0, "notes": null },
            ],
        })),
        report: Some(serde_json::json!({ "sets": [[10, 9, 8], [12]], "notes": "felt fine" })),
        feedback: None,
    }
}

#[test]
fn panel_offers_to_generate_only_without_a_workout() {
    let empty = render_panel(&Panel::new(None, Utc::now()));
    assert!(empty.contains("Generate workout"), "got: {empty}");
    assert!(!empty.contains(r#"name="amounts""#), "got: {empty}");

    let mut ready = workout("ready");
    ready.report = None;
    let ready = render_panel(&Panel::new(Some(&ready), Utc::now()));
    assert_eq!(
        ready.matches(r#"name="amounts""#).count(),
        4,
        "got: {ready}"
    );
    assert!(ready.contains("Finish workout"), "got: {ready}");
    assert!(ready.contains("&lt;b&gt;Chest up"), "got: {ready}");
    assert!(!ready.contains("Generate workout"), "got: {ready}");
}

#[test]
fn panel_turns_a_stalled_job_into_a_retry() {
    let render = |status: &str, minutes| {
        let now = Utc::now() + chrono::Duration::minutes(minutes);
        render_panel(&Panel::new(Some(&workout(status)), now))
    };

    let generating = render("generating", 0);
    assert!(generating.contains("animate-pulse"), "got: {generating}");
    assert!(!generating.contains("<form"), "got: {generating}");
    let stalled = render("generating", 11);
    assert!(
        stalled.contains(r#"<form action="/workouts" method="post">"#),
        "got: {stalled}"
    );
    assert!(stalled.contains("Try again"), "got: {stalled}");

    let reviewing = render("reviewing", 0);
    assert!(reviewing.contains("animate-pulse"), "got: {reviewing}");
    assert!(reviewing.contains("Set 1: 12 min"), "got: {reviewing}");
    assert!(reviewing.contains("felt fine"), "got: {reviewing}");
    let stalled = render("reviewing", 11);
    assert!(
        stalled.contains(r#"<form action="/workouts/7/review" method="post">"#),
        "got: {stalled}"
    );
}
