//! A props struct's callbacks as a preview logs them: what `#[derive(Props)]` generates for them, and how `preview!` hands them to the canvas's action log.

use std::cell::Cell;
use std::rc::Rc;

use telar::preview::{ActionLog, PreviewActions, PreviewContext, preview};
use telar::{
    Children, Container, Handler, LayoutError, LayoutItem, LayoutStyle, Props, box_item,
    reset_layout_runtime,
};

type OnPick = Handler<fn(u32)>;

struct Opaque;

#[derive(Props)]
struct PadProps {
    #[props(some, default)]
    on_press: Option<Handler>,
    #[props(some, default)]
    on_toggle: Option<Handler<fn(bool)>>,
    #[props(some, into, default)]
    on_pick: Option<OnPick>,
    #[props(some, default)]
    on_drop: Option<Handler<fn(Opaque)>>,
    #[props(some, default)]
    style: Option<Rc<dyn Fn(u32) -> u32>>,
    title: &'static str,
}

fn props() -> PadPropsBuilder<PadPropsMissingTitle> {
    PadProps::props()
}

fn calls(log: &ActionLog) -> Vec<(&'static str, Vec<String>)> {
    log.calls()
        .into_iter()
        .map(|call| (call.name, call.args))
        .collect()
}

fn run(props: &PadProps) {
    if let Some(on_press) = &props.on_press {
        on_press.run();
    }
    if let Some(on_toggle) = &props.on_toggle {
        on_toggle.run(true);
    }
    if let Some(on_pick) = &props.on_pick {
        on_pick.run(2);
    }
    if let Some(on_drop) = &props.on_drop {
        on_drop.run(Opaque);
    }
}

#[test]
fn the_builder_logs_every_callback_it_holds_in_any_state() {
    let log = ActionLog::new();
    let props = props()
        .on_press(|| {})
        .on_toggle(|_| {})
        .on_pick(|_| {})
        .on_drop(|_| {})
        .__preview_actions(&log)
        .title("Pad")
        .build();
    run(&props);
    let names: Vec<&str> = calls(&log).iter().map(|(name, _)| *name).collect();
    assert_eq!(
        names,
        ["on_press", "on_toggle", "on_pick", "on_drop"],
        "the callbacks are logged while the required title is still unset"
    );
    assert_eq!(calls(&log)[1].1, ["true"]);
    assert_eq!(
        calls(&log)[2].1,
        ["2"],
        "a callback named through an alias is found by its type"
    );
    assert!(calls(&log)[3].1[0].ends_with("Opaque>"));
    assert!(
        props.style.is_none(),
        "a callback that returns a value is no action and stays unset"
    );
}

#[test]
fn a_callback_set_before_the_builder_logs_still_runs() {
    let log = ActionLog::new();
    let toggled = Rc::new(Cell::new(None));
    let props = props()
        .on_toggle({
            let toggled = Rc::clone(&toggled);
            move |on| toggled.set(Some(on))
        })
        .title("Pad")
        .__preview_actions(&log)
        .build();
    run(&props);
    assert_eq!(toggled.get(), Some(true));
    assert_eq!(log.count_of("on_toggle"), 1);
}

#[test]
fn the_built_props_log_the_callbacks_they_hold() {
    let log = ActionLog::new();
    let pressed = Rc::new(Cell::new(false));
    let props = props()
        .on_press({
            let pressed = Rc::clone(&pressed);
            move || pressed.set(true)
        })
        .title("Pad")
        .build()
        .preview_actions(&log);
    run(&props);
    assert!(pressed.get());
    assert_eq!(log.count_of("on_press"), 1);
    assert_eq!(
        log.count(),
        1,
        "the optional callbacks left unset stay unset and are never called"
    );
}

thread_local! {
    static PRESSED_BY_DEFAULT: Cell<u32> = const { Cell::new(0) };
}

