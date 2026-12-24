//! End-to-end tests of the one guest contract hot reload and embed share, from a host whose global allocator is not its guests': the guests `fixtures/hot-panic-guest` and `fixtures/embed-guest` at the repository root each mark every block they allocate apart from this binary's, and either side aborts on freeing a block the other made. They build both under `target/tmp`: run them with `cargo test -p telar --features dev,shaper --test guest_contract -- --ignored`.

#![cfg(not(target_arch = "wasm32"))]

#[path = "guest_fixture.rs"]
mod guest_fixture;

#[path = "../../../fixtures/tagged_alloc.rs"]
mod tagged_alloc;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use platform_core::AccessNode;
use platform_headless::{HeadlessPlatform, HeadlessSeat, PointerStep};
use telar::backend::{AppRuntime, Ime};
use telar::focus::FocusId;
use telar::hot::{HotApp, load_hot_app};
use telar::testing::{Scoped, scoped};
use telar::{
    AppContext, AvailableSpace, Color, Component, ComponentList, Container, Delivery, DrawCommand,
    Event, EventResult, Key, LayoutItem, LayoutStyle, ModifiersState, NamedKey, NodeId,
    PointerButton, PointerSource, Rect, RedrawWaker, RenderNode, Size, SystemPreferences,
    Transform, WindowCommand, compute_layout, focus,
};
use telar_embed::{LoadedEmbed, load_embedded};
use ui_core::accessibility::perform_action;

#[global_allocator]
static ALLOCATOR: tagged_alloc::Tagged = tagged_alloc::Tagged(0x686f_7374_5f68_6f73);

/// One at a time: each installs the process's services and fonts for the guest it loads.
static SERIAL: Mutex<()> = Mutex::new(());

#[test]
#[ignore = "builds two cdylibs against this checkout: run it with `cargo test -p telar --features dev,shaper --test guest_contract -- --ignored`"]
fn a_hot_guest_with_an_allocator_of_its_own_runs_reloads_and_unloads() {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let library = build("hot-panic-guest");
    telar::font_families();
    for _ in 0..3 {
        let mut app = load_hot(&library).expect("the guest loads");
        assert!(app.window_config().is_some(), "its window config crosses");
        app.set_surface_size(Size::new(320.0, 200.0));
        app.set_system_preferences(&SystemPreferences::default());
        let mut tree = app.mount();
        app.relayout();
        let mut handled = None;
        app.in_event_batch(&mut || handled = Some(tree.on_event(&hover())));
        assert_eq!(handled, Some(EventResult::Handled));
        assert_eq!(
            tree.on_event(&pressed(PointerButton::Secondary)),
            EventResult::Handled,
            "the guest adds a face through the host's services"
        );
        app.relayout();
        assert!(runs_a_frame(&mut app), "its frame runs");
        assert!(!tree.frame().is_empty(), "its frame crosses");
        assert!(!tree.frame().is_empty(), "and the next, built on it");
        tree.end_frame();
        let mut walked = Vec::new();
        tree.walk(&mut walked);
        assert!(!walked.is_empty(), "its tree crosses");
        let snapshot = app.hot_snapshot().expect("its state crosses");
        app.hot_restore(&snapshot);
        app.drain_window_commands();
        app.next_timer_due();

        let window = telar::inspect::snapshot(&tree.frame());
        let save = control(&window, focus::Role::Button);
        assert!(
            save.id.expect("a control").surface.is_some(),
            "the window reads the guest's button under an id of the guest's surface"
        );
        let field = control(&window, focus::Role::TextInput)
            .id
            .expect("a control");
        perform_action(field, platform_core::AccessAction::Focus, |event| {
            panic!("the reader's action reaches the guest itself: {event:?}")
        });
        assert!(
            control(
                &telar::inspect::snapshot(&tree.frame()),
                focus::Role::TextInput
            )
            .focused,
            "and moves the guest's focus"
        );
        let input = app
            .ime_target()
            .expect("the window hears where the guest's field has its caret");
        assert!(input.caret.height > 0.0, "{input:?}");
        let audit = telar::inspect::audit(&tree.frame(), None);
        assert!(
            audit
                .nodes
                .iter()
                .any(|node| node.role == focus::Role::Button),
            "the inspector reads the guest's own audit"
        );
        assert_eq!(app.take_stop(), None, "precondition: nothing panicked");

        tree.on_event(&pressed(PointerButton::Primary));
        let report = app
            .take_stop()
            .expect("its panic report crosses")
            .to_string();
        assert!(
            report.ends_with("RUNTIME is already borrowed by the press handler"),
            "{report}"
        );
        assert_eq!(app.ime_target(), None, "a guest that panicked has no caret");
        drop(tree);
        drop(app);
    }
}

