//! What a document's field hears of the edits a browser makes or reports on the entry it is typed through, rather than as keys: a cluster, a word or a row deleted, a cut, the clipboard chords the browser runs on the field's selection, and what a copy or a cut hands the app's clipboard.
//!
//! A synthetic event carries no browser behind it, so no default action runs and a synthetic paste carries no text: what is checked is what the entry makes of each event a browser fires, and which events it leaves to the browser. Needs a browser, so it runs under `wasm-bindgen-test` rather than `cargo test`.

#![cfg(target_arch = "wasm32")]

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use geometry_core::Size;
use layout_core::LayoutStyle;
use platform_core::consumed_keys::CONSUMED_KEYS_ATTRIBUTE;
use platform_core::{
    ConsumedKeys, Delivery, Event, EventHandler, Key, KeyPress, KeyboardConvention, ModifiersState,
    NamedKey, Platform, WindowConfig, consumes,
};
use platform_web::{PageNames, WebPlatform, WebPlatformConfig, WebWindow};
use reactive_core::{RwSignal, signal};
use renderer_core::{Color, DrawCommand, RenderBackend, TextStyle};
use services_core::{Clipboard, ClipboardContent};
use telar_renderer_dom::{CanvasTextMetrics, DomRenderer};
use ui_core::{ComponentList, Container, Input, Lines, WindowRoot, box_item};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

const WIDTH: f32 = 320.0;
const HEIGHT: f32 = 200.0;
const WORDS: &str = "uno dos tres";

thread_local! {
    static RECORDED: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
    static MOUNTED: Cell<bool> = const { Cell::new(false) };
}

struct Recorder;

impl EventHandler<WebWindow> for Recorder {
    fn on_resume(&mut self, _window: &WebWindow) -> bool {
        true
    }

    fn on_event(&mut self, event: Event, _at: web_time::Instant, _window: &WebWindow) {
        RECORDED.with(|recorded| recorded.borrow_mut().push(event));
    }

    fn on_redraw(&mut self, _window: &WebWindow) {}
}

fn document() -> web_sys::Document {
    web_sys::window()
        .and_then(|window| window.document())
        .expect("a document")
}

fn new_host() -> web_sys::HtmlElement {
    let host: web_sys::HtmlElement = document()
        .create_element("div")
        .expect("a host element")
        .dyn_into()
        .expect("a div is an HTML element");
    document()
        .body()
        .expect("a body")
        .append_child(host.as_ref())
        .expect("the host went into the page");
    host
}

/// The platform running on a host of its own, which hands on what the entry posts at its next frame.
fn mount_platform() {
    if MOUNTED.with(|mounted| mounted.replace(true)) {
        return;
    }
    let config = WebPlatformConfig {
        host: None,
        autofocus: false,
        owns_gestures: true,
        holds_finger: || false,
        owns_scroll: true,
        owns_context_menu: false,
        owns_keyboard: false,
        delivery: Delivery::Document,
        location: None,
        page: PageNames::default(),
    };
    WebPlatform::with_host(new_host(), config)
        .run(WindowConfig::default(), Recorder)
        .expect("the platform mounted");
}

fn style() -> TextStyle {
    TextStyle::new(16.0, Color::BLACK)
}

fn key(key: Key, modifiers: ModifiersState) -> Event {
    Event::KeyPressed(
        KeyPress::typed(key)
            .with_modifiers(modifiers)
            .with_delivery(Delivery::Document),
    )
}

fn shift() -> ModifiersState {
    ModifiersState {
        is_shift: true,
        ..ModifiersState::default()
    }
}

/// A field holding [`WORDS`], focused on a page drawn into a host of its own, with the frames a runner would draw.
struct Page {
    host: web_sys::HtmlElement,
    renderer: DomRenderer,
    tree: ComponentList,
    value: RwSignal<String>,
}

