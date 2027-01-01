//! What an application says about a box for assistive technology and for a reader's forced colors: the name it goes by, what it is, the language and direction it is in, whether a reader skips it, and whether it is color content.
//!
//! Kept beside the tree rather than on each widget, so every widget that owns a layout node takes it the same way and every target reads it from the same place: a document merges it into the element it writes, and the accessibility snapshot resolves it along the frame's element nesting.

use std::borrow::Cow;
use std::sync::Arc;

use i18n_core::{Direction, LocaleTag};
use layout_core::NodeId;
use reactive_core::{IntoReactive, Reactive, ReactiveSource, RwSignal, signal};
use renderer_core::{Annotation, LayerMark, Modal, Role, Utterance};
use rustc_hash::FxHashMap;

use crate::layout_item::LayoutItem;

reactive_core::surface_local! {
    /// Per surface: node ids are minted per surface, so one map would have windows overwrite each other's annotations.
    slot ANNOTATIONS: Annotations = Annotations::default();
    access with_annotations, with_annotations_ref;
    context AnnotationsContext;
}

#[derive(Default)]
struct Annotations {
    by_node: FxHashMap<NodeId, Slot>,
    made: u64,
}

#[derive(Clone, Copy)]
struct Slot {
    annotation: RwSignal<Annotation>,
    /// Which making of the slot this is, so a withdrawal arriving after the node id was reused leaves the new widget's alone.
    generation: u64,
}

/// Forgets every annotation, for a tree being replaced wholesale.
pub(crate) fn reset() {
    with_annotations(|a| a.by_node.clear());
}

fn signal_of(node: NodeId) -> Option<RwSignal<Annotation>> {
    with_annotations_ref(|a| a.by_node.get(&node).map(|slot| slot.annotation))
}

/// What was said about `node`, subscribing the caller to it. `None` for the overwhelming majority of boxes, which say nothing.
pub(crate) fn of(node: NodeId) -> Option<Annotation> {
    signal_of(node)?
        .try_get()
        .filter(|annotation| !annotation.is_empty())
}

/// As [`of`], without subscribing: for a reader walking a finished frame.
pub(crate) fn peek(node: NodeId) -> Option<Annotation> {
    let annotation = signal_of(node).filter(RwSignal::is_alive)?;
    Some(annotation.peek_with(Clone::clone)).filter(|annotation| !annotation.is_empty())
}

/// The language `node` is written in: the nearest `lang` said on it or above it, or the surface's own, the active locale. Resolved along the [lineage](crate::inherit::lineage) every inherited value follows, the nesting a document writes its `lang` attributes along, so the case a shaper maps text into follows the language the page declares.
pub(crate) fn language_at(node: NodeId) -> Option<LocaleTag> {
    crate::inherit::lineage(node)
        .find_map(|at| of(at).and_then(|annotation| annotation.lang))
        .or_else(i18n_core::use_locale)
}

/// The signal `node`'s annotation lives in, made on first use and withdrawn with the owner that made it.
pub(crate) fn slot(node: NodeId) -> RwSignal<Annotation> {
    if let Some(existing) = signal_of(node)
        && existing.is_alive()
    {
        return existing;
    }
    let annotation = signal(Annotation::default());
    let generation = with_annotations(|a| {
        a.made += 1;
        a.by_node.insert(
            node,
            Slot {
                annotation,
                generation: a.made,
            },
        );
        a.made
    });
    reactive_core::on_cleanup(move || forget(node, generation));
    annotation
}

fn forget(node: NodeId, generation: u64) {
    with_annotations(|a| {
        if a.by_node
            .get(&node)
            .is_some_and(|slot| slot.generation == generation)
        {
            a.by_node.remove(&node);
        }
    });
}

/// Says `node` is one of the boxes the modal layer `layer` is made of. Said before the box is first drawn, so the element it draws subscribes to it.
pub(crate) fn mark_modal(node: NodeId, layer: NodeId) {
    slot(node).update(|annotation| {
        annotation.layer = Some(LayerMark::Modal(Modal {
            layer: renderer_core::ElementId(layer.into()),
            opened_from: None,
        }))
    });
}

/// Says `node` is one of the boxes of a modeless layer. Said before the box is first drawn, as [`mark_modal`] is.
pub(crate) fn mark_modeless(node: NodeId) {
    slot(node).update(|annotation| annotation.layer = Some(LayerMark::Modeless));
}