#[test]
#[ignore = "builds two cdylibs against this checkout: run it with `cargo test -p telar --features dev,shaper --test guest_contract -- --ignored`"]
fn an_embedded_guest_with_an_allocator_of_its_own_runs_and_unloads() {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let library = build("embed-guest");
    telar::font_families();
    for _ in 0..3 {
        let embed = load_embed(&library, &["embedded".to_owned(), "here".to_owned()])
            .expect("the guest loads");
        assert_eq!(embed.title(), "embedded here", "the launch args cross");
        assert_eq!(embed.id(), "embed-guest");
        assert_eq!(embed.icon(), Some(vec![1, 2, 3, 4]));
        assert_eq!(embed.clear_color(), Some(Color::rgb(0.1, 0.2, 0.3)));
        embed.set_system_preferences(&SystemPreferences::default());
        embed.activate();
        embed.relayout(320.0, 200.0);

        let first = embed.paint();
        assert!(
            first
                .iter()
                .any(|command| matches!(command, DrawCommand::Text { .. })),
            "its text crosses: {first:?}"
        );
        let image = first
            .iter()
            .find_map(|command| match command {
                DrawCommand::Image { data, .. } => Some(Arc::clone(data)),
                _ => None,
            })
            .expect("its image crosses");
        assert_eq!(image.pixels().len(), 4 * 4 * 4, "with its pixels");
        assert_eq!(
            embed.paint().len(),
            first.len(),
            "and the next frame, built on it"
        );

        assert_eq!(label(&first), "moved over 0 times");
        assert!(!embed.dispatch_overlays(&hover()));
        assert!(embed.on_event(&hover()), "events cross");
        embed.relayout_dirty();
        assert_eq!(
            label(&embed.paint()),
            "moved over 1 times",
            "and reach its signals"
        );
        assert_eq!(embed.generation(), embed.generation());
        embed.end_frame();
        embed.motion_tick();
        assert!(!embed.motion_has_active());
        assert!(
            !embed.on_event(&key('t')),
            "no key reaches it without its stop"
        );
        let host = HostRow::new();
        focus::request(embed.focus_stop(host.node, || Transform::IDENTITY));
        assert!(embed.on_event(&key('t')));
        assert_eq!(
            embed.drain_window_commands(),
            [WindowCommand::SetTitle(
                "embedded here moved 1 times".to_owned()
            )],
            "its window commands cross"
        );

        let wakes = Arc::new(AtomicUsize::new(0));
        let counting = Arc::clone(&wakes);
        let waker = RedrawWaker::new(move || {
            counting.fetch_add(1, Ordering::Relaxed);
        });
        let mut redraw_requested = false;
        let mut ctx = AppContext::new(&mut redraw_requested, Some(&waker), None, None);
        embed.on_frame(&mut ctx);
        assert!(redraw_requested, "its redraw crosses");
        assert!(
            wakes.load(Ordering::Relaxed) > 0,
            "and it wakes the host's loop"
        );
        let due = embed.next_timer_due().expect("its timer crosses");
        let wait = due.saturating_duration_since(telar::clock_now());
        assert!(wait.as_secs() <= 60, "{wait:?}");
        assert_eq!(embed.stopped(), None, "precondition: nothing panicked");

        assert!(!embed.on_event(&pressed(PointerButton::Primary)));
        let Some(telar_embed::GuestStop::Panicked(panic)) = embed.stopped() else {
            panic!("its panic report crosses: {:?}", embed.stopped());
        };
        assert_eq!(
            panic.message,
            "RUNTIME is already borrowed by the press handler"
        );
        drop(embed);
    }
}

