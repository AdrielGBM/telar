use std::time::Duration;

use telar::testing::{Drawn, drawn_text, drawn_where, play_motion, settle_motion};
use telar::{
    AvailableSpace, ComponentList, DrawCommand, LayoutItem, LayoutStyle, RwSignal, compute_layout,
    new_container, relayout_if_dirty, signal, use_theme_tokens,
};

use crate::test_support::text_body;
use crate::{CommandMenuProps, DialogProps, command_menu, dialog};

fn laid_out<C: LayoutItem + telar::Component + 'static>(item: C) -> ComponentList {
    let root = new_container(
        LayoutStyle::new().flex_column().width(400.0).height(400.0),
        &[item.layout_node()],
    )
    .unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();
    ComponentList::new(item)
}

/// A dialog titled "Confirm" bound to `open`, in a 400 px window.
fn mounted(open: RwSignal<bool>) -> ComponentList {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let item = dialog(
        DialogProps::props()
            .control(open)
            .title("Confirm")
            .children(text_body("Body"))
            .build(),
    )
    .unwrap();
    laid_out(item)
}

fn title(tree: &ComponentList) -> Option<Drawn> {
    relayout_if_dirty();
    drawn_text(tree, "Confirm")
}

fn scrim(tree: &ComponentList) -> Option<Drawn> {
    let overlay = use_theme_tokens().overlay();
    drawn_where(tree, |command| match command {
        DrawCommand::Rect { rect, style } if style.fill == Some(overlay.into()) => Some(*rect),
        _ => None,
    })
}

fn halfway() -> Duration {
    use_theme_tokens().motion_medium() / 2
}

fn heard(tree: &ComponentList) -> bool {
    telar::inspect::snapshot(&tree.commands())
        .iter()
        .any(|node| node.name == "Confirm")
}

/// Halfway through its entrance the card is drawn partly faded and a little smaller about its middle, over a scrim fading in; at rest both are whole.
#[test]
fn an_opening_dialog_grows_as_it_fades_in_over_its_scrim() {
    let open = signal(false);
    let tree = mounted(open);
    open.set(true);
    relayout_if_dirty();
    play_motion(halfway());
    let (card, dim) = (title(&tree).expect("drawn as it enters"), scrim(&tree));
    settle_motion();
    let rest = title(&tree).expect("drawn once in");

    assert!(card.opacity > 0.0 && card.opacity < 1.0, "{card:?}");
    assert!(
        card.rect.width < rest.rect.width,
        "drawn smaller: {card:?} against {rest:?}"
    );
    let dim = dim.expect("its scrim is drawn as it enters");
    assert!(dim.opacity > 0.0 && dim.opacity < 1.0, "{dim:?}");
    assert!(
        (card.opacity - dim.opacity).abs() < 1e-3,
        "the card fades once, with its scrim, not inside it"
    );
    assert_eq!(rest.opacity, 1.0);
    assert_eq!(scrim(&tree).map(|drawn| drawn.opacity), Some(1.0));
}

/// Closed, the dialog stays drawn shrinking as it fades, unheard meanwhile, and is gone once its exit has played.
#[test]
fn a_closing_dialog_shrinks_as_it_fades_out_unheard() {
    let open = signal(false);
    let tree = mounted(open);
    open.set(true);
    relayout_if_dirty();
    settle_motion();
    let rest = title(&tree).expect("open");
    assert!(heard(&tree));

    open.set(false);
    relayout_if_dirty();
    play_motion(halfway());
    let leaving = title(&tree).expect("still drawn as it leaves");
    assert!(leaving.opacity > 0.0 && leaving.opacity < 1.0);
    assert!(leaving.rect.width < rest.rect.width);
    assert!(!heard(&tree), "a reader no longer hears it");

    settle_motion();
    assert_eq!(title(&tree), None, "gone once its exit has played");
    assert_eq!(scrim(&tree), None);
}

/// Under reduced motion the dialog is drawn whole the moment it opens and is gone the moment it closes.
#[test]
fn with_reduced_motion_a_dialog_comes_and_goes_at_once() {
    telar::set_reduced_motion_override(Some(true));
    let open = signal(false);
    let tree = mounted(open);
    open.set(true);
    let opened = title(&tree);
    open.set(false);
    let closed = title(&tree);
    telar::set_reduced_motion_override(None);

    assert_eq!(opened.map(|drawn| drawn.opacity), Some(1.0));
    assert_eq!(closed, None);
}

const FRAME: Duration = Duration::from_nanos(1_000_000_000 / 60);

/// One pass of the runner's loop: time moves a frame, due timers and the motion tick run inside the loop's batch, which flushes their writes once it lifts, and the frame is drawn.
fn runner_frame(tree: &ComponentList) -> Option<Drawn> {
    telar::batch(|| {
        telar::testing::advance_time(FRAME);
        telar::motion::tick();
    });
    title(tree)
}

/// A dialog a timer opens is drawn at its entrance's start on the frame it opens, and one step into it on the next, rather than standing still for a frame first.
#[test]
fn a_dialog_a_timer_opens_moves_on_the_frame_after_it_opens() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let open = signal(false);
    let tree = telar::testing::mount(
        move || {
            dialog(
                DialogProps::props()
                    .control(open)
                    .title("Confirm")
                    .children(text_body("Body"))
                    .build(),
            )
            .unwrap()
        },
        400,
        400,
    );
    let _opening = telar::run_after(FRAME, move || open.set(true));
    let opened = runner_frame(&tree).expect("drawn on the frame it opens");
    let next = runner_frame(&tree).expect("drawn as it enters");

    assert_eq!(opened.opacity, 0.0, "the entrance's start: {opened:?}");
    assert!(
        next.opacity > 0.0 && next.opacity < 1.0,
        "one step into the entrance: {next:?}"
    );
}

/// A command menu's card comes in as a dialog's does, growing as it fades in.
#[test]
fn an_opening_command_menu_grows_as_it_fades_in() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let open = signal(false);
    let item = command_menu(
        CommandMenuProps::props()
            .label("Commands")
            .control(open)
            .children(crate::test_support::menu_items(&["Rename"]))
            .build(),
    )
    .unwrap();
    let tree = laid_out(item);
    open.set(true);
    relayout_if_dirty();
    play_motion(halfway());
    relayout_if_dirty();
    let midway = drawn_text(&tree, "Rename").expect("drawn as it enters");
    settle_motion();
    relayout_if_dirty();
    let rest = drawn_text(&tree, "Rename").expect("drawn once in");

    assert!(midway.opacity > 0.0 && midway.opacity < 1.0, "{midway:?}");
    assert!(midway.rect.width < rest.rect.width);
}