/// Names the control the modal layer `node` was opened from, once it is known, or none.
pub(crate) fn modal_opened_from(node: NodeId, owner: Option<NodeId>) {
    let Some(annotation) = signal_of(node).filter(RwSignal::is_alive) else {
        return;
    };
    annotation.update(|annotation| {
        if let Some(LayerMark::Modal(modal)) = &mut annotation.layer {
            modal.opened_from = owner.map(|owner| renderer_core::ElementId(owner.into()));
        }
    });
}

/// What [`Accessible::dir`] takes: a direction, an `Option` of one, whose `None` says none of its own, or a [`Reactive`] of that.
pub trait IntoDirection {
    /// The direction, held as it is or read as it changes.
    fn into_direction(self) -> ReactiveSource<Option<Direction>>;
}

impl IntoDirection for Direction {
    fn into_direction(self) -> ReactiveSource<Option<Direction>> {
        ReactiveSource::Constant(Some(self))
    }
}

impl IntoDirection for Option<Direction> {
    fn into_direction(self) -> ReactiveSource<Option<Direction>> {
        ReactiveSource::Constant(self)
    }
}

impl IntoDirection for Reactive<Option<Direction>> {
    fn into_direction(self) -> ReactiveSource<Option<Direction>> {
        ReactiveSource::Reading(self)
    }
}

/// Keeps one part of `node`'s annotation in step with what `amend` reads, or says it once where it reads nothing that changes. A box told that nothing is said about it is left with no annotation, as if it had not been asked.
fn follow(node: NodeId, amend: impl Fn(&mut Annotation) + 'static) {
    let settled = reactive_core::without_state(|| {
        let now = peek(node).unwrap_or_default();
        let mut next = now.clone();
        amend(&mut next);
        (now != next).then_some(next)
    });
    if let Some(settled) = settled {
        if let Some(next) = settled {
            slot(node).set(next);
        }
        return;
    }
    let annotation = slot(node);
    reactive_core::effect(move || {
        let mut next = annotation.peek();
        amend(&mut next);
        if annotation.peek() != next {
            annotation.set(next);
        }
    });
}

/// Takes `node` and everything under it out of what a reader is told while `gone` reads true, and out of the layer it is part of, so what that layer shut out is reached again at once. Both come back as they were when `gone` reads false again, a box that says it is hidden of its own staying hidden.
pub(crate) fn withdrawn_while(node: NodeId, gone: impl Fn() -> bool + 'static) {
    let annotation = slot(node);
    let withdrawn: std::cell::Cell<Option<(bool, Option<LayerMark>)>> = std::cell::Cell::new(None);
    reactive_core::effect(move || {
        let gone = gone();
        match (gone, withdrawn.get()) {
            (true, None) => annotation.update(|annotation| {
                withdrawn.set(Some((annotation.hidden, annotation.layer.take())));
                annotation.hidden = true;
            }),
            (false, Some((hidden, layer))) => {
                withdrawn.set(None);
                annotation.update(|annotation| {
                    annotation.hidden = hidden;
                    annotation.layer = layer;
                });
            }
            _ => {}
        }
    });
}

/// What a box is said to be called, or to be, or to copy: words, or an `Option` of them whose `None` says nothing, as if it had not been asked.
pub trait IntoWords {
    /// The words, `None` where none are said.
    fn into_words(self) -> Option<Arc<str>>;
}

macro_rules! words {
    ($($said:ty),*) => {
        $(impl IntoWords for $said {
            fn into_words(self) -> Option<Arc<str>> {
                Some(self.into())
            }
        })*
    };
}

words!(&str, String, Arc<str>, Box<str>, Cow<'_, str>);

impl<W: IntoWords> IntoWords for Option<W> {
    fn into_words(self) -> Option<Arc<str>> {
        self?.into_words()
    }
}

/// Keeps `node`'s name at what `read` answers, `None` or an empty name being none.
pub(crate) fn label_follows<W: IntoWords>(node: NodeId, read: impl Fn() -> W + 'static) {
    follow(node, move |annotation| {
        annotation.label = read().into_words().filter(|label| !label.is_empty());
    });
}

/// What a live region [announces](Accessible::announces): the words it said last, and which saying of them that was. Nothing is said until the first [`say`](Self::say).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Announcement {
    words: Arc<str>,
    utterance: Option<Utterance>,
}

impl Announcement {
    /// Says `words` as a saying of their own, which a reader is told even when they are the words said last: a step refused at the end of a list says where the item still stands.
    pub fn say(&mut self, words: impl Into<Arc<str>>) {
        self.words = words.into();
        self.utterance = Some(self.utterance.map_or(Utterance::FIRST, Utterance::next));
    }
}