/// One focus owner across the two runtimes: what the guest reports of its surface is read where the host draws it, a reader's action presses its button, the keyboard walks in and out of it through the host's stop, and its caret and text reach its field from the host's input method only while that stop holds the keys.
#[test]
#[ignore = "builds two cdylibs against this checkout: run it with `cargo test -p telar --features dev,shaper --test guest_contract -- --ignored`"]
fn an_embedded_guests_surface_is_read_acted_on_and_typed_into_where_the_host_draws_it() {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let library = build("embed-guest");
    telar::font_families();
    let embed = load_embed(&library, &[]).expect("the guest loads");
    embed.relayout(AT.width, AT.height);
    let host = HostRow::new();
    let stop = embed.focus_stop(host.node, || Transform::IDENTITY);
    let frame = || {
        let drawn = telar_embed::composite(AT, embed.boundary(), embed.paint());
        ComponentList::new(Drawn(RefCell::new(Some(drawn))))
            .commands()
            .clone()
    };

    let window = telar::inspect::snapshot(&frame());
    let field = control(&window, focus::Role::TextInput);
    assert_eq!(
        (field.rect.x, field.rect.y > AT.y),
        (AT.x, true),
        "{field:?}"
    );
    let button = control(&window, focus::Role::Button);
    assert_eq!(
        button.id.expect("a control").surface,
        Some(embed.boundary().key())
    );
    perform_action(
        button.id.expect("a control"),
        platform_core::AccessAction::Activate,
        |event| panic!("the reader's action reaches the guest itself: {event:?}"),
    );
    assert_eq!(
        embed.drain_window_commands(),
        [WindowCommand::SetTitle("pressed 1".to_owned())],
        "and presses its button"
    );
    assert!(focus::is_focused(stop), "whose stop takes the keys");

    focus::request(host.before);
    focus::focus_next();
    assert!(focus::is_focused(stop));
    frame();
    let caret = ui_core::peek_ime_target()
        .expect("Tab hands the guest's field the caret, which the host's input method hears")
        .caret;
    assert!(
        AT.contains(caret.x, caret.y),
        "where the host shows it: {caret:?}"
    );
    let decided = std::rc::Rc::new(std::cell::Cell::new(false));
    let (dismissed, confirmed) = (decided.clone(), decided.clone());
    let _dialog = ui_core::DismissRegistration::confirmable(
        move |_: ui_core::CloseRequest| dismissed.set(true),
        move || confirmed.set(true),
    );
    for key in [NamedKey::Enter, NamedKey::Escape] {
        assert_eq!(
            ui_core::dispatch_overlays(&named(key.clone())),
            EventResult::Ignored,
            "the guest's field keeps {key:?} from the host's dialog"
        );
    }
    assert!(!decided.get());
    let commit = Event::Ime(Ime::Commit("c".into()));
    assert!(embed.on_event(&commit));
    let typed = control(&telar::inspect::snapshot(&frame()), focus::Role::TextInput).value;
    assert!(
        typed
            .as_ref()
            .and_then(platform_core::Value::text)
            .is_some_and(|text| text.contains('c')),
        "the commit reaches the field: {typed:?}"
    );

    assert!(embed.on_event(&tab(false)));
    assert!(focus::is_focused(stop), "Tab moves on inside");
    assert!(embed.on_event(&tab(false)));
    assert_eq!(focus::current(), Some(host.after), "and out past its last");
    assert!(
        !embed.foreign_surface().holds_focus(),
        "leaving nothing focused inside"
    );
    assert!(!embed.on_event(&commit), "a commit no longer reaches it");

    embed.on_event(&pressed(PointerButton::Primary));
    assert!(embed.stopped().is_some(), "precondition: it panicked");
    assert!(embed.focus_stop_id().is_none(), "its stop is withdrawn");
    assert_eq!(ui_core::peek_ime_target(), None);
    assert!(
        telar::inspect::snapshot(&frame())
            .iter()
            .all(|node| node.role != focus::Role::Button),
        "and nothing of it is read"
    );
}

