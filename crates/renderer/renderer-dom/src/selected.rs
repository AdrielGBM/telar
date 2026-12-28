//! What a person selected in the document, reported to the app: it keeps the rows the selection ends in, and answers the browser's copy with the words it copies on every target, those of rows the document never held included.

use std::cell::Cell;
use std::rc::Rc;

use platform_core::{DocumentSelection, Event, TextPlace};
use renderer_core::{OBJECT_REPLACEMENT, SurfaceKey};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;

use crate::box_key::BoxKey;
use crate::document::{ID_ATTRIBUTE, SPOKEN_ATTRIBUTE};

/// The surface the selection last reported is in, `None` within for the window's own.
type Holder = Rc<Cell<Option<Option<SurfaceKey>>>>;

/// Listens for the document's own selection moving and for its copy, and reports the first as [`Event::DocumentSelected`] and the second as [`Event::Copy`], each to the surface the selection is in.
///
/// Only a selection of the app's text alone is reported. One that takes text of the page around the app too, or runs from one surface into another, is the browser's to copy.
pub(crate) fn follow_selection(host: &web_sys::HtmlElement) -> Option<SelectionFollower> {
    let document = host.owner_document()?;
    let holder: Holder = Rc::default();
    let moved = {
        let (host, holder) = (host.clone(), Rc::clone(&holder));
        Closure::<dyn FnMut(web_sys::Event)>::new(move |_: web_sys::Event| report(&host, &holder))
    };
    let copied = {
        let host = host.clone();
        Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
            if event.default_prevented() || is_a_fields(&event) {
                return;
            }
            report(&host, &holder);
            if let Some(surface) = holder.get() {
                platform_core::post_event(BoxKey::new(surface, 0).event(Event::Copy));
            }
        })
    };
    let listeners = [("selectionchange", moved), ("copy", copied)];
    for (name, closure) in &listeners {
        document
            .add_event_listener_with_callback(name, closure.as_ref().unchecked_ref())
            .ok()?;
    }
    Some(SelectionFollower {
        document,
        listeners,
    })
}

/// Whether a copy was asked of a field, which has a selection of its own.
fn is_a_fields(event: &web_sys::Event) -> bool {
    let target = event.target();
    target.is_some_and(|target| {
        target.has_type::<web_sys::HtmlInputElement>()
            || target.has_type::<web_sys::HtmlTextAreaElement>()
    })
}

fn report(host: &web_sys::HtmlElement, holder: &Holder) {
    let selected = selected_in(host);
    let surface = selected.as_ref().map(|(surface, _)| *surface);
    if let Some(left) = holder.replace(surface)
        && surface != Some(left)
    {
        let selection = None;
        platform_core::post_event(
            BoxKey::new(left, 0).event(Event::DocumentSelected { selection }),
        );
    }
    if let Some((surface, selection)) = selected {
        let selection = Some(selection);
        platform_core::post_event(
            BoxKey::new(surface, 0).event(Event::DocumentSelected { selection }),
        );
    }
}

/// The two ends of the document's selection, and the surface both are in, where it takes text of the app alone.
fn selected_in(host: &web_sys::HtmlElement) -> Option<(Option<SurfaceKey>, DocumentSelection)> {
    let selection = web_sys::window()?.get_selection().ok()??;
    if selection.is_collapsed() || selection.range_count() == 0 {
        return None;
    }
    let range = selection.get_range_at(0).ok()?;
    let from = (range.start_container().ok()?, range.start_offset().ok()?);
    let to = (range.end_container().ok()?, range.end_offset().ok()?);
    let is_inside = |(node, _): &(web_sys::Node, u32)| host.contains(Some(node));
    if !(is_inside(&from) && is_inside(&to)) && takes_text_beside(host, &range) {
        return None;
    }
    let held: web_sys::Node = host.clone().into();
    let within = |point: (web_sys::Node, u32), edge: u32| match is_inside(&point) {
        true => Some(point),
        false => {
            let covers = range.is_point_in_range(&held, edge).unwrap_or(false);
            covers.then(|| (held.clone(), edge))
        }
    };
    let (from, to) = (within(from, 0)?, within(to, held.child_nodes().length())?);
    let (surface, start) = place(host, from, Side::After)?;
    let (ends_in, end) = place(host, to, Side::Before)?;
    (surface == ends_in).then_some((surface, DocumentSelection { start, end }))
}

