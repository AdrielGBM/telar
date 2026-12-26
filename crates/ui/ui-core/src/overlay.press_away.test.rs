use std::cell::Cell;
use std::rc::Rc;

use platform_core::{Delivery, PointerButton, PointerSource, TAP_SLOP};
use renderer_core::{Color, RectStyle};

use super::*;
use crate::layout_item::box_item;
use crate::{
    ComponentList, Container, OwnedBuild, StyledContainer, WindowRoot, dispatch_overlays,
    observe_pointer, relayout_if_dirty, reset_layout_runtime, set_surface_size,
};

/// Beside the panel, on it, and beside it on the other side.
const AWAY: (f64, f64) = (20.0, 20.0);
const INSIDE: (f64, f64) = (200.0, 150.0);
const ELSEWHERE: (f64, f64) = (380.0, 280.0);

/// A 400 by 300 window holding a page button as large as it, under a layer whose 100 by 100 panel stands in the middle.
struct Window {
    tree: ComponentList,
    asked: Rc<Cell<u32>>,
    page_presses: Rc<Cell<u32>>,
    source: PointerSource,
    _built: OwnedBuild,
}

impl Window {
    fn new(modality: Modality, press_away: PressAway) -> Self {
        reset_layout_runtime();
        let asked = Rc::new(Cell::new(0));
        let page_presses = Rc::new(Cell::new(0));
        let (counted, pressed) = (Rc::clone(&asked), Rc::clone(&page_presses));
        let (mut tree, built) = OwnedBuild::run(|| {
            let layer = Overlay::dismissable(
                LayoutStyle::column()
                    .align(layout_core::AlignItems::CENTER)
                    .justify(layout_core::JustifyContent::CENTER),
                move |_: CloseRequest| counted.set(counted.get() + 1),
                modality,
                press_away,
                || {
                    let panel = StyledContainer::new(
                        LayoutStyle::new().width(100.0).height(100.0),
                        |_| RectStyle::filled(Color::WHITE, 0.0),
                        vec![],
                    )?
                    .input_opaque();
                    Ok(vec![box_item(panel)])
                },
            )
            .unwrap();
            let page = StyledContainer::new(
                LayoutStyle::new().width(400.0).height(300.0),
                |_| RectStyle::default(),
                vec![],
            )
            .unwrap()
            .on_press(move |_| pressed.set(pressed.get() + 1));
            let root = Container::new(
                LayoutStyle::new().flex_column().grow(1.0),
                vec![box_item(page), box_item(layer)],
            )
            .unwrap();
            set_surface_size(geometry_core::Size::new(400.0, 300.0));
            ComponentList::new(WindowRoot::new(Box::new(root)))
        });
        tree.on_event(&Event::WindowResized {
            width: 400,
            height: 300,
        });
        relayout_if_dirty();
        Self {
            tree,
            asked,
            page_presses,
            source: PointerSource::Mouse,
            _built: built,
        }
    }

    fn by_finger(mut self) -> Self {
        self.source = PointerSource::Touch { id: 1 };
        self
    }

    /// Routes `event` as the runner does, answering how often the layer has been asked to close.
    fn send(&mut self, event: Event) -> u32 {
        observe_pointer(&event);
        if dispatch_overlays(&event) == EventResult::Ignored {
            self.tree.on_event(&event);
        }
        relayout_if_dirty();
        self.asked.get()
    }

    fn press(&mut self, (x, y): (f64, f64)) -> u32 {
        self.send(Event::PointerPressed {
            x,
            y,
            button: PointerButton::Primary,
            source: self.source.clone(),
            count: None,
        })
    }

    fn move_to(&mut self, (x, y): (f64, f64)) -> u32 {
        self.send(Event::PointerMoved {
            x,
            y,
            source: self.source.clone(),
        })
    }

    fn release(&mut self, (x, y): (f64, f64)) -> u32 {
        self.send(Event::PointerReleased {
            x,
            y,
            button: PointerButton::Primary,
            source: self.source.clone(),
            delivery: Delivery::Direct,
        })
    }

    /// A stroke from `from` to `to`, answering how often the layer has been asked to close.
    fn stroke(&mut self, from: (f64, f64), to: (f64, f64)) -> u32 {
        self.press(from);
        self.move_to(to);
        self.release(to)
    }
}

const MODALITIES: [Modality; 2] = [Modality::Modal, Modality::Modeless];

#[test]
fn a_press_away_closes_a_layer_as_it_goes_down_or_once_it_is_let_go_or_never_as_the_layer_says() {
    for modality in MODALITIES {
        for (press_away, pressed, released) in [
            (PressAway::DismissesOnPress, 1, 1),
            (PressAway::DismissesOnRelease, 0, 1),
            (PressAway::Holds, 0, 0),
        ] {
            let mut window = Window::new(modality, press_away);
            assert_eq!(window.press(AWAY), pressed, "{modality:?} {press_away:?}");
            assert_eq!(
                window.release(AWAY),
                released,
                "{modality:?} {press_away:?}"
            );
            let reached = u32::from(modality == Modality::Modeless);
            assert_eq!(window.page_presses.get(), reached, "{modality:?}");
        }
    }
}

#[test]
fn a_press_slid_onto_what_the_layer_holds_or_off_it_closes_nothing() {
    for modality in MODALITIES {
        let mut window = Window::new(modality, PressAway::DismissesOnRelease);
        assert_eq!(window.stroke(AWAY, INSIDE), 0, "{modality:?}: taken back");
        assert_eq!(window.stroke(INSIDE, AWAY), 0, "{modality:?}: begun inside");
        assert_eq!(
            window.stroke(AWAY, ELSEWHERE),
            1,
            "{modality:?}: a mouse may wander"
        );
    }
}

#[test]
fn a_finger_that_scrolls_closes_nothing_and_a_tap_of_it_does() {
    for modality in MODALITIES {
        let mut window = Window::new(modality, PressAway::DismissesOnRelease).by_finger();
        window.press(AWAY);
        window.move_to((AWAY.0, AWAY.1 + f64::from(TAP_SLOP) + 5.0));
        assert_eq!(
            window.release(AWAY),
            0,
            "{modality:?}: scrolled, even back to where it landed"
        );
        assert_eq!(window.stroke(AWAY, AWAY), 1, "{modality:?}");
    }
}

#[test]
fn a_press_away_the_window_loses_closes_nothing() {
    for modality in MODALITIES {
        let mut window = Window::new(modality, PressAway::DismissesOnRelease);
        window.press(AWAY);
        window.send(Event::FocusChanged { is_focused: false });
        assert_eq!(window.release(AWAY), 0, "{modality:?}");
    }
}
