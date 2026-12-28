use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use crate::test_support::tick_at;
use layout_core::JustifyContent;
use motion_core::{Easing, tween};
use platform_core::{AccessNode, Delivery, Key, KeyPress, NamedKey, PointerButton, PointerSource};
use reactive_core::{RwSignal, signal};
use renderer_core::{Color, DrawCommand, RectStyle, Role, TextStyle};
use web_time::Instant;

use super::*;
use crate::OwnedBuild;
use crate::child_host::{ChildSlot, Outgoing, fragment_branches};
use crate::context::{relayout_if_dirty, reset_layout_runtime, set_surface_size};
use crate::focus::{self, FocusId};
use crate::layout_item::box_item;
use crate::test_support::Named;
use crate::{
    Accessible, CommandScope, ComponentList, Container, StyledContainer, Text, Transition,
    WindowRoot, commands_from,
};

const MS: u64 = 200;

/// Escape, routed as the runner routes it: the overlays first, then the tree if none took it.
fn press_escape(tree: &mut ComponentList) {
    let escape = Event::KeyPressed(KeyPress::typed(Key::Named(NamedKey::Escape)));
    if crate::dispatch_overlays(&escape) == EventResult::Ignored {
        tree.on_event(&escape);
    }
    relayout_if_dirty();
}

fn words(caption: &'static str) -> Text {
    Text::new(
        move || caption.to_string(),
        LayoutStyle::new().height(20.0),
        || TextStyle::new(12.0, Color::BLACK),
    )
    .unwrap()
}

fn button(caption: &'static str, width: f32, pressed: impl Fn() + 'static) -> StyledContainer {
    StyledContainer::new(
        LayoutStyle::new().width(width).pad(5.0),
        |_| RectStyle::default(),
        vec![box_item(words(caption))],
    )
    .unwrap()
    .stop(Role::Button)
    .on_press(move |_| pressed())
}

/// A 400 by 300 window holding, across its top, a button that opens a modeless layer declared right after it, and a wide button, under a box that counts the Escapes its command runs on; the layer pins a panel of two buttons to the window's right edge, over the wide button's end, and fades in and out.
struct Page {
    tree: ComponentList,
    open: RwSignal<bool>,
    opener: FocusId,
    wide: FocusId,
    wide_presses: Rc<Cell<u32>>,
    page_escapes: Rc<Cell<u32>>,
    inside: Rc<Cell<Option<(FocusId, FocusId)>>>,
    clock: Instant,
}

impl Page {
    fn new(press_away: PressAway) -> Self {
        reset_layout_runtime();
        focus::clear();
        motion_core::reset();
        let open = signal(false);
        let wide_presses = Rc::new(Cell::new(0));
        let page_escapes = Rc::new(Cell::new(0));
        let inside: Rc<Cell<Option<(FocusId, FocusId)>>> = Rc::default();
        let opener = button("Open", 80.0, move || open.update(|open| *open = !*open));
        let opener_id = opener.focus_id().expect("a button is a stop");
        let opener_node = opener.layout_node();
        let wide = {
            let presses = Rc::clone(&wide_presses);
            button("Page", 400.0, move || presses.set(presses.get() + 1))
        };
        let wide_id = wide.focus_id().expect("a button is a stop");
        let layer = {
            let inside = Rc::clone(&inside);
            fragment_branches(
                Outgoing::PlayingTheirExits,
                move || (open.get(), open.get()),
                move |shown| {
                    let shown = shown.peek();
                    if !shown {
                        return Ok(Vec::new());
                    }
                    let inside = Rc::clone(&inside);
                    let overlay = Overlay::dismissable(
                        LayoutStyle::new().flex_row().justify(JustifyContent::END),
                        move |_: crate::CloseRequest| open.set(false),
                        Modality::Modeless,
                        press_away,
                        move || {
                            let first = button("Inside", 100.0, || {});
                            let last = button("Last", 100.0, || {});
                            inside.set(first.focus_id().zip(last.focus_id()));
                            let panel = StyledContainer::new(
                                LayoutStyle::new().flex_column().width(120.0),
                                |_| RectStyle::filled(Color::WHITE, 0.0),
                                vec![box_item(first), box_item(last)],
                            )?
                            .role(Role::Dialog)
                            .a11y_label(|| "Panel")
                            .presence(Transition::fade(tween(
                                Duration::from_millis(MS),
                                Easing::Linear,
                            )));
                            Ok(vec![box_item(panel)])
                        },
                    )?
                    .owned_by(opener_node);
                    Ok(vec![ChildSlot::stat(box_item(overlay))])
                },
            )
        };
        let root = StyledContainer::from_slots(
            LayoutStyle::new().flex_column().grow(1.0),
            |_| RectStyle::default(),
            vec![
                ChildSlot::stat(box_item(opener)),
                layer,
                ChildSlot::stat(box_item(wide)),
            ],
        )
        .unwrap()
        .commands({
            let escapes = Rc::clone(&page_escapes);
            commands_from(
                CommandScope::Surface,
                || {
                    vec![Named {
                        name: "page.escape",
                        keys: "Escape",
                    }]
                },
                move |_| escapes.set(escapes.get() + 1),
            )
        });
        set_surface_size(geometry_core::Size::new(400.0, 300.0));
        let mut tree = ComponentList::new(WindowRoot::new(Box::new(root)));
        tree.on_event(&Event::WindowResized {
            width: 400,
            height: 300,
        });
        relayout_if_dirty();
        focus::request(opener_id);
        let clock = reactive_core::thread_clock_now();
        tick_at(clock);
        Self {
            tree,
            open,
            opener: opener_id,
            wide: wide_id,
            wide_presses,
            page_escapes,
            inside,
            clock,
        }
    }