fn press_by_default() {
    PRESSED_BY_DEFAULT.with(|presses| presses.set(presses.get() + 1));
}

#[derive(Props)]
struct ClickerProps {
    #[props(default = Handler::from(press_by_default))]
    on_press: Handler,
    #[props(default)]
    children: Children,
}

/// Presses itself as it builds, standing in for a user's tap.
fn clicker(props: ClickerProps) -> Result<Box<dyn LayoutItem>, LayoutError> {
    props.on_press.run();
    Ok(box_item(Container::new(
        LayoutStyle::new(),
        props.children.build()?,
    )?))
}

#[test]
fn a_preview_logs_the_calls_of_a_defaulted_callback_it_does_not_set() {
    let entry = preview!(clicker: ClickerProps, "Default", |_| {
        clicker(ClickerProps::props().build())
    });
    reset_layout_runtime();
    let ctx = PreviewContext::default();
    let pressed_before = PRESSED_BY_DEFAULT.with(Cell::get);
    entry.build_root(&ctx).expect("the preview builds");
    assert_eq!(calls(&ctx.actions()), [("on_press", Vec::new())]);
    assert_eq!(
        PRESSED_BY_DEFAULT.with(Cell::get),
        pressed_before + 1,
        "the default still runs once logged"
    );
}

#[test]
fn a_preview_logs_a_callback_it_sets_and_runs_it() {
    let entry = preview!(clicker: ClickerProps, "Counting", |p| {
        let presses = p.signal("presses", 0u32);
        let nested = Children::new(move || Ok(vec![clicker(ClickerProps::props().build())?]));
        clicker(
            ClickerProps::props()
                .on_press(move || presses.update(|count| *count += 1))
                .children(nested)
                .build(),
        )
    });
    reset_layout_runtime();
    let ctx = PreviewContext::default();
    entry.build_root(&ctx).expect("the preview builds");
    assert_eq!(ctx.signal("presses", 0u32).get(), 1);
    assert_eq!(
        ctx.actions().count_of("on_press"),
        2,
        "the nested call is logged too, and the children prop it was handed in passes through"
    );
}

#[test]
fn a_preview_without_props_logs_nothing() {
    let entry = preview!(clicker, "Bare", |_| {
        clicker(ClickerProps::props().build())
    });
    reset_layout_runtime();
    let ctx = PreviewContext::default();
    entry.build_root(&ctx).expect("the preview builds");
    assert_eq!(ctx.actions().count(), 0);
}

#[derive(Props)]
struct ChipProps {
    #[props(some, default)]
    on_remove: Option<Handler>,
}

/// What a component draws for a callback it is handed: a remove button for an `on_remove`.
fn chip(props: ChipProps) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let parts = match props.on_remove {
        Some(on_remove) => {
            on_remove.run();
            vec![box_item(Container::new(LayoutStyle::new(), Vec::new())?)]
        }
        None => Vec::new(),
    };
    Ok(box_item(Container::new(LayoutStyle::new(), parts)?))
}

/// Whether a callback is there can be what a component draws, so a preview hands the component only the callbacks its body set.
#[test]
fn a_preview_leaves_an_optional_callback_it_does_not_set_unset() {
    let bare = preview!(chip: ChipProps, "Bare", |_| chip(ChipProps::props().build()));
    let removable = preview!(chip: ChipProps, "Removable", |_| {
        chip(ChipProps::props().on_remove(|| {}).build())
    });
    reset_layout_runtime();
    let ctx = PreviewContext::default();
    let root = bare.build_root(&ctx).expect("the preview builds");
    assert_eq!(
        ctx.actions().count(),
        0,
        "no `on_remove` was made up for it"
    );
    drop(root);
    let ctx = PreviewContext::default();
    removable.build_root(&ctx).expect("the preview builds");
    assert_eq!(
        ctx.actions().count_of("on_remove"),
        1,
        "the one it set is logged"
    );
}