/// A guest built as `telar-embed`'s README declares one, with that crate's default features, sets its text in the faces its host serves rather than in a scan of its own.
#[test]
#[ignore = "builds two cdylibs against this checkout: run it with `cargo test -p telar --features dev,shaper --test guest_contract -- --ignored`"]
fn an_embedded_guest_with_default_features_sets_text_in_the_faces_its_host_serves() {
    const SERVED_FAMILY: &str = "Served To The Guest";
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let library = build("embed-guest");
    renderer_text::fonts::add_faces(vec![
        telar::FontAsset::embedded(renderer_text::fonts::TEST_FACE).named(SERVED_FAMILY),
    ]);
    let embed = load_embed(&library, &[]).expect("the guest loads");
    embed.relayout(AT.width, AT.height);
    let host = HostRow::new();
    focus::request(embed.focus_stop(host.node, || Transform::IDENTITY));
    assert!(embed.on_event(&key('f')));
    let families = match embed.drain_window_commands().as_slice() {
        [WindowCommand::SetTitle(families)] => families.clone(),
        other => panic!("the guest lists its font families: {other:?}"),
    };
    assert!(
        families.lines().any(|family| family == SERVED_FAMILY),
        "the guest lists the face only its host loaded: {families}"
    );
}

#[test]
#[ignore = "builds two cdylibs against this checkout: run it with `cargo test -p telar --features dev,shaper --test guest_contract -- --ignored`"]
fn an_embedded_guest_is_refused_as_a_hot_reload_library() {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let library = build("embed-guest");
    let refused = load_hot(&library)
        .err()
        .expect("an embedded guest is no app to swap in");
    assert!(
        refused
            .to_string()
            .ends_with("this is an embedded guest, not a hot-reload library"),
        "{refused}"
    );
}

#[test]
#[ignore = "builds two cdylibs against this checkout: run it with `cargo test -p telar --features dev,shaper --test guest_contract -- --ignored`"]
fn a_hot_reload_library_is_refused_as_an_embedded_guest() {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let library = build("hot-panic-guest");
    let refused = load_embed(&library, &[])
        .err()
        .expect("a hot-reload library is no guest to embed");
    assert!(
        refused
            .to_string()
            .ends_with("this is a hot-reload library, not an embedded guest"),
        "{refused}"
    );
}

/// Where the host draws an embedded guest, in a box of its own tree.
const AT: Rect = Rect {
    x: 40.0,
    y: 20.0,
    width: 200.0,
    height: 100.0,
};

/// A host row laid out and drawn: a focusable before the box an embedded guest is drawn in at [`AT`] and one after it, by their focus ids, and that box's node.
struct HostRow {
    _built: Scoped<(Container, [NodeId; 3])>,
    before: FocusId,
    node: NodeId,
    after: FocusId,
}

impl HostRow {
    fn new() -> Self {
        telar::reset_layout_runtime();
        focus::clear();
        let built = scoped(|| {
            let cell = |width: f32, height: f32| {
                Container::new(LayoutStyle::new().width(width).height(height), vec![]).unwrap()
            };
            let (before, drawn_in, after) = (
                cell(20.0, 20.0),
                cell(AT.width, AT.height),
                cell(20.0, 20.0),
            );
            let nodes = [
                before.layout_node(),
                drawn_in.layout_node(),
                after.layout_node(),
            ];
            let row = Container::new(
                LayoutStyle::new()
                    .flex_row()
                    .width(400.0)
                    .height(400.0)
                    .pad(20.0),
                vec![Box::new(before), Box::new(drawn_in), Box::new(after)],
            )
            .unwrap();
            (row, nodes)
        });
        let (row, nodes) = &*built;
        compute_layout(
            row.layout_node(),
            AvailableSpace::Definite(400.0),
            AvailableSpace::Definite(400.0),
        )
        .unwrap();
        row.view();
        let stop_at = |node| {
            let id = focus::next_id();
            focus::register_with_role(id, focus::FocusKind::Widget, node, focus::Role::Group);
            id
        };
        Self {
            before: stop_at(nodes[0]),
            node: nodes[1],
            after: stop_at(nodes[2]),
            _built: built,
        }
    }
}