impl Page {
    async fn new() -> Self {
        mount_platform();
        ui_core::init_surface_text_metrics(std::sync::Arc::new(CanvasTextMetrics));
        ui_core::set_surface_conventions(
            platform_core::SurfaceConventions::default().as_document(),
        );
        ui_core::set_surface_size(Size::new(WIDTH, HEIGHT));
        let value = signal(WORDS.to_string());
        let input = Input::new(
            value,
            Lines::One,
            LayoutStyle::new().width(300.0).height(30.0),
            style,
        )
        .expect("the field builds");
        let focus = input.focus_id();
        let column = Container::new(
            LayoutStyle::new().flex_column().width(WIDTH),
            vec![box_item(input)],
        )
        .expect("the column builds");
        let mut tree = ComponentList::new(WindowRoot::new(box_item(column)));
        tree.on_event(&Event::WindowResized {
            width: WIDTH as u32,
            height: HEIGHT as u32,
        });
        let host = new_host();
        let renderer = DomRenderer::new(host.clone()).expect("a renderer on the host");
        let mut page = Self {
            host,
            renderer,
            tree,
            value,
        };
        ui_core::focus::request(focus);
        page.frame();
        next_frames().await;
        RECORDED.with(|recorded| recorded.borrow_mut().clear());
        page
    }

    fn frame(&mut self) {
        ui_core::relayout_if_dirty();
        reactive_core::batch(|| {});
        ui_core::relayout_if_dirty();
        let commands: Vec<DrawCommand> = self.tree.commands().clone();
        self.renderer
            .render_frame(&commands, None)
            .expect("the frame reconciled");
    }

    fn send(&mut self, mut event: Event) {
        ui_core::count_press(&mut event);
        ui_core::observe_keyboard(&event);
        self.tree.on_event(&event);
        self.frame();
    }

    /// What the platform handed on since this was last asked, sent to the field as a runner sends it.
    async fn replay(&mut self) {
        next_frames().await;
        let events = RECORDED.with(|recorded| std::mem::take(&mut *recorded.borrow_mut()));
        for event in events {
            self.send(event);
        }
    }

    /// The element the field is typed through, which holds the document's focus.
    fn entry(&self) -> web_sys::Element {
        let active = document()
            .active_element()
            .expect("something holds the keyboard");
        assert!(
            active.has_attribute("data-telar-entry"),
            "the keyboard is in the entry: {}",
            active.outer_html()
        );
        active
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        self.host.remove();
    }
}

async fn next_frames() {
    for _ in 0..2 {
        let promise = js_sys::Promise::new(&mut |resolve, _| {
            let _ = web_sys::window()
                .expect("a window")
                .request_animation_frame(&resolve);
        });
        let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
    }
}

/// A `beforeinput` of `kind`, as a browser reports an edit it is about to make, sent to `target`.
fn before_input(target: &web_sys::Element, kind: &str) {
    let init = web_sys::InputEventInit::new();
    init.set_input_type(kind);
    init.set_bubbles(true);
    init.set_cancelable(true);
    let event = web_sys::InputEvent::new_with_event_init_dict("beforeinput", &init)
        .expect("an input event");
    target.dispatch_event(&event).expect("dispatched");
}

/// A keydown of `key` with `held` sent to `target` as a browser sends it, and whether something kept its default from running.
fn keydown(target: &web_sys::Element, key: &str, held: ModifiersState) -> bool {
    let init = web_sys::KeyboardEventInit::new();
    init.set_key(key);
    init.set_shift_key(held.is_shift);
    init.set_ctrl_key(held.is_ctrl);
    init.set_alt_key(held.is_alt);
    init.set_meta_key(held.is_meta);
    init.set_bubbles(true);
    init.set_cancelable(true);
    let event = web_sys::KeyboardEvent::new_with_keyboard_event_init_dict("keydown", &init)
        .expect("a keyboard event");
    target.dispatch_event(&event).expect("dispatched");
    event.default_prevented()
}

/// The field with its caret after "uno do", and with "s t" selected after it when `selecting`.
async fn placed(selecting: bool) -> Page {
    let mut page = Page::new().await;
    page.send(key(Key::Named(NamedKey::End), ModifiersState::default()));
    for _ in 0.."s tres".len() {
        page.send(key(
            Key::Named(NamedKey::ArrowLeft),
            ModifiersState::default(),
        ));
    }
    if selecting {
        for _ in 0.."s t".len() {
            page.send(key(Key::Named(NamedKey::ArrowRight), shift()));
        }
    }
    page
}

