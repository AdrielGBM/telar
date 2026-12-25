use std::cell::{Cell, RefCell};

use telar::focus::Role;
use telar::preview::{Play, PreviewContext, PreviewEntry, Query, by_role, by_text};
use telar::{
    Children, CloseCause, CloseRequest, Key, LayoutError, LayoutItem, Modality, NamedKey, RwSignal,
    Side,
};

use crate::test_support::{fresh_layout_runtime, text_body};
use crate::{
    ButtonProps, DialogForm, DialogProps, DrawerProps, PopoverProps, TextInputProps, button,
    dialog, drawer, popover, text_input,
};

thread_local! {
    static HOLDS: Cell<bool> = const { Cell::new(true) };
    static ASKED: RefCell<Vec<CloseCause>> = const { RefCell::new(Vec::new()) };
    static CLOSED: Cell<usize> = const { Cell::new(0) };
    static OPEN: Cell<Option<RwSignal<bool>>> = const { Cell::new(None) };
}

type Build = fn(&PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError>;

/// The overlay `build` shows, open over a surface as wide as `width`, kept open by its owner while `holds`.
fn opened(build: Build, width: f32, holds: bool) -> Play {
    fresh_layout_runtime();
    HOLDS.set(holds);
    ASKED.take();
    CLOSED.set(0);
    let entry = PreviewEntry::new("test--overlay--closing", "overlay", "closing", build)
        .locale(const { &telar::locale_tag!("en") })
        .viewport(width, 600.0);
    let mut play =
        Play::mount(&entry).unwrap_or_else(|error| panic!("the overlay mounts: {error}"));
    play.expect(panel()).unwrap();
    play
}

fn on_closing(request: CloseRequest) {
    ASKED.with_borrow_mut(|asked| asked.push(request.cause()));
    if HOLDS.get() {
        request.hold();
    }
}

fn on_close() {
    CLOSED.set(CLOSED.get() + 1);
}

fn open(cx: &PreviewContext) -> RwSignal<bool> {
    let open = cx.signal("open", true);
    OPEN.set(Some(open));
    open
}

fn name_field() -> Children {
    Children::new(|| {
        [
            text_body(LEAD).build().map(|mut words| words.remove(0)),
            text_input(TextInputProps::props().label("Name").build()),
        ]
        .into_iter()
        .collect()
    })
}

fn trigger() -> Children {
    Children::one(|| button(ButtonProps::props().label("Edit").build()))
}

fn a_dialog(cx: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    dialog(
        DialogProps::props()
            .open(open(cx))
            .title("Panel")
            .narrow_form(DialogForm::Drawer)
            .trigger(trigger())
            .children(name_field())
            .on_closing(on_closing)
            .on_close(on_close)
            .build(),
    )
}

fn a_drawer(cx: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    drawer(
        DrawerProps::props()
            .open(open(cx))
            .title("Panel")
            .side(Side::Below)
            .trigger(trigger())
            .children(name_field())
            .on_closing(on_closing)
            .on_close(on_close)
            .build(),
    )
}

fn a_modeless_drawer(cx: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    drawer(
        DrawerProps::props()
            .open(open(cx))
            .title("Panel")
            .side(Side::Below)
            .modality(Modality::Modeless)
            .trigger(trigger())
            .children(text_body("Beside the page"))
            .on_closing(on_closing)
            .on_close(on_close)
            .build(),
    )
}

fn a_popover(cx: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    popover(
        PopoverProps::props()
            .open(open(cx))
            .label("Panel")
            .trigger(trigger())
            .children(name_field())
            .on_closing(on_closing)
            .on_close(on_close)
            .build(),
    )
}

const MODAL: [Build; 3] = [a_dialog, a_drawer, a_popover];
const WIDE: f32 = 1000.0;
const NARROW: f32 = 360.0;

fn panel() -> Query {
    by_role(Role::Dialog).named("Panel")
}

fn name() -> Query {
    by_role(Role::TextInput).named("Name")
}

fn close_button() -> Query {
    by_role(Role::Button).named("Close")
}

const LEAD: &str = "Shown beside your work.";

/// Leaves the field, then presses Escape again, which reaches the overlay.
fn escape(play: &mut Play) {
    play.press(Key::Named(NamedKey::Escape)).unwrap();
    play.press(Key::Named(NamedKey::Escape)).unwrap();
}

fn asked() -> Vec<CloseCause> {
    ASKED.take()
}

#[test]
fn an_overlay_its_owner_holds_stays_open_with_the_keyboard_inside() {
    for build in MODAL {
        for width in [WIDE, NARROW] {
            let mut play = opened(build, width, true);
            play.type_text(name(), "Ada").unwrap();
            play.click_outside(panel()).unwrap();
            assert_eq!(asked(), [CloseCause::PressAway], "once a press");
            play.expect_focused(name()).unwrap();
            play.click_outside(panel()).unwrap();
            assert_eq!(asked(), [CloseCause::PressAway], "and again at the next");
            escape(&mut play);
            assert_eq!(asked(), [CloseCause::Escape]);
            assert!(play.within(|| telar::dismiss_top(CloseCause::Back)));
            assert_eq!(asked(), [CloseCause::Back]);
            play.settle().unwrap();
            play.expect(panel()).unwrap();
            play.expect_value(name(), "Ada").unwrap();
            assert_eq!(CLOSED.get(), 0);
        }
    }
}

#[test]
fn an_overlay_nobody_holds_closes_and_says_so_once() {
    for build in MODAL {
        let mut play = opened(build, WIDE, false);
        play.click_outside(panel()).unwrap();
        play.expect_absent(panel()).unwrap();
        assert_eq!(asked(), [CloseCause::PressAway]);
        assert_eq!(CLOSED.get(), 1);
    }
}

#[test]
fn the_close_an_overlay_draws_asks_as_what_it_is() {
    for build in [a_dialog as Build, a_drawer] {
        let mut play = opened(build, WIDE, true);
        play.click(close_button()).unwrap();
        assert_eq!(asked(), [CloseCause::CloseButton]);
        play.expect(panel()).unwrap();
        HOLDS.set(false);
        play.click(close_button()).unwrap();
        play.expect_absent(panel()).unwrap();
        assert_eq!(CLOSED.get(), 1);
    }
}

#[test]
fn a_panel_held_as_it_is_swiped_away_goes_back_where_it_stood() {
    for build in MODAL {
        let mut play = opened(build, NARROW, true);
        let stood = play.find(&panel()).unwrap().rect;
        play.drag(by_text(LEAD), 0.0, 400.0).unwrap();
        assert_eq!(asked(), [CloseCause::Swipe]);
        play.settle().unwrap();
        assert_eq!(play.find(&panel()).unwrap().rect, stood);
        assert_eq!(CLOSED.get(), 0);
    }
}

#[test]
fn the_trigger_of_a_drawer_beside_the_page_asks_too() {
    let mut play = opened(a_modeless_drawer, WIDE, true);
    let edit = by_role(Role::Button).named("Edit");
    play.click(edit.clone()).unwrap();
    assert_eq!(asked(), [CloseCause::Trigger]);
    play.expect(panel()).unwrap();
    HOLDS.set(false);
    play.click(edit).unwrap();
    play.expect_absent(panel()).unwrap();
}

#[test]
fn an_owner_that_writes_open_false_is_not_asked() {
    for build in MODAL {
        let mut play = opened(build, WIDE, true);
        let open = OPEN.get().expect("built");
        play.within(|| open.set(false));
        play.settle().unwrap();
        play.expect_absent(panel()).unwrap();
        assert!(asked().is_empty());
        assert_eq!(CLOSED.get(), 1);
    }
}

#[test]
fn an_overlay_on_its_way_out_is_not_asked_again() {
    for build in MODAL {
        let play = opened(build, WIDE, false);
        play.within(|| {
            assert!(telar::dismiss_top(CloseCause::Escape));
            assert!(!telar::dismiss_top(CloseCause::Escape));
        });
        assert_eq!(asked(), [CloseCause::Escape]);
    }
}
