//! One page written ahead, fitted to whoever opens it before the app has run.
//!
//! A page is written for one reader, and what every other one would be shown is written too and compared with it, element by element. What differs in how an element looks goes into the page as rules over its inline styles, each under the [`Condition`]s the reader it is for meets. What no rule can say, such as other words or an element the page lacks, comes back as a [`Misfit`].
//!
//! The rules are for the time before the app runs. The first frame drawn over the page says everything itself, so it takes them away: see [`READERS_ID`].

use std::collections::BTreeMap;

use platform_core::ColorScheme;
use platform_core::primary_scroll::DOCUMENT_SCROLL_ATTRIBUTE;
use rustc_hash::FxHashMap;

use crate::document::{
    ARRIVAL_ID, AUDIT_ATTRIBUTE, HOST_ATTRIBUTE, ID_ATTRIBUTE, SPOKEN_ATTRIBUTE,
};
use crate::read::{Element, Node, declarations, read};

/// The `id` of the `<style>` that fits a page to whoever opens it.
pub(crate) const READERS_ID: &str = "telar-readers";

/// Who a page is shown to, as far as a browser can tell before the app runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reader {
    /// The color scheme they prefer.
    pub scheme: ColorScheme,
    /// How wide their surface is, in CSS pixels.
    pub width: u32,
}

/// What a browser can be asked about a reader by a stylesheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Condition {
    Prefers(ColorScheme),
    NarrowerThan(u32),
    AtLeast(u32),
}

impl Condition {
    fn is_met_by(self, reader: &Reader) -> bool {
        match self {
            Self::Prefers(scheme) => reader.scheme == scheme,
            Self::NarrowerThan(width) => reader.width < width,
            Self::AtLeast(width) => reader.width >= width,
        }
    }

    fn query(self) -> String {
        match self {
            Self::Prefers(scheme) => format!("(prefers-color-scheme:{})", scheme.as_str()),
            Self::NarrowerThan(width) => format!("(width<{width}px)"),
            Self::AtLeast(width) => format!("(width>={width}px)"),
        }
    }
}

/// A page as it is written for one reader.
#[derive(Clone, Copy, Debug)]
pub struct Written<'a> {
    /// The attributes of the element the app fills, as they are written inside its start tag.
    pub host_attributes: &'a str,
    /// What [`Prerendered::head`](crate::Prerendered::head) says.
    pub head: &'a str,
    /// The content of the element the app fills.
    pub markup: &'a str,
}

/// How far one page serves every reader it was written for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fitted {
    /// The `<style>` that fits the page to each, which goes ahead of every other of the page's. Empty where nobody is shown anything else.
    pub stylesheet: String,
    /// What the page shows a reader that is not theirs until the app runs, in the order of the page.
    pub misfits: Vec<Misfit>,
}

/// Something of a page that stays another reader's until the app runs.
#[derive(Clone, Debug, PartialEq)]
pub struct Misfit {
    /// The element, by its tag and what it says.
    pub element: String,
    /// What is not theirs about it.
    pub lack: Lack,
    /// Who it is so for.
    pub readers: Vec<Reader>,
}

/// What a stylesheet cannot make of an element.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lack {
    /// It is not in the page at all.
    Missing,
    /// It is in the page, and others stand in its place for the reader.
    Replaced,
    /// It stands elsewhere among the elements beside it.
    Moved,
    /// It says other words.
    Words,
    /// Its drawing has shapes a stylesheet cannot redraw.
    Drawing,
    /// It has another value of this attribute.
    Attribute(String),
}

/// Fits `page`, written for `own`, to each of `others` as the page was written for them.
pub fn fit_to_readers(page: Written, own: Reader, others: &[(Reader, Written)]) -> Fitted {
    let mut others: Vec<&(Reader, Written)> = others.iter().collect();
    // Every rule that holds for a reader is known before they are compared, so only what those leave different is written for them.
    others.sort_by_key(|(reader, _)| {
        (
            reader.scheme != own.scheme,
            reader.width > own.width,
            reader.width.abs_diff(own.width),
        )
    });
    let widths: Vec<u32> = others
        .iter()
        .map(|(reader, _)| reader.width)
        .chain([own.width])
        .collect();
    let page = Parts::of(page);
    let mut fitting = Fitting::default();
    for (reader, written) in others {
        let conditions = conditions(reader, &own, &widths);
        if !conditions.is_empty() {
            fitting.begin(*reader, conditions);
            fitting.page(&page, &Parts::of(*written));
        }
    }
    Fitted {
        stylesheet: fitting.stylesheet(),
        misfits: fitting.misfits,
    }
}

