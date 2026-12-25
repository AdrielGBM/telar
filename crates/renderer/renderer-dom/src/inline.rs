//! What an element that holds text holds: the inline elements and the text a paragraph is written as, whether into markup ahead of time or into the live document, where only what changed is touched.

use std::borrow::Cow;

use crate::box_key::BoxKey;
use crate::document::SPOKEN_ATTRIBUTE;
use crate::markup::{attribute, escape_html};
use crate::runs::Run;

/// One thing among what an element holds: a stretch of text, or an inline element around more of them.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Inline {
    Text(String),
    Element(InlineElement),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct InlineElement {
    pub tag: Cow<'static, str>,
    pub attributes: Vec<(Cow<'static, str>, String)>,
    pub holds: Vec<Inline>,
}

impl InlineElement {
    pub(crate) fn new(tag: &'static str) -> Self {
        Self {
            tag: Cow::Borrowed(tag),
            attributes: Vec::new(),
            holds: Vec::new(),
        }
    }

    pub(crate) fn with(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.attributes.push((Cow::Borrowed(name), value.into()));
        self
    }

    pub(crate) fn holding(mut self, holds: Vec<Inline>) -> Self {
        self.holds = holds;
        self
    }

    pub(crate) fn saying(self, text: &str) -> Self {
        let mut holds = Vec::new();
        push_text(&mut holds, text);
        self.holding(holds)
    }
}

/// Adds `text` to `out`, joined to the text before it: a browser reads two stretches side by side back from markup as one, and an empty one as none.
pub(crate) fn push_text(out: &mut Vec<Inline>, text: &str) {
    if text.is_empty() {
        return;
    }
    match out.last_mut() {
        Some(Inline::Text(before)) => before.push_str(text),
        _ => out.push(Inline::Text(text.to_owned())),
    }
}

/// Writes `inlines` as markup.
pub(crate) fn write_markup(out: &mut String, inlines: &[Inline]) {
    for inline in inlines {
        match inline {
            Inline::Text(text) => out.push_str(&escape_html(text)),
            Inline::Element(element) => {
                out.push('<');
                out.push_str(&element.tag);
                for (name, value) in &element.attributes {
                    attribute(out, name, value);
                }
                out.push('>');
                write_markup(out, &element.holds);
                out.push_str("</");
                out.push_str(&element.tag);
                out.push('>');
            }
        }
    }
}

/// What an element holding text says: the name it is read by in place of the text, then the text, cut into runs when it has spans, which a reader skips when it is muted.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Said<'a> {
    pub spoken: Option<&'a str>,
    pub text: &'a str,
    pub runs: Option<&'a [Run]>,
    pub muted: bool,
}

impl<'a> Said<'a> {
    pub(crate) fn plain(text: &'a str, runs: Option<&'a [Run]>) -> Self {
        Self {
            spoken: None,
            text,
            runs,
            muted: false,
        }
    }

    /// The inline elements and text it is written as, in an element of box `owner`.
    pub(crate) fn inlines(&self, owner: BoxKey) -> Vec<Inline> {
        let text = match self.runs {
            Some(runs) => crate::runs::inlines(runs, owner),
            None => {
                let mut text = Vec::new();
                push_text(&mut text, self.text);
                text
            }
        };
        if self.spoken.is_none() && !self.muted {
            return text;
        }
        let spoken = self.spoken.map(|name| {
            InlineElement::new("span")
                .with(SPOKEN_ATTRIBUTE, "")
                .saying(name)
        });
        let shown = match self.muted {
            true => InlineElement::new("span").with("aria-hidden", "true"),
            false => InlineElement::new("span"),
        };
        spoken
            .into_iter()
            .chain([shown.holding(text)])
            .map(Inline::Element)
            .collect()
    }
}

/// [`Said`], kept to tell the next frame's from.
#[derive(Clone, PartialEq)]
pub(crate) struct Shown {
    spoken: Option<String>,
    text: String,
    runs: Option<Vec<Run>>,
    muted: bool,
}

impl Shown {
    pub(crate) fn as_said(&self) -> Said<'_> {
        Said {
            spoken: self.spoken.as_deref(),
            text: &self.text,
            runs: self.runs.as_deref(),
            muted: self.muted,
        }
    }
}

impl From<Said<'_>> for Shown {
    fn from(said: Said<'_>) -> Self {
        Self {
            spoken: said.spoken.map(str::to_owned),
            text: said.text.to_owned(),
            runs: said.runs.map(<[Run]>::to_vec),
            muted: said.muted,
        }
    }
}

