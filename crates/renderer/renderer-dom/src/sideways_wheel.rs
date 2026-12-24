//! A vertical wheel over a box that scrolls only sideways, turned into that box's sideways scroll, as the app turns it on every other target: a browser moves such a box by a vertical wheel only with Shift held.

use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;

/// The wheel listener on one box marked [`Element::wheel_scrolls_sideways`](renderer_core::Element::wheel_scrolls_sideways), taken off when the box stops being marked or goes.
pub(crate) struct SidewaysWheel {
    node: web_sys::Element,
    closure: Closure<dyn FnMut(web_sys::Event)>,
}

impl SidewaysWheel {
    /// Listens for the wheel on `node`, not passively, so a turn it answers does not scroll the page as well. Only these boxes keep the browser waiting on a listener before it scrolls, never the page or any other box.
    pub(crate) fn on(node: &web_sys::Element) -> Option<Self> {
        let target = node.clone();
        let closure = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
            if event.default_prevented() {
                return;
            }
            if let Some(wheel) = event.dyn_ref::<web_sys::WheelEvent>()
                && turn_sideways(&target, wheel)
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

impl Drop for SidewaysWheel {
    fn drop(&mut self) {
        let _ = self
            .node
            .remove_event_listener_with_callback("wheel", self.closure.as_ref().unchecked_ref());
    }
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
    web_sys::window()
        .and_then(|window| window.get_computed_style(node).ok().flatten())
        .and_then(|style| style.get_property_value("direction").ok())
        .is_some_and(|direction| direction == "rtl")
}