/// What tells `reader` from `own`, whom the page is written for. A width the page was written at serves from there up to the next, so nothing sized by the surface is ever wider than it.
fn conditions(reader: &Reader, own: &Reader, widths: &[u32]) -> Vec<Condition> {
    let scheme = (reader.scheme != own.scheme).then_some(Condition::Prefers(reader.scheme));
    let width = match reader.width.cmp(&own.width) {
        std::cmp::Ordering::Equal => None,
        std::cmp::Ordering::Greater => Some(Condition::AtLeast(reader.width)),
        std::cmp::Ordering::Less => {
            let wider = widths.iter().filter(|width| **width > reader.width);
            wider.min().map(|next| Condition::NarrowerThan(*next))
        }
    };
    scheme.into_iter().chain(width).collect()
}

/// A page taken apart into what is compared.
struct Parts {
    /// What the page says of the document's root.
    root: Element,
    host: Element,
}

impl Parts {
    fn of(written: Written) -> Self {
        let mut host = read(&format!("<div{}>", written.host_attributes))
            .holds
            .pop()
            .and_then(|node| match node {
                Node::Element(host) => Some(host),
                Node::Text(_) => None,
            })
            .unwrap_or_default();
        host.holds = read(written.markup).holds;
        let arrival = read(written.head)
            .children()
            .find(|style| style.attribute("id") == Some(ARRIVAL_ID))
            .map(Element::text);
        let style = arrival
            .as_deref()
            .and_then(|rule| rule.strip_prefix(":root{")?.strip_suffix('}'))
            .unwrap_or_default();
        Self {
            root: Element {
                tag: "html".to_string(),
                attributes: vec![("style".to_string(), style.to_string())],
                holds: Vec::new(),
            },
            host,
        }
    }
}

type Declarations = Vec<(String, String)>;

/// What an element declares, by what each declaration is compared with: itself, or the shorthand that would undo it.
type Look = BTreeMap<String, Declarations>;

/// One thing about one element that the page says otherwise for some readers.
struct Rule {
    block: usize,
    key: String,
    declared: Declarations,
    /// The properties taken off the element, which it declares for those the rule is not for.
    dropped: Vec<String>,
}

/// The rules for the readers who meet every one of `conditions`.
struct Block {
    conditions: Vec<Condition>,
    reader: Reader,
    /// The selectors a rule was written for, in the order of the page.
    order: Vec<String>,
}

#[derive(Default)]
struct Fitting {
    blocks: Vec<Block>,
    rules: FxHashMap<String, Vec<Rule>>,
    misfits: Vec<Misfit>,
}

/// An element by where it is: the nearest box around it, and the way down from there.
#[derive(Clone)]
struct Place {
    selector: String,
    /// The nearest box at or around it, as a person would know it.
    named: String,
}

impl Place {
    fn of_box(key: &str, element: &Element) -> Self {
        Self {
            selector: format!("[{ID_ATTRIBUTE}=\"{key}\"]"),
            named: name_of(element),
        }
    }

    fn inside(&self, index: usize) -> Self {
        Self {
            selector: format!("{}>:nth-child({})", self.selector, index + 1),
            named: self.named.clone(),
        }
    }
}

