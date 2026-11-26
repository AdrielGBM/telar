//! Named views: `view name` stands for the body of `[view "name"]`, built again wherever it is placed.

use telar_parser::{Element, NamedView, Value, ViewNode};

/// `nodes` with every `view name` replaced by the body of the named view it names, itself expanded, so what is emitted afterwards sees one tree written out in full. An unknown name, a view placed inside itself, a placement written with anything but its name and a named view placed nowhere are errors, each naming the line it is on.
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
                let name = placement_name(el)?;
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
                out.extend(expand_nodes(&views[index].body, views, placing, placed)?);
                placing.pop();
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
            ViewNode::LetStmt(_) | ViewNode::Comment(_) => out.push(node.clone()),
        }
    }
    Ok(out)
}

/// The name a `view name` placement gives: one bare word and nothing else, since a named view takes no props and holds no children.
fn placement_name(el: &Element) -> Result<String, String> {
    match el.attributes.as_slice() {
        [only]
            if only.value == Value::Flag
                && el.children.is_empty()
                && el.content.is_none()
                && el.classes.is_empty() =>
        {
            Ok(only.key.clone())
        }
        _ => Err(format!(
            "line {}: `view` places a named view by its name alone, `view name`: a named view takes no props, classes or children",
            el.line
        )),
    }
}

#[cfg(test)]
#[path = "named.test.rs"]
mod tests;
