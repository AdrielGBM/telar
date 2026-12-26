//! Named views: `view name` stands for the body of `[view "name"]`, built again wherever it is placed.

use std::fmt::Write;

use telar_parser::{Attr, Element, NamedView, Placement, Value, ViewNode};

use super::signals::{reads_as_worked_out, scoped_snippets, substitute_reads};
use super::{ChildEmit, ViewGen, expr_marker};
use crate::registry::WITH_ATTR;

/// `nodes` with every `view name` replaced by the body of the named view it names, itself expanded, so what is emitted afterwards sees one tree written out in full; the body of one that takes values is held in a [`Placement`], which binds them for it alone. An unknown name, a view placed inside itself, a placement handing other values than its view takes and a named view placed nowhere are errors, each naming the line it is on.
pub(crate) fn expand(nodes: &[ViewNode], views: &[NamedView]) -> Result<Vec<ViewNode>, String> {
    let mut placed = vec![false; views.len()];
    let expanded = expand_nodes(nodes, views, &mut Vec::new(), &mut placed)?;
    if let Some((view, _)) = views.iter().zip(&placed).find(|(_, placed)| !**placed) {
        return Err(format!(
            "line {}: `[view \"{}\"]` is placed nowhere: place it with `view {}`, or remove it",
            view.line, view.name, view.name
        ));
    }
    Ok(expanded)
}

fn expand_nodes(
    nodes: &[ViewNode],
    views: &[NamedView],
    placing: &mut Vec<String>,
    placed: &mut [bool],
) -> Result<Vec<ViewNode>, String> {
    let mut out = Vec::with_capacity(nodes.len());
    for node in nodes {
        match node {
            ViewNode::Element(el) if el.tag == "view" => {
                let (name, with) = placement_parts(el)?;
                let index = views
                    .iter()
                    .position(|view| view.name == name)
                    .ok_or_else(|| {
                        format!(
                            "line {}: `view {name}` places no view: write it as `[view \"{name}\"]` after the `[view]`",
                            el.line
                        )
                    })?;
                if placing.contains(&name) {
                    return Err(format!(
                        "line {}: `view {name}` is placed inside itself, which would never end",
                        el.line
                    ));
                }
                placed[index] = true;
                placing.push(name);
                let view = &views[index];
                let args = arguments(view, with, el.line)?;
                let body = expand_nodes(&view.body, views, placing, placed)?;
                placing.pop();
                match view.params.is_empty() {
                    true => out.extend(body),
                    false => out.push(ViewNode::Placement(Placement {
                        params: view.params.clone(),
                        args,
                        body,
                        line: el.line,
                    })),
                }
            }
            ViewNode::Element(el) => {
                let mut el = el.clone();
                el.children = expand_nodes(&el.children, views, placing, placed)?;
                out.push(ViewNode::Element(el));
            }
            ViewNode::IfBlock(block) => {
                let mut block = block.clone();
                block.then_branch = expand_nodes(&block.then_branch, views, placing, placed)?;
                if let Some(other) = &block.else_branch {
                    block.else_branch = Some(expand_nodes(other, views, placing, placed)?);
                }
                out.push(ViewNode::IfBlock(block));
            }
            ViewNode::ForBlock(block) => {
                let mut block = block.clone();
                block.body = expand_nodes(&block.body, views, placing, placed)?;
                out.push(ViewNode::ForBlock(block));
            }
            ViewNode::MatchBlock(block) => {
                let mut block = block.clone();
                for arm in &mut block.arms {
                    arm.body = expand_nodes(&arm.body, views, placing, placed)?;
                }
                out.push(ViewNode::MatchBlock(block));
            }
            ViewNode::Placement(_) | ViewNode::LetStmt(_) | ViewNode::Comment(_) => {
                out.push(node.clone());
            }
        }
    }
    Ok(out)
}