/// An element as a person looking for it would know it: its tag, and the name it is read by or the first of its words.
fn name_of(element: &Element) -> String {
    const LIMIT: usize = 40;
    let spoken = element
        .children()
        .find(|child| child.attribute(SPOKEN_ATTRIBUTE).is_some())
        .map(Element::text);
    let words = element
        .attribute("aria-label")
        .or(element.attribute("alt").filter(|alt| !alt.is_empty()))
        .map(str::to_string)
        .or(spoken)
        .unwrap_or_else(|| element.text());
    let words: Vec<&str> = words.split_whitespace().collect();
    let words = words.join(" ");
    let shown = match words.char_indices().nth(LIMIT) {
        Some((end, _)) => format!("{}…", &words[..end]),
        None => words,
    };
    match shown.is_empty() {
        true => format!("<{}>", element.tag),
        false => format!("<{}> \"{shown}\"", element.tag),
    }
}

impl Fitting {
    fn begin(&mut self, reader: Reader, conditions: Vec<Condition>) {
        self.blocks.push(Block {
            conditions,
            reader,
            order: Vec::new(),
        });
    }

    fn reader(&self) -> Option<Reader> {
        self.blocks.last().map(|block| block.reader)
    }

    fn page(&mut self, own: &Parts, theirs: &Parts) {
        let root = Place {
            selector: ":root".to_string(),
            named: "the document".to_string(),
        };
        self.restyle(&root, look_of(&own.root), look_of(&theirs.root));
        let host = Place {
            selector: format!("[{HOST_ATTRIBUTE}]"),
            named: "the page".to_string(),
        };
        let (mut before, mut after) = (look_of(&own.host), look_of(&theirs.host));
        let scrolls = |host: &Element| host.attribute(DOCUMENT_SCROLL_ATTRIBUTE).is_some();
        if scrolls(&own.host) != scrolls(&theirs.host) {
            self.lacks(
                &host.named,
                Lack::Attribute(DOCUMENT_SCROLL_ATTRIBUTE.to_string()),
            );
            let is_color = |key: &String, _: &mut Declarations| key.contains("color");
            before.retain(is_color);
            after.retain(is_color);
        }
        self.restyle(&host, before, after);
        self.holds(&own.host, &theirs.host, &host);
    }

    fn lacks(&mut self, element: &str, lack: Lack) {
        let Some(reader) = self.reader() else {
            return;
        };
        let known = self
            .misfits
            .iter_mut()
            .find(|misfit| misfit.element == element && misfit.lack == lack);
        match known {
            Some(misfit) if misfit.readers.contains(&reader) => {}
            Some(misfit) => misfit.readers.push(reader),
            None => self.misfits.push(Misfit {
                element: element.to_string(),
                lack,
                readers: vec![reader],
            }),
        }
    }

    /// Compares an element of the page with the one standing for it in the reader's.
    fn element(&mut self, own: &Element, theirs: &Element, place: &Place) {
        self.restyle(place, look_of(own), look_of(theirs));
        for name in differing_attributes(own, theirs) {
            if !is_moot(name) {
                self.lacks(&place.named, Lack::Attribute(name.to_string()));
            }
        }
        if own.tag == "svg" {
            self.drawing(own, theirs, place);
            return;
        }
        if own.own_text() != theirs.own_text() {
            self.lacks(&place.named, Lack::Words);
        }
        self.holds(own, theirs, place);
    }

