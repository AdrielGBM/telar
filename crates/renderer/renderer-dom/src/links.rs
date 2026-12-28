//! A document's boxes activated the way a browser and an assistive technology activate them, and reported to the app: every activation of a link is the app's to run, and every one but what only the browser can do for a link that leaves the app is the app's to follow; of any other box, only the press no pointer and no key told the app of.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use platform_core::consumed_keys::FOCUS_BOX_ATTRIBUTE;
use platform_core::{
    ActivatedBy, Event, FollowedBy, LinkOpening, ModifiersState, PointerButton, PressCount,
};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;

use crate::box_key::BoxKey;
use crate::document::{CAUGHT_ATTRIBUTE, SELECT_ATTRIBUTE, SELECT_NOTHING};

/// The events a box is activated by: `click` for the primary button, Enter and a reader, `auxclick` for the middle button.
const ACTIVATIONS: [&str; 2] = ["click", "auxclick"];

/// The input a browser answers with a `click` before anything else runs.
const INPUTS: [&str; 3] = ["keydown", "keyup", "pointerup"];

/// The event a stroke begins with, heard before the browser decides whether it drags the link.
const PRESS: &str = "pointerdown";

const DRAGGABLE: &str = "draggable";

/// The `pointerId` of a pointer event no pointing device made, as one made up for an assistive technology's press carries.
const NO_POINTER: i32 = -1;

/// Listens for activations of the app's boxes.
///
/// A link's `<a>` is the link: the browser activates it on a click, on Enter and for a screen reader, offers it in its context menu, and opens it in a new tab or window on a modified or middle click. Each activation is reported as [`Event::BoxActivated`], or for the run of a paragraph [`Event::RunActivated`], so the app runs what the box does when pressed, and is taken back — its default prevented — to be followed by the app as the activation asked ([`LinkOpening::pressed`]) and as the link's surface follows links.
///
/// One case is left to the browser to follow, and reported as followed by it ([`FollowedBy::Surface`]): on a surface whose links go out, an activation the browser opens beside the page — a modified or middle click, or a web page outside the app, which its `<a>` opens in a new tab. A tab opened from a script is always brought to the front, never opened behind the page or in a window of its own, and some browsers refuse one opened after the click is over, which is when the app follows. On a surface that keeps its links (`data-telar-caught`) nothing is left to the browser.
///
/// A stroke on selectable text inside a link is the text's where it selects something or lets go of what was selected there, so the `click` it ends in activates nothing; the browser would drag the link by it, so the link is not draggable from there. Pressed anywhere else, the link is dragged as any link of a page is.
///
/// Any other box hears its pointer and its keys as input, so a `click` they made is already told. One neither of them made is an assistive technology's press, which reaches a document in no other form, and is reported for the control it lands on.
pub(crate) fn follow_links(host: &web_sys::HtmlElement) -> Option<LinkFollower> {
    let behind: Rc<Cell<Option<Input>>> = Rc::default();
    let heard = behind.clone();
    let input = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
        let made_by = match event.dyn_ref::<web_sys::PointerEvent>() {
            Some(pointer) if pointer.pointer_id() == NO_POINTER => return,
            Some(_) => Input::Pointer,
            None => Input::Key,
        };
        heard.set(Some(made_by));
        let answered = heard.clone();
        let task_ended = Closure::once_into_js(move || answered.set(None));
        if let Some(window) = web_sys::window() {
            let _ = window.set_timeout_with_callback(task_ended.unchecked_ref());
        }
    });
    for name in INPUTS {
        host.add_event_listener_with_callback_and_bool(name, input.as_ref().unchecked_ref(), true)
            .ok()?;
    }

    let on_text: Rc<RefCell<Option<PressedText>>> = Rc::default();
    let landed = on_text.clone();
    let pressed = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
        landed.replace(PressedText::under(&event));
    });
    host.add_event_listener_with_callback_and_bool(PRESS, pressed.as_ref().unchecked_ref(), true)
        .ok()?;

    let watched = host.clone();
    let activated = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
        let Some((activated, followed_by)) = activation(&watched, &event, behind.get()) else {
            return;
        };
        if on_text.take().is_some_and(|text| text.took(&event)) {
            event.prevent_default();
            return;
        }
        if let FollowedBy::App(_) = followed_by {
            event.prevent_default();
        }
        platform_core::post_event(activated);
    });
    for activation in ACTIVATIONS {
        host.add_event_listener_with_callback(activation, activated.as_ref().unchecked_ref())
            .ok()?;
    }
    Some(LinkFollower {
        host: host.clone(),
        activated,
        input,
        pressed,
    })
}

/// A block of selectable text inside a link, pressed.
struct PressedText {
    block: web_sys::Element,
    /// Whether some of it was selected as the press landed, which a click lets go of.
    was_selected: bool,
}

