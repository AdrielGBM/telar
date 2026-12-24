//! A document's links activated the way a browser activates them, and reported to the app: every activation is the app's to run, and every one but what only the browser can do for a link that leaves the app is the app's to follow.

use platform_core::{FollowedBy, LinkOpening, ModifiersState, PointerButton, PressCount};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;

use crate::box_key::BoxKey;
use crate::document::CAUGHT_ATTRIBUTE;

/// The events a link is activated by: `click` for the primary button, Enter and a reader, `auxclick` for the middle button.
const ACTIVATIONS: [&str; 2] = ["click", "auxclick"];

/// Listens for activations of the app's `<a>` elements.
///
/// The `<a>` is the link: the browser activates it on a click, on Enter and for a screen reader, offers it in its context menu, and opens it in a new tab or window on a modified or middle click. Each activation is reported as [`Event::BoxActivated`](platform_core::Event::BoxActivated), or for the run of a paragraph [`Event::RunActivated`](platform_core::Event::RunActivated), so the app runs what the box does when pressed, and is taken back — its default prevented — to be followed by the app as the activation asked ([`LinkOpening::pressed`]) and as the link's surface follows links.
///
/// One case is left to the browser to follow, and reported as followed by it ([`FollowedBy::Surface`]): on a surface whose links go out, an activation the browser opens beside the page — a modified or middle click, or a web page outside the app, which its `<a>` opens in a new tab. A tab opened from a script is always brought to the front, never opened behind the page or in a window of its own, and some browsers refuse one opened after the click is over, which is when the app follows. On a surface that keeps its links (`data-telar-caught`) nothing is left to the browser.
pub(crate) fn follow_links(host: &web_sys::HtmlElement) -> Option<LinkFollower> {
    let watched = host.clone();
    let closure = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
        let Some((activated, followed_by)) = activation(&watched, &event) else {
            return;
        };
        if let FollowedBy::App(_) = followed_by {
            event.prevent_default();
        }
        platform_core::post_event(activated);
    });
    for activation in ACTIVATIONS {
        host.add_event_listener_with_callback(activation, closure.as_ref().unchecked_ref())
            .ok()?;
    }
    Some(LinkFollower {
        host: host.clone(),
        closure,
    })
}

/// What an activation of one of the app's links reports — a link box, or a link run inside a text — and who follows it.
fn activation(
    host: &web_sys::HtmlElement,
    event: &web_sys::Event,
) -> Option<(platform_core::Event, FollowedBy)> {
    let click = event.dyn_ref::<web_sys::MouseEvent>()?;
    let button = match (event.type_().as_str(), click.button()) {
        ("click", 0) => PointerButton::Primary,
        ("auxclick", 1) => PointerButton::Auxiliary,
        _ => return None,
    };
    if event.default_prevented() {
        return None;
    }
    let anchor = event
        .target()?
        .dyn_into::<web_sys::Element>()
        .ok()?
        .closest("a[href]")
        .ok()??;
    if !host.contains(Some(anchor.as_ref())) {
        return None;
    }
    let modifiers = ModifiersState {
        is_shift: click.shift_key(),
        is_ctrl: click.ctrl_key(),
        is_alt: click.alt_key(),
        is_meta: click.meta_key(),
    };
    let opening = LinkOpening::pressed(modifiers, button);
    let caught = anchor.has_attribute(CAUGHT_ATTRIBUTE);
    let opens_beside = opening == LinkOpening::Beside || anchor.get_attribute("target").is_some();
    let followed_by = if opens_beside && !caught {
        FollowedBy::Surface
    } else {
        FollowedBy::App(opening)
    };
    let activated = match anchor.get_attribute(crate::runs::RUN_ATTRIBUTE) {
        Some(run) => {
            let owner = BoxKey::parse(&anchor.get_attribute(crate::runs::RUN_BOX_ATTRIBUTE)?)?;
            owner.event(platform_core::Event::RunActivated {
                box_id: owner.element(),
                run: run.parse().ok()?,
                followed_by,
            })
        }
        None => {
            let key = crate::reconcile::focus_box_of(&anchor)?;
            key.event(platform_core::Event::BoxActivated {
                box_id: key.element(),
                followed_by,
                count: PressCount::from_reported(click.detail()),
            })
        }
    };
    Some((activated, followed_by))
}

/// The activation listeners on the host, taken off when the reconcile goes.
pub(crate) struct LinkFollower {
    host: web_sys::HtmlElement,
    closure: Closure<dyn FnMut(web_sys::Event)>,
}

impl Drop for LinkFollower {
    fn drop(&mut self) {
        for activation in ACTIVATIONS {
            let _ = self.host.remove_event_listener_with_callback(
                activation,
                self.closure.as_ref().unchecked_ref(),
            );
        }
    }
}