    /// Compares what two elements hold: a box with the box of its name or the one the app built again in its place, and anything else with what stands in the same place among the rest.
    fn holds(&mut self, own: &Element, theirs: &Element, place: &Place) {
        let mut others: Vec<&Element> = theirs.children().filter(|e| key_of(e).is_none()).collect();
        others.reverse();
        let mut boxes: Vec<(&str, &Element)> = theirs
            .children()
            .filter_map(|element| Some((key_of(element)?, element)))
            .collect();
        let mut gone = Vec::new();
        let mut last_seen = 0;
        for (index, element) in own.children().enumerate() {
            let (place, match_) = match key_of(element) {
                Some(key) => {
                    let found = theirs
                        .children()
                        .position(|other| key_of(other) == Some(key) && other.tag == element.tag);
                    let place = Place::of_box(key, element);
                    if let Some(at) = found {
                        if at < last_seen {
                            self.lacks(&place.named, Lack::Moved);
                        }
                        last_seen = last_seen.max(at);
                    }
                    let found = boxes
                        .iter()
                        .position(|(other, held)| *other == key && held.tag == element.tag)
                        .or_else(|| {
                            boxes.iter().position(|(other, held)| {
                                !is_held(own, other) && is_built_again(element, held)
                            })
                        })
                        .map(|at| boxes.remove(at).1);
                    (place, found)
                }
                None => {
                    let found = others.pop_if(|other| other.tag == element.tag);
                    (place.inside(index), found)
                }
            };
            match match_ {
                Some(theirs) => self.element(element, theirs, &place),
                None => gone.push((element, place)),
            }
        }
        // Paint that says nothing, such as the thumb of a scrollbar, comes and goes with the app.
        let words = others.into_iter().rev().filter(|e| !e.text().is_empty());
        let missing: Vec<&Element> = boxes.into_iter().map(|(_, e)| e).chain(words).collect();
        for element in &missing {
            self.lacks(&name_of(element), Lack::Missing);
        }
        for (element, place) in gone {
            // Taken off the page with nothing in its place, it could leave a reader without their way around it.
            match missing.is_empty() {
                true => self.hide(&place, element),
                false => self.lacks(&name_of(element), Lack::Replaced),
            }
        }
    }

    fn hide(&mut self, place: &Place, element: &Element) {
        let mut after = self.look_now(&place.selector, look_of(element));
        let hidden = vec![("display".to_string(), "none".to_string())];
        after.insert("display".to_string(), hidden);
        self.restyle(place, look_of(element), after);
    }

    /// Compares what two drawings hold. One with anything a stylesheet cannot say keeps its shapes whole and takes only their colors, since shapes moved without the ones beside them would draw neither picture.
    fn drawing(&mut self, own: &Element, theirs: &Element, place: &Place) {
        let mut shapes = Shapes::default();
        shapes.compare(own, theirs, place);
        if !shapes.is_sayable {
            self.lacks(&place.named, Lack::Drawing);
        }
        for (place, mut before, mut after) in shapes.found {
            if !shapes.is_sayable {
                let is_paint = |key: &String, _: &mut Declarations| is_paint(key);
                before.retain(is_paint);
                after.retain(is_paint);
            }
            self.restyle(&place, before, after);
        }
    }

    /// How an element that looks as `own` in the page does for the reader by the rules already written.
    fn look_now(&self, selector: &str, own: Look) -> Look {
        let Some(reader) = self.reader() else {
            return own;
        };
        let mut look = own;
        for rule in self.rules.get(selector).into_iter().flatten() {
            let conditions = &self.blocks[rule.block].conditions;
            if conditions.iter().all(|at| at.is_met_by(&reader)) {
                match rule.declared.is_empty() {
                    true => look.remove(&rule.key),
                    false => look.insert(rule.key.clone(), rule.declared.clone()),
                };
            }
        }
        look
    }

    /// Writes what it takes for an element that looks as `own` in the page to look as `wanted` for the reader.
    fn restyle(&mut self, place: &Place, own: Look, wanted: Look) {
        let Some(block) = self.blocks.len().checked_sub(1) else {
            return;
        };
        let now = self.look_now(&place.selector, own);
        let keys: std::collections::BTreeSet<&String> = now.keys().chain(wanted.keys()).collect();
        let mut rules = Vec::new();
        for key in keys {
            let (before, after) = (now.get(key), wanted.get(key));
            if before == after {
                continue;
            }
            let declared = after.cloned().unwrap_or_default();
            let dropped = before.into_iter().flatten().map(|(property, _)| property);
            rules.push(Rule {
                block,
                key: key.clone(),
                dropped: dropped
                    .filter(|property| !declared.iter().any(|(said, _)| said == *property))
                    .cloned()
                    .collect(),
                declared,
            });
        }
        if rules.is_empty() {
            return;
        }
        self.blocks[block].order.push(place.selector.clone());
        self.rules
            .entry(place.selector.clone())
            .or_default()
            .extend(rules);
    }