/// How assistive technology treats a box, what markup's `a11y:` says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum A11y {
    /// Left out of what it is told, with everything under it: still drawn, and still answering the pointer.
    Hidden,
    /// Left out with everything under it for as long as it goes by no name: artwork that only decorates unless whoever places it names it.
    Decorative,
}

/// The annotations every widget with a layout node takes. See the module docs.
///
/// Prefixed because a widget may well have a `label` of its own that means something else — the text a button draws — and a method of that name here would silently lose to it. `lang` is not: the language a box is written in is one thing on every widget, and `lang:` spells it in `.rsx` too.
pub trait Accessible: LayoutItem + Sized {
    /// The name assistive technology reads for this box. Re-read when what `label` reads changes, so a translated name follows the locale.
    ///
    /// On a box with no role of its own, the name replaces what the box draws ([`Role::name_replaces_content`]): a counter showing "3" and named "3 unread comments" is read as its name alone, while a control inside the box keeps its own name and stays reachable. A box with a role, such as a dialog or a list, holds what it draws under the name. A drawing, such as a canvas, an svg or a path, is one picture under the name, the words it paints included.
    ///
    /// `None` and an empty name are no name: the box goes by what it draws, as if it had been given none. A control named `""` would otherwise be announced as nothing at all.
    fn a11y_label<W: IntoWords>(self, label: impl Fn() -> W + 'static) -> Self {
        label_follows(self.layout_node(), label);
        self
    }

    /// What a reader calls the kind of box this is, in place of the word its role carries, for a box whose role says too little of it: a region heard as a carousel, a group heard as one of its slides. Re-read when what `described` reads changes, so the word follows the locale; `None` and an empty one leave the role's own word. It says what kind of box this is and nothing of its name, which a role description never replaces.
    fn role_description<W: IntoWords>(self, described: impl Fn() -> W + 'static) -> Self {
        follow(self.layout_node(), move |annotation| {
            annotation.role_description = described()
                .into_words()
                .filter(|described| !described.is_empty());
        });
        self
    }

    /// Makes this box, a live region holding nothing else ([`Role::live`]), say what `said` reads: its name is the words, and every target announces it each time the words are [said](Announcement::say), the words said last included. `None` says nothing.
    fn announces<A: Into<Option<Announcement>>>(self, said: impl Fn() -> A + 'static) -> Self {
        follow(self.layout_node(), move |annotation| {
            let said: Announcement = said().into().unwrap_or_default();
            annotation.label = Some(said.words).filter(|words| !words.is_empty());
            annotation.utterance = said.utterance;
        });
        self
    }

    /// Keeps what changes inside this box from being announced while `silences` reads true, though it is in a live region ([`Role::live`]): an answer still being written in a log, which a reader would otherwise hear piece by piece. What it holds is still read where it stands. It only silences: a box that announces is one whose role does, and one inside this box still speaks.
    fn silent(self, silences: impl Fn() -> bool + 'static) -> Self {
        follow(self.layout_node(), move |annotation| {
            annotation.silent = silences();
        });
        self
    }

    /// What this box is, said from outside the widget that made it: a region, an article, a heading, a live region, an item of the list around it, or a plain group ([`Role::is_annotatable`]).
    ///
    /// Taken only by a box that is no more than a group or a region and that the keyboard does not reach ([`Role::annotated`]): a control, a list or anything else the widget made it keeps that role on every target, since what a box is decides how it is reached and what pressing it does.
    fn a11y_role(self, role: impl IntoReactive<Role>) -> Self {
        let role = role.into_source().keep();
        follow(self.layout_node(), move |annotation| {
            let role = role();
            debug_assert!(
                role.is_annotatable(),
                "`{}` is not a role that can be said from outside a widget",
                role.as_str()
            );
            annotation.role = Some(role);
        });
        self
    }

    /// The language this box and everything under it is written in. Nearer boxes win, so a quotation inside a paragraph says only its own, and `None` says none of its own.
    fn lang<L: Into<Option<LocaleTag>>>(self, lang: impl Fn() -> L + 'static) -> Self {
        follow(self.layout_node(), move |annotation| {
            annotation.lang = lang().into();
        });
        self
    }