/// Whether `range` takes text shown on the page outside `host`.
fn takes_text_beside(host: &web_sys::HtmlElement, range: &web_sys::Range) -> bool {
    let mut at: web_sys::Node = host.clone().into();
    while let Some(parent) = at.parent_node() {
        let siblings = parent.child_nodes();
        let beside = (0..siblings.length()).filter_map(|index| siblings.item(index));
        if beside
            .filter(|sibling| !sibling.is_same_node(Some(&at)))
            .any(|sibling| range.intersects_node(&sibling).unwrap_or(false) && shows_text(&sibling))
        {
            return true;
        }
        if parent.has_type::<web_sys::HtmlBodyElement>() {
            return false;
        }
        at = parent;
    }
    false
}

fn shows_text(node: &web_sys::Node) -> bool {
    let shown = match node.dyn_ref::<web_sys::HtmlElement>() {
        Some(element) if element.get_client_rects().length() > 0 => Some(element.inner_text()),
        Some(_) => None,
        None => node
            .node_value()
            .filter(|_| node.node_type() == web_sys::Node::TEXT_NODE),
    };
    shown.is_some_and(|text| !text.trim().is_empty())
}

/// Which side of a place in the document the selection takes from there: what comes after its start, what comes before its end.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Before,
    After,
}

/// Where the point `offset` into `node` is in the text of the app: a byte of the box whose words it is among, or else the nearest box on the `side` the selection takes.
fn place(
    host: &web_sys::HtmlElement,
    (node, offset): (web_sys::Node, u32),
    side: Side,
) -> Option<(Option<SurfaceKey>, TextPlace)> {
    let (element, byte) = match among_words(&node, offset, side) {
        Some(owner) => {
            let byte = bytes_before(&owner, &node, offset);
            (owner, Some(byte))
        }
        None => (nearest_box(host, &node, offset, side)?, None),
    };
    let key = BoxKey::parse(&element.get_attribute(ID_ATTRIBUTE)?)?;
    let box_id = key.element();
    Some((key.surface, TextPlace { box_id, byte }))
}

fn is_box(node: &web_sys::Node) -> bool {
    node.dyn_ref::<web_sys::Element>()
        .is_some_and(|element| element.has_attribute(ID_ATTRIBUTE))
}

fn holds_a_box(node: &web_sys::Node) -> bool {
    node.dyn_ref::<web_sys::Element>()
        .is_some_and(|element| box_inside(element).is_some())
}

/// Whether `pressed` is a paragraph of the app or among its words, rather than a box around paragraphs.
pub(crate) fn is_on_words(pressed: &web_sys::Element) -> bool {
    let owner = pressed.closest(&format!("[{ID_ATTRIBUTE}]")).ok().flatten();
    owner.is_some_and(|owner| says_words(&owner))
}

/// Whether `node` shows words of its own, past the boxes in it and what is only there for a reader.
fn says_words(node: &web_sys::Node) -> bool {
    let children = node.child_nodes();
    (0..children.length())
        .filter_map(|index| children.item(index))
        .any(|child| match child.dyn_ref::<web_sys::Element>() {
            Some(element) => {
                !is_box(&child) && !element.has_attribute(SPOKEN_ATTRIBUTE) && says_words(&child)
            }
            None => child
                .node_value()
                .is_some_and(|text| !text.trim().is_empty()),
        })
}

fn box_inside(element: &web_sys::Element) -> Option<web_sys::Element> {
    let boxes = format!("[{ID_ATTRIBUTE}]");
    element.query_selector(&boxes).ok().flatten()
}

/// The child of `node` the selection takes first on `side` of `offset`.
fn child_at(node: &web_sys::Node, offset: u32, side: Side) -> Option<web_sys::Node> {
    let children = node.child_nodes();
    match side {
        Side::After => children.item(offset),
        Side::Before => children.item(offset.checked_sub(1)?),
    }
}

/// The box whose words the point is among, `None` for a point between boxes.
fn among_words(node: &web_sys::Node, offset: u32, side: Side) -> Option<web_sys::Element> {
    let is_words = |node: &web_sys::Node| !is_box(node) && !holds_a_box(node);
    let beside = child_at(node, offset, side);
    let among = match beside {
        _ if node.node_type() == web_sys::Node::TEXT_NODE => true,
        Some(beside) => is_words(&beside),
        None => is_words(node),
    };
    let owner = match node.dyn_ref::<web_sys::Element>() {
        Some(element) => element.clone(),
        None => node.parent_element()?,
    };
    among
        .then(|| owner.closest(&format!("[{ID_ATTRIBUTE}]")).ok().flatten())
        .flatten()
}