impl PressedText {
    /// The text the press `event` landed on, if it is inside a link, leaving the link draggable only where it is not.
    fn under(event: &web_sys::Event) -> Option<Self> {
        let pressed = event.target()?.dyn_into::<web_sys::Element>().ok()?;
        let link = pressed.closest("a[href]").ok()??;
        let block = pressed
            .closest(&format!("[{SELECT_ATTRIBUTE}]"))
            .ok()
            .flatten()
            .filter(|block| {
                block.get_attribute(SELECT_ATTRIBUTE).as_deref() != Some(SELECT_NOTHING)
                    && !block.is_same_node(Some(&link))
                    && link.contains(Some(block))
            });
        let Some(block) = block else {
            let _ = link.remove_attribute(DRAGGABLE);
            return None;
        };
        let _ = link.set_attribute(DRAGGABLE, "false");
        let was_selected = takes_some_of(&block);
        Some(Self {
            block,
            was_selected,
        })
    }

    /// Whether the stroke that ends in `click` was this text's: nothing else a click comes of has a pointer behind it.
    fn took(&self, click: &web_sys::Event) -> bool {
        let is_pointers = click
            .dyn_ref::<web_sys::MouseEvent>()
            .is_some_and(|click| click.detail() > 0);
        is_pointers && (self.was_selected || takes_some_of(&self.block))
    }
}

/// Whether the document's selection takes some of the text of `block`.
fn takes_some_of(block: &web_sys::Element) -> bool {
    let selection = web_sys::window().and_then(|window| window.get_selection().ok().flatten());
    selection.is_some_and(|selection| {
        !selection.is_collapsed()
            && selection
                .get_range_at(0)
                .and_then(|range| range.intersects_node(block))
                .unwrap_or(false)
    })
}

/// What a person did in the task that is running.
#[derive(Clone, Copy)]
enum Input {
    Key,
    Pointer,
}

/// What an activation reports — of a link box, a link run inside a text, or a control only an assistive technology pressed — and who follows it. `behind` is the input the browser is answering, if any.
fn activation(
    host: &web_sys::HtmlElement,
    event: &web_sys::Event,
    behind: Option<Input>,
) -> Option<(Event, FollowedBy)> {
    let click = event.dyn_ref::<web_sys::MouseEvent>()?;
    let button = match (event.type_().as_str(), click.button()) {
        ("click", 0) => PointerButton::Primary,
        ("auxclick", 1) => PointerButton::Auxiliary,
        _ => return None,
    };
    if event.default_prevented() {
        return None;
    }
    let by = match (PressCount::from_reported(click.detail()), behind) {
        (Some(count), _) => ActivatedBy::Pointer(count),
        (None, Some(Input::Pointer)) => ActivatedBy::Pointer(PressCount::ONE),
        (None, Some(Input::Key)) => ActivatedBy::Key,
        (None, None) => ActivatedBy::Reader,
    };
    let pressed = event
        .target()?
        .dyn_into::<web_sys::Element>()
        .ok()?
        .closest(&format!("a[href], [{FOCUS_BOX_ATTRIBUTE}]"))
        .ok()??;
    if !host.contains(Some(pressed.as_ref())) {
        return None;
    }
    let modifiers = ModifiersState {
        is_shift: click.shift_key(),
        is_ctrl: click.ctrl_key(),
        is_alt: click.alt_key(),
        is_meta: click.meta_key(),
    };
    let opening = LinkOpening::pressed(modifiers, button);
    let is_link = pressed.has_attribute("href");
    let leads_nowhere = pressed.tag_name() == "A" && !is_link;
    if leads_nowhere || !is_link && by != ActivatedBy::Reader {
        return None;
    }
    let caught = pressed.has_attribute(CAUGHT_ATTRIBUTE);
    let opens_beside = opening == LinkOpening::Beside || pressed.has_attribute("target");
    let followed_by = if is_link && opens_beside && !caught {
        FollowedBy::Surface
    } else {
        FollowedBy::App(opening)
    };
    let activated = match pressed.get_attribute(crate::runs::RUN_ATTRIBUTE) {
        Some(run) => {
            let owner = BoxKey::parse(&pressed.get_attribute(crate::runs::RUN_BOX_ATTRIBUTE)?)?;
            owner.event(Event::RunActivated {
                box_id: owner.element(),
                run: run.parse().ok()?,
                followed_by,
            })
        }
        None => {
            let key = crate::reconcile::focus_box_of(&pressed)?;
            key.event(Event::BoxActivated {
                box_id: key.element(),
                followed_by,
                by,
            })
        }
    };
    Some((activated, followed_by))
}

/// The activation listeners on the host, taken off when the reconcile goes.
pub(crate) struct LinkFollower {
    host: web_sys::HtmlElement,
    activated: Closure<dyn FnMut(web_sys::Event)>,
    input: Closure<dyn FnMut(web_sys::Event)>,
    pressed: Closure<dyn FnMut(web_sys::Event)>,
}

impl Drop for LinkFollower {
    fn drop(&mut self) {
        let _ = self.host.remove_event_listener_with_callback_and_bool(
            PRESS,
            self.pressed.as_ref().unchecked_ref(),
            true,
        );
        for activation in ACTIVATIONS {
            let _ = self.host.remove_event_listener_with_callback(
                activation,
                self.activated.as_ref().unchecked_ref(),
            );
        }
        for name in INPUTS {
            let _ = self.host.remove_event_listener_with_callback_and_bool(
                name,
                self.input.as_ref().unchecked_ref(),
                true,
            );
        }
    }
}
