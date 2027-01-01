//! Markup this crate wrote, read back as the elements it says: what two pages are compared by.
//!
//! It reads what [`html`](crate::html) writes and no more: every element closed but a picture's, every attribute in double quotes.

/// One thing an element holds.
#[derive(Debug, PartialEq)]
pub(crate) enum Node {
    Element(Element),
    Text(String),
}

#[derive(Debug, Default, PartialEq)]
pub(crate) struct Element {
    pub tag: String,
    pub attributes: Vec<(String, String)>,
    pub holds: Vec<Node>,
}

impl Element {
    pub(crate) fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(written, _)| written == name)
            .map(|(_, value)| value.as_str())
    }

    /// The elements right inside it, in order.
    pub(crate) fn children(&self) -> impl Iterator<Item = &Element> {
        self.holds.iter().filter_map(|node| match node {
            Node::Element(element) => Some(element),
            Node::Text(_) => None,
        })
    }

    /// The text right inside it, outside every element it holds.
    pub(crate) fn own_text(&self) -> String {
        let texts = self.holds.iter().filter_map(|node| match node {
            Node::Text(text) => Some(text.as_str()),
            Node::Element(_) => None,
        });
        texts.collect()
    }

    /// The text anywhere inside it.
    pub(crate) fn text(&self) -> String {
        let texts = self.holds.iter().map(|node| match node {
            Node::Text(text) => text.clone(),
            Node::Element(element) => element.text(),
        });
        texts.collect()
    }
}

/// An element holding what `markup` says.
pub(crate) fn read(markup: &str) -> Element {
    let mut open = vec![Element::default()];
    let mut rest = markup;
    while !rest.is_empty() {
        let Some(tag) = rest.strip_prefix('<') else {
            let end = rest.find('<').unwrap_or(rest.len());
            put(&mut open, Node::Text(unescape(&rest[..end])));
            rest = &rest[end..];
            continue;
        };
        if let Some(closing) = tag.strip_prefix('/') {
            close(&mut open);
            rest = closing.split_once('>').map_or("", |(_, rest)| rest);
            continue;
        }
        let (element, is_whole, after) = start_tag(tag);
        rest = after;
        match is_whole || element.tag == "img" {
            true => put(&mut open, Node::Element(element)),
            false => open.push(element),
        }
    }
    while open.len() > 1 {
        close(&mut open);
    }
    open.pop().unwrap_or_default()
}

fn put(open: &mut [Element], node: Node) {
    if let Some(around) = open.last_mut() {
        around.holds.push(node);
    }
}

fn close(open: &mut Vec<Element>) {
    if open.len() > 1
        && let Some(element) = open.pop()
    {
        put(open, Node::Element(element));
    }
}

/// The element whose start tag `text` goes on with, whether it ends there, and what follows it.
fn start_tag(text: &str) -> (Element, bool, &str) {
    let end = text.find([' ', '>', '/']).unwrap_or(text.len());
    let mut element = Element {
        tag: text[..end].to_string(),
        ..Element::default()
    };
    let mut rest = text[end..].trim_start();
    while let Some((name, value)) = rest
        .split_once("=\"")
        .filter(|(name, _)| !name.contains(['>', '/']))
    {
        let (value, after) = value.split_once('"').unwrap_or((value, ""));
        element.attributes.push((name.to_string(), unescape(value)));
        rest = after.trim_start();
    }
    let (tail, after) = rest.split_once('>').unwrap_or((rest, ""));
    (element, tail.ends_with('/'), after)
}

/// What [`escape_html`](crate::markup::escape_html) wrote, as it was.
fn unescape(text: &str) -> String {
    const ESCAPED: [(&str, char); 6] = [
        ("&amp;", '&'),
        ("&lt;", '<'),
        ("&gt;", '>'),
        ("&quot;", '"'),
        ("&#39;", '\''),
        ("&#13;", '\r'),
    ];
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let (length, character) = ESCAPED
            .iter()
            .find(|(escaped, _)| rest.starts_with(escaped))
            .map_or((1, '&'), |(escaped, character)| (escaped.len(), *character));
        out.push(character);
        rest = &rest[length..];
    }
    out.push_str(rest);
    out
}

/// The declarations of a `style` attribute, in order. A `;` inside quotes or parentheses, as an address carries one, ends none.
pub(crate) fn declarations(style: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let (mut start, mut depth, mut quote) = (0, 0usize, None);
    for (at, c) in style.char_indices() {
        match (quote, c) {
            (Some(open), c) if c == open => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '(') => depth += 1,
            (None, ')') => depth = depth.saturating_sub(1),
            (None, ';') if depth == 0 => {
                found.extend(declaration(&style[start..at]));
                start = at + 1;
            }
            (None, _) => {}
        }
    }
    found.extend(declaration(&style[start..]));
    found
}

fn declaration(text: &str) -> Option<(String, String)> {
    let (property, value) = text.split_once(':')?;
    Some((property.trim().to_string(), value.trim().to_string()))
}

#[cfg(test)]
#[path = "read.test.rs"]
mod tests;
