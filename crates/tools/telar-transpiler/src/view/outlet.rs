//! Emission of `outlet`, the box a `Movable` is shown in.

use std::fmt::Write;

use telar_parser::{Attr, Element, ViewNode};

use super::{ChildEmit, ViewGen};

impl ViewGen<'_> {
    /// An `outlet panel grow:1`: the box `Movable::outlet` makes of the movable it names, laid out by its attributes.
    pub(super) fn emit_outlet(&mut self, el: &Element) -> ChildEmit {
        let var = self.next_variable_name("outlet");
        let pad = self.indent_str();
        let movable = match outlet_movable(el) {
            Ok(movable) => self.named_value(&movable.key, movable.value_start),
            Err(message) => {
                return ChildEmit::Simple {
                    name: var,
                    code: format!("{pad}::core::compile_error!({message:?});"),
                };
            }
        };
        let style = self.make_layout_style("outlet", &el.attributes);
        let mut code = format!("{pad}let {var} = ::telar::Movable::outlet(&{movable}, {style})?;");
        let _ = write!(
            code,
            "{}",
            self.style_follows_call(&var, &el.tag, &el.attributes, &style, &pad)
        );
        ChildEmit::Simple { name: var, code }
    }
}

/// The attribute naming what `el` shows: its one positional expression.
fn outlet_movable(el: &Element) -> Result<&Attr, String> {
    const USAGE: &str = "`outlet` shows a `Movable` by its name: write `outlet panel`, with `let panel = Movable::of(props.children)?;` in `[logic]` or `with:panel` on a slot handed one";
    let holds = |node: &ViewNode| !matches!(node, ViewNode::Comment(_));
    if el.children.iter().any(holds) || el.content.is_some() {
        return Err(
            "an `outlet` holds the subtree it shows and nothing else: write what goes with it beside it"
                .to_string(),
        );
    }
    let mut operands = el
        .attributes
        .iter()
        .filter(|a| a.value.is_flag() && crate::registry::attr_spec("outlet", &a.key).is_none());
    match (operands.next(), operands.next()) {
        (Some(movable), None) => Ok(movable),
        (None, _) => Err(USAGE.to_string()),
        (Some(_), Some(extra)) => Err(format!(
            "`outlet` shows one `Movable`, and `{}` is a second",
            extra.key
        )),
    }
}

#[cfg(test)]
#[path = "outlet.test.rs"]
mod tests;
