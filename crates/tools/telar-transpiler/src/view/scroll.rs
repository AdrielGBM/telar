//! Scroll-area emitter.

use std::fmt::Write;

use telar_parser::{Attr, Element};

use super::{ChildEmit, ChildMode, ViewGen, is_component_tag, wrap_as_single_content};

impl ViewGen<'_> {
    pub(super) fn emit_scroll(&mut self, el: &Element) -> ChildEmit {
        let var = self.next_variable_name(&el.tag);
        let pad = self.indent_str();
        let style = self.make_layout_style(&el.tag, &el.attributes);
        // Named and opt-in rather than implicit: a scroll emitted inside a `for` would otherwise have every row sharing one position.
        let keep = el
            .attributes
            .iter()
            .find(|attr| attr.key == "keep")
            .map(kept_name);
        // Only the closure forms hand over a live viewport, so the constructor's shape follows what the subtree asked for and every other scroll keeps the cheaper form.
        let viewport = wants_viewport(&el.children).then(|| "__viewport".to_string());
        let arrival = crate::edges::insets(&el.attributes, "arrival_margin", self.theme_access)
            .map(|margin| {
                let written: Vec<&str> = el
                    .attributes
                    .iter()
                    .filter(|attr| attr.key.starts_with("arrival_margin"))
                    .map(|attr| attr.value.text())
                    .collect();
                let read = self.owning(&written, &format!("move || {margin}"));
                format!(".arrival_margin({read})")
            })
            .unwrap_or_default();
        let flag = |key: &str, call: &'static str| match el
            .attributes
            .iter()
            .any(|attr| attr.key == key)
        {
            true => call,
            false => "",
        };
        let fade = flag("fade_edges", ".fade_edges()");
        let drags = flag("drag_scrolls", ".drag_scrolls()");
        let bare = flag("bars_hidden", ".bars_hidden()");
        let sideways = flag("wheel_scrolls_sideways", ".wheel_scrolls_sideways()");
        let tail = format!(
            "{arrival}{fade}{drags}{bare}{sideways}{}{}",
            self.snap_calls(el),
            place_calls(
                el,
                &self.predicate_call(el, "follow_end"),
                self.theme_access
            )
        );
        let bind = viewport.as_deref().unwrap_or("_");
        let build = |content: &str| match (&keep, &viewport) {
            (Some(key), _) => format!(
                "LayoutScrollArea::new_kept({key}, {style}, |{bind}| Ok(Box::new({content}) as Box<dyn LayoutItem>))?{tail}"
            ),
            (None, Some(_)) => format!(
                "LayoutScrollArea::new_with({style}, |{bind}| Ok(Box::new({content}) as Box<dyn LayoutItem>))?{tail}"
            ),
            (None, None) => {
                format!("LayoutScrollArea::new({style}, Box::new({content}))?{tail}")
            }
        };
        let body_pad = format!("{pad}    ");
        let build_with_body = |body: &str, content: &str| {
            let ctor = match &keep {
                Some(key) => format!("LayoutScrollArea::new_kept({key}, {style}, |{bind}| {{"),
                None => format!("LayoutScrollArea::new_with({style}, |{bind}| {{"),
            };
            format!(
                "{body_pad}{ctor}\n{body}{body_pad}    Ok(Box::new({content}) as Box<dyn LayoutItem>)\n{body_pad}}})?{tail}\n"
            )
        };

        // A reactive region becomes a transparent fragment flowing in the wrapping flex-column content; static control flow uses a `Container::column`; a plain single child needs no wrapper.
        let mode = Self::child_mode(&el.children);
        self.indent += 1;
        let inner_pad = self.indent_str();
        let outer_viewport = std::mem::replace(&mut self.scroll_viewport, viewport.clone());
        let child_emits: Vec<ChildEmit> = self.with_child_sink(mode, |g| {
            el.children.iter().map(|child| g.emit_node(child)).collect()
        });
        self.scroll_viewport = outer_viewport;
        self.indent -= 1;

        // Built into their own buffer first: a `VirtualList` among them reads `__viewport`, which exists only inside the constructor's closure, so their code has to go in there rather than above it.
        let mut inner = String::new();
        let content = if mode == ChildMode::Literal {
            let mut names = Vec::new();
            for emit in &child_emits {
                if let ChildEmit::Simple { name, code: c } = emit {
                    let _ = writeln!(inner, "{c}");
                    names.push(name.clone());
                }
            }
            wrap_as_single_content(&names)
        } else {
            let children =
                self.emit_children_collection(&mut inner, &child_emits, &inner_pad, mode);
            let built = if mode == ChildMode::Slots {
                format!("Container::from_slots(LayoutStyle::new().flex_column(), {children})?")
            } else {
                format!("Container::column({children})?")
            };
            let _ = writeln!(inner, "{inner_pad}let __scroll_content = {built};");
            "__scroll_content".to_string()
        };

        let mut code = String::new();
        let _ = writeln!(code, "{pad}let {var} = {{");
        match &viewport {
            Some(_) => {
                let _ = write!(code, "{}", build_with_body(&inner, &content));
            }
            None => {
                let _ = write!(code, "{inner}");
                let _ = writeln!(code, "{inner_pad}{}", build(&content));
            }
        }
        let _ = write!(code, "{pad}}};");
        code.push_str(&self.style_follows_call(&var, &el.tag, &el.attributes, &style, &pad));
        ChildEmit::Simple { name: var, code }
    }
}

