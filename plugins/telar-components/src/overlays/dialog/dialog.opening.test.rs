use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use telar::backend::drain_tasks;
use telar::testing::{play_motion, press, release, route, settle_motion};
use telar::{
    AccessNode, Accessible, Children, ComponentList, Container, Handler, LayoutStyle, Press,
    PressAway, Role, RwSignal, relayout_if_dirty, signal, spawn_task,
};

use crate::test_support::text_body;
use crate::{ButtonProps, DialogKind, DialogProps, InitialFocus, button, dialog};

/// A dialog titled "Export" built from `props`, bound to `open`, on an 800×600 surface.
fn mounted(props: DialogProps, open: RwSignal<bool>) -> telar::testing::Scoped<ComponentList> {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let tree = telar::testing::mount(
        move || {
            let dialog = dialog(DialogProps {
                open: Some(open.into()),
                title: telar::Reactive::constant("Export".to_string()),
                ..props
            })
            .expect("the dialog builds");
            Container::new(LayoutStyle::new().width(800.0).height(600.0), vec![dialog])
                .expect("the root builds")
        },
        800,
        600,
    );
    settle_motion();
    relayout_if_dirty();
    tree
}

fn reading(tree: &ComponentList) -> Vec<AccessNode> {
    relayout_if_dirty();
    telar::inspect::snapshot(&tree.commands())
}

fn has_close(tree: &ComponentList) -> bool {
    reading(tree)
        .iter()
        .any(|node| node.role == Role::Button && node.name == "Close")
}

fn focused(tree: &ComponentList) -> Option<(Role, String)> {
    reading(tree)
        .into_iter()
        .find(|node| node.focused)
        .map(|node| (node.role, node.name))
}

fn press_scrim(tree: &mut ComponentList) {
    route(tree, &press(20.0, 20.0));
    route(tree, &release(20.0, 20.0));
    relayout_if_dirty();
}

fn named_button(label: &'static str) -> Children {
    Children::one(move || button(ButtonProps::props().label(label).build()))
}

/// A dialog told to leave its Close out draws none, and Escape and a press on the scrim still close it.
#[test]
fn a_dialog_without_its_close_still_closes_from_escape_and_the_scrim() {
    let open = signal(true);
    let mut tree = mounted(
        DialogProps::props()
            .title("Export")
            .close_button(false)
            .children(text_body("Body"))
            .build(),
        open,
    );
    assert!(!has_close(&tree), "no Close is drawn");
    assert!(
        telar::dismiss_top(telar::CloseCause::Escape),
        "Escape reaches it"
    );
    relayout_if_dirty();
    assert!(!open.get());

    open.set(true);
    relayout_if_dirty();
    settle_motion();
    press_scrim(&mut tree);
    assert!(!open.get(), "a press on the scrim closes it");
}

/// A dialog whose scrim holds stays up when the scrim is pressed, and Escape still closes it; an alert holds whatever it is told.
#[test]
fn a_dialog_whose_scrim_holds_stays_up_when_the_scrim_is_pressed() {
    for (kind, press_away) in [
        (DialogKind::Standard, PressAway::Holds),
        (DialogKind::Alert, PressAway::DismissesOnRelease),
    ] {
        let open = signal(true);
        let mut tree = mounted(
            DialogProps::props()
                .title("Export")
                .kind(kind)
                .press_away(press_away)
                .children(text_body("Body"))
                .build(),
            open,
        );
        press_scrim(&mut tree);
        assert!(open.get(), "{kind:?}: the press left it up");
        assert!(telar::dismiss_top(telar::CloseCause::Escape));
        relayout_if_dirty();
        assert!(!open.get(), "{kind:?}: Escape closes it");
    }
}

/// A dialog takes the keyboard onto the first control of its body, or onto itself where it is told to, and a control marked `autofocus` takes it over either.
#[test]
fn a_dialog_lands_the_keyboard_where_it_is_told() {
    let tree = mounted(
        DialogProps::props()
            .title("Export")
            .children(named_button("Choose folder"))
            .build(),
        signal(true),
    );
    assert_eq!(focused(&tree), Some((Role::Button, "Choose folder".into())));
    drop(tree);

    let tree = mounted(
        DialogProps::props()
            .title("Export")
            .initial_focus(InitialFocus::Panel)
            .children(named_button("Choose folder"))
            .build(),
        signal(true),
    );
    assert_eq!(focused(&tree), Some((Role::Dialog, "Export".into())));
    drop(tree);

    for initial_focus in [InitialFocus::FirstControl, InitialFocus::Panel] {
        let tree = mounted(
            DialogProps::props()
                .title("Export")
                .kind(DialogKind::Alert)
                .initial_focus(initial_focus)
                .children(named_button("Choose folder"))
                .footer(Children::new(|| {
                    Ok(vec![
                        button(ButtonProps::props().label("Cancel").build())?.autofocus(|| true),
                        button(ButtonProps::props().label("Delete").build())?,
                    ])
                }))
                .build(),
            signal(true),
        );
        assert_eq!(
            focused(&tree),
            Some((Role::Button, "Cancel".into())),
            "{initial_focus:?}"
        );
    }
}

