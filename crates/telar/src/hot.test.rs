use super::*;

use platform_core::guest::{Lifecycle, Timestamp, WallTimestamp};
use services_core::guest::UpperTable;

thread_local! {
    static HANDED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static HANDED_BEFORE_BUILD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static SERVED_NOTHING: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    static CALLS: std::cell::RefCell<Vec<&'static str>> = const { std::cell::RefCell::new(Vec::new()) };
}

struct Blank;

impl crate::app::App for Blank {
    fn root(&self) -> Box<dyn ui_core::LayoutItem> {
        Box::new(
            ui_core::Container::new(layout_core::LayoutStyle::new(), Vec::new())
                .expect("an empty box builds"),
        )
    }
}

unsafe extern "C" fn hand_over(services: HostServices<UpperTable>) -> CallOutcome {
    HANDED.set(!services.data.is_null());
    SERVED_NOTHING.set(Some(services.data.is_null()));
    CallOutcome::OK
}

unsafe extern "C" fn build_blank(app: *mut Handle<GuestApp>) -> CallOutcome {
    HANDED_BEFORE_BUILD.set(HANDED.get());
    unsafe { guest::create(app, || Box::new(Blank)) }
}

fn record(call: &'static str) -> CallOutcome {
    CALLS.with_borrow_mut(|calls| calls.push(call));
    CallOutcome::OK
}

extern "C" fn record_loaded() -> CallOutcome {
    record("loaded")
}

extern "C" fn record_unloading() -> CallOutcome {
    record("unloading")
}

extern "C" fn record_quiesce() -> CallOutcome {
    record("quiesce")
}

extern "C" fn keep_services(_: HostServices<UpperTable>) -> CallOutcome {
    CallOutcome::OK
}

// Adopting an epoch would move the one every table this process serves itself counts from, under the tests running beside it.
extern "C" fn keep_epoch(_: Timestamp) -> CallOutcome {
    CallOutcome::OK
}

/// The library's lifecycle with `install_services`, recording the calls that would make this test process a guest rather than running them.
fn recorded(
    install_services: unsafe extern "C" fn(HostServices<UpperTable>) -> CallOutcome,
) -> Lifecycle<UpperTable> {
    Lifecycle {
        loaded: record_loaded,
        unloading: record_unloading,
        quiesce: record_quiesce,
        adopt_epoch: keep_epoch,
        ..Lifecycle::serving(install_services)
    }
}

/// A build carries its own copy of every store, which left alone answers for nothing: the app's setup already reads the host's clipboard, preferences and paths.
#[cfg(unix)]
#[test]
fn a_build_is_handed_the_host_services_before_it_is_made() {
    let entries = HotEntries {
        lifecycle: recorded(hand_over),
        ..HotEntries::serving(build_blank)
    };
    let this_process = libloading::Library::from(libloading::os::unix::Library::this());
    let app = HotApp::start(entries, Some(this_process));
    assert!(HANDED.get());
    assert!(
        HANDED_BEFORE_BUILD.get(),
        "the app's setup already reads the host's stores"
    );
    drop(app);
}

#[test]
fn entries_this_process_serves_itself_are_served_nothing() {
    let entries = HotEntries {
        lifecycle: Lifecycle::serving(hand_over),
        ..HotEntries::serving(build_blank)
    };
    let app = HotApp::start(entries, None);
    assert_eq!(
        SERVED_NOTHING.get(),
        Some(true),
        "they share every store of this process already, its one font database included, which handed over would defer to itself"
    );
    drop(app);
}

unsafe extern "C" fn release_app(app: Handle<GuestApp>) -> CallOutcome {
    unsafe { app.release() };
    record("release")
}

unsafe extern "C" fn mount_tree(app: Handle<GuestApp>, tree: *mut Handle<HotTree>) -> CallOutcome {
    unsafe { guest::mount(app, tree) };
    record("mount")
}

unsafe extern "C" fn paint_tree(
    tree: Handle<HotTree>,
    frame: *mut LentBytes<renderer_core::wire::DrawList>,
) -> CallOutcome {
    unsafe { guest::tree_paint(tree, frame) };
    record("tree_paint")
}

unsafe extern "C" fn release_tree(tree: Handle<HotTree>) -> CallOutcome {
    unsafe { tree.release() };
    record("tree_release")
}

