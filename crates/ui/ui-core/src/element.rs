//! Every widget that owns a layout node has to appear as an element, and the reason is structural rather than cosmetic: on a document target CSS does the layout, so a node with no element is a box the browser never creates — and its children are then laid out by the wrong parent, in the wrong flow, with the wrong gap. One missing element is not one missing box; it is every box under it in the wrong place.

use geometry_core::Rect;
use layout_core::NodeId;
use renderer_core::{Editing, Element, ElementId, Semantics};
use std::sync::Arc;

/// What a box is: what it was told, or what it does.
///
/// A box a primary press or the keyboard activates *is* a button whether or not anybody said so; one answering only an alt or a long press is not, or a reader would offer an activation that does nothing over the controls it wraps. The derivation is what keeps most of an interface meaningful without a word of markup. It stays a derivation and not a default, so a box that says it is a menu item is one, press or no press.
pub(crate) fn role_of(
    declared: Option<&renderer_core::Role>,
    activates: bool,
) -> renderer_core::Role {
    match (declared, activates) {
        (Some(role), _) => role.clone(),
        (None, true) => renderer_core::Role::Button,
        (None, false) => renderer_core::Role::Group,
    }
}

/// Built lazily: calling `document` eagerly would subscribe this view to whatever it reads, even when nothing here needs more than the box's identity and `role`.
///
/// The role travels on every target because the accessibility snapshot reads it along the frame's element nesting: a named tab list names itself, where a named box with no role names the one control it wraps.
pub(crate) fn for_target(
    node: NodeId,
    role: renderer_core::Role,
    document: impl FnOnce() -> Arc<Element>,
) -> Arc<Element> {
    for_stated_target(node, role, |semantics| semantics, document)
}

/// [`for_target`] for a box that is no control and says something of itself a reader cannot see, such as where it sits among the items of its set or how far a bar has filled: what `state` adds to the role travels with it, since the snapshot reads it along the same nesting and a box that only says so is announced for it. `state` is read only where the document is not built, which reads it itself.
pub(crate) fn for_stated_target(
    node: NodeId,
    role: renderer_core::Role,
    state: impl FnOnce(Semantics) -> Semantics,
    document: impl FnOnce() -> Arc<Element>,
) -> Arc<Element> {
    if crate::conventions::reads_elements() {
        document()
    } else {
        identity_as(node, state(Semantics::of(role)))
    }
}

pub(crate) fn identity(node: NodeId) -> Arc<Element> {
    identity_as(node, Semantics::of(renderer_core::Role::Group))
}

pub(crate) fn identity_as(node: NodeId, semantics: Semantics) -> Arc<Element> {
    Arc::new(Element::new(
        ElementId(node.into()),
        semantics,
        "",
        Rect::default(),
    ))
}

/// Where a box laid out at `rect` paints what stands inside its edge: there on the surface, or, on a target that places it against the box's element, from that element's corner, as a leaf paints its content.
pub(crate) fn painted_within(rect: Rect) -> Rect {
    match crate::conventions::reads_elements() {
        true => Rect::new(0.0, 0.0, rect.width, rect.height),
        false => rect,
    }
}

/// [`identity`], for a box that is a link to `destination`, and the current one of its set when `current` says so.
pub(crate) fn identity_linking(
    node: NodeId,
    destination: platform_core::Destination,
    current: bool,
) -> Arc<Element> {
    Arc::new(Element::new(
        ElementId(node.into()),
        Semantics {
            current,
            ..Semantics::of(renderer_core::Role::Link(renderer_core::Link::to(
                destination,
            )))
        },
        "",
        Rect::default(),
    ))
}

/// The element for a box that scrolls, saying what `scrolled` says of it: where it asks the backend to put its own scroll, whether it is the surface's primary scroll, how far short of its edges it stops what it brings into view, where it comes to rest, how it fades and whether a mouse drags it. See [`renderer_core::Element::scroll_to`] and the fields beside it.
pub(crate) fn with_semantics_scrolled(
    node: NodeId,
    semantics: Semantics,
    scrolled: impl FnOnce(Element) -> Element,
) -> Arc<Element> {
    Arc::new(scrolled(element_of(node, semantics).scrolling()))
}

/// The element for the box a layer drawn over the page is made of, which a document reads `at`. See [`renderer_core::Element::fixed_at`].
pub(crate) fn fixed_at(node: NodeId, at: renderer_core::FixedAt) -> Arc<Element> {
    Arc::new(element_of(node, Semantics::group()).fixed_at(at))
}

