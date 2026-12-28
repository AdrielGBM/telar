use std::time::Duration;

use super::*;
use crate::guest::GuestInstance;
use layout_core::LayoutStyle;
#[cfg(all(feature = "host", not(target_arch = "wasm32")))]
use platform_core::guest::Lifecycle;
use platform_core::guest::{CWaker, HostServices};
use platform_core::{Delivery, Key, ModifiersState};
use renderer_core::{Color, RectStyle};
#[cfg(all(feature = "host", not(target_arch = "wasm32")))]
use services_core::guest::UpperTable;

struct Stub {
    node: Option<NodeId>,
    seen: usize,
}

impl Stub {
    fn new() -> Self {
        Self {
            node: None,
            seen: 0,
        }
    }
}

impl EmbeddedApp for Stub {
    fn build(&mut self) {
        let (node, _) =
            ui_core::new_leaf(LayoutStyle::new().width(40.0).height(20.0)).expect("leaf");
        self.node = Some(node);
    }
    fn layout_root(&self) -> NodeId {
        self.node.expect("build ran first")
    }
    fn view(&self) -> RenderNode {
        RenderNode::rect(
            Rect::new(0.0, 0.0, 40.0, 20.0),
            RectStyle::filled(Color::WHITE, 0.0),
        )
    }
    fn on_event(&mut self, _event: &Event) -> EventResult {
        self.seen += 1;
        EventResult::Ignored
    }
    fn title(&self) -> String {
        "stub".into()
    }
    fn id(&self) -> String {
        "stub".into()
    }
}

fn shift() -> ModifiersState {
    ModifiersState {
        is_shift: true,
        ..ModifiersState::default()
    }
}

// Expanded here too, so a change that breaks the macro fails this crate's own tests rather than only the fixtures `telar`'s ignored `guest_contract` suite builds.
crate::embed!(|_args: &[String]| -> Box<dyn EmbeddedApp> { Box::new(Stub::new()) });

/// Builds an instance through the exported table, and hands it back with the outcome.
fn create_through_table() -> (CallOutcome, Handle<GuestInstance>) {
    let args = wire_core::encode(&Vec::<String>::new());
    let conventions = wire_core::encode(&SurfaceConventions::default());
    let uri_schemes = wire_core::encode(&UriSchemes::default());
    let mut instance = Handle::NULL;
    let outcome = unsafe {
        (TELAR_EMBED_ENTRIES.create)(
            LentBytes::lend(&args),
            LentBytes::lend(&conventions),
            LentBytes::lend(&uri_schemes),
            &mut instance,
        )
    };
    (outcome, instance)
}

#[test]
fn the_export_macro_builds_a_table_that_answers_in_bytes() {
    let (outcome, instance) = create_through_table();
    assert_eq!(outcome.status(), CallOutcome::RETURNED);
    let mut id = LentBytes::EMPTY;
    let outcome = unsafe { (TELAR_EMBED_ENTRIES.id)(instance, &mut id) };
    assert_eq!(outcome.status(), CallOutcome::RETURNED);
    assert_eq!(unsafe { id.decode() }.expect("the id is a string"), "stub");
    let dark = SystemPreferences {
        color_scheme: Some(platform_core::ColorScheme::Dark),
        reduced_motion: Some(true),
        today: platform_core::LocalDate::new(2024, 2, 29),
        ..SystemPreferences::default()
    };
    let spelled = wire_core::encode(&dark);
    let outcome = unsafe {
        (TELAR_EMBED_ENTRIES.set_system_preferences)(instance, LentBytes::lend(&spelled))
    };
    assert_eq!(outcome.status(), CallOutcome::RETURNED);
    assert_eq!(
        preferences_core::peek_system_preferences(),
        dark,
        "the whole snapshot crosses, not only the scheme"
    );
    preferences_core::set_system_preferences(SystemPreferences::default());
    let touch = wire_core::encode(&platform_core::PointerHover::Unavailable);
    let outcome =
        unsafe { (TELAR_EMBED_ENTRIES.set_pointer_hover)(instance, LentBytes::lend(&touch)) };
    assert_eq!(outcome.status(), CallOutcome::RETURNED);
    assert_eq!(
        ui_core::peek_pointer_hover(),
        platform_core::PointerHover::Unavailable
    );
    let outcome = unsafe { (TELAR_EMBED_ENTRIES.release)(instance) };
    assert_eq!(outcome.status(), CallOutcome::RETURNED);
}

#[test]
fn a_guest_hears_who_looks_at_its_host_what_of_the_network_and_that_it_leaves() {
    use platform_core::{AppAttention, Connection};

    let visible = wire_core::encode(&AppAttention::Visible);
    let outcome = unsafe { (TELAR_EMBED_ENTRIES.set_app_attention)(LentBytes::lend(&visible), 5) };
    assert_eq!(outcome.status(), CallOutcome::RETURNED);
    assert_eq!(lifecycle_core::peek_app_attention(), AppAttention::Visible);
    assert_eq!(lifecycle_core::peek_app_returns(), 5, "as the host counts");

    let offline = wire_core::encode(&Connection::Offline);
    let outcome = unsafe { (TELAR_EMBED_ENTRIES.set_connection)(LentBytes::lend(&offline)) };
    assert_eq!(outcome.status(), CallOutcome::RETURNED);
    assert_eq!(lifecycle_core::peek_connection(), Connection::Offline);

    let left = Rc::new(std::cell::Cell::new(false));
    let leaving = Rc::clone(&left);
    lifecycle_core::on_leaving(move || leaving.set(true));
    let outcome = unsafe { (TELAR_EMBED_ENTRIES.leaving)() };
    assert_eq!(outcome.status(), CallOutcome::RETURNED);
    assert!(left.get());
}

// These deliberately never observe on the caller's behalf, so they fail the moment either observe call leaves `EmbedInstance::on_event`.
#[test]
fn a_guest_records_the_modifiers_it_is_handed() {
    let mut inst = EmbedInstance::new(
        Box::new(Stub::new()),
        SurfaceConventions::default(),
        UriSchemes::default(),
    );
    inst.canvas
        .with_entered(|| assert_eq!(ui_core::modifiers(), ModifiersState::default()));

    inst.on_event(&Event::ModifiersChanged { modifiers: shift() });

    inst.canvas.with_entered(|| {
        assert!(
            ui_core::modifiers().is_shift,
            "a shift-drag inside a guest is indistinguishable from a plain one without this"
        );
    });
}

