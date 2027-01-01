use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use telar::Variant;
use telar::backend::{AppRuntime, LocalApp, for_each_with_matrix, transform_clip_rect};
use telar::preview::{
    ArgSpec, ArgValue, ControlKind, PreviewContext, PreviewEntry, PropDefault, PropField,
    PropsSchema,
};
use telar::testing::{Scoped, center, key_with, mount, press, release, route, texts};
use telar::{
    AccessNode, App, Color, ComponentList, DrawCommand, Event, Key, LayoutError, LayoutItem,
    LayoutStyle, ModifiersState, NamedKey, Rect, Role, StyledContainer, Text, TextStyle, box_item,
};
use telar_components::{ButtonProps, button};

use crate::WorkshopApp;
use crate::test_support::{control, keep_layout, settle};

const WIDTH: u32 = 1600;
const HEIGHT: u32 = 1800;
const BADGE: &str = "fake--badge--all";
const LIVE: &str = "fake--badge--live";
const BARE: &str = "fake--badge--bare";
const FIRING: &str = "fake--fire--all";
const TELLING: &str = "fake--socket--telling";
const WAITING: &str = "fake--feed--waiting";

#[derive(Clone, Copy, Debug, PartialEq, telar::PreviewArg)]
enum Tone {
    Warm,
    Cool,
}

#[derive(Clone, Copy, Debug, PartialEq, telar::PreviewArg)]
enum Day {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
}

#[derive(Debug)]
struct Shape(u8);

fn text_control() -> ControlKind {
    ControlKind::TEXT
}

fn count_control() -> ControlKind {
    ControlKind::INTEGER.range(0.0, 10.0).slider()
}

fn size_control() -> ControlKind {
    ControlKind::FLOAT.range(0.0, 4.0).step(1.0)
}

fn multiline() -> ControlKind {
    ControlKind::MULTILINE
}

static FIELDS: [PropField; 2] = [
    PropField::new("label", "Reactive<String>", text_control)
        .doc("The text on the badge.")
        .default(PropDefault::Expr("\"Save\"")),
    PropField::new("count", "u32", count_control).doc("How many it counts."),
];

static SCHEMA: PropsSchema = PropsSchema::new("BadgeProps", "A badge.").fields(&FIELDS);

fn schema() -> &'static PropsSchema {
    &SCHEMA
}

static DECLARED: [ArgSpec; 2] = [
    ArgSpec::new("notes").control(multiline),
    ArgSpec::new("size").control(size_control),
];

fn line(text: String) -> Result<Box<dyn LayoutItem>, LayoutError> {
    Ok(box_item(Text::new(
        move || text.clone(),
        LayoutStyle::new(),
        || TextStyle::new(13.0, Color::BLACK),
    )?))
}

fn column(lines: Vec<Box<dyn LayoutItem>>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    Ok(box_item(StyledContainer::new(
        LayoutStyle::new().flex_column(),
        |_| Default::default(),
        lines,
    )?))
}

fn badge(ctx: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let label: String = ctx.arg("label", "Save".to_string());
    let count: u32 = ctx.arg("count", 3);
    let size: f32 = ctx.arg("size", 1.5);
    let on: bool = ctx.arg("on", false);
    let tint: Color = ctx.arg("tint", Color::from_hex("#ff0000").unwrap());
    let tone: Tone = ctx.arg("tone", Tone::Warm);
    let day: Day = ctx.arg("day", Day::Monday);
    let variant: Variant = ctx.arg("variant", Variant::Solid);
    let note: Option<String> = ctx.arg("note", None);
    let notes: String = ctx.arg("notes", String::new());
    let shape = telar::__preview_arg!(ctx, "shape", Shape(3));
    column(vec![
        line(format!("label={label}"))?,
        line(format!("count={count}"))?,
        line(format!("size={size}"))?,
        line(format!("on={on}"))?,
        line(format!("tint={}", ArgValue::Color(tint)))?,
        line(format!("tone={tone:?}"))?,
        line(format!("day={day:?}"))?,
        line(format!("variant={variant:?}"))?,
        line(format!("note={note:?}"))?,
        line(format!("notes={notes}"))?,
        line(format!("shape={}", shape.0))?,
    ])
}

thread_local! {
    static LIVE_BUILDS: Cell<u32> = const { Cell::new(0) };
}

fn live(ctx: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    LIVE_BUILDS.with(|builds| builds.set(builds.get() + 1));
    let on = ctx.signal("lit", false);
    Ok(box_item(Text::new(
        move || format!("lit={}", on.get()),
        LayoutStyle::new(),
        || TextStyle::new(13.0, Color::BLACK),
    )?))
}

fn bare(_: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    line("bare body".to_string())
}