/// The name a `view name with:(…)` placement gives and the attribute holding the values it hands over. A placement says nothing else, since a named view has no props and holds no children.
fn placement_parts(el: &Element) -> Result<(String, Option<&Attr>), String> {
    let (names, rest): (Vec<&Attr>, Vec<&Attr>) =
        el.attributes.iter().partition(|attr| attr.value.is_flag());
    let bare = el.children.is_empty() && el.content.is_none() && el.classes.is_empty();
    match (names.as_slice(), rest.as_slice()) {
        ([name], []) if bare => Ok((name.key.clone(), None)),
        ([name], [with]) if bare && with.key == WITH_ATTR => Ok((name.key.clone(), Some(with))),
        _ => Err(format!(
            "line {}: `view` places a named view by its name, `view name`, and hands it the values its header names, `view name with:(…)`: it takes no props, classes or children",
            el.line
        )),
    }
}

/// The expression `with` hands each value `view` takes, or why they are not as many: one alone bare or in parens, several between parens and commas.
fn arguments(
    view: &NamedView,
    with: Option<&Attr>,
    line: usize,
) -> Result<Vec<(String, usize)>, String> {
    let taken: Vec<&str> = view
        .params
        .iter()
        .map(|param| param.name.as_str())
        .collect();
    let name = &view.name;
    let Some(with) = with else {
        return match taken.is_empty() {
            true => Ok(Vec::new()),
            false => Err(format!(
                "line {line}: `view {name}` hands nothing, and `[view \"{name}\"]` takes `{}`: write `view {name} with:({})`",
                taken.join("`, `"),
                taken.join(", ")
            )),
        };
    };
    if taken.is_empty() {
        return Err(format!(
            "line {line}: `[view \"{name}\"]` takes no values, and this hands it some: name them in its header, `[view \"{name}\" with:(name: Type)]`"
        ));
    }
    let Value::Expr(text) = &with.value else {
        return Err(format!(
            "line {line}: `with:` hands Rust values, so a text is written in parens: `view {name} with:(\"…\")`"
        ));
    };
    let lead = text.len() - text.trim_start().len();
    let written = text.trim();
    let args: Vec<(String, usize)> =
        match written.strip_prefix('(').and_then(|v| v.strip_suffix(')')) {
            Some(list) => crate::rust::arguments(list)
                .into_iter()
                .map(|(at, arg)| (arg.to_string(), with.value_start + lead + 1 + at))
                .collect(),
            None => vec![(written.to_string(), with.value_start + lead)],
        };
    if args.len() != taken.len() {
        return Err(format!(
            "line {line}: `view {name}` hands {}, and `[view \"{name}\"]` takes {}: `{}`",
            args.len(),
            taken.len(),
            taken.join("`, `")
        ));
    }
    Ok(args)
}

/// The node of `body` that builds something, where only one does.
pub(super) fn sole_widget(body: &[ViewNode]) -> Option<&ViewNode> {
    let mut built = body
        .iter()
        .filter(|node| !matches!(node, ViewNode::Comment(_) | ViewNode::LetStmt(_)));
    match (built.next(), built.next()) {
        (Some(only), None) => Some(only),
        _ => None,
    }
}