/// The name `keep:` keeps the view under, as a string literal: a word or a quoted string, and nothing worked out, since the name is part of the program.
fn kept_name(attr: &Attr) -> String {
    let name = attr.value.text();
    let word = |name: &str| {
        name.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | ':' | '.' | '/'))
    };
    match attr.value.is_quoted() || word(name) && !name.is_empty() {
        true => format!("{name:?}"),
        false => format!(
            "compile_error!({:?})",
            format!(
                "`keep:{name}`: a scroll keeps its place under a name, a word or a quoted string"
            )
        ),
    }
}

/// Whether anything in this subtree may read the scroll it is built in: a `virtual` loop, or code the view does not see — a component call, a placed `children`, a `let` — any of which can call `use_scroll_viewport()`, so the enclosing `scroll` builds its content inside its viewport. A nested `scroll` is not descended into: its own content is its own to serve.
fn wants_viewport(nodes: &[telar_parser::ViewNode]) -> bool {
    use telar_parser::ViewNode;
    nodes.iter().any(|node| match node {
        ViewNode::ForBlock(block) => block.virtual_clause.is_some() || wants_viewport(&block.body),
        ViewNode::IfBlock(block) => {
            wants_viewport(&block.then_branch)
                || block.else_branch.as_deref().is_some_and(wants_viewport)
        }
        ViewNode::MatchBlock(block) => block.arms.iter().any(|arm| wants_viewport(&arm.body)),
        ViewNode::Element(el) if el.tag == "scroll" => false,
        ViewNode::Element(el) => {
            el.tag == "children" || is_component_tag(&el.tag) || wants_viewport(&el.children)
        }
        ViewNode::Placement(placement) => wants_viewport(&placement.body),
        ViewNode::LetStmt(_) => true,
        ViewNode::Comment(_) => false,
    })
}