fn firing(ctx: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let log = ctx.actions();
    let fired = Rc::new(Cell::new(0u32));
    let fire = button(
        ButtonProps::props()
            .label("Fire")
            .on_press(move |_| {
                fired.set(fired.get() + 1);
                log.log("on_fire", vec![fired.get().to_string()]);
            })
            .build(),
    )?;
    let pick = button(
        ButtonProps::props()
            .label("Pick")
            .on_press(move |_| log.log("on_pick", vec!["\"apple\"".to_string(), "2".to_string()]))
            .build(),
    )?;
    column(vec![fire, pick])
}

thread_local! {
    static RECEIVED: Cell<u32> = const { Cell::new(0) };
}

/// What a widget holds and draws nowhere: how many times it connected, and what it received, which no signal says.
struct Socket {
    attempts: telar::RwSignal<u32>,
}

impl telar::panels::Panel for Socket {
    fn title(&self) -> String {
        "Socket".into()
    }

    fn describe(&self, view: &mut telar::panels::View) {
        let attempts = self.attempts;
        view.fact("Attempts", format!("{} so far", attempts.get()));
        view.fact("Received", format!("{} messages", RECEIVED.get()));
        view.button("Reconnect", move || attempts.update(|count| *count += 1));
    }
}

fn telling(_: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    telar::panels::register(|| Socket {
        attempts: telar::signal(1),
    });
    line("a socket".to_string())
}

fn wait_for_an_answer(name: &'static str) {
    telar::spawn_future(telar::wait(Duration::from_secs(3600)), |()| {}).named(name);
}

fn waiting(_: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    wait_for_an_answer("the socket answers");
    line("a socket".to_string())
}

fn entries() -> Vec<PreviewEntry> {
    vec![
        PreviewEntry::new(BADGE, "badge", "All", badge)
            .props(schema)
            .args(&DECLARED),
        PreviewEntry::new(LIVE, "badge", "Live", live),
        PreviewEntry::new(BARE, "badge", "Bare", bare),
        PreviewEntry::new(FIRING, "fire", "All", firing),
        PreviewEntry::new(TELLING, "socket", "Telling", telling),
        PreviewEntry::new(WAITING, "feed", "Waiting", waiting),
    ]
}

struct Workshop {
    runtime: LocalApp<WorkshopApp>,
    tree: Scoped<ComponentList>,
}

impl Workshop {
    fn open(entries: Vec<PreviewEntry>, id: &str) -> Self {
        Self::open_at(entries, id, WIDTH)
    }

    fn open_at(entries: Vec<PreviewEntry>, id: &str, width: u32) -> Self {
        telar::testing::install_test_face();
        keep_layout(&[("workshop.panel.size", "1000.0")]);
        let runtime = LocalApp(WorkshopApp::new(entries).select(id));
        let tree = mount(|| runtime.0.root(), width, HEIGHT);
        let workshop = Self { runtime, tree };
        settle(&workshop.tree);
        workshop
    }

    fn draws(&self, text: &str) -> bool {
        texts(&self.tree).iter().any(|drawn| drawn == text)
    }

    fn access(&self) -> Vec<AccessNode> {
        self.runtime.access_snapshot(&self.tree.commands())
    }

    fn control(&self, role: Role, name: &str) -> AccessNode {
        control(&self.access(), role, name)
    }

    fn dispatch(&mut self, event: Event) {
        route(&mut self.tree, &event);
        settle(&self.tree);
    }

    fn click(&mut self, role: Role, name: &str) {
        let rect = self.control(role, name).rect;
        self.press_at(rect);
    }

    fn press_at(&mut self, rect: Rect) {
        let (x, y) = center(rect);
        self.dispatch(press(x, y));
        self.dispatch(release(x, y));
    }

    fn key(&mut self, key: Key) {
        self.dispatch(key_with(key, ModifiersState::default()));
    }

    fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            self.key(Key::Char(c));
        }
    }

    /// Focuses the field, empties it and types `text` in.
    fn retype(&mut self, role: Role, name: &str, text: &str) {
        self.click(role, name);
        self.key(Key::Named(NamedKey::End));
        for _ in 0..16 {
            self.key(Key::Named(NamedKey::Backspace));
        }
        self.type_text(text);
    }

    /// Presses the first string drawn that contains `needle`, wherever it is drawn: in the chrome or inside a canvas.
    fn press_text(&mut self, needle: &str) {
        let mut found = None;
        for_each_with_matrix(&self.tree.commands(), |command, matrix| {
            if let DrawCommand::Text { text, rect, .. } = command
                && found.is_none()
                && text.contains(needle)
            {
                found = Some(transform_clip_rect(matrix, *rect));
            }
        });
        let rect = found.unwrap_or_else(|| panic!("{needle} is not drawn"));
        self.press_at(rect);
    }

    /// What is drawn on the control `name`.
    fn texts_in(&self, role: Role, name: &str) -> Vec<String> {
        let control = self.control(role, name).rect;
        let mut found = Vec::new();
        for_each_with_matrix(&self.tree.commands(), |command, matrix| {
            if let DrawCommand::Text { text, rect, .. } = command {
                let (x, y) = center(transform_clip_rect(matrix, *rect));
                if control.contains(x as f32, y as f32) {
                    found.push(text.to_string());
                }
            }
        });
        found
    }

    fn shows_tab(&self, name: &str) -> bool {
        self.control(Role::Tab, name).toggled == Some(telar::Toggled::On)
    }
}