/// A host's tree that draws one node once.
struct Drawn(RefCell<Option<RenderNode>>);

impl Component for Drawn {
    fn view(&self) -> RenderNode {
        self.0.borrow_mut().take().unwrap_or(RenderNode::Empty)
    }
}

/// The first control of `role` in `nodes`.
fn control(nodes: &[AccessNode], role: focus::Role) -> AccessNode {
    nodes
        .iter()
        .find(|node| node.role == role)
        .cloned()
        .unwrap_or_else(|| panic!("a {role:?} is read: {nodes:?}"))
}

fn tab(backwards: bool) -> Event {
    Event::KeyPressed {
        key: Key::Named(NamedKey::Tab),
        modifiers: ModifiersState {
            is_shift: backwards,
            ..ModifiersState::default()
        },
        unmodified: None,
        delivery: Delivery::Direct,
    }
}

/// The text the embed fixture's label draws in `frame`.
fn label(frame: &[DrawCommand]) -> String {
    frame
        .iter()
        .find_map(|command| match command {
            DrawCommand::Text { text, .. } => Some(text.to_string()),
            _ => None,
        })
        .expect("the label draws")
}

/// Whether the guest's frame ran: the hot fixture asks for a redraw every time it does.
fn runs_a_frame(app: &mut dyn AppRuntime) -> bool {
    let mut redraw_requested = false;
    let mut ctx = AppContext::new(&mut redraw_requested, None, None, None);
    app.on_frame(&mut ctx);
    redraw_requested
}

fn hover() -> Event {
    Event::PointerMoved {
        x: 10.0,
        y: 10.0,
        source: PointerSource::Mouse,
    }
}

fn pressed(button: PointerButton) -> Event {
    Event::PointerPressed {
        x: 10.0,
        y: 10.0,
        button,
        source: PointerSource::Mouse,
        count: None,
    }
}

fn key(character: char) -> Event {
    Event::KeyPressed {
        key: Key::Char(character),
        modifiers: ModifiersState::default(),
        unmodified: None,
        delivery: Delivery::Direct,
    }
}

fn build(fixture: &str) -> PathBuf {
    guest_fixture::build_guest_fixture(Path::new(env!("CARGO_TARGET_TMPDIR")), fixture)
}

fn load_hot(library: &Path) -> Result<HotApp, Box<dyn std::error::Error>> {
    // SAFETY: the fixture was just built from this checkout, against the telar this test links.
    unsafe { load_hot_app(library) }
}

fn load_embed(library: &Path, args: &[String]) -> Result<LoadedEmbed, Box<dyn std::error::Error>> {
    // SAFETY: the fixture was just built from this checkout, against the telar-embed this test links.
    unsafe { load_embedded(library, args) }
}

fn named(key: NamedKey) -> Event {
    Event::KeyPressed {
        key: Key::Named(key),
        modifiers: ModifiersState::default(),
        unmodified: None,
        delivery: Delivery::Direct,
    }
}

/// The type the embed fixture's pad drags carry and takes drops of.
fn token() -> telar::MimeType {
    telar::MimeType::from_static("application/x-telar-embed-guest")
}

type Told = Arc<Mutex<Vec<String>>>;

/// The surface the host of two guests answers to on the seat, and the one another program's window does.
const HOST: telar::backend::SurfaceId = telar::backend::SurfaceId(1);
const ELSEWHERE: telar::backend::SurfaceId = telar::backend::SurfaceId(2);

/// Each guest is laid out to this size, the one named `left` drawn at the host's left edge and `right` beside it.
const GUEST: Size = Size {
    width: 200.0,
    height: 100.0,
};

/// A point on the embed fixture's drag pad, in the coordinates of the guest drawn at `origin_x` in the host.
fn on_pad(origin_x: f64) -> (f64, f64) {
    (origin_x + 170.0, 30.0)
}