/// The element for the box a disclosed overlay's content hangs from, read right after `owner`, the control it belongs to, while it names one. Where it is read travels on every target, since a reader's snapshot reads it too; the rest only where a document is built.
pub(crate) fn disclosed_by(node: NodeId, owner: Option<NodeId>) -> Arc<Element> {
    let at = owner.map(|owner| renderer_core::FixedAt::After(ElementId(owner.into())));
    let element = match crate::conventions::reads_elements() {
        true => element_of(node, Semantics::group()),
        false => Element::new(
            ElementId(node.into()),
            Semantics::group(),
            "",
            Rect::default(),
        ),
    };
    Arc::new(Element {
        fixed_at: at,
        ..element
    })
}

/// The element for a node that means something more than a box.
pub(crate) fn with_semantics(node: NodeId, semantics: Semantics) -> Arc<Element> {
    Arc::new(element_of(node, semantics))
}

/// The element for a box that paints, carrying the frame its paint declares without showing, whether the box answers its own context menu, whether a mouse drags it, and whether it is drawn over the boxes beside it. See [`renderer_core::Element::unpainted_frame`], [`renderer_core::Element::owns_context_menu`], [`renderer_core::Element::dragged_by_mouse`] and [`renderer_core::Element::raised`].
pub(crate) fn painted_box(
    node: NodeId,
    semantics: Semantics,
    frame: Option<renderer_core::UnpaintedFrame>,
    owns_context_menu: bool,
    is_dragged: bool,
    raised: bool,
) -> Arc<Element> {
    Arc::new(
        element_of(node, semantics)
            .with_unpainted_frame(frame)
            .with_context_menu(owns_context_menu)
            .dragged_by_mouse(is_dragged)
            .with_raised(raised),
    )
}

/// The element for a text, carrying how the keyboard reaches the links among its words. See [`renderer_core::Element::links`].
pub(crate) fn of_words(node: NodeId, links: Option<renderer_core::WordLinks>) -> Arc<Element> {
    Arc::new(element_of(node, Semantics::group()).with_links(links))
}

/// The element for a field, carrying what it shows while it holds the keyboard. See [`renderer_core::Element::editing`].
pub(crate) fn editing(node: NodeId, semantics: Semantics, editing: Editing) -> Arc<Element> {
    Arc::new(element_of(node, semantics).editing(Some(editing)))
}

pub(crate) fn showing(
    node: NodeId,
    semantics: Semantics,
    picture: renderer_core::Picture,
) -> Arc<Element> {
    Arc::new(element_of(node, semantics).showing(picture))
}

fn element_of(node: NodeId, semantics: Semantics) -> Element {
    let layout = layout_reactive::declared_css(node)
        .map(|css| css.into_string())
        .unwrap_or_default();
    // Read, not peeked: a box that moves has to re-emit, because where it is is part of what a document needs.
    let rect = layout_reactive::layout_signal(node)
        .map(|rect| rect.get())
        .unwrap_or_default();
    let annotation = crate::annotation::of(node);
    let forced_colors = annotation
        .as_ref()
        .map_or(renderer_core::ForcedColors::Adjust, |annotation| {
            annotation.forced_colors
        });
    let semantics = match annotation {
        Some(annotation) => semantics.annotated(&annotation),
        None => semantics,
    };
    Element::new(ElementId(node.into()), semantics, layout, rect)
        .with_forced_colors(forced_colors)
        .with_selecting(crate::text_selection::selecting_of(node))
}

/// The shape most widgets need: they own a node, they draw children into it, and they have nothing to say about what it means beyond being a box.
pub(crate) fn wrap(node: NodeId, content: ui_tree::RenderNode) -> ui_tree::RenderNode {
    let element = for_target(node, renderer_core::Role::Group, || {
        with_semantics(node, Semantics::group())
    });
    holding(element, [content])
}

/// `element` drawn around `content`, or around nothing while its box is out of layout flow: a hidden box draws nothing, and neither it nor anything in it is read, on every target. The element itself stays, so a document still has the box to show again.
///
/// Read reactively: the caller runs again when the box is hidden or shown. Only the box's own display is asked, since every box above it drops what it holds the same way.
pub(crate) fn holding(
    element: Arc<Element>,
    content: impl IntoIterator<Item = ui_tree::RenderNode>,
) -> ui_tree::RenderNode {
    if layout_reactive::use_display_none(NodeId::from(element.id.0)) {
        return ui_tree::RenderNode::element(element, []);
    }
    ui_tree::RenderNode::element(element, content)
}

#[cfg(test)]
#[path = "element.test.rs"]
mod tests;
