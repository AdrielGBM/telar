use ui_core::LayoutItem;

use super::*;
use crate::tree::tests::panel_with_a_button;

struct Blank;

impl crate::app::App for Blank {
    fn root(&self) -> Box<dyn LayoutItem> {
        ui_core::reset_layout_runtime();
        Box::new(
            ui_core::Rectangle::new(
                layout_core::LayoutStyle::new().width(10.0).height(10.0),
                || renderer_core::RectStyle::filled(renderer_core::Color::BLACK, 0.0),
            )
            .expect("a rectangle builds"),
        )
    }
}

/// A tree behind the hot-reload boundary has to feed the input registries **its own** widgets read.
///
/// A `cdylib` carries its own copy of every `thread_local` in `ui-core`, so the runner observing on the host side filled a registry nothing in the app ever looked at: `modifiers()` answered "none held" and `pointer_buttons()` answered "nothing pressed", confidently, for a whole `cargo telar dev` session. A ⇧-click was a plain click and a right-drag was a left-drag, and every gesture built on either did the wrong thing in the window while passing its own tests — which is exactly the shape of failure a state registry has, because it never says it does not know.
///
/// The boundary itself cannot be built in a unit test; the property that fixes it can: whoever dispatches an event observes it.
#[test]
fn the_hot_tree_feeds_the_registries_its_own_widgets_read() {
    ui_core::reset_keyboard();
    ui_core::reset_pointer();
    let mut tree = HotTree::mount(&Blank);

    assert!(
        !ui_core::modifiers().is_shift,
        "shift is not down before the event"
    );
    tree.on_event(&Event::ModifiersChanged {
        modifiers: platform_core::ModifiersState {
            is_shift: true,
            ..Default::default()
        },
    });
    assert!(
        ui_core::modifiers().is_shift,
        "the side that dispatched has to be the side that knows"
    );

    tree.on_event(&Event::PointerPressed {
        x: 5.0,
        y: 5.0,
        button: platform_core::PointerButton::Secondary,
        source: platform_core::PointerSource::Mouse,
        count: None,
    });
    assert!(
        ui_core::pointer_buttons().secondary,
        "and the same for which button is down"
    );
    drop(tree);
    ui_core::reset_keyboard();
    ui_core::reset_pointer();
}

#[test]
fn releasing_a_hot_tree_frees_the_controls_it_built() {
    struct Panel(std::rc::Rc<std::cell::Cell<Option<ui_core::focus::FocusId>>>);
    impl crate::app::App for Panel {
        fn root(&self) -> Box<dyn LayoutItem> {
            ui_core::reset_layout_runtime();
            panel_with_a_button(self.0.clone())
        }
    }
    let id = std::rc::Rc::new(std::cell::Cell::new(None));
    let tree = HotTree::mount(&Panel(id.clone()));
    let button = id.get().expect("the button is focusable");
    assert!(ui_core::focus::is_registered(button));

    drop(tree);
    assert!(!ui_core::focus::is_registered(button));
}

/// A reload mounts the new library's tree once the old one is gone: a key runs the command as it was written last, and only that one's keys are kept from the host.
#[test]
fn a_reloaded_tree_answers_with_its_own_commands() {
    use std::cell::RefCell;
    use std::rc::Rc;

    use crate::{CommandScope, Commands, commands};

    #[derive(Clone, Copy, PartialEq, Commands)]
    #[commands(name = "before")]
    enum Before {
        #[command(label = "Open", keys("Ctrl+K"))]
        Open,
        #[command(label = "Gone in the next build", keys("Ctrl+G"))]
        Gone,
    }

    #[derive(Clone, Copy, PartialEq, Commands)]
    #[commands(name = "after")]
    enum After {
        #[command(label = "Open", keys("Ctrl+K"))]
        Open,
    }

    struct Bound<F>(F);
    impl<F: Fn() -> crate::CommandTable + 'static> crate::app::App for Bound<F> {
        fn root(&self) -> Box<dyn LayoutItem> {
            ui_core::reset_layout_runtime();
            Box::new(
                ui_core::StyledContainer::new(
                    layout_core::LayoutStyle::new(),
                    |_| renderer_core::RectStyle::default(),
                    Vec::new(),
                )
                .expect("a box builds")
                .commands((self.0)()),
            )
        }
    }

    let ran = Rc::new(RefCell::new(Vec::new()));
    let note = |build: &'static str| {
        let ran = Rc::clone(&ran);
        move || ran.borrow_mut().push(build)
    };
    let press = |letter| {
        Event::KeyPressed(
            platform_core::KeyPress::typed(platform_core::Key::Char(letter)).with_modifiers(
                platform_core::ModifiersState {
                    is_ctrl: true,
                    ..Default::default()
                },
            ),
        )
    };
    let (before, after) = (note("before"), note("after"));
    let mut tree = HotTree::mount(&Bound(move || {
        let before = before.clone();
        commands(CommandScope::Surface, move |_: Before| before()).into()
    }));
    tree.on_event(&press('k'));
    drop(tree);

    let mut tree = HotTree::mount(&Bound(move || {
        let after = after.clone();
        commands(CommandScope::Surface, move |_: After| after()).into()
    }));
    for letter in ['k', 'g'] {
        tree.on_event(&press(letter));
    }
    assert_eq!(*ran.borrow(), ["before", "after"]);
    assert_eq!(
        ui_core::peek_command_keys(),
        platform_core::ConsumedKeys::character('k').chord(platform_core::ChordModifiers::CTRL)
    );
}

/// What a hot tree paints is what it composed, read back on the host's side; a host that lost a frame has the tree reset, and the next frame stands alone.
#[test]
fn a_hot_tree_paints_what_it_composed_and_a_reset_frame_stands_alone() {
    let mut tree = HotTree::mount(&Blank);
    ui_core::relayout_if_dirty();
    let composed = tree.tree.list.commands().clone();
    assert!(!composed.is_empty(), "precondition: the tree draws");
    let read = |decoder: &mut renderer_core::wire::FrameDecoder,
                frame: LentBytes<renderer_core::wire::DrawList>| {
        let mut commands = Vec::new();
        decoder
            .decode(unsafe { frame.as_slice() }, &mut commands, |_| None)
            .map(|()| commands)
    };

    let mut decoder = renderer_core::wire::FrameDecoder::new();
    assert_eq!(read(&mut decoder, tree.paint()), Ok(composed.clone()));
    assert_eq!(read(&mut decoder, tree.paint()), Ok(composed.clone()));

    let mut fresh = renderer_core::wire::FrameDecoder::new();
    assert!(
        read(&mut fresh, tree.paint()).is_err(),
        "precondition: a frame builds on the ones before it"
    );
    tree.reset_frames();
    assert_eq!(read(&mut fresh, tree.paint()), Ok(composed));
}