    fn opened(press_away: PressAway) -> Self {
        let mut page = Self::new(press_away);
        page.set_open(true);
        page.play(MS + 50);
        page
    }

    fn play(&mut self, ms: u64) {
        tick_at(self.clock);
        self.clock += Duration::from_millis(ms);
        tick_at(self.clock);
        relayout_if_dirty();
    }

    fn set_open(&mut self, open: bool) {
        self.open.set(open);
        relayout_if_dirty();
    }

    fn first_inside(&self) -> Option<FocusId> {
        self.inside.get().map(|(first, _)| first)
    }

    fn last_inside(&self) -> Option<FocusId> {
        self.inside.get().map(|(_, last)| last)
    }

    /// A press and a release at `(x, y)`, routed as the runner routes them: the overlays first, then the tree if none took it.
    fn click(&mut self, x: f64, y: f64) {
        let pressed = Event::PointerPressed {
            x,
            y,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            count: None,
        };
        let released = Event::PointerReleased {
            x,
            y,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            delivery: Delivery::Direct,
        };
        for event in [pressed, released] {
            if crate::dispatch_overlays(&event) == EventResult::Ignored {
                self.tree.on_event(&event);
            }
            relayout_if_dirty();
        }
    }

    /// Where the wide page button is drawn and nothing of the layer is.
    fn click_page_beside_the_panel(&mut self) {
        self.click(40.0, 45.0);
    }

    /// Where the wide page button is drawn under the panel.
    fn click_page_under_the_panel(&mut self) {
        self.click(380.0, 45.0);
    }

    fn press_escape(&mut self) {
        press_escape(&mut self.tree);
    }

    fn read(&self) -> Vec<AccessNode> {
        crate::accessibility::snapshot(&self.tree.commands())
    }

    fn heard(&self, name: &str) -> Vec<AccessNode> {
        self.read()
            .into_iter()
            .filter(|node| node.name == name)
            .collect()
    }
}

#[test]
fn a_press_on_the_page_reaches_it_and_a_press_on_the_panel_does_not() {
    let mut page = Page::opened(PressAway::Holds);
    assert_eq!(
        focus::current(),
        page.first_inside(),
        "it took the keyboard"
    );

    page.click_page_beside_the_panel();
    assert_eq!(page.wide_presses.get(), 1, "the page button was pressed");
    assert!(page.open.get(), "and the layer stays up");

    page.click_page_under_the_panel();
    assert_eq!(page.wide_presses.get(), 1, "the panel took the press");
}

fn assert_its_opener_closes_it_once(press_away: PressAway) {
    let mut page = Page::opened(press_away);
    page.click(40.0, 15.0);
    assert!(!page.open.get());
}

#[test]
fn a_press_on_its_opener_closes_a_layer_dismissed_on_press_once_by_the_openers_own_press() {
    assert_its_opener_closes_it_once(PressAway::DismissesOnPress);
}

#[test]
fn a_press_on_its_opener_closes_a_layer_dismissed_on_release_once_by_the_openers_own_press() {
    assert_its_opener_closes_it_once(PressAway::DismissesOnRelease);
}