/// The stretch in which `now` differs from `was`: where it starts and how long it was, in UTF-16 units, and what stands there now.
fn changed<'a>(was: &str, now: &'a str) -> (u32, u32, &'a str) {
    let before: usize = was
        .chars()
        .zip(now.chars())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum();
    let after: usize = was[before..]
        .chars()
        .rev()
        .zip(now[before..].chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum();
    let units = |text: &str| text.encode_utf16().count() as u32;
    (
        units(&was[..before]),
        units(&was[before..was.len() - after]),
        &now[before..now.len() - after],
    )
}

#[cfg(target_arch = "wasm32")]
mod live {
    use wasm_bindgen::JsCast;

    use super::*;

    /// Brings what `node`, an element of box `owner`, holds in line with `said`, given what it was last told to hold: `None` reads it off the element, which a served page filled or nothing has yet.
    pub(crate) fn bring(
        document: &web_sys::Document,
        node: &web_sys::Element,
        was: Option<&Shown>,
        said: Said,
        owner: BoxKey,
    ) {
        let had = match was {
            Some(was) => was.as_said().inlines(owner),
            None => held_by(node),
        };
        patch(document, node, &had, &said.inlines(owner));
    }

    fn held_by(node: &web_sys::Node) -> Vec<Inline> {
        let children = node.child_nodes();
        (0..children.length())
            .filter_map(|index| children.item(index))
            .map(|child| match child.dyn_ref::<web_sys::Element>() {
                Some(element) => Inline::Element(InlineElement {
                    tag: Cow::Owned(element.local_name()),
                    attributes: attributes_of(element),
                    holds: held_by(&child),
                }),
                None => Inline::Text(child.node_value().unwrap_or_default()),
            })
            .collect()
    }

    fn attributes_of(element: &web_sys::Element) -> Vec<(Cow<'static, str>, String)> {
        let attributes = element.attributes();
        (0..attributes.length())
            .filter_map(|index| attributes.item(index))
            .map(|attribute| (Cow::Owned(attribute.name()), attribute.value()))
            .collect()
    }

    /// Turns what `node` holds from `had` into `wanted`, each thing where it stands: a text keeps its node and only the stretch that changed is replaced in it, an element of the same kind keeps its place, and only one of another kind is made anew. A person's selection is held by the document between two places in its text nodes, so it outlives a change only if those stay and the change says which letters it touched.
    fn patch(
        document: &web_sys::Document,
        node: &web_sys::Node,
        had: &[Inline],
        wanted: &[Inline],
    ) {
        let children = node.child_nodes();
        for (index, want) in wanted.iter().enumerate() {
            let live = children.item(index as u32);
            let kept = match (had.get(index), want, &live) {
                (Some(have), want, Some(_)) if have == want => true,
                (Some(Inline::Text(was)), Inline::Text(now), Some(live)) => rewrite(live, was, now),
                (Some(Inline::Element(have)), Inline::Element(want), Some(live)) => {
                    repurpose(document, live, have, want)
                }
                _ => false,
            };
            if kept {
                continue;
            }
            let Some(made) = create(document, want) else {
                continue;
            };
            let _ = match &live {
                Some(live) => node.replace_child(&made, live),
                None => node.append_child(&made),
            };
        }
        crate::reconcile::truncate(node, wanted.len() as u32);
    }

    /// Makes the text node `live` say `now` instead of `was`, unless something else stands there.
    fn rewrite(live: &web_sys::Node, was: &str, now: &str) -> bool {
        let Some(live) = live.dyn_ref::<web_sys::Text>() else {
            return false;
        };
        // Something besides this reconcile, a page translator say, may have rewritten the node, and offsets into `was` mean nothing there.
        if live.length() != was.encode_utf16().count() as u32 {
            live.set_data(now);
            return true;
        }
        let (at, long, stands) = changed(was, now);
        let written = match (long, at == live.length()) {
            (0, true) => live.append_data(stands),
            _ => live.replace_data(at, long, stands),
        };
        written.is_ok()
    }

    fn repurpose(
        document: &web_sys::Document,
        live: &web_sys::Node,
        have: &InlineElement,
        want: &InlineElement,
    ) -> bool {
        let Some(element) = live.dyn_ref::<web_sys::Element>() else {
            return false;
        };
        if have.tag != want.tag || element.local_name() != want.tag {
            return false;
        }
        for (name, _) in &have.attributes {
            if !want.attributes.iter().any(|(wanted, _)| wanted == name) {
                let _ = element.remove_attribute(name);
            }
        }
        for attribute in &want.attributes {
            if !have.attributes.contains(attribute) {
                let _ = element.set_attribute(&attribute.0, &attribute.1);
            }
        }
        patch(document, live, &have.holds, &want.holds);
        true
    }

    fn create(document: &web_sys::Document, inline: &Inline) -> Option<web_sys::Node> {
        match inline {
            Inline::Text(text) => Some(document.create_text_node(text).into()),
            Inline::Element(want) => {
                let element = document.create_element(&want.tag).ok()?;
                for (name, value) in &want.attributes {
                    let _ = element.set_attribute(name, value);
                }
                for held in want.holds.iter().filter_map(|held| create(document, held)) {
                    let _ = element.append_child(&held);
                }
                Some(element.into())
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) use live::bring;

#[cfg(test)]
#[path = "inline.test.rs"]
mod tests;