#[test]
fn an_overlay_event_reaches_the_registry_too() {
    let inst = EmbedInstance::new(
        Box::new(Stub::new()),
        SurfaceConventions::default(),
        UriSchemes::default(),
    );
    inst.dispatch_overlays(&Event::ModifiersChanged { modifiers: shift() });

    inst.canvas.with_entered(|| {
        assert!(
            ui_core::modifiers().is_shift,
            "an overlay event reaches the shared registry"
        );
    })
}

#[test]
fn a_press_answers_for_one_frame_and_end_frame_closes_it() {
    let mut inst = EmbedInstance::new(
        Box::new(Stub::new()),
        SurfaceConventions::default(),
        UriSchemes::default(),
    );
    inst.on_event(&Event::KeyPressed {
        key: Key::Char('c'),
        modifiers: ModifiersState::default(),
        unmodified: None,
        delivery: Delivery::Direct,
    });

    inst.canvas.with_entered(|| {
        assert!(
            ui_core::key_pressed(&Key::Char('c')),
            "the press answers for the frame it arrived in"
        );
    });
    inst.end_frame();
    inst.canvas.with_entered(|| {
        assert!(
            !ui_core::key_pressed(&Key::Char('c')),
            "without end_frame the press answers forever, not for its frame"
        );
        assert!(
            ui_core::key_held(&Key::Char('c')),
            "held is not what end_frame clears"
        );
    })
}

#[test]
fn a_guest_paints_and_its_generation_is_stable_between_frames() {
    let mut inst = EmbedInstance::new(
        Box::new(Stub::new()),
        SurfaceConventions::default(),
        UriSchemes::default(),
    );
    inst.relayout(40.0, 20.0);
    assert!(
        !inst.paint().is_empty(),
        "a guest that paints emits commands"
    );
    assert_eq!(inst.generation(), inst.generation());
}

#[test]
fn the_driver_forwards_metadata_from_the_embedded_app() {
    let inst = EmbedInstance::new(
        Box::new(Stub::new()),
        SurfaceConventions::default(),
        UriSchemes::default(),
    );
    assert_eq!(inst.title(), "stub");
    assert_eq!(inst.id(), "stub");
    assert_eq!(inst.clear_color(), None);
}

/// A foreign surface that reports nothing, for a boundary to mark a frame with.
struct Silent;

impl ForeignSurface for Silent {
    fn access_snapshot(&self) -> Vec<platform_core::AccessNode> {
        Vec::new()
    }
    fn perform_access_action(
        &self,
        _id: platform_core::AccessId,
        _action: platform_core::AccessAction,
    ) {
    }
    fn ime_target(&self) -> Option<platform_core::ImeTarget> {
        None
    }
    fn arrive(&self, _backwards: bool) -> bool {
        false
    }
    fn tab(&self, _key: &Event) -> bool {
        false
    }
    fn blur(&self) {}
    fn holds_focus(&self) -> bool {
        false
    }
    fn text_entry_focused(&self) -> bool {
        false
    }
    fn kept_keys(&self) -> platform_core::ConsumedKeys {
        platform_core::ConsumedKeys::EMPTY
    }
    fn shortcut_keys(&self) -> platform_core::ConsumedKeys {
        platform_core::ConsumedKeys::EMPTY
    }

    fn overlaid_boxes(&self) -> Vec<geometry_core::Rect> {
        Vec::new()
    }
}

#[test]
fn composite_translates_into_the_sub_rect_clips_to_it_and_marks_the_guests_frame() {
    let rect = Rect::new(10.0, 20.0, 100.0, 50.0);
    let silent: Rc<dyn ForeignSurface> = Rc::new(Silent);
    let boundary = ForeignBoundary::new(&silent);
    let node = composite(
        rect,
        &boundary,
        vec![DrawCommand::Rect {
            rect: Rect::new(0.0, 0.0, 5.0, 5.0),
            style: std::sync::Arc::new(RectStyle::default()),
        }],
    );
    let RenderNode::Clip {
        rect: clip,
        children,
        ..
    } = node
    else {
        panic!("expected the guest's frame to be wrapped in a clip");
    };
    assert_eq!(clip, rect, "clipped to the host's sub-rect");
    let drawn = ui_tree::ComponentList::new(Drawn(RefCell::new(Some(RenderNode::group(children)))))
        .commands()
        .clone();
    assert!(
        drawn.contains(&DrawCommand::PushSurface {
            surface: boundary.key(),
            links: renderer_core::SurfaceLinks::Out,
        }),
        "the guest's frame is marked as its: {drawn:?}"
    );
}

/// A host's tree that draws one node once.
struct Drawn(RefCell<Option<RenderNode>>);

impl Component for Drawn {
    fn view(&self) -> RenderNode {
        self.0.borrow_mut().take().unwrap_or(RenderNode::Empty)
    }
}

/// A guest's frame crosses as bytes its own encoder lent, and a host decodes it into commands of its own that draw what the guest's canvas holds.
#[test]
fn a_frame_crosses_as_bytes_the_host_decodes_into_its_own_commands() {
    let (_, instance) = create_through_table();
    unsafe { (TELAR_EMBED_ENTRIES.relayout)(instance, 40.0, 20.0) };
    let mut frame = LentBytes::EMPTY;
    let outcome = unsafe { (TELAR_EMBED_ENTRIES.paint)(instance, &mut frame) };
    assert_eq!(outcome.status(), CallOutcome::RETURNED);
    let mut commands = Vec::new();
    renderer_core::wire::FrameDecoder::new()
        .decode(unsafe { frame.as_slice() }, &mut commands, |_| None)
        .expect("the frame decodes");
    assert_eq!(commands.len(), 1, "{commands:?}");
    assert!(matches!(commands[0], DrawCommand::Rect { .. }));
    unsafe { (TELAR_EMBED_ENTRIES.release)(instance) };
}

const DELAY: Duration = Duration::from_millis(500);

