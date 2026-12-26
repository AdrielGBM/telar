//! What the app answers of the wheel in a document, where the browser scrolls every box by itself: a vertical turn over a box that scrolls only sideways, which slides it sideways as on every other target where a browser would ask for Shift, and one over a box of a layer, which never scrolls the page behind it.

use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;

/// The wheel listener on one box, taken off as it drops.
pub(crate) struct WheelListener {
    node: web_sys::Element,
    closure: Closure<dyn FnMut(web_sys::Event)>,
}

impl WheelListener {
    /// Slides `node`, a box marked [`Element::wheel_scrolls_sideways`](renderer_core::Element::wheel_scrolls_sideways), by a vertical turn.
    pub(crate) fn slides_sideways(node: &web_sys::Element) -> Option<Self> {
        Self::on(node, turn_sideways)
    }

    /// Keeps the page still under `node`, a box of a layer over it: a turn goes to what scrolls inside the layer and to nothing behind it.
    pub(crate) fn keeps_inside(node: &web_sys::Element) -> Option<Self> {
        Self::on(node, |layer, wheel| !scrolls_inside(layer, wheel))
    }

    /// Listens for the wheel on `node`, not passively, so a turn `answers` says it answered does not scroll the page as well. Only these boxes keep the browser waiting on a listener before it scrolls, never the page or any other box.
    fn on(
        node: &web_sys::Element,
        answers: fn(&web_sys::Element, &web_sys::WheelEvent) -> bool,
    ) -> Option<Self> {
        let target = node.clone();
        let closure = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
            if event.default_prevented() {
                return;
            }
            if let Some(wheel) = event.dyn_ref::<web_sys::WheelEvent>()
                && answers(&target, wheel)
            {
                event.prevent_default();
            }
        });
        let options = web_sys::AddEventListenerOptions::new();
        options.set_passive(false);
        node.add_event_listener_with_callback_and_add_event_listener_options(
            "wheel",
            closure.as_ref().unchecked_ref(),
            &options,
        )
        .ok()?;
        Some(Self {
            node: node.clone(),
            closure,
        })
    }
}

impl Drop for WheelListener {
    fn drop(&mut self) {
        let _ = self
            .node
            .remove_event_listener_with_callback("wheel", self.closure.as_ref().unchecked_ref());
    }
}

/// Whether the browser has something to scroll by `wheel` between what it turned over and `layer`: a box running past its view along the turn, which keeps the turn to itself at its ends too. A turn that holds Ctrl is no scroll: it zooms the page.
fn scrolls_inside(layer: &web_sys::Element, wheel: &web_sys::WheelEvent) -> bool {
    if wheel.ctrl_key() {
        return true;
    }
    let sideways = wheel.shift_key() || wheel.delta_x().abs() > wheel.delta_y().abs();
    let mut at = wheel
        .target()
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok());
    while let Some(node) = at {
        let runs_past = match sideways {
            true => node.scroll_width() > node.client_width(),
            false => node.scroll_height() > node.client_height(),
        };
        if runs_past && scrolls_along(&node, sideways) {
            return true;
        }
        if node.is_same_node(Some(layer)) {
            return false;
        }
        at = node.parent_element();
    }
    false
}

fn scrolls_along(node: &web_sys::Element, sideways: bool) -> bool {
    let name = match sideways {
        true => "overflow-x",
        false => "overflow-y",
    };
    matches!(computed(node, name).as_deref(), Some("auto" | "scroll"))
}

/// Scrolls `node` sideways by the vertical turn of `wheel`, toward the end of the line as the wheel turns toward the person, and says whether it did. It leaves alone a turn that holds Shift or goes mostly sideways, which the browser already moves sideways, a box with room to scroll down, and a box with no room left the way the turn goes, whose wheel goes on to the page.
fn turn_sideways(node: &web_sys::Element, wheel: &web_sys::WheelEvent) -> bool {
    let (across, down) = (wheel.delta_x(), wheel.delta_y());
    if wheel.shift_key() || down == 0.0 || across.abs() >= down.abs() {
        return false;
    }
    if node.scroll_height() > node.client_height() {
        return false;
    }
    let (_, gesture) =
        platform_core::ScrollDelta::of_document_wheel(0.0, down as f32, wheel.delta_mode())
            .pixels();
    let toward_end = -f64::from(gesture);
    let backward = reads_right_to_left(node);
    let room = f64::from(node.scroll_width() - node.client_width());
    // Right to left a document counts the offset from 0 at the start down to minus the room at the end.
    let from_start = match backward {
        false => f64::from(node.scroll_left()),
        true => -f64::from(node.scroll_left()),
    };
    let left_that_way = match toward_end > 0.0 {
        true => room - from_start,
        false => from_start,
    };
    if left_that_way < 1.0 {
        return false;
    }
    let options = web_sys::ScrollToOptions::new();
    options.set_left(match backward {
        false => toward_end,
        true => -toward_end,
    });
    node.scroll_by_with_scroll_to_options(&options);
    true
}

fn reads_right_to_left(node: &web_sys::Element) -> bool {
    computed(node, "direction").as_deref() == Some("rtl")
}

fn computed(node: &web_sys::Element, name: &str) -> Option<String> {
    web_sys::window()?
        .get_computed_style(node)
        .ok()??
        .get_property_value(name)
        .ok()
}