    fn stylesheet(&self) -> String {
        let mut sheet = String::new();
        for (index, block) in self.blocks.iter().enumerate() {
            let mut order: Vec<String> = Vec::new();
            let mut selectors: FxHashMap<String, Vec<&str>> = FxHashMap::default();
            for selector in &block.order {
                let said = self.said(index, selector);
                let all = selectors.entry(said.clone()).or_default();
                if all.is_empty() {
                    order.push(said);
                }
                all.push(selector);
            }
            if order.is_empty() {
                continue;
            }
            let queries: Vec<String> = block.conditions.iter().map(|at| at.query()).collect();
            sheet.push_str(&format!("@media {}{{", queries.join(" and ")));
            for said in order {
                sheet.push_str(&format!("{}{{{said}}}", selectors[&said].join(",")));
            }
            sheet.push('}');
        }
        match sheet.is_empty() {
            true => String::new(),
            // An end tag inside an address would end the stylesheet; escaped, CSS reads the same address.
            false => format!(
                "<style id=\"{READERS_ID}\">{}</style>",
                sheet.replace("</", "<\\/")
            ),
        }
    }

    /// The declarations block `block` holds for `selector`. What is taken off goes first: a shorthand among it would undo what follows.
    fn said(&self, block: usize, selector: &str) -> String {
        let rules = || {
            self.rules[selector]
                .iter()
                .filter(|rule| rule.block == block)
        };
        let dropped = rules()
            .flat_map(|rule| &rule.dropped)
            .map(|property| (property.as_str(), unstyled(property)));
        let declared = rules()
            .flat_map(|rule| &rule.declared)
            .map(|(property, value)| (property.as_str(), value.as_str()));
        let said: Vec<String> = dropped
            .chain(declared)
            .map(|(property, value)| format!("{property}:{value}!important"))
            .collect();
        said.join(";")
    }
}

/// The shapes of a drawing beside those a reader is shown.
struct Shapes {
    found: Vec<(Place, Look, Look)>,
    is_sayable: bool,
}

impl Default for Shapes {
    fn default() -> Self {
        Self {
            found: Vec::new(),
            is_sayable: true,
        }
    }
}

impl Shapes {
    fn compare(&mut self, own: &Element, theirs: &Element, place: &Place) {
        let pairs: Vec<_> = own.children().zip(theirs.children()).collect();
        self.is_sayable &= own.children().count() == theirs.children().count()
            && own.own_text() == theirs.own_text();
        for (index, (own, theirs)) in pairs.into_iter().enumerate() {
            if own.tag != theirs.tag {
                self.is_sayable = false;
                continue;
            }
            let place = place.inside(index);
            self.is_sayable &= differing_attributes(own, theirs)
                .all(|name| name == "style" || presentation(&own.tag, name, "").is_some());
            self.found
                .push((place.clone(), shape_look(own), shape_look(theirs)));
            self.compare(own, theirs, &place);
        }
    }
}

/// Whether `element` holds the box `key` names.
fn is_held(element: &Element, key: &str) -> bool {
    element.children().any(|held| key_of(held) == Some(key))
}

/// Whether `theirs` is `own` under other names, as a part the app builds again for a reader is: the same in everything but how it looks.
fn is_built_again(own: &Element, theirs: &Element) -> bool {
    own.tag == theirs.tag
        && differing_attributes(own, theirs).all(is_moot)
        && (own.tag == "svg"
            || own.own_text() == theirs.own_text()
                && own.children().count() == theirs.children().count()
                && own
                    .children()
                    .zip(theirs.children())
                    .all(|(own, theirs)| is_built_again(own, theirs)))
}

fn key_of(element: &Element) -> Option<&str> {
    element.attribute(ID_ATTRIBUTE)
}

/// The attributes two elements do not agree on.
fn differing_attributes<'a>(
    own: &'a Element,
    theirs: &'a Element,
) -> impl Iterator<Item = &'a str> {
    let added = theirs
        .attributes
        .iter()
        .filter(|(name, _)| own.attribute(name).is_none());
    own.attributes
        .iter()
        .chain(added)
        .map(|(name, _)| name.as_str())
        .filter(|name| own.attribute(name) != theirs.attribute(name))
}