#[test]
fn every_arg_gets_a_row_and_the_preview_its_defaults() {
    let workshop = Workshop::open(entries(), BADGE);
    for text in [
        "label=Save",
        "count=3",
        "size=1.5",
        "on=false",
        "tint=#ff0000",
        "tone=Warm",
        "day=Monday",
        "note=None",
        "notes=",
        "shape=3",
    ] {
        assert!(workshop.draws(text), "the preview draws {text}");
    }
    for name in [
        "label", "count", "size", "on", "tint", "tone", "day", "note", "notes", "shape",
    ] {
        assert!(workshop.draws(name), "a row names {name}");
    }
    for heading in ["Controls", "Name", "Value", "Default", "Description"] {
        assert!(workshop.draws(heading), "the panel draws {heading}");
    }
}

#[test]
fn a_linked_prop_shows_its_type_default_and_doc() {
    let workshop = Workshop::open(entries(), BADGE);
    for text in [
        "Reactive<String>",
        "\"Save\"",
        "The text on the badge.",
        "u32",
        "How many it counts.",
    ] {
        assert!(workshop.draws(text), "the panel draws {text}");
    }
}

#[test]
fn an_arg_without_a_prop_shows_what_its_control_says_of_it() {
    let workshop = Workshop::open(entries(), BADGE);
    for text in [
        "bool",
        "float",
        "Color",
        "Warm | Cool",
        "Option<String>",
        "1.5",
        "false",
    ] {
        assert!(workshop.draws(text), "the panel draws {text}");
    }
}

#[test]
fn a_read_only_row_shows_its_value() {
    let workshop = Workshop::open(entries(), BADGE);
    assert!(workshop.draws("Shape(3)"));
}

#[test]
fn every_control_is_named_by_its_arg() {
    let workshop = Workshop::open(entries(), BADGE);
    workshop.control(Role::Switch, "on");
    workshop.control(Role::TextInput, "label");
    workshop.control(Role::Slider, "count");
    workshop.control(Role::TextInput, "tint");
    workshop.control(Role::MultilineTextInput, "notes");
    workshop.control(Role::Switch, "Unset note");
    let nodes = workshop.access();
    let named = |role: Role, name: &str| {
        nodes
            .iter()
            .any(|node| node.role == role && node.name.starts_with(name))
    };
    assert!(named(Role::SpinButton, "size"), "{nodes:#?}");
    assert!(named(Role::ComboBox, "day"), "{nodes:#?}");
}

#[test]
fn a_toggle_sets_its_arg_and_the_preview_builds_again() {
    let mut workshop = Workshop::open(entries(), BADGE);
    workshop.click(Role::Switch, "on");
    assert!(workshop.draws("on=true"));
}

#[test]
fn a_text_input_sets_its_arg_as_it_is_typed() {
    let mut workshop = Workshop::open(entries(), BADGE);
    workshop.click(Role::TextInput, "label");
    workshop.key(Key::Named(NamedKey::End));
    workshop.type_text("!");
    assert!(workshop.draws("label=Save!"));
}

#[test]
fn a_multiline_field_sets_its_arg() {
    let mut workshop = Workshop::open(entries(), BADGE);
    workshop.click(Role::MultilineTextInput, "notes");
    workshop.type_text("hi");
    assert!(workshop.draws("notes=hi"));
}

#[test]
fn a_number_field_steps_its_arg() {
    let mut workshop = Workshop::open(entries(), BADGE);
    let size = workshop
        .access()
        .into_iter()
        .find(|node| node.role == Role::SpinButton && node.name.starts_with("size"))
        .expect("the size field is listed");
    workshop.click(Role::SpinButton, &size.name);
    workshop.key(Key::Named(NamedKey::ArrowUp));
    assert!(workshop.draws("size=2.5"));
}

