//! The ids a package's `.rsx` gives a component-named asset kind, such as `icon name:"mdi:home"`, collected for the bake.

use std::path::{Path, PathBuf};

use telar_parser::{Element, QuotedText, RsxDocument, Value, ViewNode};
use telar_project::AssetKind;

use crate::macro_ids::collect_macro_ids;

/// What an element says of the strokes of the artwork it draws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StrokeSetting {
    /// The attribute that says it.
    pub attr: String,
    /// The 1-based line of the element.
    pub line: usize,
}

impl StrokeSetting {
    /// The first attribute of `el` that says how strokes are drawn.
    pub(crate) fn of(el: &Element) -> Option<Self> {
        el.attributes
            .iter()
            .find(|attr| matches!(attr.key.as_str(), "stroke_width" | "stroke_in_pixels"))
            .map(|attr| Self {
                attr: attr.key.clone(),
                line: el.line,
            })
    }
}

/// One prop, or one macro call, that names an asset by id.
#[derive(Clone)]
pub struct IdRef {
    /// The kind of asset the prop names.
    pub kind: AssetKind,
    /// The component the id was given to, or for a macro call, the component the macro is named after.
    pub tag: String,
    /// The prop the id was given to, or for a macro call, the prop of the component the macro is named after.
    pub prop: String,
    /// The id, when the prop is written as a literal. `None` for a signal or an expression, which cannot be baked.
    pub literal: Option<String>,
    /// The value as written, for a message about it.
    pub written: String,
    /// The source file the reference is written in.
    pub file: PathBuf,
    /// 1-based.
    pub line: usize,
    /// What the element says of the strokes of its artwork, where it is the kind's own component.
    pub stroke: Option<StrokeSetting>,
}

/// Every prop of `kinds` that `doc`'s view and previews write, and every `tag!("id")` its Rust names one by — in its logic zone, its `[play]` zones and the expressions its view writes — where `tag` is the kind's component. `file` is where `doc` was read from, and `source` its text.
pub fn collect_id_refs(
    doc: &RsxDocument,
    source: &str,
    file: &Path,
    kinds: &[AssetKind],
    out: &mut Vec<IdRef>,
) {
    collect_macro_ids(&doc.logic.source, file, doc.logic.start_line, kinds, out);
    let mut walk = Walk {
        source,
        file,
        kinds,
        out,
    };
    for nodes in doc.views() {
        walk.nodes(nodes);
    }
    for preview in &doc.previews {
        for arg in &preview.args {
            if let Value::Expr(text) = &arg.default {
                walk.rust(text, preview.line);
            }
        }
        walk.nodes(&preview.body);
        if let Some(play) = &preview.play {
            walk.rust(&play.source, play.start_line);
        }
    }
}

struct Walk<'a> {
    source: &'a str,
    file: &'a Path,
    kinds: &'a [AssetKind],
    out: &'a mut Vec<IdRef>,
}

impl Walk<'_> {
    fn rust(&mut self, text: &str, line: usize) {
        collect_macro_ids(text, self.file, line, self.kinds, self.out);
    }

    /// The Rust in the braces of a string that begins at byte `start`.
    fn text(&mut self, text: &QuotedText, start: usize) {
        let line = self.line_at(start);
        for rust in text.code() {
            self.rust(rust, line);
        }
    }

    fn line_at(&self, offset: usize) -> usize {
        self.source
            .get(..offset)
            .map_or(1, |before| before.matches('\n').count() + 1)
    }

    fn nodes(&mut self, nodes: &[ViewNode]) {
        for node in nodes {
            match node {
                ViewNode::Element(el) => {
                    let tag = el.tag.rsplit("::").next().unwrap_or(&el.tag);
                    for attr in &el.attributes {
                        let Some(kind) = AssetKind::for_component(tag, &attr.key)
                            .filter(|kind| self.kinds.contains(kind))
                        else {
                            continue;
                        };
                        let literal = match &attr.value {
                            Value::Quoted(id) => Some(id.as_str().trim().to_string()),
                            _ => None,
                        };
                        let carried = kind.component().is_some_and(|c| c.carries(tag, &attr.key));
                        if carried && literal.is_none() {
                            continue;
                        }
                        self.out.push(IdRef {
                            kind,
                            tag: tag.to_string(),
                            prop: attr.key.clone(),
                            literal,
                            written: attr.value.text().trim().to_string(),
                            file: self.file.to_path_buf(),
                            line: el.line,
                            stroke: if carried { None } else { StrokeSetting::of(el) },
                        });
                    }
                    for attr in &el.attributes {
                        match &attr.value {
                            Value::Expr(text) => self.rust(text, self.line_at(attr.value_start)),
                            Value::Quoted(text) => self.text(text, attr.value_start),
                            Value::Flag | Value::Directive(_) => {}
                        }
                    }
                    if let Some(content) = &el.content {
                        self.text(content, el.content_start);
                    }
                    self.nodes(&el.children);
                }
                ViewNode::IfBlock(block) => {
                    self.rust(&block.condition, block.line);
                    self.nodes(&block.then_branch);
                    if let Some(else_branch) = &block.else_branch {
                        self.nodes(else_branch);
                    }
                }
                ViewNode::ForBlock(block) => {
                    self.rust(&block.iterable, block.line);
                    self.nodes(&block.body);
                }
                ViewNode::MatchBlock(block) => {
                    self.rust(&block.scrutinee, block.line);
                    for arm in &block.arms {
                        self.nodes(&arm.body);
                    }
                }
                ViewNode::Placement(placement) => self.nodes(&placement.body),
                ViewNode::LetStmt(statement) => {
                    self.rust(&statement.source, self.line_at(statement.source_start));
                }
                ViewNode::Comment(_) => {}
            }
        }
    }
}