/// A host that draws two embed fixtures side by side, as a host of tabs or panes does: it hands each the events of its window in that guest's coordinates, overlays first, and a press only to the guest it lands on, and writes down what the guests leave it to apply.
struct TwoGuests {
    library: PathBuf,
    told: Told,
}

impl telar::App for TwoGuests {
    fn root(&self) -> Box<dyn LayoutItem> {
        telar::reset_layout_runtime();
        let guests = ["left", "right"]
            .into_iter()
            .enumerate()
            .map(|(column, name)| {
                let embed = load_embed(&self.library, &[name.to_owned()]).expect("the guest loads");
                embed.relayout(GUEST.width, GUEST.height);
                let at = Rect::new(column as f32 * GUEST.width, 0.0, GUEST.width, GUEST.height);
                (at, embed)
            })
            .collect();
        let node = telar::new_container(
            LayoutStyle::new()
                .width(telar::SizeDimension::Percent(1.0))
                .height(telar::SizeDimension::Percent(1.0)),
            &[],
        )
        .expect("the host's box builds");
        Box::new(Guests {
            node,
            guests,
            told: self.told.clone(),
        })
    }
}

struct Guests {
    node: NodeId,
    guests: Vec<(Rect, LoadedEmbed)>,
    told: Told,
}

impl LayoutItem for Guests {
    fn layout_node(&self) -> NodeId {
        self.node
    }
}

impl Component for Guests {
    fn view(&self) -> RenderNode {
        RenderNode::group(
            self.guests
                .iter()
                .map(|(at, embed)| telar_embed::composite(*at, embed.boundary(), embed.paint())),
        )
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        let mut taken = false;
        for (at, embed) in &self.guests {
            if let Event::PointerPressed { x, y, .. } = event
                && !at.contains(*x as f32, *y as f32)
            {
                continue;
            }
            let placed = Transform::translate(at.x, at.y);
            let local = telar::transform_pointer(event, placed).unwrap_or_else(|| event.clone());
            taken |= embed.dispatch_overlays(&local) || embed.on_event(&local);
            for command in embed.drain_window_commands() {
                if let WindowCommand::SetTitle(said) = command {
                    self.told.lock().unwrap().push(said);
                }
            }
        }
        if taken {
            EventResult::Handled
        } else {
            EventResult::Ignored
        }
    }
}

/// Another program's window, which takes drops of the fixture's type and writes down what it took.
struct Elsewhere {
    told: Told,
}

impl telar::App for Elsewhere {
    fn root(&self) -> Box<dyn LayoutItem> {
        telar::reset_layout_runtime();
        let told = self.told.clone();
        let pane = telar::StyledContainer::new(
            LayoutStyle::new()
                .width(telar::SizeDimension::Percent(1.0))
                .height(telar::SizeDimension::Percent(1.0)),
            |_| telar::RectStyle::default(),
            vec![],
        )
        .expect("the pane builds")
        .drop_target(
            telar::DropTarget::new([token()]),
            |_| {},
            move |data, _, _| {
                told.lock().unwrap().push(format!(
                    "elsewhere took {}",
                    String::from_utf8_lossy(&data.bytes)
                ))
            },
        );
        Box::new(pane)
    }
}

/// A seat's window `width` wide and as tall as a guest, answering to `surface` on `seat`.
fn headless(
    width: f32,
    surface: telar::backend::SurfaceId,
    seat: &HeadlessSeat,
) -> HeadlessPlatform {
    HeadlessPlatform::new(width as u32, GUEST.height as u32)
        .with_seat(seat.clone())
        .with_surface_id(surface)
}

fn window(width: f32) -> telar::AppConfig {
    telar::AppConfig::from(telar::WindowConfig {
        width: width as u32,
        height: GUEST.height as u32,
        ..telar::WindowConfig::default()
    })
}