    /// The direction this box and everything under it is laid out and read in, in place of the surface's: code, a number or a phone field reads left to right inside a right-to-left page. Nearer boxes win, and its rows, logical edges, arrow keys and what a reader is told all follow it.
    ///
    /// `None` says none of its own, so a widget that reads in a direction only for some of what it is handed, a field of an address among fields of words, passes its own along. A reading of either is followed as it changes.
    fn dir(self, direction: impl IntoDirection) -> Self {
        let node = self.layout_node();
        let direction = direction.into_direction().settled();
        if matches!(direction, ReactiveSource::Constant(None)) {
            return self;
        }
        let annotation = slot(node);
        let turn = move |direction: Option<Direction>| {
            if annotation.peek().direction == direction {
                return;
            }
            annotation.update(|annotation| annotation.direction = direction);
            layout_reactive::set_own_direction(node, direction);
        };
        match direction {
            ReactiveSource::Constant(direction) => turn(direction),
            ReactiveSource::Reading(direction) => {
                reactive_core::effect(move || turn(direction.get()))
            }
        }
        reactive_core::on_cleanup(move || layout_reactive::set_own_direction(node, None));
        self
    }

    /// Reads each text under this box in the direction its own first strong letter is written in ([`Direction::of_text`]), as a document's `dir="auto"` reads a field, and a text with no such letter in the direction around it: a Latin `https://` beside a field stays left to right on a right-to-left page, and an Arabic word right to left on a left-to-right one. The box's rows, logical edges and arrow keys keep the direction around it, and a box under it saying [`dir`](Self::dir) wins there.
    fn dir_auto(self) -> Self {
        slot(self.layout_node()).update(|annotation| annotation.direction_from_text = true);
        self
    }

    /// Makes this box, while `lands` reads true as the keyboard is handed in, where the keyboard lands when a layer around it hands it in as it opens, a dialog, a drawer or a popover, over where that layer would start it: on the box itself where it [takes focus](crate::StyledContainer::takes_focus), and otherwise on its first stop, or where the box starts the keyboard itself, as a date picker does on its day. A box so marked inside another wins over it, and the first in reading order among the rest; on a page no layer hands the keyboard in, so it stays where it is. See [`focus::pass_to_first_in`](crate::focus::pass_to_first_in).
    fn autofocus(self, lands: impl Fn() -> bool + 'static) -> Self {
        let node = self.layout_node();
        crate::focus::mark_autofocus(node, lands);
        let home = crate::surface_context::HomeSurface::here();
        reactive_core::on_cleanup(move || {
            home.with_entered(|| crate::focus::unmark_autofocus(node));
        });
        self
    }

    /// Makes this box where the keyboard starts when a region around it hands the keyboard in, as a dialog does as it opens, where no box inside the region is marked with [`autofocus`](Self::autofocus): its first control is taken over the ones before it, the first such box in reading order that holds one winning. Where such boxes hold none, the keyboard goes to the first box inside the region that [takes focus](crate::StyledContainer::takes_focus), and where no box is so marked to the region's first control; to the other of the two where the first is not there. For a dialog whose Close comes first in reading order and is not where an answer starts.
    fn autofocus_fallback(self) -> Self {
        let node = self.layout_node();
        crate::focus::mark_start(node);
        let home = crate::surface_context::HomeSurface::here();
        reactive_core::on_cleanup(move || {
            home.with_entered(|| crate::focus::unmark_start(node));
        });
        self
    }

    /// Takes this box and everything under it out of what assistive technology is told. It is still drawn and still answers the pointer.
    fn a11y_hidden(self) -> Self {
        follow(self.layout_node(), |annotation| annotation.hidden = true);
        self
    }

    /// How assistive technology treats this box, followed as `treated` reads, `None` telling a reader of it: what only repeats the control around it is [`A11y::Hidden`] until it holds a control of its own, as a row's label a field takes the place of.
    fn a11y(self, treated: impl Fn() -> Option<A11y> + 'static) -> Self {
        let decorated = std::cell::Cell::new(false);
        follow(self.layout_node(), move |annotation| {
            let treated = treated();
            annotation.hidden = treated == Some(A11y::Hidden);
            let decorates = treated == Some(A11y::Decorative);
            if decorated.replace(decorates) || decorates {
                annotation.decorative = decorates;
            }
        });
        self
    }

    /// Says this box and everything under it is color content, such as a swatch or the area a color is picked on: a document keeps its colors when the reader forces their own, where every other box takes theirs.
    fn color_content(self) -> Self {
        follow(self.layout_node(), |annotation| {
            annotation.forced_colors = renderer_core::ForcedColors::Keep
        });
        self
    }

    /// Takes this box and everything under it out of what assistive technology is told for as long as it goes by no name, for artwork that only decorates unless whoever places it names it with [`Self::a11y_label`], called before or after this.
    fn a11y_decorative(self) -> Self {
        follow(self.layout_node(), |annotation| {
            annotation.decorative = true
        });
        self
    }
}

impl<T: LayoutItem> Accessible for T {}

#[cfg(test)]
#[path = "annotation.test.rs"]
mod tests;
