use telar::backend::{AppRuntime, LocalApp};
use telar::preview::host::PreviewRequest;
use telar::preview::{ArgValue, PreviewContext};
use telar::testing::{Scoped, find_text, mount};
use telar::{
    Color, ComponentList, ControlSize, LayoutError, LayoutItem, LayoutStyle, Text, TextStyle,
    box_item, relayout_if_dirty,
};
use telar_devtools::{WORKBENCH_SIDEBAR_WIDTH, WorkbenchTheme};

use super::*;
use crate::canvas::canvas_area::{CanvasAreaProps, canvas_area};
use crate::state::{PANEL_DEFAULT_SIZE, PANEL_MAX_FRACTION, PANEL_MIN_SIZE};
use crate::test_support::{AREA_GAP, keep_layout};

const WIDTH: u32 = 1200;
const HEIGHT: u32 = 800;

fn label(ctx: &PreviewContext, default: &'static str) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let text = ctx.arg("label", default.to_string());
    Ok(box_item(Text::new(
        move || text.clone(),
        LayoutStyle::new(),
        || TextStyle::new(13.0, Color::BLACK),
    )?))
}

fn entries() -> Vec<PreviewEntry> {
    vec![
        PreviewEntry::new("fake--button--primary", "button", "Primary", |ctx| {
            label(ctx, "primary body")
        }),
        PreviewEntry::new("fake--button--secondary", "button", "Secondary", |ctx| {
            label(ctx, "secondary body")
        }),
    ]
}

fn lay_out(app: &WorkshopApp) -> Scoped<ComponentList> {
    telar::testing::install_test_face();
    let tree = mount(|| app.root(), WIDTH, HEIGHT);
    relayout_if_dirty();
    tree
}

/// The width of the region announced as `name`, read from the access tree: what a region draws need not span it.
fn region_width(runtime: &LocalApp<WorkshopApp>, tree: &ComponentList, name: &str) -> f32 {
    region(runtime, tree, name).width
}

fn region(runtime: &LocalApp<WorkshopApp>, tree: &ComponentList, name: &str) -> telar::Rect {
    runtime
        .access_snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.id.is_none() && node.name == name)
        .unwrap_or_else(|| panic!("no region is announced as {name}"))
        .rect
}

#[test]
fn the_shell_lays_out_every_region() {
    let runtime = LocalApp(WorkshopApp::new(entries()).project_name("bench"));
    let tree = lay_out(&runtime.0);
    for text in ["bench", "Search previews", "Controls"] {
        assert!(find_text(&tree, text), "{text} is not drawn");
    }
    assert_eq!(
        region_width(&runtime, &tree, "Previews"),
        WORKBENCH_SIDEBAR_WIDTH
    );
    let panels = region(&runtime, &tree, "Panels");
    assert_eq!(panels.x + panels.width, WIDTH as f32 - AREA_GAP);
    assert_eq!(panels.x, 2.0 * AREA_GAP + WORKBENCH_SIDEBAR_WIDTH);
}

#[test]
fn only_the_selected_preview_mounts() {
    let tree = lay_out(&WorkshopApp::new(entries()));
    assert!(find_text(&tree, "primary body"));
    assert!(!find_text(&tree, "secondary body"));
}

#[test]
fn a_requested_preview_mounts_instead() {
    let tree = lay_out(&WorkshopApp::new(entries()).select("fake--button--secondary"));
    assert!(find_text(&tree, "secondary body"));
    assert!(!find_text(&tree, "primary body"));
}

#[test]
fn the_canvas_builds_with_the_args_the_state_holds() {
    telar::testing::install_test_face();
    reset_layout_runtime();
    let state = WorkshopState::new(entries().into(), &PreviewRequest::default());
    let tree = mount(
        || canvas_area(CanvasAreaProps::props().state(state.clone()).build()).unwrap(),
        WIDTH,
        HEIGHT,
    );
    relayout_if_dirty();
    assert!(find_text(&tree, "primary body"));
    state
        .args(&state.entries()[0])
        .set("label", ArgValue::Text("edited body".into()))
        .unwrap();
    relayout_if_dirty();
    assert!(find_text(&tree, "edited body"));
}

#[test]
fn an_empty_workshop_says_so() {
    let tree = lay_out(&WorkshopApp::new(Vec::new()));
    assert!(find_text(&tree, "No previews"));
}

#[test]
fn panels_on_the_right_take_their_size_in_width() {
    keep_layout(&[
        ("workshop.panel.position", "\"Right\""),
        ("workshop.sidebar.width", "300.0"),
    ]);
    let runtime = LocalApp(WorkshopApp::new(entries()));
    let tree = lay_out(&runtime.0);
    assert_eq!(region_width(&runtime, &tree, "Previews"), 300.0);
    assert_eq!(region_width(&runtime, &tree, "Panels"), PANEL_DEFAULT_SIZE);
}

#[test]
fn a_sidebar_width_out_of_range_is_kept_within_it() {
    keep_layout(&[("workshop.sidebar.width", "40.0")]);
    let runtime = LocalApp(WorkshopApp::new(entries()));
    let tree = lay_out(&runtime.0);
    let (narrowest, _) = sidebar_limits();
    assert_eq!(region_width(&runtime, &tree, "Previews"), narrowest);
}