#[test]
fn a_ranged_number_is_a_field_that_keeps_to_its_range() {
    let mut workshop = Workshop::open(entries(), BADGE);
    let size = workshop
        .access()
        .into_iter()
        .find(|node| node.role == Role::SpinButton && node.name.starts_with("size"))
        .expect("a ranged number is still a number field");
    assert_eq!(
        size.value
            .as_ref()
            .and_then(telar::Value::reading)
            .map(|value| (value.min(), value.max())),
        Some((0.0, 4.0))
    );
    workshop.click(Role::SpinButton, &size.name);
    workshop.key(Key::Named(NamedKey::End));
    assert!(
        workshop.draws("size=4"),
        "End goes to the range's end and no further"
    );
}

#[test]
fn a_number_asked_for_as_a_slider_is_one() {
    let mut workshop = Workshop::open(entries(), BADGE);
    let count = workshop.control(Role::Slider, "count");
    assert_eq!(
        count
            .value
            .as_ref()
            .and_then(telar::Value::reading)
            .map(|value| (value.min(), value.max())),
        Some((0.0, 10.0))
    );
    workshop.click(Role::Slider, "count");
    workshop.key(Key::Named(NamedKey::ArrowRight));
    assert!(
        workshop.draws("count=4"),
        "a press on the thumb takes the keyboard where it stands, at 3, and → steps once"
    );
}

#[test]
fn a_color_field_sets_its_arg_once_it_reads_as_one() {
    let mut workshop = Workshop::open(entries(), BADGE);
    workshop.retype(Role::TextInput, "tint", "#00ff00");
    assert!(workshop.draws("tint=#00ff00"));
}

#[test]
fn a_short_choice_is_segmented() {
    let mut workshop = Workshop::open(entries(), BADGE);
    workshop.click(Role::Tab, "Cool");
    assert!(workshop.draws("tone=Cool"));
}