/// A guest that schedules a timer as it builds and counts the moves its content hears.
struct Waiting {
    node: Option<NodeId>,
    fired: Rc<std::cell::Cell<bool>>,
    moves: Rc<std::cell::Cell<u32>>,
    timer: Option<reactive_core::Timer>,
}

impl Waiting {
    fn new(fired: &Rc<std::cell::Cell<bool>>, moves: &Rc<std::cell::Cell<u32>>) -> Self {
        Self {
            node: None,
            fired: Rc::clone(fired),
            moves: Rc::clone(moves),
            timer: None,
        }
    }
}

impl EmbeddedApp for Waiting {
    fn build(&mut self) {
        let (node, _) =
            ui_core::new_leaf(LayoutStyle::new().width(40.0).height(20.0)).expect("leaf");
        self.node = Some(node);
        let fired = Rc::clone(&self.fired);
        self.timer = Some(reactive_core::run_after(DELAY, move || fired.set(true)));
    }
    fn layout_root(&self) -> NodeId {
        self.node.expect("build ran first")
    }
    fn view(&self) -> RenderNode {
        RenderNode::rect(
            Rect::new(0.0, 0.0, 40.0, 20.0),
            RectStyle::filled(Color::WHITE, 0.0),
        )
    }
    fn on_event(&mut self, event: &Event) -> EventResult {
        if matches!(event, Event::PointerMoved { .. }) {
            self.moves.set(self.moves.get() + 1);
        }
        EventResult::Ignored
    }
    fn title(&self) -> String {
        "waiting".into()
    }
    fn id(&self) -> String {
        "waiting".into()
    }
}

fn waiting() -> (
    EmbedInstance,
    Rc<std::cell::Cell<bool>>,
    Rc<std::cell::Cell<u32>>,
) {
    let fired = Rc::new(std::cell::Cell::new(false));
    let moves = Rc::new(std::cell::Cell::new(0));
    let inst = EmbedInstance::new(
        Box::new(Waiting::new(&fired, &moves)),
        SurfaceConventions::default(),
        UriSchemes::default(),
    );
    (inst, fired, moves)
}

fn run_frame(inst: &mut EmbedInstance, waker: Option<&platform_core::RedrawWaker>) {
    let mut redraw_requested = false;
    let mut ctx = AppContext::new(&mut redraw_requested, waker, None, None);
    inst.on_frame(&mut ctx);
}

#[test]
fn a_guest_timer_is_reported_until_its_frame_fires_it() {
    let (mut inst, fired, _) = waiting();
    let due = inst
        .next_timer_due()
        .expect("the guest reports its deadline");
    assert_eq!(
        due,
        reactive_core::thread_clock_now() + DELAY,
        "its delay from when it was scheduled"
    );

    run_frame(&mut inst, None);
    assert!(!fired.get(), "not before it is due");
    assert_eq!(inst.next_timer_due(), Some(due), "the deadline holds still");

    reactive_core::advance_clock(DELAY);
    run_frame(&mut inst, None);
    assert!(fired.get(), "the guest's frame runs what came due");
    assert_eq!(inst.next_timer_due(), None);
}