/// What `AltGr` types reaches the field once, as text, though some systems report it as Ctrl and Alt held.
#[wasm_bindgen_test]
async fn a_character_typed_with_alt_graph_is_typed_once() {
    platform_core::set_keyboard_convention(KeyboardConvention::Pc);
    let mut page = placed(false).await;
    let init = web_sys::KeyboardEventInit::new();
    init.set_key("@");
    init.set_code("KeyQ");
    init.set_ctrl_key(true);
    init.set_alt_key(true);
    init.set_modifier_alt_graph(true);
    init.set_bubbles(true);
    init.set_cancelable(true);
    let down = web_sys::KeyboardEvent::new_with_keyboard_event_init_dict("keydown", &init)
        .expect("a keyboard event");
    page.entry().dispatch_event(&down).expect("dispatched");
    assert!(!down.default_prevented(), "the browser goes on to type it");
    let init = web_sys::InputEventInit::new();
    init.set_input_type("insertText");
    init.set_data(Some("@"));
    init.set_bubbles(true);
    init.set_cancelable(true);
    let input = web_sys::InputEvent::new_with_event_init_dict("beforeinput", &init)
        .expect("an input event");
    page.entry().dispatch_event(&input).expect("dispatched");
    page.replay().await;
    assert_eq!(page.value.get(), "uno do@s tres");
    platform_core::set_keyboard_convention(KeyboardConvention::native());
}

/// **A deletion a browser reports as the edit deletes as much as the keys that ask for it, and with a selection exactly the selection.** A soft keyboard, a menu or the browser's own handling of a chord reports a cluster, a word or a row deleted, or a cut, as the edit rather than as a key, and the field takes it as the deletion it is, under either convention.
#[wasm_bindgen_test]
async fn each_deletion_a_browser_reports_deletes_as_much_and_a_selection_exactly() {
    for convention in [KeyboardConvention::Mac, KeyboardConvention::Pc] {
        platform_core::set_keyboard_convention(convention);
        for (kind, left) in [
            ("deleteContentBackward", "uno ds tres"),
            ("deleteContentForward", "uno do tres"),
            ("deleteWordBackward", "uno s tres"),
            ("deleteWordForward", "uno do tres"),
            ("deleteSoftLineBackward", "s tres"),
            ("deleteByCut", WORDS),
        ] {
            let mut page = placed(false).await;
            before_input(&page.entry(), kind);
            page.replay().await;
            assert_eq!(page.value.get(), left, "{convention:?}: {kind}");

            let mut page = placed(true).await;
            before_input(&page.entry(), kind);
            page.replay().await;
            assert_eq!(
                page.value.get(),
                "uno dores",
                "{convention:?}: {kind} with a selection takes exactly the selection"
            );
        }
    }
    platform_core::set_keyboard_convention(KeyboardConvention::native());
}

/// The text the app's clipboard service was last handed.
static CLIPBOARD: Mutex<Option<String>> = Mutex::new(None);

struct Recorded;

impl Clipboard for Recorded {
    fn text(&self) -> Option<String> {
        CLIPBOARD.lock().expect("the clipboard").clone()
    }

    fn reads_on_demand(&self) -> bool {
        false
    }

    fn put(&self, content: &ClipboardContent) {
        *CLIPBOARD.lock().expect("the clipboard") = Some(content.text.clone());
    }
}

fn clipboard_event(name: &str) -> web_sys::ClipboardEvent {
    let init = web_sys::ClipboardEventInit::new();
    init.set_clipboard_data(Some(
        &web_sys::DataTransfer::new().expect("a data transfer"),
    ));
    init.set_bubbles(true);
    init.set_cancelable(true);
    web_sys::ClipboardEvent::new_with_event_init_dict(name, &init).expect("a clipboard event")
}