fn sidebar_limits() -> (f32, f32) {
    WorkbenchTheme::light().sidebar.limits(ControlSize::Regular)
}

fn splitter(
    runtime: &LocalApp<WorkshopApp>,
    tree: &ComponentList,
    name: &str,
) -> telar::AccessNode {
    runtime
        .access_snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.role == telar::Role::Splitter && node.name == name)
        .unwrap_or_else(|| panic!("no splitter is announced as {name}"))
}

#[test]
fn each_splitter_is_named_and_reports_the_room_its_pane_has() {
    let runtime = LocalApp(WorkshopApp::new(entries()));
    let tree = lay_out(&runtime.0);
    let sidebar = splitter(&runtime, &tree, "Resize the sidebar")
        .value
        .as_ref()
        .and_then(telar::Value::reading)
        .expect("the sidebar's splitter carries its width");
    let (narrowest, widest) = sidebar_limits();
    assert_eq!(
        (sidebar.now(), sidebar.min(), sidebar.max()),
        (
            f64::from(WORKBENCH_SIDEBAR_WIDTH),
            f64::from(narrowest),
            f64::from(widest)
        )
    );
    let panels = splitter(&runtime, &tree, "Resize the panels")
        .value
        .as_ref()
        .and_then(telar::Value::reading)
        .expect("the panels' splitter carries their size");
    assert_eq!(panels.now(), f64::from(PANEL_DEFAULT_SIZE));
    assert_eq!(panels.min(), f64::from(PANEL_MIN_SIZE));
    let shared = splitter(&runtime, &tree, "Resize the sidebar").rect.height;
    assert!(
        (panels.max() - f64::from(shared * PANEL_MAX_FRACTION)).abs() < 0.5,
        "{} is not {PANEL_MAX_FRACTION} of {shared}",
        panels.max()
    );
}

#[test]
fn collapsed_panes_keep_their_sizes_for_when_they_open() {
    keep_layout(&[
        ("workshop.sidebar.open", "false"),
        (
            "workshop.panel.collapsed",
            r#"{"canvas":true,"matrix":true,"docs":true}"#,
        ),
        ("workshop.sidebar.width", "300.0"),
    ]);
    let runtime = LocalApp(WorkshopApp::new(entries()));
    let tree = lay_out(&runtime.0);
    let announced = runtime.access_snapshot(&tree.commands());
    assert!(
        !announced
            .iter()
            .any(|node| node.role == telar::Role::Navigation),
        "a folded sidebar is not announced"
    );
    assert_eq!(runtime.0.entries.len(), 2);
    let folded = splitter(&runtime, &tree, "Resize the panels")
        .value
        .as_ref()
        .and_then(telar::Value::reading)
        .unwrap()
        .now();
    assert!(
        folded > 0.0 && folded < f64::from(crate::panels::HEADER_HEIGHT) + 4.0,
        "folded down to the strip of tabs: {folded}"
    );
    assert!(
        find_text(&tree, "primary body"),
        "the canvas takes the room"
    );
}

#[test]
#[should_panic(expected = "preview id `fake--button--primary` names 2 previews")]
fn previews_sharing_an_id_are_reported() {
    let mut entries = entries();
    entries.push(entries[0]);
    let _ = WorkshopApp::new(entries);
}

#[test]
fn a_requested_component_mounts_its_first_preview() {
    let mut app = WorkshopApp::new(vec![
        PreviewEntry::new("fake--field--a", "field", "A", |ctx| {
            label(ctx, "field body")
        }),
        PreviewEntry::new("fake--button--a", "button", "A", |ctx| {
            label(ctx, "button body")
        }),
    ]);
    app.requested = PreviewRequest::new(None, Some("button"));
    let tree = lay_out(&app);
    assert!(find_text(&tree, "button body"));
    assert!(!find_text(&tree, "field body"));
}

#[test]
fn a_requested_id_beats_a_requested_component_on_the_app() {
    let mut app = WorkshopApp::new(vec![
        PreviewEntry::new("fake--field--a", "field", "A", |ctx| {
            label(ctx, "field body")
        }),
        PreviewEntry::new("fake--button--a", "button", "A", |ctx| {
            label(ctx, "button body")
        }),
    ]);
    app.requested = PreviewRequest::new(Some("fake--field--a"), Some("button"));
    let tree = lay_out(&app);
    assert!(find_text(&tree, "field body"));
}

#[test]
fn without_its_chrome_the_workshop_is_the_preview_alone() {
    telar::hot_restore_json(r#"{"@workshop/chrome":"false"}"#);
    let runtime = LocalApp(WorkshopApp::new(entries()).project_name("bench"));
    let tree = lay_out(&runtime.0);
    assert!(find_text(&tree, "primary body"));
    let announced = runtime.access_snapshot(&tree.commands());
    for name in ["Previews", "Panels", "Canvas tools", "Remount", "Copy link"] {
        assert!(
            !announced.iter().any(|node| node.name == name),
            "{name} is shown"
        );
    }
    for text in ["bench", "Primary"] {
        assert!(!find_text(&tree, text), "{text} is drawn");
    }
}