#[test]
fn a_timer_the_guest_schedules_wakes_the_host_loop() {
    let (mut inst, _, _) = waiting();
    let this_thread = std::thread::current().id();
    let wakes = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
    let counting = std::sync::Arc::clone(&wakes);
    // The waker slot is process-wide; counting only this thread's wakes keeps the other tests' timers out of the count.
    let waker = platform_core::RedrawWaker::new(move || {
        if std::thread::current().id() == this_thread {
            counting.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    });
    let outcome = unsafe { (TELAR_EMBED_ENTRIES.install_task_waker)(CWaker::new(waker.clone())) };
    assert_eq!(outcome.status(), CallOutcome::RETURNED);
    run_frame(&mut inst, Some(&waker));
    let before = wakes.load(std::sync::atomic::Ordering::SeqCst);

    let _sooner = inst
        .canvas
        .with_entered(|| reactive_core::run_after(DELAY / 10, || {}));
    assert!(
        wakes.load(std::sync::atomic::Ordering::SeqCst) > before,
        "a timer due before the one the host sleeps for wakes it"
    );
}

/// A blocking overlay over the whole guest that takes every pointer event.
struct Blanket;

impl ui_tree::OverlaySink for Blanket {
    fn content_rect(&self) -> Rect {
        Rect::new(0.0, 0.0, 40.0, 20.0)
    }
    fn dispatch(&self, _event: &Event) -> EventResult {
        EventResult::Handled
    }
    fn drawn_boxes(&self) -> Vec<Rect> {
        vec![self.content_rect()]
    }
}

#[test]
fn a_move_an_overlay_takes_still_reaches_the_content_under_it() {
    let (inst, _, moves) = waiting();
    let overlay = inst
        .canvas
        .with_entered(|| ui_tree::register_overlay(Rc::new(Blanket)));
    let moved = Event::PointerMoved {
        x: 10.0,
        y: 10.0,
        source: platform_core::PointerSource::Mouse,
    };
    assert!(inst.dispatch_overlays(&moved), "the overlay takes the move");
    assert_eq!(moves.get(), 1, "and the content hears it, covered");

    let pressed = Event::PointerPressed {
        x: 10.0,
        y: 10.0,
        button: platform_core::PointerButton::Primary,
        source: platform_core::PointerSource::Mouse,
        count: None,
    };
    assert!(inst.dispatch_overlays(&pressed));
    assert_eq!(moves.get(), 1, "what else it takes stays its own");

    inst.canvas.with_entered(|| {
        ui_tree::unregister_overlay(overlay);
    })
}

#[cfg(all(feature = "host", not(target_arch = "wasm32")))]
#[test]
fn the_host_wakes_for_a_guest_deadline_on_its_own_clock() {
    let mirror = crate::host::TimerMirror::default();
    let due = reactive_core::clock_now() + DELAY;
    mirror.follow(Some(due));
    assert_eq!(
        reactive_core::next_timer_due(),
        Some(due),
        "the host's loop wakes for it"
    );

    reactive_core::advance_clock(DELAY / 2);
    mirror.follow(Some(due));
    assert_eq!(
        reactive_core::next_timer_due(),
        Some(due),
        "time passing moves no deadline"
    );

    let later = due + DELAY;
    mirror.follow(Some(later));
    assert_eq!(
        reactive_core::next_timer_due(),
        Some(later),
        "a moved deadline is followed"
    );

    mirror.follow(None);
    assert_eq!(
        reactive_core::next_timer_due(),
        None,
        "nothing left to wake for"
    );
}

/// The guest's clock follows the host's: the entry the host drives it through moves it to the time the host hands it, and never back.
#[test]
fn the_host_moves_the_guest_clock_to_its_own_time() {
    let before = reactive_core::thread_clock_now();
    let later = platform_core::guest::host_epoch().stamp(before + DELAY);

    let date = platform_core::guest::WallTimestamp { nanos: 7_000 };
    let outcome = unsafe { (TELAR_EMBED_ENTRIES.advance_clock)(later, date) };
    assert_eq!(outcome.status(), CallOutcome::RETURNED);
    assert_eq!(reactive_core::thread_clock_now(), before + DELAY);

    let earlier = platform_core::guest::host_epoch().stamp(before);
    unsafe { (TELAR_EMBED_ENTRIES.advance_clock)(earlier, date) };
    assert_eq!(reactive_core::thread_clock_now(), before + DELAY);
    assert_eq!(reactive_core::wall_now(), date.time());
}

/// An event crosses with the time it happened, which is what the guest times it by, while its clock stays where the host's is.
#[test]
fn the_guest_times_an_event_by_the_stamp_it_crossed_with() {
    let (built, instance) = create_with(|_| Box::new(BorrowsTwice::new(false)));
    assert_eq!(built.status(), CallOutcome::RETURNED, "the guest builds");
    let happened = reactive_core::thread_clock_now();
    reactive_core::advance_clock(DELAY);
    let handled = reactive_core::thread_clock_now();

    let pressed = wire_core::encode(&press());
    let at = platform_core::guest::host_epoch().stamp(happened);
    let mut taken = false;
    let outcome = unsafe {
        (TELAR_EMBED_ENTRIES.on_event)(instance, LentBytes::lend(&pressed), at, &mut taken)
    };

    assert_eq!(outcome.status(), CallOutcome::RETURNED);
    assert_eq!(PRESSED_AT.with(std::cell::Cell::get), Some(happened));
    assert_eq!(reactive_core::thread_clock_now(), handled);
}

thread_local! {
    static PRESSES_HEARD: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static APPS_DROPPED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static PRESSED_AT: std::cell::Cell<Option<web_time::Instant>> = const { std::cell::Cell::new(None) };
}

/// A guest whose press handler panics, as one that writes a signal its own effect still borrows does, and which counts the presses it hears and the times it is dropped.
struct BorrowsTwice {
    stub: Stub,
    panics: bool,
}

impl BorrowsTwice {
    fn new(panics: bool) -> Self {
        Self {
            stub: Stub::new(),
            panics,
        }
    }
}

impl Drop for BorrowsTwice {
    fn drop(&mut self) {
        APPS_DROPPED.with(|dropped| dropped.set(dropped.get() + 1));
    }
}

impl EmbeddedApp for BorrowsTwice {
    fn build(&mut self) {
        self.stub.build();
    }
    fn layout_root(&self) -> NodeId {
        self.stub.layout_root()
    }
    fn view(&self) -> RenderNode {
        self.stub.view()
    }
    fn on_event(&mut self, event: &Event) -> EventResult {
        if matches!(event, Event::PointerPressed { .. }) {
            PRESSES_HEARD.with(|heard| heard.set(heard.get() + 1));
            PRESSED_AT.with(|at| at.set(Some(reactive_core::event_time())));
            if self.panics {
                panic!("RUNTIME is already borrowed");
            }
        }
        EventResult::Ignored
    }
    fn title(&self) -> String {
        "borrows twice".into()
    }
    fn id(&self) -> String {
        "borrows-twice".into()
    }
}

fn press() -> Event {
    Event::PointerPressed {
        x: 10.0,
        y: 10.0,
        button: platform_core::PointerButton::Primary,
        source: platform_core::PointerSource::Mouse,
        count: None,
    }
}

fn create_with(
    make: impl FnOnce(&[String]) -> Box<dyn EmbeddedApp>,
) -> (CallOutcome, Handle<GuestInstance>) {
    let args = wire_core::encode(&Vec::<String>::new());
    let conventions = wire_core::encode(&SurfaceConventions::default());
    let uri_schemes = wire_core::encode(&UriSchemes::default());
    let mut instance = Handle::NULL;
    let outcome = unsafe {
        guest::create(
            LentBytes::lend(&args),
            LentBytes::lend(&conventions),
            LentBytes::lend(&uri_schemes),
            &mut instance,
            make,
        )
    };
    (outcome, instance)
}

/// What a panic in the guest's handler hands back instead of unwinding into the host's copy of std, which can only abort on it.
#[test]
fn a_panic_in_a_guest_entry_comes_back_as_its_report() {
    let (built, instance) = create_with(|_| Box::new(BorrowsTwice::new(true)));
    assert_eq!(built.status(), CallOutcome::RETURNED, "the guest builds");
    let pressed = wire_core::encode(&press());
    let at = platform_core::guest::host_epoch().stamp(reactive_core::clock_now());
    let mut handled = false;
    let outcome = unsafe {
        (TELAR_EMBED_ENTRIES.on_event)(instance, LentBytes::lend(&pressed), at, &mut handled)
    };
    let panic = unsafe { outcome.into_result() }.expect_err("the panic is caught");
    assert_eq!(panic.message, "RUNTIME is already borrowed");
    let location = panic.location.as_deref().expect("the hook saw where");
    assert!(location.starts_with(&format!("{}:", file!())), "{location}");
}

#[test]
fn a_guest_whose_build_panics_hands_back_no_instance() {
    let (outcome, instance) = create_with(|_| panic!("the guest could not find its assets"));
    let panic = unsafe { outcome.into_result() }.expect_err("the panic is caught");
    assert_eq!(panic.message, "the guest could not find its assets");
    assert!(instance.is_null());
}

#[cfg(all(feature = "host", not(target_arch = "wasm32")))]
unsafe extern "C" fn create_panicking(
    args: LentBytes<Vec<String>>,
    conventions: LentBytes<SurfaceConventions>,
    uri_schemes: LentBytes<UriSchemes>,
    instance: *mut Handle<GuestInstance>,
) -> CallOutcome {
    unsafe {
        guest::create(args, conventions, uri_schemes, instance, |_| {
            Box::new(BorrowsTwice::new(true))
        })
    }
}

#[cfg(all(feature = "host", not(target_arch = "wasm32")))]
unsafe extern "C" fn create_fixed(
    args: LentBytes<Vec<String>>,
    conventions: LentBytes<SurfaceConventions>,
    uri_schemes: LentBytes<UriSchemes>,
    instance: *mut Handle<GuestInstance>,
) -> CallOutcome {
    unsafe {
        guest::create(args, conventions, uri_schemes, instance, |_| {
            Box::new(BorrowsTwice::new(false))
        })
    }
}

#[cfg(all(feature = "host", not(target_arch = "wasm32")))]
unsafe extern "C" fn create_nothing(
    args: LentBytes<Vec<String>>,
    conventions: LentBytes<SurfaceConventions>,
    uri_schemes: LentBytes<UriSchemes>,
    instance: *mut Handle<GuestInstance>,
) -> CallOutcome {
    unsafe {
        guest::create(args, conventions, uri_schemes, instance, |_| {
            panic!("the guest could not find its assets")
        })
    }
}

/// A guest served by this process's own table, through the same catch and the same bookkeeping a dylib's go through. What stays untested here is the second copy of std a real dylib carries, which `telar`'s `guest_contract` suite loads.
#[cfg(all(feature = "host", not(target_arch = "wasm32")))]
fn embedded(create: CreateInstance) -> Result<LoadedEmbed, GuestStop> {
    LoadedEmbed::start(
        EmbedEntries {
            create,
            ..TELAR_EMBED_ENTRIES
        },
        &[],
        None,
    )
}

/// A panic in an embedded guest's handler used to unwind into the host and abort it. Now the host is told what panicked and where, nothing more of that guest runs, and a fresh one takes its place.
#[cfg(all(feature = "host", not(target_arch = "wasm32")))]
#[test]
fn a_guest_that_panics_is_reported_and_never_called_again() {
    PRESSES_HEARD.with(|heard| heard.set(0));
    APPS_DROPPED.with(|dropped| dropped.set(0));
    let broken = embedded(create_panicking).expect("the guest loads");
    broken.relayout(40.0, 20.0);
    assert_eq!(broken.stopped(), None, "precondition: a guest that runs");
    assert!(
        !broken.paint().is_empty(),
        "precondition: a guest that paints"
    );

    assert!(!broken.on_event(&press()));
    assert_eq!(PRESSES_HEARD.with(std::cell::Cell::get), 1);
    let Some(GuestStop::Panicked(panic)) = broken.stopped() else {
        panic!(
            "the host is told the guest panicked: {:?}",
            broken.stopped()
        );
    };
    assert_eq!(panic.message, "RUNTIME is already borrowed");
    assert!(
        panic
            .location
            .as_deref()
            .is_some_and(|location| location.starts_with(file!())),
        "the report says where: {panic}"
    );

    assert!(!broken.on_event(&press()));
    assert!(!broken.dispatch_overlays(&press()));
    assert!(
        broken.paint().is_empty(),
        "a guest that panicked draws nothing"
    );
    assert_eq!(broken.title(), "");
    run_embedded_frame(&broken);
    assert_eq!(
        PRESSES_HEARD.with(std::cell::Cell::get),
        1,
        "nothing more of the guest that panicked runs"
    );
    drop(broken);
    assert_eq!(
        APPS_DROPPED.with(std::cell::Cell::get),
        0,
        "its instance is kept rather than released by code that already panicked"
    );

    let fresh = embedded(create_fixed).expect("a fresh guest loads");
    fresh.on_event(&press());
    assert_eq!(
        PRESSES_HEARD.with(std::cell::Cell::get),
        2,
        "the fresh guest hears the press"
    );
    assert_eq!(fresh.stopped(), None);
    drop(fresh);
    assert_eq!(
        APPS_DROPPED.with(std::cell::Cell::get),
        1,
        "and is released as usual"
    );
}

#[cfg(all(feature = "host", not(target_arch = "wasm32")))]
#[test]
fn a_guest_whose_build_panics_is_refused_with_the_report() {
    let Some(GuestStop::Panicked(panic)) = embedded(create_nothing).err() else {
        panic!("a guest that cannot build does not load, and says why");
    };
    assert_eq!(panic.message, "the guest could not find its assets");
}

/// The host reads every answer the guest lends into values of its own: its metadata, the commands its title bar queued and the timer it waits on, on the host's clock.
#[cfg(all(feature = "host", not(target_arch = "wasm32")))]
#[test]
fn a_host_reads_what_a_guest_answers_into_its_own_values() {
    let embed = embedded(create_waiting).expect("the guest loads");
    assert_eq!(embed.title(), "waiting");
    assert_eq!(embed.id(), "waiting");
    assert_eq!(embed.icon(), None);
    assert_eq!(embed.clear_color(), None);
    assert!(embed.drain_window_commands().is_empty());
    let due = embed.next_timer_due().expect("the guest's timer crosses");
    assert_eq!(
        embed.next_timer_due(),
        Some(due),
        "the same deadline reads the same on the host's clock"
    );
    assert_eq!(
        due,
        reactive_core::clock_now() + DELAY,
        "its delay from when it was scheduled, on the host's clock"
    );
    assert_eq!(embed.stopped(), None);
}

#[cfg(all(feature = "host", not(target_arch = "wasm32")))]
unsafe extern "C" fn create_waiting(
    args: LentBytes<Vec<String>>,
    conventions: LentBytes<SurfaceConventions>,
    uri_schemes: LentBytes<UriSchemes>,
    instance: *mut Handle<GuestInstance>,
) -> CallOutcome {
    let fired = Rc::new(std::cell::Cell::new(false));
    let moves = Rc::new(std::cell::Cell::new(0));
    unsafe {
        guest::create(args, conventions, uri_schemes, instance, |_| {
            Box::new(Waiting::new(&fired, &moves))
        })
    }
}

#[cfg(all(feature = "host", not(target_arch = "wasm32")))]
fn run_embedded_frame(embed: &LoadedEmbed) {
    let waker = platform_core::RedrawWaker::new(|| panic!("the host's loop is gone"));
    let mut redraw_requested = false;
    let mut ctx = AppContext::new(&mut redraw_requested, Some(&waker), None, None);
    embed.on_frame(&mut ctx);
}

/// A guest that wakes the host's loop every frame.
#[cfg(all(feature = "host", not(target_arch = "wasm32")))]
struct WakesTheHost(Stub);

#[cfg(all(feature = "host", not(target_arch = "wasm32")))]
impl EmbeddedApp for WakesTheHost {
    fn build(&mut self) {
        self.0.build();
    }
    fn layout_root(&self) -> NodeId {
        self.0.layout_root()
    }
    fn view(&self) -> RenderNode {
        self.0.view()
    }
    fn on_event(&mut self, event: &Event) -> EventResult {
        self.0.on_event(event)
    }
    fn on_frame(&mut self, ctx: &mut AppContext) {
        if let Some(waker) = ctx.redraw_waker() {
            waker.wake();
        }
        ctx.request_redraw();
    }
    fn title(&self) -> String {
        "wakes".into()
    }
    fn id(&self) -> String {
        "wakes".into()
    }
}

#[cfg(all(feature = "host", not(target_arch = "wasm32")))]
unsafe extern "C" fn create_waking(
    args: LentBytes<Vec<String>>,
    conventions: LentBytes<SurfaceConventions>,
    uri_schemes: LentBytes<UriSchemes>,
    instance: *mut Handle<GuestInstance>,
) -> CallOutcome {
    unsafe {
        guest::create(args, conventions, uri_schemes, instance, |_| {
            Box::new(WakesTheHost(Stub::new()))
        })
    }
}

/// The waker the guest is handed is host code; a panic in it stays on the host's side instead of unwinding through the guest, and the redraw the guest asks for reaches the host's context.
#[cfg(all(feature = "host", not(target_arch = "wasm32")))]
#[test]
fn a_panic_in_the_host_waker_does_not_reach_the_guest() {
    let embed = embedded(create_waking).expect("the guest loads");
    let waker = platform_core::RedrawWaker::new(|| panic!("the host's loop is gone"));
    let mut redraw_requested = false;
    let mut ctx = AppContext::new(&mut redraw_requested, Some(&waker), None, None);
    embed.on_frame(&mut ctx);
    assert_eq!(embed.stopped(), None, "the guest kept running");
    assert!(redraw_requested, "its redraw reaches the host");
}

#[cfg(all(feature = "host", not(target_arch = "wasm32")))]
thread_local! {
    static HOST_SERVED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static HANDED_BEFORE_BUILD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static SERVED_NOTHING: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

#[cfg(all(feature = "host", not(target_arch = "wasm32")))]
unsafe extern "C" fn record_services(services: HostServices<UpperTable>) -> CallOutcome {
    HOST_SERVED.set(!services.data.is_null());
    SERVED_NOTHING.set(Some(services.data.is_null()));
    CallOutcome::OK
}

#[cfg(all(feature = "host", unix))]
unsafe extern "C" fn create_after_services(
    args: LentBytes<Vec<String>>,
    conventions: LentBytes<SurfaceConventions>,
    uri_schemes: LentBytes<UriSchemes>,
    instance: *mut Handle<GuestInstance>,
) -> CallOutcome {
    HANDED_BEFORE_BUILD.set(HOST_SERVED.get());
    unsafe {
        guest::create(args, conventions, uri_schemes, instance, |_| {
            Box::new(Stub::new())
        })
    }
}

#[cfg(all(feature = "host", unix))]
extern "C" fn does_nothing() -> CallOutcome {
    CallOutcome::OK
}

// This process stands in for a guest it loaded, so adopting an epoch would move the one every table it serves itself counts from, under the tests running beside it.
#[cfg(all(feature = "host", unix))]
extern "C" fn keep_epoch(_now: platform_core::guest::Timestamp) -> CallOutcome {
    CallOutcome::OK
}

/// A guest carries its own copy of every store, which left alone answers for nothing: its build already reads the host's clipboard, preferences and paths.
#[cfg(all(feature = "host", unix))]
#[test]
fn a_guest_is_handed_the_host_services_before_it_is_built() {
    let this_process = libloading::Library::from(libloading::os::unix::Library::this());
    let embed = LoadedEmbed::start(
        EmbedEntries {
            create: create_after_services,
            lifecycle: Lifecycle {
                install_services: record_services,
                loaded: does_nothing,
                adopt_epoch: keep_epoch,
                unloading: does_nothing,
                quiesce: does_nothing,
            },
            ..TELAR_EMBED_ENTRIES
        },
        &[],
        Some(this_process),
    )
    .expect("the guest loads");
    assert!(HOST_SERVED.get());
    assert!(
        HANDED_BEFORE_BUILD.get(),
        "the guest's build already reads the host's stores"
    );
    drop(embed);
}

/// A table this process serves itself already shares every store there is, the one font database included: handed it, its shaper would defer to itself.
#[cfg(all(feature = "host", not(target_arch = "wasm32")))]
#[test]
fn a_guest_of_this_process_is_served_nothing() {
    let embed = LoadedEmbed::start(
        EmbedEntries {
            lifecycle: Lifecycle {
                install_services: record_services,
                ..TELAR_EMBED_ENTRIES.lifecycle
            },
            ..TELAR_EMBED_ENTRIES
        },
        &[],
        None,
    )
    .expect("the guest loads");
    assert_eq!(SERVED_NOTHING.get(), Some(true));
    drop(embed);
}

#[test]
fn the_exported_table_installs_the_values_it_is_handed() {
    platform_core::set_asset_base("https://host.example/assets/");
    let served = services_core::guest::ServedServices::installed(None);
    platform_core::set_asset_base("https://guest.example/");
    let full = served.table();
    let only_the_asset_base = HostServices {
        data: full.data,
        asset_base: full.asset_base,
        ..HostServices::NONE
    };
    let outcome = unsafe { (TELAR_EMBED_ENTRIES.lifecycle.install_services)(only_the_asset_base) };
    assert_eq!(outcome.status(), CallOutcome::RETURNED);
    assert_eq!(
        platform_core::asset_base().as_deref(),
        Some("https://host.example/assets/")
    );
}

#[cfg(all(feature = "host", unix))]
thread_local! {
    static LIFE: std::cell::RefCell<Vec<&'static str>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(all(feature = "host", unix))]
fn live(call: &'static str) -> CallOutcome {
    LIFE.with_borrow_mut(|calls| calls.push(call));
    CallOutcome::OK
}

#[cfg(all(feature = "host", unix))]
extern "C" fn live_loaded() -> CallOutcome {
    live("loaded")
}

#[cfg(all(feature = "host", unix))]
extern "C" fn live_unloading() -> CallOutcome {
    live("unloading")
}

#[cfg(all(feature = "host", unix))]
extern "C" fn live_quiesce() -> CallOutcome {
    live("quiesce")
}

#[cfg(all(feature = "host", unix))]
extern "C" fn serves_nothing(_services: HostServices<UpperTable>) -> CallOutcome {
    CallOutcome::OK
}

/// Held with this process as its library, so dropping it runs the unload path a built library's does.
#[cfg(all(feature = "host", unix))]
fn embedded_as_loaded(create: CreateInstance) -> Result<LoadedEmbed, GuestStop> {
    LIFE.with_borrow_mut(Vec::clear);
    let this_process = libloading::Library::from(libloading::os::unix::Library::this());
    LoadedEmbed::start(
        EmbedEntries {
            create,
            lifecycle: Lifecycle {
                loaded: live_loaded,
                adopt_epoch: keep_epoch,
                unloading: live_unloading,
                quiesce: live_quiesce,
                install_services: serves_nothing,
            },
            ..TELAR_EMBED_ENTRIES
        },
        &[],
        Some(this_process),
    )
}

#[cfg(all(feature = "host", unix))]
#[test]
fn a_guest_is_released_told_it_is_unloading_then_quiesced_before_its_library_is_closed() {
    APPS_DROPPED.with(|dropped| dropped.set(0));
    drop(embedded_as_loaded(create_fixed).expect("the guest loads"));
    assert_eq!(APPS_DROPPED.with(std::cell::Cell::get), 1);
    assert_eq!(LIFE.take(), ["loaded", "unloading", "quiesce"]);
}

/// Its worker threads may still be running its code, so the one call a guest that panicked still gets is the one that joins them.
#[cfg(all(feature = "host", unix))]
#[test]
fn a_guest_that_panicked_is_still_quiesced_before_its_library_is_closed() {
    APPS_DROPPED.with(|dropped| dropped.set(0));
    let broken = embedded_as_loaded(create_panicking).expect("the guest loads");
    broken.relayout(40.0, 20.0);
    broken.on_event(&press());
    assert!(broken.stopped().is_some(), "precondition: it panicked");
    drop(broken);
    assert_eq!(APPS_DROPPED.with(std::cell::Cell::get), 0);
    assert_eq!(LIFE.take(), ["loaded", "quiesce"]);
}

#[cfg(all(feature = "host", unix))]
#[test]
fn a_guest_whose_build_panics_is_still_quiesced_before_its_library_is_closed() {
    let refused = embedded_as_loaded(create_nothing);
    assert!(refused.is_err(), "precondition: it does not load");
    assert_eq!(LIFE.take(), ["loaded", "quiesce"]);
}

struct PanicsWhenTicked;

impl motion_core::Tickable for PanicsWhenTicked {
    fn tick(&self, _now: Instant, _scale: f32) {
        panic!("an animation callback panicked");
    }
    fn is_settled(&self) -> bool {
        false
    }
}

#[test]
fn an_animation_that_panics_mid_tick_leaves_later_flushes_working() {
    let inst = EmbedInstance::new(
        Box::new(Stub::new()),
        SurfaceConventions::default(),
        UriSchemes::default(),
    );
    let animation: std::rc::Rc<dyn motion_core::Tickable> = std::rc::Rc::new(PanicsWhenTicked);
    inst.canvas.with_entered(|| {
        motion_core::register(motion_core::next_id(), std::rc::Rc::downgrade(&animation))
    });

    let ticked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| inst.motion_tick()));
    assert!(ticked.is_err(), "precondition: the tick panicked");
    drop(animation);

    let count = reactive_core::signal(0);
    let seen = std::rc::Rc::new(std::cell::Cell::new(0));
    let into = std::rc::Rc::clone(&seen);
    reactive_core::effect(move || into.set(count.get()));
    count.set(3);
    assert_eq!(
        seen.get(),
        3,
        "the batch the tick opened ended with the unwind, so the write flushed"
    );
}

/// Two 20×20 focusables side by side in the guest's top-left corner.
struct TwoFocusables {
    content: Option<Box<dyn ui_core::LayoutItem>>,
}

impl EmbeddedApp for TwoFocusables {
    fn build(&mut self) {
        let focusable = || {
            Box::new(
                ui_core::StyledContainer::new(
                    LayoutStyle::new().width(20.0).height(20.0),
                    |_| RectStyle::default(),
                    vec![],
                )
                .expect("box")
                .on_focus(|_| {}),
            ) as Box<dyn ui_core::LayoutItem>
        };
        let row = ui_core::Container::new(
            LayoutStyle::new().flex_row().width(100.0).height(100.0),
            vec![focusable(), focusable()],
        )
        .expect("row");
        self.content = Some(Box::new(row));
    }
    fn layout_root(&self) -> NodeId {
        self.content
            .as_ref()
            .expect("build ran first")
            .layout_node()
    }
    fn view(&self) -> RenderNode {
        self.content.as_ref().expect("build ran first").view()
    }
    fn on_event(&mut self, event: &Event) -> EventResult {
        self.content
            .as_mut()
            .expect("build ran first")
            .on_event(event)
    }
    fn title(&self) -> String {
        "focusables".into()
    }
    fn id(&self) -> String {
        "focusables".into()
    }
}

fn primary_press(x: f64, y: f64) -> Event {
    Event::PointerPressed {
        x,
        y,
        button: platform_core::PointerButton::Primary,
        source: platform_core::PointerSource::Mouse,
        count: None,
    }
}

fn tab() -> Event {
    Event::KeyPressed {
        key: Key::Named(platform_core::NamedKey::Tab),
        modifiers: ModifiersState::default(),
        unmodified: None,
        delivery: Delivery::Direct,
    }
}

#[test]
fn a_press_on_nothing_in_a_guest_lets_its_keyboard_go() {
    let mut inst = EmbedInstance::new(
        Box::new(TwoFocusables { content: None }),
        SurfaceConventions::default(),
        UriSchemes::default(),
    );
    inst.relayout(100.0, 100.0);
    let _ = inst.paint();

    inst.on_event(&primary_press(10.0, 10.0));
    assert!(
        inst.canvas.holds_focus(),
        "a press on a focusable takes focus"
    );
    inst.on_event(&primary_press(80.0, 80.0));
    assert!(
        !inst.canvas.holds_focus(),
        "a press on nothing focusable clears focus inside the guest"
    );
}

#[test]
fn tab_past_a_guests_last_focusable_steps_out_to_the_host() {
    let mut inst = EmbedInstance::new(
        Box::new(TwoFocusables { content: None }),
        SurfaceConventions::default(),
        UriSchemes::default(),
    );
    inst.relayout(100.0, 100.0);
    let _ = inst.paint();

    assert!(
        !inst.on_event(&tab()),
        "Tab with nothing focused is the host's to move"
    );
    assert!(inst.canvas.arrive(false));
    assert!(!inst.canvas.tab(&tab()), "Tab walks the guest's focusables");
    assert!(inst.canvas.tab(&tab()), "and past the last one steps out");
    assert!(!inst.canvas.holds_focus());
}

fn on_cells() -> SurfaceConventions {
    SurfaceConventions {
        grid: geometry_core::LayoutGrid::new(8.0, 16.0).expect("a positive, finite step"),
        keyboard: platform_core::KeyboardConvention::Pc,
        smooth_wheel: false,
        focus_boundary: platform_core::FocusBoundary::Release,
        ..SurfaceConventions::default()
    }
}

#[cfg(all(feature = "host", not(target_arch = "wasm32")))]
thread_local! {
    static CONVENTIONS_HANDED: std::cell::Cell<Option<SurfaceConventions>> = const { std::cell::Cell::new(None) };
    static SCHEMES_HANDED: std::cell::RefCell<Option<UriSchemes>> = const { std::cell::RefCell::new(None) };
}

#[cfg(all(feature = "host", not(target_arch = "wasm32")))]
unsafe extern "C" fn create_recording(
    args: LentBytes<Vec<String>>,
    conventions: LentBytes<SurfaceConventions>,
    uri_schemes: LentBytes<UriSchemes>,
    instance: *mut Handle<GuestInstance>,
) -> CallOutcome {
    CONVENTIONS_HANDED.set(Some(unsafe { conventions.read() }));
    SCHEMES_HANDED.set(Some(unsafe { uri_schemes.read() }));
    unsafe {
        guest::create(args, conventions, uri_schemes, instance, |_| {
            Box::new(Stub::new())
        })
    }
}

/// A guest is drawn inside a surface of the host's, so it is built on that surface's conventions rather than on the defaults its own copy starts with.
#[cfg(all(feature = "host", not(target_arch = "wasm32")))]
#[test]
fn a_guest_is_handed_the_conventions_of_the_surface_it_is_drawn_inside() {
    ui_core::set_surface_conventions(on_cells());
    let embed = embedded(create_recording).expect("the guest loads");
    assert_eq!(CONVENTIONS_HANDED.get(), Some(on_cells()));
    drop(embed);
}

/// A guest hands its host a frame already drawn, so nothing of a document reaches the tree inside it, whatever its host is shown as.
#[cfg(all(feature = "host", not(target_arch = "wasm32")))]
#[test]
fn a_guest_inside_a_document_is_drawn() {
    ui_core::set_surface_conventions(on_cells().as_document());
    let embed = embedded(create_recording).expect("the guest loads");
    assert_eq!(CONVENTIONS_HANDED.get(), Some(on_cells()));
    drop(embed);
}

fn embed_test_schemes() -> UriSchemes {
    UriSchemes::default().allowing("telar-embed-host").unwrap()
}

/// A guest's links go where the host's surface lets its own go, not where the guest's copy would by itself.
#[cfg(all(feature = "host", not(target_arch = "wasm32")))]
#[test]
fn a_guest_is_handed_the_uri_schemes_of_the_surface_it_is_drawn_inside() {
    ui_core::set_surface_uri_schemes(embed_test_schemes());
    let embed = embedded(create_recording).expect("the guest loads");
    assert_eq!(SCHEMES_HANDED.take(), Some(embed_test_schemes()));
    drop(embed);
}

#[test]
fn an_instance_links_by_the_uri_schemes_it_is_given() {
    let inst = EmbedInstance::new(
        Box::new(Stub::new()),
        SurfaceConventions::default(),
        embed_test_schemes(),
    );
    assert_eq!(
        inst.canvas.with_entered(ui_core::surface_uri_schemes),
        embed_test_schemes()
    );
    assert_eq!(ui_core::surface_uri_schemes(), UriSchemes::default());
}

#[test]
fn an_instance_lays_out_on_the_conventions_it_is_given() {
    let inst = EmbedInstance::new(Box::new(Stub::new()), on_cells(), UriSchemes::default());
    assert_eq!(
        inst.canvas.with_entered(ui_core::surface_conventions),
        on_cells()
    );
    assert_eq!(
        ui_core::surface_conventions(),
        SurfaceConventions::default()
    );
}

#[cfg(all(feature = "host", target_os = "linux", target_env = "gnu"))]
#[test]
fn a_file_that_is_no_library_is_refused_with_what_the_system_said_of_it() {
    let path =
        std::env::temp_dir().join(format!("telar-embed-no-library-{}.so", std::process::id()));
    std::fs::write(&path, [b'x'; 4096]).unwrap();
    let refused = unsafe { crate::load_embedded(&path, &[]) }.map(|_| ());
    std::fs::remove_file(&path).unwrap();
    let message = refused.expect_err("a text file is no library").to_string();
    assert!(message.contains(&path.display().to_string()), "{message}");
    assert!(message.contains("invalid ELF header"), "{message}");
}