/// **A copy or a cut the browser makes of the field's selection reaches the app's clipboard too**, so an app reading its clipboard service finds what was copied in a document as it does wherever it draws its own pixels.
#[wasm_bindgen_test]
async fn a_native_copy_or_cut_hands_the_selection_to_the_app_s_clipboard() {
    services_core::set_clipboard(Arc::new(Recorded));
    for name in ["copy", "cut"] {
        *CLIPBOARD.lock().expect("the clipboard") = None;
        let page = placed(true).await;
        let event = clipboard_event(name);
        page.entry().dispatch_event(&event).expect("dispatched");
        assert!(
            !event.default_prevented(),
            "the browser {name}s the selection itself"
        );
        assert_eq!(
            services_core::clipboard_text().as_deref(),
            Some("s t"),
            "{name}"
        );
    }
}

/// **Copy, cut and paste in a document are the browser's, on the field's selection, and only on the primary modifier alone.** The field keeps those chords, as it answers them where the app draws its own pixels, yet in a document the entry lets the browser run them: it copies and cuts the entry's selection, and hands a paste over as its event, the one place a page is given the clipboard without asking for it. Select-all goes on to the platform, which keeps it from the browser as it keeps any key the field keeps, and the same letters with more held, Ctrl+Shift+V among them, go on to the app's shortcuts and the browser.
#[wasm_bindgen_test]
async fn the_clipboard_chords_are_left_to_the_browser_and_a_paste_reaches_the_field() {
    platform_core::set_keyboard_convention(KeyboardConvention::Pc);
    let mut page = Page::new().await;
    let entry = page.entry();
    let kept = ConsumedKeys::from_names(
        &entry
            .get_attribute(CONSUMED_KEYS_ATTRIBUTE)
            .expect("the entry carries the field's keys"),
    );
    let ctrl = ModifiersState {
        is_ctrl: true,
        ..ModifiersState::default()
    };
    let ctrl_shift = ModifiersState {
        is_shift: true,
        ..ctrl
    };
    for letter in ['a', 'c', 'x', 'v'] {
        assert!(
            consumes(
                kept,
                &KeyPress::typed(Key::Char(letter)).with_modifiers(ctrl),
                platform_core::keyboard_convention()
            ),
            "Ctrl+{letter}"
        );
        assert!(
            !consumes(
                kept,
                &KeyPress::typed(Key::Char(letter)).with_modifiers(ctrl_shift),
                platform_core::keyboard_convention()
            ),
            "Ctrl+Shift+{letter}"
        );
    }

    let heard = Rc::new(Cell::new(0));
    let hearing = Rc::clone(&heard);
    let listener =
        Closure::<dyn FnMut(web_sys::Event)>::new(move |_| hearing.set(hearing.get() + 1));
    page.host
        .add_event_listener_with_callback("keydown", listener.as_ref().unchecked_ref())
        .expect("listening");
    for letter in ["c", "x", "v"] {
        assert!(
            !keydown(&entry, letter, ctrl),
            "the browser runs Ctrl+{letter} on the entry"
        );
    }
    assert_eq!(heard.get(), 0, "the clipboard chords stop at the entry");
    keydown(&entry, "a", ctrl);
    assert_eq!(heard.get(), 1, "select-all goes on");
    assert!(
        !keydown(&entry, "v", ctrl_shift),
        "nothing keeps Ctrl+Shift+V from the browser"
    );
    assert_eq!(
        heard.get(),
        2,
        "Ctrl+Shift+V goes on to the app's shortcuts"
    );
    page.host
        .remove_event_listener_with_callback("keydown", listener.as_ref().unchecked_ref())
        .expect("no longer listening");

    page.send(key(Key::Named(NamedKey::End), ModifiersState::default()));
    let paste = clipboard_event("paste");
    page.entry().dispatch_event(&paste).expect("dispatched");
    assert!(
        paste.default_prevented(),
        "the field inserts what was pasted, not the browser"
    );
    next_frames().await;
    let heard = RECORDED.with(|recorded| std::mem::take(&mut *recorded.borrow_mut()));
    assert!(
        matches!(heard.as_slice(), [Event::Paste { .. }]),
        "the paste is handed on whole, as a paste: {heard:?}"
    );
    page.send(Event::Paste {
        text: "!".to_string(),
    });
    assert_eq!(
        page.value.get(),
        "uno dos tres!",
        "the field takes it at its caret"
    );
    platform_core::set_keyboard_convention(KeyboardConvention::native());
}