impl ViewGen<'_> {
    /// A placement of a named view that takes values: its body built where the placement stands, inside a block of Rust binding each value to the name and the type its header gives, so nothing beside the placement sees them and nothing stands around what the body builds.
    pub(super) fn emit_placement(&mut self, placement: &Placement) -> ChildEmit {
        let pad = self.indent_str();
        let bound = self.placement_bindings(placement);
        self.within_placement(placement, |g| {
            let mut emits: Vec<ChildEmit> = placement
                .body
                .iter()
                .map(|node| g.emit_node(node))
                .collect();
            let sole = placement.body.iter().position(|node| {
                sole_widget(&placement.body).is_some_and(|sole| std::ptr::eq(sole, node))
            });
            if let Some(at) = sole
                && let ChildEmit::Simple { name, .. } = &emits[at]
            {
                let name = name.clone();
                let mut code = format!("{pad}let {name} = {{\n{bound}\n");
                for emit in emits {
                    let (ChildEmit::Simple { code: line, .. }
                    | ChildEmit::Dynamic { code: line }
                    | ChildEmit::Fragment { code: line, .. }) = emit;
                    let _ = writeln!(code, "{line}");
                }
                let _ = write!(code, "{pad}    {name}\n{pad}}};");
                return ChildEmit::Simple { name, code };
            }
            let mut code = format!("{pad}{{\n{bound}\n");
            for emit in emits.drain(..) {
                g.push_emitted(emit, &mut code);
            }
            let _ = write!(code, "{pad}}}");
            ChildEmit::Dynamic { code }
        })
    }

    /// Runs `emit` one block in, with what `placement` binds in scope.
    pub(super) fn within_placement<R>(
        &mut self,
        placement: &Placement,
        emit: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let snippets = scoped_snippets(&placement.body, &[], self.classes);
        let names: Vec<String> = placement
            .params
            .iter()
            .map(|param| param.name.clone())
            .collect();
        let outer = self.placed_params.len();
        self.placed_params.extend(names.iter().map(|name| {
            let readers = snippets
                .iter()
                .filter(|snippet| snippet.names(name))
                .count();
            (name.clone(), readers)
        }));
        self.indent += 1;
        let result = self.with_bindings(names, emit);
        self.indent -= 1;
        self.placed_params.truncate(outer);
        result
    }

    /// The `let` binding every value `placement` hands over at once, so none is read by the name of another.
    pub(super) fn placement_bindings(&self, placement: &Placement) -> String {
        let pad = self.indent_str();
        let marked = |text: &str, start: usize| format!("{}{text}", expr_marker(start, text.len()));
        let names: Vec<String> = placement
            .params
            .iter()
            .map(|param| marked(&param.name, param.name_start))
            .collect();
        let types: Vec<String> = placement
            .params
            .iter()
            .map(|param| marked(&param.ty, param.ty_start))
            .collect();
        let values: Vec<String> = placement
            .args
            .iter()
            .map(|(arg, start)| self.handed_value(arg, *start))
            .collect();
        match (names.as_slice(), types.as_slice(), values.as_slice()) {
            ([name], [ty], [value]) => format!("{pad}    let {name}: {ty} = {value};"),
            _ => format!(
                "{pad}    let ({}): ({}) = ({});",
                names.join(", "),
                types.join(", "),
                values.join(", ")
            ),
        }
    }

    /// `arg`, written at `start`, as the value a placement hands over: a color, a word of the vocabulary and a closure as an attribute takes them, a binding copied where something else still needs it, and any other expression worked out as it stands. A `$` outside a closure is refused, since it would hand over what the signal held as the view was built.
    fn handed_value(&self, arg: &str, start: usize) -> String {
        if reads_as_worked_out(arg) {
            let message = format!(
                "`with:` hands over what `{arg}` reads as the view is built, which never changes again: name it without the `$`, `{}`, and read it with one in the view",
                arg.replace('$', "")
            );
            return format!("compile_error!({message:?})");
        }
        if telar_parser::starts_closure(arg) {
            return self.emit_closure_value(&Attr {
                key: WITH_ATTR.to_string(),
                value: Value::Expr(arg.to_string()),
                value_start: start,
            });
        }
        if arg.starts_with('#') {
            return crate::style::hex_to_color_expr(arg);
        }
        if self.is_vocabulary_word(arg) {
            return super::component::vocabulary_word(arg, start);
        }
        let written = format!("{}{arg}", expr_marker(start, arg.len()));
        if arg.contains('$') {
            return self.owning(&[arg], &substitute_reads(arg, self.theme_access));
        }
        self.by_value(arg, written.clone()).unwrap_or(written)
    }
}

#[cfg(test)]
#[path = "named.test.rs"]
mod tests;