/// Whether a reader is as well served by the page's own value of an attribute: the style, which rules fit, what only the running app reads, and the width a picture is chosen for, which decides how sharp it is.
fn is_moot(attribute: &str) -> bool {
    matches!(attribute, "style" | "sizes" | AUDIT_ATTRIBUTE) || attribute.starts_with("data-telar-")
}

fn look_of(element: &Element) -> Look {
    gathered(declarations(element.attribute("style").unwrap_or_default()))
}

/// The look of a shape: its style over what its attributes say of how it is drawn.
fn shape_look(shape: &Element) -> Look {
    let mut declared: Declarations = shape
        .attributes
        .iter()
        .filter_map(|(name, value)| Some((name.clone(), presentation(&shape.tag, name, value)?)))
        .collect();
    declared.extend(declarations(shape.attribute("style").unwrap_or_default()));
    gathered(declared)
}

fn gathered(declared: Declarations) -> Look {
    let mut look = Look::new();
    for (property, value) in declared {
        look.entry(compared_as(&property).to_string())
            .or_default()
            .push((property, value));
    }
    look
}

/// What a property is compared under: the shorthand that sets it, where a page writes both.
fn compared_as(property: &str) -> &str {
    let plain = property.strip_prefix("-webkit-").unwrap_or(property);
    match plain {
        "border-radius" => property,
        _ if plain.starts_with("background") => "background",
        _ if plain.starts_with("border") => "border",
        _ if plain.starts_with("outline") => "outline",
        _ => property,
    }
}

/// What an element has of `property` once its own declaration is set aside: what [`RESET`](crate::document::RESET) gives it, and the browser where that says nothing.
fn unstyled(property: &str) -> &'static str {
    let is_of = |names: &[&str]| names.iter().any(|name| property.starts_with(name));
    match property {
        "box-sizing" => "border-box",
        "color-scheme" => "light dark",
        "color" | "text-align" | "line-height" => "inherit",
        _ if is_of(&["font"]) => "inherit",
        "margin" | "padding" => "initial",
        _ if is_of(&["background", "border", "outline", "text-decoration"]) => "initial",
        _ => "revert",
    }
}

/// The value a stylesheet gives the property an attribute of a shape sets, or `None` for one it has no property for.
fn presentation(tag: &str, attribute: &str, value: &str) -> Option<String> {
    match (tag, attribute) {
        ("rect" | "svg" | "image" | "foreignObject", "x" | "y" | "width" | "height")
        | ("rect", "rx") => Some(format!("{value}px")),
        ("path", "d") => Some(format!("path(\"{value}\")")),
        (_, "transform") => Some(moved(value)),
        (_, "clip-path" | "mask" | "filter") => Some(value.to_string()),
        (_, name) if is_paint(name) || is_line(name) => Some(value.to_string()),
        _ => None,
    }
}

/// Whether a property says what a shape is colored with, which looks right whatever its outline.
fn is_paint(property: &str) -> bool {
    matches!(
        property,
        "fill" | "stroke" | "color" | "opacity" | "flood-color" | "stop-color" | "background"
    )
}

fn is_line(property: &str) -> bool {
    matches!(
        property,
        "stroke-width"
            | "stroke-linecap"
            | "stroke-linejoin"
            | "stroke-dasharray"
            | "stroke-dashoffset"
            | "fill-rule"
    )
}

/// A `transform` attribute as the property takes it: a distance has a unit there.
fn moved(transform: &str) -> String {
    let distances = transform
        .strip_prefix("translate(")
        .and_then(|rest| rest.strip_suffix(')')?.split_once(','));
    match distances {
        Some((x, y)) => format!("translate({}px,{}px)", x.trim(), y.trim()),
        None => transform.to_string(),
    }
}

/// Takes the page's rules for its readers away: what is drawn from now on is the reader's own, and a rule left would be over it.
#[cfg(target_arch = "wasm32")]
pub fn leave_readers_rules() {
    let sheet = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id(READERS_ID));
    if let Some(sheet) = sheet {
        sheet.remove();
    }
}

#[cfg(test)]
#[path = "readers.test.rs"]
mod tests;