/// Runs the host of two guests on `seat` until the seat has nothing left for it.
fn run_two_guests(library: &Path, seat: &HeadlessSeat, told: &Told) {
    telar::backend::run_with_platform::<_, _, ()>(
        headless(2.0 * GUEST.width, HOST, seat),
        window(2.0 * GUEST.width),
        Arc::new(telar::NoPaths),
        TwoGuests {
            library: library.to_owned(),
            told: told.clone(),
        },
        telar::AppIdentity::new(
            "telar-two-guests",
            telar::AppId::for_package("telar-two-guests"),
        ),
    )
    .expect("the host's run settles");
}

/// Presses on the left guest's pad and drags past a tap's slop without leaving it.
fn drag_from_the_left_pad(seat: &HeadlessSeat) {
    let (x, y) = on_pad(0.0);
    seat.script([
        PointerStep::Press {
            surface: HOST,
            x,
            y,
            button: PointerButton::Primary,
            count: None,
        },
        PointerStep::Move {
            surface: HOST,
            x: x + 15.0,
            y: y + 15.0,
        },
    ]);
}

fn sorted(told: &Told) -> Vec<String> {
    let mut said = told.lock().unwrap().clone();
    said.sort();
    said
}

#[test]
#[ignore = "builds two cdylibs against this checkout: run it with `cargo test -p telar --features dev,shaper --test guest_contract -- --ignored`"]
fn a_drag_one_guest_starts_is_dropped_on_another_guest_of_the_same_host() {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let library = build("embed-guest");
    telar::font_families();
    let seat = HeadlessSeat::new();
    let told = Told::default();
    let (x, y) = on_pad(GUEST.width as f64);
    drag_from_the_left_pad(&seat);
    seat.script([
        PointerStep::Move {
            surface: HOST,
            x,
            y,
        },
        PointerStep::Release,
    ]);
    run_two_guests(&library, &seat, &told);
    assert_eq!(
        sorted(&told),
        [
            format!(
                "left ended {:?}",
                telar::DragOutcome::Dropped(telar::DropAction::Copy)
            ),
            "right took left".to_owned(),
        ]
    );
}

#[test]
#[ignore = "builds two cdylibs against this checkout: run it with `cargo test -p telar --features dev,shaper --test guest_contract -- --ignored`"]
fn a_drag_a_guest_starts_is_dropped_in_another_program() {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let library = build("embed-guest");
    telar::font_families();
    let seat = HeadlessSeat::new();
    let told = Told::default();
    drag_from_the_left_pad(&seat);
    seat.script([
        PointerStep::Move {
            surface: ELSEWHERE,
            x: 50.0,
            y: 50.0,
        },
        PointerStep::Release,
    ]);
    let elsewhere = {
        let (seat, told) = (seat.clone(), told.clone());
        std::thread::spawn(move || {
            telar::backend::run_with_platform::<_, _, ()>(
                headless(GUEST.width, ELSEWHERE, &seat),
                window(GUEST.width),
                Arc::new(telar::NoPaths),
                Elsewhere { told },
                telar::AppIdentity::new(
                    "telar-elsewhere",
                    telar::AppId::for_package("telar-elsewhere"),
                ),
            )
        })
    };
    run_two_guests(&library, &seat, &told);
    elsewhere
        .join()
        .unwrap()
        .expect("the other program's run settles");
    assert_eq!(
        sorted(&told),
        [
            "elsewhere took left".to_owned(),
            format!(
                "left ended {:?}",
                telar::DragOutcome::Dropped(telar::DropAction::Copy)
            ),
        ]
    );
}

#[test]
#[ignore = "builds two cdylibs against this checkout: run it with `cargo test -p telar --features dev,shaper --test guest_contract -- --ignored`"]
fn a_drag_a_guest_starts_that_leaves_for_where_nothing_takes_it_ends_canceled() {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let library = build("embed-guest");
    telar::font_families();
    let seat = HeadlessSeat::new();
    let told = Told::default();
    drag_from_the_left_pad(&seat);
    seat.script([PointerStep::Leave, PointerStep::Release]);
    run_two_guests(&library, &seat, &told);
    assert_eq!(
        sorted(&told),
        [format!("left ended {:?}", telar::DragOutcome::Canceled)]
    );
}