/// A tree handed out by `mount` is `'static`, so safe code can keep it past the app it came from: it keeps driving its guest, and is released into it, rather than calling code the app took with it.
#[test]
fn a_tree_outliving_its_app_still_drives_its_guest() {
    use crate::app_runtime::AppRuntime;
    CALLS.with_borrow_mut(Vec::clear);
    let entries = HotEntries {
        lifecycle: Lifecycle::serving(keep_services),
        release: release_app,
        mount: mount_tree,
        tree_paint: paint_tree,
        tree_release: release_tree,
        ..HotEntries::serving(build_blank)
    };
    let mut app = HotApp::start(entries, None);
    let tree = app.mount();
    drop(app);
    let _ = tree.frame();
    drop(tree);
    assert_eq!(
        CALLS.take(),
        ["mount", "release", "tree_paint", "tree_release"]
    );
}

thread_local! {
    static SKIPPED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

unsafe extern "C" fn paint_skipping_one(
    tree: Handle<HotTree>,
    frame: *mut LentBytes<renderer_core::wire::DrawList>,
) -> CallOutcome {
    let painted = unsafe { tree.get() };
    if !SKIPPED.replace(true) {
        painted.paint();
    }
    unsafe { frame.write(painted.paint()) };
    record("tree_paint")
}

unsafe extern "C" fn reset_frames(tree: Handle<HotTree>) -> CallOutcome {
    unsafe { guest::tree_reset_frames(tree) };
    record("tree_reset_frames")
}

/// Frames build on the ones before them, so one the host never read leaves its decoder a step behind: the guest is asked for a frame that stands alone, and the host still draws what the tree composed.
#[test]
fn a_frame_the_host_cannot_read_is_painted_again_on_its_own() {
    use crate::app_runtime::AppRuntime;
    CALLS.with_borrow_mut(Vec::clear);
    let entries = HotEntries {
        lifecycle: Lifecycle::serving(keep_services),
        tree_paint: paint_skipping_one,
        tree_reset_frames: reset_frames,
        ..HotEntries::serving(build_blank)
    };
    let mut app = HotApp::start(entries, None);
    let tree = app.mount();
    let _ = tree.frame();
    assert_eq!(
        CALLS.take(),
        ["tree_paint", "tree_reset_frames", "tree_paint"]
    );
    assert_eq!(app.take_stop(), None);
}

unsafe extern "C" fn moved_to(at: Timestamp, wall: WallTimestamp) -> CallOutcome {
    MOVED_TO.set(Some((at, wall)));
    CallOutcome::OK
}

thread_local! {
    static MOVED_TO: std::cell::Cell<Option<(Timestamp, WallTimestamp)>> = const { std::cell::Cell::new(None) };
}

/// The guest's clock is its own copy, moved with the host's: an `Instant` means nothing to another copy of std, so the time crosses as the time since the epoch the guest adopted when it loaded.
#[test]
fn the_host_moves_the_guest_clock_as_the_time_since_the_epoch_it_adopted() {
    use crate::app_runtime::AppRuntime;
    let entries = HotEntries {
        lifecycle: Lifecycle::serving(keep_services),
        advance_clock: moved_to,
        ..HotEntries::serving(build_blank)
    };
    let app = HotApp::start(entries, None);
    let later = app.library().epoch().instant(Timestamp { nanos: 5_000 });
    let wall = WallTimestamp { nanos: 7_000 };
    app.advance_clock_to(later, wall.time());
    assert_eq!(MOVED_TO.get(), Some((Timestamp { nanos: 5_000 }, wall)));
}

/// The app and its setup are built at the host's time, not at the date a copy of the clock nobody has moved stands at.
#[test]
fn the_guest_clock_is_at_the_host_s_time_before_the_guest_builds() {
    thread_local! {
        static BUILT_AT: std::cell::Cell<Option<WallTimestamp>> = const { std::cell::Cell::new(None) };
    }
    unsafe extern "C" fn build(app: *mut Handle<GuestApp>) -> CallOutcome {
        BUILT_AT.set(MOVED_TO.get().map(|(_, wall)| wall));
        unsafe { guest::create(app, || Box::new(Blank)) }
    }
    reactive_core::advance_clock(std::time::Duration::from_secs(9));
    let entries = HotEntries {
        lifecycle: Lifecycle::serving(keep_services),
        advance_clock: moved_to,
        ..HotEntries::serving(build)
    };
    let _app = HotApp::start(entries, None);
    let host = WallTimestamp::of(reactive_core::wall_now());
    assert_eq!(BUILT_AT.get(), Some(host));
}

/// What the guest answers in bytes reads back on the host's side as the values it spelled.
#[test]
fn what_a_guest_lends_reads_back_as_what_it_spelled() {
    use crate::app_runtime::AppRuntime;
    let entries = HotEntries {
        lifecycle: Lifecycle::serving(keep_services),
        ..HotEntries::serving(build_blank)
    };
    let mut app = HotApp::start(entries, None);
    assert!(app.window_config().is_none());
    assert_eq!(app.ime_target(), None);
    assert_eq!(app.drain_window_commands(), Vec::new());
    let tree = app.mount();
    let mut nodes = Vec::new();
    tree.walk(&mut nodes);
    assert!(!nodes.is_empty(), "the tree walks");
    assert!(app.hot_snapshot().is_some());
    assert_eq!(app.take_stop(), None);
}

/// Registers a panel whose button counts its presses, on the surface the library's app is built on.
#[cfg(feature = "panels")]
unsafe extern "C" fn build_counting(app: *mut Handle<GuestApp>) -> CallOutcome {
    use crate::panels::{Panel, View, register};
    struct Presses(reactive_core::RwSignal<u32>);
    impl Panel for Presses {
        fn title(&self) -> String {
            "Presses".into()
        }

        fn describe(&self, view: &mut View) {
            let count = self.0;
            view.fact("Count", count.get());
            view.button("Press", move || count.update(|count| *count += 1));
        }
    }
    unsafe {
        guest::create(app, || {
            register(|| Presses(reactive_core::signal(0)));
            Box::new(Blank)
        })
    }
}

/// The host cannot read the panels itself, so a press is told by its number alone and done in the library that answered it.
#[cfg(feature = "panels")]
#[test]
fn a_panel_of_the_library_is_read_and_pressed_from_its_host() {
    use crate::app_runtime::AppRuntime;
    use ui_tree::{PanelAnswer, PanelAsk, PanelBlock, PanelCell};
    let entries = HotEntries {
        lifecycle: Lifecycle::serving(keep_services),
        ..HotEntries::serving(build_counting)
    };
    let app = HotApp::start(entries, None);
    let read = |ask: &PanelAsk| {
        app.read_panels(ask, &mut |_| -> PanelAnswer {
            panic!("the host reads its own panels")
        })
        .expect("the library answers")
    };
    let press = |action| app.press_panel(action, &mut |_| panic!("the host presses its own"));
    let count = |answer: &PanelAnswer| match &answer.shown.as_ref().expect("it is shown").blocks[0]
    {
        PanelBlock::Facts(facts) => facts[0].value.clone(),
        other => panic!("the count comes first: {other:?}"),
    };

    press(0);
    let listed = read(&PanelAsk::default()).panels;
    assert_eq!(listed[0].title, "Presses");
    let ask = PanelAsk {
        shown: Some(listed[0].key),
        open_row: None,
    };
    assert_eq!(count(&read(&ask)), PanelCell::Number(0.0));
    press(0);
    press(7);
    assert_eq!(count(&read(&ask)), PanelCell::Number(1.0));
    assert_eq!(app.take_stop(), None);
}

unsafe extern "C" fn build_panicking(app: *mut Handle<GuestApp>) -> CallOutcome {
    unsafe { guest::create(app, || panic!("the build could not find its assets")) }
}

/// Held with this process as its library, so dropping it runs the unload path a built library's does.
#[cfg(unix)]
fn start_as_loaded(create: CreateApp) -> HotApp {
    let entries = HotEntries {
        lifecycle: recorded(keep_services),
        release: release_app,
        ..HotEntries::serving(create)
    };
    let this_process = libloading::Library::from(libloading::os::unix::Library::this());
    HotApp::start(entries, Some(this_process))
}

#[cfg(unix)]
#[test]
fn a_guest_is_released_then_quiesced_before_its_library_is_closed() {
    CALLS.with_borrow_mut(Vec::clear);
    drop(start_as_loaded(build_blank));
    assert_eq!(CALLS.take(), ["loaded", "release", "unloading", "quiesce"]);
}

/// Its worker threads may still be running its code, so the one call a guest that panicked still gets is the one that joins them.
#[cfg(unix)]
#[test]
fn a_guest_that_panicked_is_still_quiesced_before_its_library_is_closed() {
    CALLS.with_borrow_mut(Vec::clear);
    let app = start_as_loaded(build_panicking);
    assert!(
        app.library().guest().has_stopped(),
        "precondition: it panicked"
    );
    let Some(GuestStop::Panicked(report)) = app.library().guest().stop() else {
        panic!("the panic is kept: {:?}", app.library().guest().stop());
    };
    assert_eq!(report.message, "the build could not find its assets");
    assert!(report.location.is_some(), "it says where");
    drop(app);
    assert_eq!(CALLS.take(), ["loaded", "quiesce"]);
}

#[cfg(feature = "desktop-bare")]
#[test]
fn the_app_opens_the_hot_channel_with_its_token() {
    use std::io::BufRead;
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let _app = connect_hot_channel(port, "s3cret").unwrap();
    let (cli, _) = listener.accept().unwrap();
    let mut first = String::new();
    std::io::BufReader::new(cli).read_line(&mut first).unwrap();
    assert_eq!(first, "s3cret\n");
}

#[cfg(feature = "desktop-bare")]
#[test]
fn the_app_says_it_answers_reloads_then_answers_each_one_naming_its_library() {
    use std::io::BufRead;
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let app = std::sync::Arc::new(std::sync::Mutex::new(
        connect_hot_channel(port, "s3cret").unwrap(),
    ));
    let (replies_tx, replies) = std::sync::mpsc::channel();
    answer_reloads(app, replies);
    let sent = [
        HotOutcome::Refused("libapp.so: line one\nline two".to_owned()),
        HotOutcome::Panicked("panicked at src/app.rs:4:9:\nno assets".to_owned()),
        HotOutcome::Loaded,
    ]
    .map(|outcome| HotReply {
        library: "/t/libapp.so".to_owned(),
        outcome,
    });
    let replies = HotReplies::new(replies_tx);
    for reply in sent.clone() {
        replies.send(reply);
    }

    let (cli, _) = listener.accept().unwrap();
    cli.set_read_timeout(Some(std::time::Duration::from_secs(5)))
        .unwrap();
    let lines: Vec<String> = std::io::BufReader::new(cli)
        .lines()
        .take(5)
        .map(Result::unwrap)
        .collect();
    assert_eq!(lines[..2], ["s3cret", HOT_REPLIES_LINE]);
    let heard: Vec<_> = lines[2..]
        .iter()
        .map(|line| HotReply::parse(line))
        .collect();
    assert_eq!(heard, sent.map(Some));
}

/// A place the app asks to open reaches cargo-telar as a line of its own beside the replies.
#[cfg(feature = "desktop-bare")]
#[test]
fn the_app_asks_cargo_telar_to_open_a_place_on_a_line_of_its_own() {
    use std::io::BufRead;
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let app = std::sync::Arc::new(std::sync::Mutex::new(
        connect_hot_channel(port, "s3cret").unwrap(),
    ));
    let (requests_tx, requests) = std::sync::mpsc::channel();
    send_requests(app, requests);
    let spot = SourceSpot {
        file: "src/app.rsx".into(),
        line: 12,
        columns: Some(9..14),
    };
    let opener = ChannelSourceOpener(std::sync::Mutex::new(requests_tx));
    assert!(services_core::SourceOpener::open(&opener, &spot));

    let (cli, _) = listener.accept().unwrap();
    cli.set_read_timeout(Some(std::time::Duration::from_secs(5)))
        .unwrap();
    let lines: Vec<String> = std::io::BufReader::new(cli)
        .lines()
        .take(3)
        .map(Result::unwrap)
        .collect();
    assert_eq!(HotRequest::parse(&lines[2]), Some(HotRequest::Open(spot)));
}

thread_local! {
    static CONVENTIONS: std::cell::Cell<Option<platform_core::SurfaceConventions>> = const { std::cell::Cell::new(None) };
}

unsafe extern "C" fn record_conventions(
    conventions: LentBytes<platform_core::SurfaceConventions>,
) -> CallOutcome {
    CONVENTIONS.set(Some(unsafe { conventions.read() }));
    CallOutcome::OK
}

/// The library builds the tree in worlds of its own, so what the platform says about the window has to cross into them: left on this side, the tree would lay out on the defaults its copy started with.
#[test]
fn the_window_s_conventions_cross_into_the_library_that_builds_its_tree() {
    let entries = HotEntries {
        set_surface_conventions: record_conventions,
        ..HotEntries::serving(build_blank)
    };
    let app = HotApp::start(entries, None);
    let cells = platform_core::SurfaceConventions {
        grid: geometry_core::LayoutGrid::new(8.0, 16.0).expect("a positive, finite step"),
        keyboard: platform_core::KeyboardConvention::Mac,
        smooth_wheel: false,
        reserved_keys: platform_core::ConsumedKeys::TAB.chord(platform_core::ChordModifiers::CTRL),
        focus_boundary: platform_core::FocusBoundary::Release,
        reads_elements: true,
        scrolls_content: true,
        selects_text: false,
    };
    crate::app_runtime::AppRuntime::set_surface_conventions(&app, cells);
    assert_eq!(CONVENTIONS.get(), Some(cells));
    drop(app);
}

thread_local! {
    static HOVER: std::cell::Cell<Option<platform_core::PointerHover>> = const { std::cell::Cell::new(None) };
}

unsafe extern "C" fn record_hover(hover: LentBytes<platform_core::PointerHover>) -> CallOutcome {
    HOVER.set(Some(unsafe { hover.read() }));
    CallOutcome::OK
}

thread_local! {
    static ATTENTION: std::cell::RefCell<Vec<(platform_core::AppAttention, u64)>> = const { std::cell::RefCell::new(Vec::new()) };
    static CONNECTION: std::cell::Cell<Option<platform_core::Connection>> = const { std::cell::Cell::new(None) };
    static LEFT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

unsafe extern "C" fn record_attention(
    attention: LentBytes<platform_core::AppAttention>,
    returns: u64,
) -> CallOutcome {
    ATTENTION.with_borrow_mut(|heard| heard.push((unsafe { attention.read() }, returns)));
    CallOutcome::OK
}

unsafe extern "C" fn record_connection(
    connection: LentBytes<platform_core::Connection>,
) -> CallOutcome {
    CONNECTION.set(Some(unsafe { connection.read() }));
    CallOutcome::OK
}

extern "C" fn record_leaving() -> CallOutcome {
    LEFT.set(true);
    CallOutcome::OK
}

#[test]
fn what_the_system_says_of_the_app_crosses_into_the_library_and_stays_on_this_side() {
    use platform_core::{AppAttention, Connection};

    let entries = HotEntries {
        set_app_attention: record_attention,
        set_connection: record_connection,
        leaving: record_leaving,
        ..HotEntries::serving(build_blank)
    };
    let app = HotApp::start(entries, None);
    let before = lifecycle_core::peek_app_returns();
    let app_runtime: &dyn crate::app_runtime::AppRuntime = &app;
    app_runtime.set_app_attention(AppAttention::Hidden);
    app_runtime.set_app_attention(AppAttention::Focused);
    app_runtime.set_connection(Connection::Offline);
    app_runtime.leaving();

    ATTENTION.with_borrow(|heard| {
        assert_eq!(
            *heard,
            [
                (AppAttention::Hidden, before),
                (AppAttention::Focused, before + 1)
            ],
            "with the returns this side counted"
        );
    });
    assert_eq!(CONNECTION.get(), Some(Connection::Offline));
    assert_eq!(lifecycle_core::peek_connection(), Connection::Offline);
    assert!(LEFT.get());
    drop(app);
}

/// The library's views read its own copy of the store, so whether the pointer can hover has to cross into it, and the host's devtools read the host's.
#[test]
fn whether_the_pointer_hovers_crosses_into_the_library_and_stays_on_this_side() {
    let entries = HotEntries {
        set_pointer_hover: record_hover,
        ..HotEntries::serving(build_blank)
    };
    let app = HotApp::start(entries, None);
    crate::app_runtime::AppRuntime::set_pointer_hover(
        &app,
        platform_core::PointerHover::Unavailable,
    );
    assert_eq!(HOVER.get(), Some(platform_core::PointerHover::Unavailable));
    assert_eq!(
        ui_core::peek_pointer_hover(),
        platform_core::PointerHover::Unavailable
    );
    drop(app);
}
