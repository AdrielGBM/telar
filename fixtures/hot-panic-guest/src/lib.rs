//! A hot-reload guest the `hot_panic` test in `telar` loads into a host with its own copy of std: its tree, with a text field and a button a screen reader reaches through its host, reaches what an app's does (reactive runtime, layout, theme, text measurer, input registries, plugin slots, baked assets) from an allocator of its own, and its pointer events panic, add a face, leave a task running, start a thread with its own std or leave a worker that cannot be stopped, as each test needs.

use telar::panels::{Entry, Log, Panel, View, register};
use telar::{
    App, AppContext, AtDisposal, Chord, Component, Event, EventResult, FontAsset, Input,
    LayoutItem, LayoutStyle, Lines, NodeId, Pace, Paced, PointerButton, RectStyle, RenderNode,
    RwSignal, StyledContainer, Text, TextStyle, WindowConfig, box_item, preference_store, signal,
    spawn_task, use_theme_tokens,
};
use telar_components::{ButtonProps, button};
use telar_icons::{IconProps, icon};
use telar_rsx_fixture::{GreetingCardProps, greeting_card};

#[path = "../../tagged_alloc.rs"]
mod tagged_alloc;

/// An allocator of its own, marked apart from the host's, so a block that crosses the contract owned and is freed on the other side stops the process.
#[global_allocator]
static ALLOCATOR: tagged_alloc::Tagged = tagged_alloc::Tagged(0x686f_745f_6775_6573);

/// How long the task an auxiliary press or a secondary release leaves running takes: the `hot_panic` test waits at least this long for the guest to unload.
const TASK_RUNS_FOR: std::time::Duration = std::time::Duration::from_millis(300);

/// Longer than any test runs the guest: what waits this long is written only as the guest goes.
const NEVER_RESTS: std::time::Duration = std::time::Duration::from_secs(3600);

const ARRIVING_FACE: &[u8] =
    include_bytes!("../../../crates/renderer/renderer-text/test-fonts/TelarTest.ttf");

struct PanicsOnPress {
    content: Box<dyn LayoutItem>,
    moves: RwSignal<u32>,
    saves_moves: Paced<()>,
}

impl PanicsOnPress {
    fn new() -> Self {
        let moves = signal(0);
        let saves_moves = Pace::debounce(NEVER_RESTS).run(AtDisposal::Run, move |()| {
            preference_store().set("fixture.moves", Some(&moves.peek().to_string()));
        });
        let label = Text::new(
            move || format!("moved over {} times", moves.get()),
            LayoutStyle::new(),
            || TextStyle::new(14.0, use_theme_tokens().ink()),
        )
        .expect("the label builds");
        let field = Input::new(
            signal(String::from("ab")),
            Lines::One,
            LayoutStyle::new().width(120.0).height(20.0),
            || TextStyle::new(14.0, use_theme_tokens().ink()),
        )
        .expect("the field builds");
        let save = button(ButtonProps::props().label("Save").build()).expect("the button builds");
        let missing =
            icon(IconProps::props().name("fixture:unbaked").build()).expect("the icon builds");
        let card =
            greeting_card(GreetingCardProps::props().name("Ada").build()).expect("the card builds");
        let panel = StyledContainer::new(
            LayoutStyle::new().pad(8.0),
            |_| RectStyle::filled(use_theme_tokens().surface_alt(), 4.0),
            vec![box_item(label), box_item(field), save, missing, card],
        )
        .expect("the panel builds");
        Self {
            content: box_item(panel),
            moves,
            saves_moves,
        }
    }
}

impl LayoutItem for PanicsOnPress {
    fn layout_node(&self) -> NodeId {
        self.content.layout_node()
    }
}

impl Component for PanicsOnPress {
    fn view(&self) -> RenderNode {
        self.content.view()
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        match event {
            Event::PointerPressed {
                button: PointerButton::Secondary,
                ..
            } => {
                telar_renderer_text::fonts::add_faces(vec![
                    FontAsset::embedded(ARRIVING_FACE).named("Arriving Face"),
                ]);
                EventResult::Handled
            }
            Event::PointerPressed { button, .. } => {
                if *button == PointerButton::Auxiliary {
                    leave_a_task_running();
                }
                panic!("RUNTIME is already borrowed by the press handler");
            }
            Event::PointerReleased {
                button: PointerButton::Primary,
                ..
            } => {
                telar_reactive_local::thread_exit::on_quiesce(stop_a_worker_that_will_not);
                EventResult::Handled
            }
            Event::PointerReleased {
                button: PointerButton::Secondary,
                ..
            } => {
                leave_a_task_running();
                EventResult::Handled
            }
            Event::PointerReleased {
                button: PointerButton::Auxiliary,
                ..
            } => {
                let _ = std::thread::spawn(|| ()).join();
                EventResult::Handled
            }
            Event::PointerMoved { .. } => {
                self.moves.update(|moves| *moves += 1);
                self.saves_moves.call(());
                EventResult::Handled
            }
            _ => EventResult::Ignored,
        }
    }
}

/// How often its own button was pressed, each press written in its history as well.
struct Presses {
    count: RwSignal<u32>,
    log: RwSignal<Option<Log>>,
}

impl Panel for Presses {
    fn title(&self) -> String {
        "Presses".into()
    }

    fn describe(&self, view: &mut View) {
        let (count, log) = (self.count, self.log);
        view.fact("Count", count.get());
        view.button("Press", move || {
            count.update(|count| *count += 1);
            if let Some(log) = log.peek() {
                log.record(|| Entry::new("Pressed"));
            }
        });
        view.button("Speak Spanish", || {
            telar::set_locale(telar::locale_tag!("es"))
        });
    }
}

fn stop_a_worker_that_will_not() {
    std::panic::panic_any("a worker that will not stop");
}

/// Asks for a redraw every frame, so the host can tell whether its frame reached the guest, and titles its window with a shortcut as the surface it was put on shows it, so the host can read which keyboard the guest shows it for.
struct Fixture;

impl App for Fixture {
    fn root(&self) -> Box<dyn LayoutItem> {
        Box::new(PanicsOnPress::new())
    }

    fn on_frame(&mut self, ctx: &mut AppContext) {
        ctx.request_redraw();
    }

    fn window_config(&self) -> Option<WindowConfig> {
        let save = Chord::parse("Mod+S").expect("the shortcut parses");
        Some(WindowConfig {
            title: Some(save.text(telar::keyboard_convention())),
            ..WindowConfig::default()
        })
    }
}

telar::__hot_guest!(|| -> Box<dyn App> {
    let started = signal(String::from("started"));
    Pace::debounce(NEVER_RESTS)
        .run(AtDisposal::Run, move |()| {
            preference_store().set("fixture.app", Some(&started.peek()))
        })
        .call(());
    let log = signal(None);
    log.set(Some(register(|| Presses {
        count: signal(0),
        log,
    })));
    Box::new(Fixture)
});

/// Starts a task that runs for [`TASK_RUNS_FOR`] and returns once it is running: a job still queued when the guest unloads is dropped unrun, so only a started one is a task the host has to join.
fn leave_a_task_running() {
    let started = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let running = std::sync::Arc::clone(&started);
    spawn_task(
        move || {
            running.store(true, std::sync::atomic::Ordering::Release);
            std::thread::sleep(TASK_RUNS_FOR);
        },
        |()| {},
    );
    while !started.load(std::sync::atomic::Ordering::Acquire) {
        std::thread::yield_now();
    }
}