#[test]
fn a_word_of_the_vocabulary_is_chosen_and_kept_by_the_word_a_rsx_writes() {
    let mut workshop = Workshop::open(entries(), BADGE);
    workshop.click(Role::Tab, "ghost");
    assert!(workshop.draws("variant=Ghost"));
    let kept = telar::hot_snapshot_json();
    assert!(kept.contains(r#"{\"variant\":\"ghost\"}"#), "{kept}");
}

#[test]
fn a_choice_kept_by_its_variant_name_before_the_words_loads_as_the_default() {
    telar::hot_restore_json(
        r#"{"@telar/preview.args/fake--badge--all":"{\"variant\":\"Outline\"}"}"#,
    );
    let workshop = Workshop::open(entries(), BADGE);
    assert!(workshop.draws("variant=Solid"));
}

#[test]
fn a_long_choice_is_a_select() {
    let mut workshop = Workshop::open(entries(), BADGE);
    let day = workshop
        .access()
        .into_iter()
        .find(|node| node.role == Role::ComboBox && node.name.starts_with("day"))
        .expect("the day select is listed");
    workshop.click(Role::ComboBox, &day.name);
    workshop.click(Role::Option, "Friday");
    assert!(workshop.draws("day=Friday"));
}

#[test]
fn an_optional_arg_is_set_by_its_control_and_unset_by_its_switch() {
    let mut workshop = Workshop::open(entries(), BADGE);
    assert_eq!(
        workshop.control(Role::Switch, "Unset note").toggled,
        Some(telar::Toggled::On)
    );
    workshop.click(Role::TextInput, "note");
    workshop.type_text("hi");
    assert!(workshop.draws("note=Some(\"hi\")"));
    assert_eq!(
        workshop.control(Role::Switch, "Unset note").toggled,
        Some(telar::Toggled::Off)
    );
    workshop.click(Role::Switch, "Unset note");
    assert!(workshop.draws("note=None"));
    workshop.click(Role::Switch, "Unset note");
    assert!(
        workshop.draws("note=Some(\"hi\")"),
        "setting it again restores what the control shows"
    );
}

#[test]
fn a_live_arg_reaches_the_preview_without_building_it_again() {
    let mut workshop = Workshop::open(entries(), LIVE);
    let builds = LIVE_BUILDS.with(Cell::get);
    workshop.click(Role::Switch, "lit");
    assert!(workshop.draws("lit=true"));
    assert_eq!(LIVE_BUILDS.with(Cell::get), builds);
}

#[test]
fn an_edited_arg_offers_its_own_reset() {
    let mut workshop = Workshop::open(entries(), BADGE);
    assert!(!workshop.draws("Reset"), "nothing to reset yet");
    workshop.click(Role::Switch, "on");
    workshop.click(Role::TextInput, "label");
    workshop.type_text("x");
    workshop.click(Role::Button, "Reset label");
    assert!(workshop.draws("label=Save"));
    assert!(workshop.draws("on=true"), "only its own arg goes back");
    workshop.control(Role::Button, "Reset on");
    assert!(
        !workshop
            .access()
            .iter()
            .any(|node| node.name == "Reset label"),
        "a reset arg offers no reset"
    );
}

#[test]
fn reset_all_puts_every_arg_back() {
    let mut workshop = Workshop::open(entries(), BADGE);
    assert!(!workshop.draws("Reset all"));
    workshop.click(Role::Switch, "on");
    workshop.click(Role::Tab, "Cool");
    workshop.click(Role::Button, "Reset all");
    assert!(workshop.draws("on=false"));
    assert!(workshop.draws("tone=Warm"));
    assert!(!workshop.draws("Reset all"));
    assert_eq!(
        workshop.control(Role::Switch, "on").toggled,
        Some(telar::Toggled::Off)
    );
}

#[test]
fn edited_args_survive_a_hot_reload() {
    let mut workshop = Workshop::open(entries(), BADGE);
    workshop.click(Role::Switch, "on");
    let snapshot = telar::hot_snapshot_json();
    drop(workshop);
    telar::hot_restore_json(&snapshot);
    let workshop = Workshop::open(entries(), BADGE);
    assert!(workshop.draws("on=true"));
    assert_eq!(
        workshop.control(Role::Switch, "on").toggled,
        Some(telar::Toggled::On)
    );
    workshop.control(Role::Button, "Reset on");
}

#[test]
fn a_preview_without_args_says_so_and_how_to_give_it_some() {
    let workshop = Workshop::open(entries(), BARE);
    assert!(workshop.draws("This preview has no args"));
    assert!(workshop.draws(".label(p.arg(\"label\", \"Save\"))"));
}

#[test]
fn the_controls_tab_counts_the_preview_s_args() {
    let workshop = Workshop::open(entries(), LIVE);
    let drawn = crate::test_support::drawn(&workshop.tree);
    let at = |text: &str| {
        drawn
            .iter()
            .find(|drawn| drawn.text == text)
            .unwrap_or_else(|| panic!("{text} is drawn"))
            .rect
    };
    let (controls, actions) = (at("Controls"), at("Actions"));
    assert!(
        drawn.iter().any(|drawn| drawn.text == "1"
            && drawn.rect.x > controls.x
            && drawn.rect.x < actions.x
            && (drawn.rect.y - controls.y).abs() < controls.height),
        "one arg, counted after the tab's name"
    );
}

#[test]
fn nothing_selected_says_so() {
    let workshop = Workshop::open(Vec::new(), BADGE);
    assert!(workshop.draws("Nothing selected"));
}

#[test]
fn the_controls_tab_is_shown_first_and_the_actions_tab_beside_it() {
    let workshop = Workshop::open(entries(), FIRING);
    assert!(workshop.shows_tab("Controls"));
    assert!(!workshop.shows_tab("Actions"));
}

#[test]
fn a_press_in_the_preview_lists_the_call_with_its_payload() {
    let mut workshop = Workshop::open(entries(), FIRING);
    workshop.click(Role::Tab, "Actions");
    assert!(workshop.shows_tab("Actions"));
    assert!(workshop.draws("No actions yet"));
    assert!(workshop.draws(
        "Each call of a callback the preview hands its component, such as on_press, is listed here as it happens."
    ));
    workshop.press_text("Pick");
    for text in ["#1", "on_pick", "\"apple\", 2"] {
        assert!(workshop.draws(text), "the log draws {text}");
    }
    workshop.press_text("Fire");
    assert!(workshop.draws("#2"));
    assert!(workshop.draws("on_fire"));
    let drawn = texts(&workshop.tree);
    let position = |needle: &str| drawn.iter().position(|text| text == needle);
    assert!(
        position("on_fire") < position("on_pick"),
        "the newest call is listed first: {drawn:?}"
    );
}

#[test]
fn the_tab_counts_the_calls_whichever_panel_is_shown() {
    let mut workshop = Workshop::open(entries(), FIRING);
    workshop.press_text("Fire");
    workshop.press_text("Fire");
    workshop.press_text("Pick");
    assert!(workshop.shows_tab("Controls"));
    assert!(workshop.draws("3"), "the Actions tab carries the count");
}

#[test]
fn the_filter_keeps_the_calls_whose_name_or_payload_match() {
    let mut workshop = Workshop::open(entries(), FIRING);
    workshop.click(Role::Tab, "Actions");
    workshop.press_text("Fire");
    workshop.press_text("Pick");
    workshop.click(Role::TextInput, "Filter actions");
    workshop.type_text("APPLE");
    assert!(workshop.draws("on_pick"));
    assert!(!workshop.draws("on_fire"));
    workshop.retype(Role::TextInput, "Filter actions", "fire");
    assert!(workshop.draws("on_fire"));
    assert!(!workshop.draws("on_pick"));
    workshop.retype(Role::TextInput, "Filter actions", "nothing");
    assert!(workshop.draws("No actions match the filter"));
}

#[test]
fn clear_empties_the_log_and_drops_the_count() {
    let mut workshop = Workshop::open(entries(), FIRING);
    workshop.click(Role::Tab, "Actions");
    workshop.press_text("Fire");
    workshop.press_text("Fire");
    assert!(workshop.draws("2"), "the tab counts two calls");
    workshop.click(Role::Button, "Clear");
    assert!(workshop.draws("No actions yet"));
    assert!(!workshop.draws("2"), "the count goes with the calls");
    assert!(!workshop.draws("on_fire"));
    workshop.press_text("Fire");
    assert!(workshop.draws("#3"), "numbering carries on after a clear");
    assert!(workshop.draws("1"), "the count starts again");
}

#[test]
fn the_arrows_move_along_the_tabs() {
    let mut workshop = Workshop::open(entries(), FIRING);
    workshop.click(Role::Tab, "Controls");
    workshop.key(Key::Named(NamedKey::ArrowRight));
    assert!(workshop.shows_tab("Actions"));
    for tab in [
        "Interactions",
        "Layout",
        "Accessibility",
        "State",
        "Snapshot",
    ] {
        workshop.key(Key::Named(NamedKey::ArrowRight));
        assert!(workshop.shows_tab(tab));
    }
    workshop.key(Key::Named(NamedKey::ArrowRight));
    assert!(workshop.shows_tab("Controls"), "the strip wraps at its end");
    workshop.key(Key::Named(NamedKey::End));
    assert!(workshop.shows_tab("Snapshot"));
}

#[test]
fn the_panel_shown_survives_a_hot_reload() {
    let mut workshop = Workshop::open(entries(), FIRING);
    workshop.click(Role::Tab, "Actions");
    let snapshot = telar::hot_snapshot_json();
    drop(workshop);
    telar::hot_restore_json(&snapshot);
    let workshop = Workshop::open(entries(), FIRING);
    assert!(workshop.shows_tab("Actions"));
}

#[test]
fn matching_lists_the_newest_first_and_ignores_case() {
    use telar::preview::ActionCall;

    let calls = [
        ActionCall::new(1, "on_press", Vec::new()),
        ActionCall::new(2, "on_change", vec!["\"Apple\"".to_string()]),
        ActionCall::new(3, "on_press", Vec::new()),
    ];
    let seqs = |filter: &str| -> Vec<u64> {
        super::actions::matching(&calls, filter)
            .iter()
            .map(|call| call.seq)
            .collect()
    };
    assert_eq!(seqs(""), [3, 2, 1]);
    assert_eq!(seqs("  "), [3, 2, 1]);
    assert_eq!(seqs("PRESS"), [3, 1]);
    assert_eq!(seqs("apple"), [2]);
    assert!(seqs("pear").is_empty());
}

fn inspected(id: &str) -> (crate::state::WorkshopState, Scoped<ComponentList>) {
    telar::testing::install_test_face();
    keep_layout(&[("workshop.panel.size", "1000.0")]);
    let request = telar::preview::host::PreviewRequest::new(Some(id), None);
    let state = crate::state::WorkshopState::new(entries().into(), &request);
    let tree = mount(
        || {
            let chrome =
                telar_devtools::workbench_scope(|| crate::shell::shell(&state, None)).unwrap();
            box_item(chrome)
        },
        WIDTH,
        HEIGHT,
    );
    settle(&tree);
    (state, tree)
}

#[test]
fn the_layout_panel_lists_the_preview_s_components_with_its_root_chosen() {
    let (state, tree) = inspected(FIRING);
    state.panel_tab().set(crate::state::PanelTab::Layout);
    settle(&tree);
    let shown = texts(&tree);
    for expected in ["StyledContainer", "Outline", "Measure"] {
        assert!(
            shown.iter().any(|text| text == expected),
            "{expected:?} is shown: {shown:?}"
        );
    }
    for host in ["SurfaceRoot", "ReactiveList", "Region", "ErrorBoundary"] {
        assert!(
            !shown.iter().any(|text| text == host),
            "{host} is the workshop's, not the preview's: {shown:?}"
        );
    }
    let inspection = state.inspection();
    let nodes = inspection.nodes();
    let root = nodes
        .first()
        .expect("the inspection follows the mounted canvas");
    assert_eq!(root.depth, 0);
    assert_eq!(
        inspection.selected_node().map(|node| node.id),
        Some(root.id),
        "the preview's root is chosen"
    );
}

/// The acceptance the inspection panels are built for: what the canvas's own panels show is what the whole window shows of it, placed where the window draws it.
#[test]
fn the_canvas_panels_agree_with_a_reading_of_the_whole_window() {
    let (state, tree) = inspected(FIRING);
    state.panel_tab().set(crate::state::PanelTab::Accessibility);
    settle(&tree);
    let inspection = state.inspection();
    let placement = inspection.placement();
    let place = |rect: Rect| transform_clip_rect(placement, rect);

    let canvas = inspection
        .audit()
        .expect("the accessibility panel reads the canvas");
    let window = telar::inspect::audit(&tree.commands(), None);
    assert!(
        canvas.nodes.iter().any(|node| node.name == "Fire"),
        "{:#?}",
        canvas.nodes
    );
    for node in &canvas.nodes {
        assert!(
            window.nodes.iter().any(|seen| seen.name == node.name
                && seen.role == node.role
                && seen.rect == place(node.rect)),
            "the window tells a reader of {:?} where the canvas sits: {:#?}",
            node.name,
            window.nodes
        );
    }
    for violation in &canvas.violations {
        assert!(
            window
                .violations
                .iter()
                .any(|seen| seen.rule == violation.rule && seen.rect == violation.rect.map(place)),
            "the window finds {violation} too"
        );
    }

    let mut walked = Vec::new();
    tree.walk_tree(&mut walked);
    for node in inspection.nodes().iter() {
        assert!(
            walked
                .iter()
                .any(|seen| *seen.name == *node.name && seen.rect == place(node.rect)),
            "the window's walk has {} where the canvas sits",
            node.name
        );
    }
}

#[test]
fn the_selected_component_is_marked_over_the_canvas_where_the_window_draws_it() {
    let (state, tree) = inspected(FIRING);
    state.panel_tab().set(crate::state::PanelTab::Layout);
    settle(&tree);
    let inspection = state.inspection();
    let chosen = inspection
        .nodes()
        .iter()
        .find(|node| node.depth > 0 && node.rect.width > 0.0 && node.rect.height > 0.0)
        .cloned()
        .expect("the canvas mounted something to choose");
    inspection.select(Some(chosen.id));
    settle(&tree);

    let expected = transform_clip_rect(inspection.placement(), chosen.rect);
    let mut stroked = Vec::new();
    for_each_with_matrix(&tree.commands(), |command, matrix| {
        if let DrawCommand::Rect { rect, style } = command
            && style.border.is_some()
            && style.fill.is_none()
        {
            stroked.push(transform_clip_rect(matrix, *rect));
        }
    });
    let close = |a: Rect, b: Rect| {
        (a.x - b.x).abs() < 0.01
            && (a.y - b.y).abs() < 0.01
            && (a.width - b.width).abs() < 0.01
            && (a.height - b.height).abs() < 0.01
    };
    assert!(
        stroked.iter().any(|rect| close(*rect, expected)),
        "{expected:?} is outlined among {stroked:?}"
    );
}

/// Beside tabs that need the room, a panel's tools fold behind one menu, offering each as a row, before the tabs have to scroll.
#[test]
fn a_panel_s_tools_fold_behind_a_menu_where_the_tabs_need_the_room() {
    let mut workshop = Workshop::open_at(entries(), FIRING, 560);
    workshop.click(Role::Tab, "Interactions");
    assert!(
        workshop
            .access()
            .iter()
            .all(|node| node.name != "Run on mount"),
        "no switch on the strip"
    );
    workshop.click(Role::Button, "More panel tools");
    let rows: Vec<String> = workshop
        .access()
        .into_iter()
        .filter(|node| matches!(node.role, Role::MenuItem | Role::MenuItemCheckBox))
        .map(|node| node.name)
        .collect();
    assert_eq!(rows, ["Run on mount", "Replay"]);
}

#[test]
fn a_panel_s_tools_stand_on_the_strip_where_there_is_room() {
    let mut workshop = Workshop::open(entries(), FIRING);
    workshop.click(Role::Tab, "Interactions");
    assert!(
        workshop
            .control(Role::Switch, "Run on mount")
            .toggled
            .is_some()
    );
    assert!(
        workshop
            .access()
            .iter()
            .all(|node| node.name != "More panel tools")
    );
}

/// The arrow folds the panels down to their tabs, and choosing a tab, the one shown included, brings them back.
#[test]
fn the_arrow_folds_the_panels_to_their_tabs_and_a_tab_unfolds_them() {
    let mut workshop = Workshop::open(entries(), FIRING);
    workshop.click(Role::Button, "Fold the panels");
    assert!(
        workshop
            .access()
            .iter()
            .any(|node| node.name == "Unfold the panels")
    );
    assert!(
        workshop
            .access()
            .iter()
            .any(|node| node.role == Role::Tab && node.name == "Controls"),
        "the tabs stay"
    );
    workshop.click(Role::Tab, "Controls");
    assert!(
        workshop
            .access()
            .iter()
            .any(|node| node.name == "Fold the panels")
    );
}

/// Every editor fills its cell, so a text field, a number field and a color field beside its swatch end where the column does.
#[test]
fn the_fields_of_the_value_column_end_together() {
    let workshop = Workshop::open(entries(), BADGE);
    let nodes = workshop.access();
    let end = |role: Role, name: &str| {
        let rect = nodes
            .iter()
            .find(|node| node.role == role && node.name.starts_with(name))
            .unwrap_or_else(|| panic!("{name} is listed"))
            .rect;
        rect.x + rect.width
    };
    let label = end(Role::TextInput, "label");
    assert_eq!(end(Role::SpinButton, "size"), label);
    assert_eq!(end(Role::TextInput, "tint"), label);
}

const LEVEL: &str = "fake--level--all";

fn level_control() -> ControlKind {
    ControlKind::FLOAT.range(0.0, 1.0).slider()
}

static LEVEL_ARGS: [ArgSpec; 1] = [ArgSpec::new("level").control(level_control)];

fn level(ctx: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let level: f32 = ctx.arg("level", 0.5);
    line(format!("level={level}"))
}

/// The level slider's reading, as a reader hears it.
fn reading(workshop: &Workshop) -> f64 {
    workshop
        .control(Role::Slider, "level")
        .value
        .as_ref()
        .and_then(telar::Value::reading)
        .map(|value| value.now())
        .expect("a slider reads as a number")
}

/// A slider in a side panel steps finer on Alt with an arrow: the focused control answers before the workshop's shortcut table, which binds Alt+← to the previous component and hears only what the slider left.
#[test]
fn alt_with_an_arrow_steps_a_panel_s_slider_finer_rather_than_change_the_component() {
    let mut entries = entries();
    entries.push(PreviewEntry::new(LEVEL, "level", "All", level).args(&LEVEL_ARGS));
    let mut workshop = Workshop::open(entries, LEVEL);
    workshop.click(Role::Slider, "level");
    let before = reading(&workshop);
    let alt = ModifiersState {
        is_alt: true,
        ..ModifiersState::default()
    };
    workshop.dispatch(key_with(Key::Named(NamedKey::ArrowLeft), alt));
    let after = reading(&workshop);
    assert!(
        after < before && before - after < 0.05 - 1e-6,
        "a step finer than a plain arrow's, from {before} to {after}"
    );
    assert!(
        texts(&workshop.tree)
            .iter()
            .any(|drawn| drawn.starts_with("level=")),
        "the component and its preview stay where they were"
    );
}

#[test]
fn a_panel_the_preview_registers_is_counted_shown_and_pressed_on_its_tab() {
    let mut workshop = Workshop::open(entries(), TELLING);
    assert!(workshop.shows_tab("Controls"));
    assert_eq!(
        workshop.texts_in(Role::Tab, "State"),
        ["State", "1"],
        "the tab counts it before it is shown"
    );

    workshop.click(Role::Tab, "State");
    for text in ["Attempts", "1 so far", "0 messages"] {
        assert!(workshop.draws(text), "the panel draws {text}");
    }
    workshop.click(Role::Button, "Reconnect");
    assert!(workshop.draws("2 so far"));
}

/// Nothing on the canvas moves with it, so no layout pass says it is time to read it again.
#[test]
fn a_panel_on_show_follows_state_that_draws_nothing() {
    let mut workshop = Workshop::open(entries(), TELLING);
    workshop.click(Role::Tab, "State");
    RECEIVED.set(3);
    telar::testing::advance_time(Duration::from_millis(100));
    settle(&workshop.tree);
    assert!(workshop.draws("3 messages"));
}

#[test]
fn another_preview_drops_the_panels_of_the_last() {
    let (state, tree) = inspected(TELLING);
    state.panel_tab().set(crate::state::PanelTab::State);
    settle(&tree);
    assert_eq!(state.panels().count(), 1);

    state.select(BARE);
    settle(&tree);
    assert_eq!(state.panels().count(), 0);
    let shown = texts(&tree);
    assert!(shown.iter().any(|text| text == "No panels"), "{shown:?}");
}

#[test]
fn the_work_a_preview_starts_is_listed_and_canceled_on_its_tab_and_the_workshop_s_own_is_not() {
    wait_for_an_answer("the workshop loads");
    let mut workshop = Workshop::open(entries(), WAITING);
    assert_eq!(workshop.texts_in(Role::Tab, "State"), ["State", "1"]);
    workshop.click(Role::Tab, "State");
    assert!(workshop.draws("running"));
    assert!(!workshop.draws("the workshop loads"));

    workshop.press_text("the socket answers");
    workshop.click(Role::Button, "Cancel and drop it where it waits");
    assert!(workshop.draws("No background task is running."));
    let left: Vec<_> = telar::running_tasks()
        .iter()
        .map(|task| task.origin.name)
        .collect();
    assert_eq!(left, [Some("the workshop loads")]);
}