#[test]
fn escape_with_the_keyboard_inside_a_modeless_layer_closes_it_and_gives_the_keyboard_back_to_its_opener()
 {
    let mut page = Page::opened(PressAway::Holds);
    focus::focus_next();
    assert_eq!(focus::current(), page.last_inside());

    page.press_escape();
    assert!(!page.open.get(), "Escape closed the layer");
    assert_eq!(focus::current(), Some(page.opener));
    assert_eq!(page.page_escapes.get(), 0, "and never reached the page");
}

#[test]
fn escape_on_the_control_a_modeless_layer_was_opened_from_closes_it_and_leaves_the_keyboard_there()
{
    let mut page = Page::opened(PressAway::Holds);
    focus::request(page.opener);
    assert_eq!(
        crate::peek_dismiss_depth(),
        1,
        "the opener speaks for the layer"
    );

    page.press_escape();
    assert!(!page.open.get(), "Escape closed the layer");
    assert_eq!(focus::current(), Some(page.opener), "the keyboard stays");
    assert_eq!(page.page_escapes.get(), 0, "and the page never heard it");
}

/// A 400 by 300 window holding a button that opens a `modality` layer declared right after it; the layer holds a dialog that takes the keyboard when given it, around a field.
struct Form {
    tree: ComponentList,
    open: RwSignal<bool>,
    field: FocusId,
    dialog: FocusId,
    _built: OwnedBuild,
}

impl Form {
    fn new(modality: Modality) -> Self {
        reset_layout_runtime();
        focus::clear();
        let open = signal(true);
        let ((mut tree, field_id, dialog_id), built) = OwnedBuild::run(|| {
            let opener = button("Open", 80.0, || {});
            let opener_node = opener.layout_node();
            let field = crate::Input::new(
                signal(String::new()),
                crate::Lines::One,
                LayoutStyle::new().width(100.0).height(20.0),
                || TextStyle::new(12.0, Color::BLACK),
            )
            .unwrap();
            let field_id = field.focus_id();
            let dialog = StyledContainer::new(
                LayoutStyle::new().flex_column().width(120.0),
                |_| RectStyle::filled(Color::WHITE, 0.0),
                vec![box_item(field)],
            )
            .unwrap()
            .takes_focus(Role::Dialog)
            .a11y_label(|| "Panel");
            let dialog_id = dialog.focus_id().expect("a box that takes focus has an id");
            let layer = Overlay::dismissable(
                LayoutStyle::new().flex_row().justify(JustifyContent::END),
                move |_: crate::CloseRequest| open.set(false),
                modality,
                modality.press_away(),
                move || Ok(vec![box_item(dialog)]),
            )
            .unwrap()
            .owned_by(opener_node);
            let root = Container::new(
                LayoutStyle::new().flex_column().grow(1.0),
                vec![box_item(opener), box_item(layer)],
            )
            .unwrap();
            set_surface_size(geometry_core::Size::new(400.0, 300.0));
            (
                ComponentList::new(WindowRoot::new(Box::new(root))),
                field_id,
                dialog_id,
            )
        });
        tree.on_event(&Event::WindowResized {
            width: 400,
            height: 300,
        });
        relayout_if_dirty();
        focus::request(field_id);
        Self {
            tree,
            open,
            field: field_id,
            dialog: dialog_id,
            _built: built,
        }
    }
}

#[test]
fn escape_in_a_field_hands_the_keyboard_to_its_dialog_and_escape_again_closes_a_layer_of_either_modality()
 {
    for modality in [Modality::Modal, Modality::Modeless] {
        let mut form = Form::new(modality);
        assert_eq!(focus::current(), Some(form.field));

        press_escape(&mut form.tree);
        assert!(
            form.open.get(),
            "{modality:?}: the first Escape leaves the field"
        );
        assert_eq!(
            focus::current(),
            Some(form.dialog),
            "{modality:?}: for the dialog around it"
        );

        press_escape(&mut form.tree);
        assert!(
            !form.open.get(),
            "{modality:?}: the second closes the layer"
        );
    }
}