impl ViewGen<'_> {
    /// What a scroll's `snap_x:` or `snap_y:`, `snap_near`, `snap_several`, `snap_every:`, `snapped:` and `track_snap_count:` chain onto it: where its view comes to rest, and the signals that read and ask for the point it rests at. Nothing when it names no axis to snap along and nothing that reads one.
    fn snap_calls(&self, el: &Element) -> String {
        let find = |key: &str| el.attributes.iter().find(|attr| attr.key == key);
        let refused = |message: &str| format!(".snap(compile_error!({message:?}))");
        let along: Vec<(&str, &str)> = [("snap_x", "Horizontal"), ("snap_y", "Vertical")]
            .into_iter()
            .filter_map(|(key, axis)| find(key).map(|attr| (axis, attr.value.text().trim())))
            .collect();
        let snap = match along.as_slice() {
            [] => {
                return match [
                    "snap_near",
                    "snap_several",
                    "snap_every",
                    "snapped",
                    "track_snap_count",
                ]
                .into_iter()
                .find(|key| find(key).is_some())
                {
                    Some(key) => refused(&format!(
                        "`{key}` says how a scroll comes to rest at its snap points, and this one names none: give it `snap_x:` or `snap_y:`"
                    )),
                    None => String::new(),
                };
            }
            [(axis, align)] => {
                let align = crate::registry::keyword(crate::registry::SNAP_VALUES, align)
                    .unwrap_or("Start");
                let near = find("snap_near").map_or("", |_| ".near()");
                let several = find("snap_several").map_or("", |_| ".several()");
                let every = find("snap_every").map_or(String::new(), |attr| {
                    format!(".snap_every({})", self.reading_closure(attr))
                });
                format!(
                    ".snap(::telar::Snap::new(::telar::Axis::{axis}, ::telar::Align::{align}){near}{several}){every}"
                )
            }
            _ => {
                return refused(
                    "a scroll comes to rest along one axis: give it `snap_x:` or `snap_y:`, not both",
                );
            }
        };
        let written = |key: &str| {
            find(key).map_or(String::new(), |attr| {
                match super::signals::written_handle(key, attr.value.text()) {
                    Ok(target) => format!(".{key}({target}.clone())"),
                    Err(message) => format!(".{key}(compile_error!({message:?}))"),
                }
            })
        };
        format!(
            "{snap}{}{}",
            written("snapped"),
            written("track_snap_count")
        )
    }
}

/// What a scroll's `follow_end`, `following:`, `open_at:` and `track_page_anchors:` chain onto it: `follow_end`, the call following the end of its content, the signal that reads and asks for it, where it opens and the signal that reads which anchors it shows. `following:` on a scroll that does not follow its end is refused where it is written.
fn place_calls(el: &Element, follow_end: &str, theme: crate::theme_access::ThemeAccess) -> String {
    let find = |key: &str| el.attributes.iter().find(|attr| attr.key == key);
    let mut calls = follow_end.to_string();
    if let Some(attr) = find("following") {
        let call = match (
            !follow_end.is_empty(),
            super::signals::written_handle("following", attr.value.text()),
        ) {
            (false, _) => format!(
                ".following(compile_error!({:?}))",
                "`following` says whether a scroll follows the end of its content, and this one does not: give it `follow_end`"
            ),
            (true, Ok(target)) => format!(".following({target}.clone())"),
            (true, Err(message)) => format!(".following(compile_error!({message:?}))"),
        };
        calls.push_str(&call);
    }
    if let Some(attr) = find("open_at") {
        let call = match crate::style::keyword_or_expression(
            "open_at",
            attr.value.text(),
            crate::registry::OPEN_AT_VALUES,
            theme,
        ) {
            Ok(crate::style::Spelled::Keyword(at)) => format!(".open_at({at})"),
            Ok(crate::style::Spelled::Expression(at)) => {
                format!(".open_at(::telar::OpenAt::from(::telar::untrack(|| {at})))")
            }
            Err(message) => format!(".open_at(compile_error!({message:?}))"),
        };
        calls.push_str(&call);
    }
    if let Some(attr) = find("track_page_anchors") {
        let call = match super::signals::written_handle("track_page_anchors", attr.value.text()) {
            Ok(target) => format!(".track_page_anchors({target}.clone())"),
            Err(message) => format!(".track_page_anchors(compile_error!({message:?}))"),
        };
        calls.push_str(&call);
    }
    calls
}