/// How far into the text of the box `owner`, as the app wrote it, the point `offset` into `node` is: a box set among the words counts as the one character that stands for it, and what is only there for a reader, or read above the words, as none.
fn bytes_before(owner: &web_sys::Element, node: &web_sys::Node, offset: u32) -> usize {
    let mut bytes = 0;
    count_to(owner, owner, (node, offset), &mut bytes);
    bytes
}

/// Adds the text of `at` up to `point` to `bytes`, answering whether the point is in it.
fn count_to(
    owner: &web_sys::Element,
    at: &web_sys::Node,
    point: (&web_sys::Node, u32),
    bytes: &mut usize,
) -> bool {
    let (node, offset) = point;
    let is_here = at.is_same_node(Some(node));
    let Some(element) = at.dyn_ref::<web_sys::Element>() else {
        let text = at.node_value().unwrap_or_default();
        let units = if is_here { offset as usize } else { usize::MAX };
        *bytes += bytes_of_units(&text, units);
        return is_here;
    };
    if !element.is_same_node(Some(owner)) {
        if is_box(at) {
            *bytes += OBJECT_REPLACEMENT.len_utf8();
            return at.contains(Some(node));
        }
        let is_beside_the_words = element.has_attribute(SPOKEN_ATTRIBUTE)
            || matches!(element.local_name().as_str(), "rt" | "rp");
        if is_beside_the_words {
            return at.contains(Some(node));
        }
    }
    let children = at.child_nodes();
    let count = if is_here { offset } else { children.length() };
    (0..count)
        .filter_map(|index| children.item(index))
        .any(|child| count_to(owner, &child, point, bytes))
        || is_here
}

/// How many bytes the first `units` UTF-16 units of `text` take.
fn bytes_of_units(text: &str, units: usize) -> usize {
    let mut left = units;
    text.chars()
        .take_while(|letter| {
            let fits = letter.len_utf16() <= left;
            left = left.saturating_sub(letter.len_utf16());
            fits
        })
        .map(char::len_utf8)
        .sum()
}

/// The first box inside `host` that starts on `side` of the point `offset` into `node`, or for the side before, the last that ends there.
fn nearest_box(
    host: &web_sys::HtmlElement,
    node: &web_sys::Node,
    offset: u32,
    side: Side,
) -> Option<web_sys::Element> {
    let beside = |node: &web_sys::Node| match side {
        Side::After => node.next_sibling(),
        Side::Before => node.previous_sibling(),
    };
    let mut at = node.clone();
    let mut next = child_at(node, offset, side);
    loop {
        while let Some(sibling) = next {
            if let Some(found) = outermost_box(&sibling, side) {
                return Some(found);
            }
            next = beside(&sibling);
        }
        if at.is_same_node(Some(host)) {
            return None;
        }
        next = beside(&at);
        at = at.parent_node()?;
    }
}

/// The first of the outermost boxes `node` is or holds, or the last for the side before.
fn outermost_box(node: &web_sys::Node, side: Side) -> Option<web_sys::Element> {
    if is_box(node) {
        return node.dyn_ref::<web_sys::Element>().cloned();
    }
    let children = node.child_nodes();
    let mut children = (0..children.length()).filter_map(|index| children.item(index));
    match side {
        Side::After => children.find_map(|child| outermost_box(&child, side)),
        Side::Before => {
            let children: Vec<_> = children.collect();
            let mut last = children.iter().rev();
            last.find_map(|child| outermost_box(child, side))
        }
    }
}

/// The listeners on the document, taken off when the reconcile goes.
pub(crate) struct SelectionFollower {
    document: web_sys::Document,
    listeners: [(&'static str, Closure<dyn FnMut(web_sys::Event)>); 2],
}

impl Drop for SelectionFollower {
    fn drop(&mut self) {
        for (name, closure) in &self.listeners {
            let _ = self
                .document
                .remove_event_listener_with_callback(name, closure.as_ref().unchecked_ref());
        }
    }
}