#[test]
fn escape_with_the_keyboard_on_the_page_is_the_pages_and_leaves_a_modeless_layer_open() {
    let mut page = Page::opened(PressAway::Holds);
    focus::request(page.wide);

    page.press_escape();
    assert!(page.open.get(), "the layer stays up");
    assert_eq!(page.page_escapes.get(), 1, "the page heard Escape");
    assert_eq!(crate::peek_dismiss_depth(), 0, "nothing Escape would close");

    focus::request(page.first_inside().expect("the layer holds a stop"));
    assert_eq!(
        crate::peek_dismiss_depth(),
        1,
        "until the keyboard is back inside"
    );
    page.press_escape();
    assert!(!page.open.get());
    assert_eq!(page.page_escapes.get(), 1);
}

#[test]
fn tab_walks_out_of_a_modeless_layer_into_the_page_and_back() {
    let page = Page::opened(PressAway::Holds);
    assert_eq!(focus::current(), page.first_inside());

    focus::focus_next();
    assert_eq!(focus::current(), page.last_inside());
    focus::focus_next();
    assert_eq!(
        focus::current(),
        Some(page.opener),
        "past its last stop Tab reaches the page"
    );
    focus::focus_previous();
    assert_eq!(focus::current(), page.last_inside(), "and comes back");

    focus::request(page.first_inside().expect("the layer holds a stop"));
    focus::focus_previous();
    assert_eq!(
        focus::current(),
        Some(page.wide),
        "its stops come after the page's"
    );
}

#[test]
fn a_reader_hears_the_page_and_the_panel_as_a_dialog_that_is_not_modal() {
    let page = Page::opened(PressAway::Holds);

    assert_eq!(page.heard("Page").len(), 1, "the page is still heard");
    let panel = page.heard("Panel");
    let [panel] = &panel[..] else {
        panic!("the panel is heard once: {panel:#?}");
    };
    assert_eq!(panel.role, Role::Dialog);
    assert!(!panel.modal);
    let marked_modal = page.tree.commands().iter().any(|command| {
        matches!(command, DrawCommand::PushElement { element } if element.semantics.layer.and_then(renderer_core::LayerMark::modal).is_some())
    });
    assert!(
        !marked_modal,
        "nothing tells a document to shut the page out"
    );
}

#[test]
fn a_closed_modeless_layer_is_out_of_reach_while_it_fades_out_and_turns_back_when_reopened() {
    let mut page = Page::opened(PressAway::Holds);
    let first = page.first_inside();

    page.set_open(false);
    assert_eq!(page.heard("Panel").len(), 0, "a reader no longer hears it");
    assert_eq!(
        focus::current(),
        Some(page.opener),
        "the keyboard is back on the opener at once"
    );
    focus::focus_next();
    focus::focus_next();
    assert_eq!(
        focus::current(),
        Some(page.opener),
        "Tab passes over it, wrapping round the page"
    );
    page.click_page_under_the_panel();
    assert_eq!(page.wide_presses.get(), 1, "the pointer reaches the page");

    page.play(MS / 2);
    page.set_open(true);
    assert_eq!(page.first_inside(), first, "the same layer, turning back");
    assert_eq!(focus::current(), first, "which takes the keyboard again");
    assert_eq!(page.heard("Panel").len(), 1, "and is heard again");
    page.click_page_under_the_panel();
    assert_eq!(page.wide_presses.get(), 1, "and takes the press on itself");
}

#[test]
fn a_modeless_dialog_drawn_over_a_page_control_does_not_lend_it_its_name() {
    reset_layout_runtime();
    focus::clear();
    let layer = Overlay::dismissable(
        LayoutStyle::new(),
        |_: crate::CloseRequest| {},
        Modality::Modeless,
        PressAway::Holds,
        || {
            let panel = StyledContainer::new(
                LayoutStyle::new().flex_column(),
                |_| RectStyle::default(),
                vec![box_item(button("Apply", 60.0, || {}))],
            )?
            .role(Role::Dialog)
            .a11y_label(|| "Filters");
            Ok(vec![box_item(panel)])
        },
    )
    .unwrap();
    let root = Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(button("Search", 200.0, || {})), box_item(layer)],
    )
    .unwrap();
    set_surface_size(geometry_core::Size::new(400.0, 300.0));
    let mut tree = ComponentList::new(WindowRoot::new(Box::new(root)));
    tree.on_event(&Event::WindowResized {
        width: 400,
        height: 300,
    });
    relayout_if_dirty();

    let mut buttons: Vec<String> = crate::accessibility::snapshot(&tree.commands())
        .into_iter()
        .filter(|node| node.role == Role::Button)
        .map(|node| node.name)
        .collect();
    buttons.sort_unstable();
    assert_eq!(buttons, ["Apply", "Search"]);
}