/// `on_opened` runs once per opening, once the dialog has grown and faded in, and not for an opening closed before it got there.
#[test]
fn a_dialog_tells_once_it_has_finished_opening() {
    let open = signal(false);
    let count = Rc::new(Cell::new(0));
    let told = {
        let count = Rc::clone(&count);
        move || count.set(count.get() + 1)
    };
    let tree = mounted(
        DialogProps::props()
            .title("Export")
            .on_opened(told)
            .children(text_body("Body"))
            .build(),
        open,
    );
    open.set(true);
    relayout_if_dirty();
    let _ = tree.commands();
    play_motion(Duration::from_millis(16));
    relayout_if_dirty();
    assert_eq!(count.get(), 0, "still growing in");
    settle_motion();
    relayout_if_dirty();
    assert_eq!(count.get(), 1, "in");

    open.set(false);
    relayout_if_dirty();
    settle_motion();
    open.set(true);
    relayout_if_dirty();
    play_motion(Duration::from_millis(16));
    open.set(false);
    relayout_if_dirty();
    settle_motion();
    assert_eq!(count.get(), 1, "closed before it got there");
}

/// A dialog opened again while it was still fading out has opened a second time, and says so.
#[test]
fn a_dialog_opened_again_as_it_goes_tells_it_has_opened_again() {
    let open = signal(true);
    let count = Rc::new(Cell::new(0));
    let told = {
        let count = Rc::clone(&count);
        move || count.set(count.get() + 1)
    };
    let tree = mounted(
        DialogProps::props()
            .title("Export")
            .on_opened(told)
            .children(text_body("Body"))
            .build(),
        open,
    );
    assert_eq!(count.get(), 1);
    open.set(false);
    relayout_if_dirty();
    let _ = tree.commands();
    play_motion(Duration::from_millis(16));
    open.set(true);
    relayout_if_dirty();
    let _ = tree.commands();
    settle_motion();
    relayout_if_dirty();
    assert_eq!(count.get(), 2);
}

/// A panel drawn over the page under an `if let`, whose branch is built again whenever its source runs, keeps the editor it was built with while a dialog opens over it.
#[test]
fn a_dialog_opened_over_a_panel_holding_an_editor_leaves_the_panel_as_it_was() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let (editing, confirming) = (signal(Some(1u32)), signal(false));
    let builds = Rc::new(Cell::new(0));
    let counted = Rc::clone(&builds);
    let runs = Cell::new(0u32);
    let tree = telar::testing::mount(
        move || {
            let mut slots = telar::__markup::branches(
                move || {
                    runs.set(runs.get() + 1);
                    (editing.get().map(|_| runs.get()), ())
                },
                move |_| {
                    counted.set(counted.get() + 1);
                    let panel = telar::Overlay::dismissable(
                        LayoutStyle::new().flex_column(),
                        |_: telar::CloseRequest| {},
                        telar::Modality::Modal,
                        PressAway::Holds,
                        || {
                            Ok(vec![crate::text_input(
                                crate::TextInputProps::props().label("Name").build(),
                            )?])
                        },
                    )?;
                    Ok(vec![telar::ChildSlot::stat(telar::box_item(panel))])
                },
            )
            .expect("the branch builds");
            let confirm = dialog(
                DialogProps::props()
                    .open(confirming)
                    .title("Discard")
                    .children(text_body("Body"))
                    .build(),
            )
            .expect("the dialog builds");
            slots.push(telar::ChildSlot::stat(confirm));
            Container::from_slots(LayoutStyle::new().width(800.0).height(600.0), slots)
                .expect("the root builds")
        },
        800,
        600,
    );
    relayout_if_dirty();
    confirming.set(true);
    let read = reading(&tree);
    assert!(read.iter().any(|node| node.role == Role::Dialog));
    assert_eq!(builds.get(), 1, "the panel is the one first built");
}

/// Presses the button named `label`, closes the dialog and lets the work started by the press come back.
fn press_and_leave(tree: &mut ComponentList, open: RwSignal<bool>, label: &str) {
    let button = reading(tree)
        .into_iter()
        .find(|node| node.role == Role::Button && node.name == label)
        .expect("the dialog holds the button");
    let (x, y) = telar::testing::center(button.rect);
    route(tree, &press(x, y));
    route(tree, &release(x, y));
    open.set(false);
    settle_motion();
    relayout_if_dirty();
    assert!(reading(tree).iter().all(|node| node.role != Role::Dialog));
    let deadline = web_time::Instant::now() + Duration::from_secs(5);
    while !telar::running_tasks().is_empty() {
        assert!(web_time::Instant::now() < deadline, "the work never ended");
        std::thread::sleep(Duration::from_millis(1));
        drain_tasks();
    }
}

/// Work belongs to where the handler starting it is written: with the dialog's content it goes as the dialog closes, and outside it stays.
#[test]
fn a_dialog_closed_takes_the_work_its_own_content_started_and_no_other() {
    let saved = Rc::new(Cell::new(0));
    let saving = |into: &Rc<Cell<u32>>| {
        let into = Rc::clone(into);
        move |_: Press| {
            let into = Rc::clone(&into);
            spawn_task(|| (), move |()| into.set(into.get() + 1));
        }
    };

    let open = signal(true);
    let written_inside = saving(&saved);
    let content = Children::one(move || {
        button(
            ButtonProps::props()
                .label("Save")
                .on_press(written_inside.clone())
                .build(),
        )
    });
    let mut tree = mounted(
        DialogProps::props()
            .title("Export")
            .children(content)
            .build(),
        open,
    );
    press_and_leave(&mut tree, open, "Save");
    assert_eq!(saved.get(), 0);
    drop(tree);

    let open = signal(true);
    let written_outside = Handler::from(saving(&saved));
    let content = Children::one(move || {
        button(
            ButtonProps::props()
                .label("Save")
                .maybe_on_press(Some(written_outside))
                .build(),
        )
    });
    let mut tree = mounted(
        DialogProps::props()
            .title("Export")
            .children(content)
            .build(),
        open,
    );
    press_and_leave(&mut tree, open, "Save");
    assert_eq!(saved.get(), 1);
}
