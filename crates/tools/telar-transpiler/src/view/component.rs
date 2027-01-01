//! Component-call and `widget` reference emitters.

use std::fmt::Write;

use telar_parser::{Attr, Element, ForBlock, IfBlock, QuotedText, Value, ViewNode};

use crate::style::{
    PropCall, format_f32, hex_to_color_expr, in_application_order, layout_prop_call,
};
use telar_project::naming::to_pascal_case;
use telar_project::{AssetContext, IdBaking};

use super::signals::substitute_reads;
use super::{ChildEmit, ChildSink, ViewGen, expr_marker};

impl ViewGen<'_> {
    /// Emits a non-primitive tag as a component call, `tag(TagProps::props()….build())`: one setter per attribute, and one recipe per prop its markup children are routed to — `.children(…)` for the bare ones, `.header(…)` for those written with `slot:"header"`.
    ///
    /// A prop no child is routed to gets no setter, so children handed to a leaf, or to a slot the callee lacks, are rustc's error on the caller's line: a `.rsx` transpiles knowing nothing but itself, so that is the only place the name can be checked.
    pub(super) fn emit_component_call(&mut self, el: &Element, tag: &str) -> ChildEmit {
        let pad = self.indent_str();
        let ComponentCall {
            before,
            props,
            var,
            placed,
        } = self.component_call(el, tag);
        let code = match before.is_empty() {
            true => format!("{pad}let {var} = {tag}({props})?;{placed}"),
            // Built inside a block so its recipe bindings never collide with a sibling call's.
            false => {
                format!("{pad}let {var} = {{\n{before}{pad}    {tag}({props})?\n{pad}}};{placed}")
            }
        };
        ChildEmit::Simple { name: var, code }
    }

    /// A component call inside a prop's content written as markup: `::telar::__markup::MarkupCall::call(__m, props, tag)`, the props built where the call stands and `tag` the component that builds them; or, for a call with keys of its own, `::telar::__markup::MarkupCallKeys::call_with_keys(__m, props, tag, keys)`, `keys` applying them to the item the component made, which a sink whose holder lays out and draws what it holds refuses.
    ///
    /// Either line names both the tag and its `Props`, as `tag(TagProps::props()…)` does elsewhere, for an error on either to be said about the tag.
    pub(super) fn emit_markup_call(&mut self, el: &Element) -> ChildEmit {
        let pad = self.indent_str();
        let errors = self.element_errors(el);
        let ComponentCall {
            before,
            props,
            var,
            placed,
        } = self.component_call(el, &el.tag);
        let built = ChildEmit::Simple {
            name: var.clone(),
            code: placed,
        };
        let built = self.accessible_tail(el, built);
        let built = self.clip_tail(el, built);
        let (name, then) = match built {
            ChildEmit::Simple { name, code } => (name, code),
            other => return other,
        };
        let tag = &el.tag;
        let call = match then.is_empty() {
            true => format!("::telar::__markup::MarkupCall::call(__m, {props}, {tag})?;"),
            false => {
                let made = match name == var {
                    true => name,
                    false => format!("box_item({name})"),
                };
                let keys = format!(
                    "move |{var}: Box<dyn LayoutItem>| {{{then}\n{pad}    Ok({made})\n{pad}}}"
                );
                let keys = self.owning(&call_key_values(el, &self.class_attrs(&el.classes)), &keys);
                format!(
                    "::telar::__markup::MarkupCallKeys::call_with_keys(__m, {props}, {tag}, {keys})?;"
                )
            }
        };
        let code = match before.is_empty() {
            true => format!("{errors}{pad}{call}"),
            false => format!("{errors}{pad}{{\n{before}{pad}    {call}\n{pad}}}"),
        };
        ChildEmit::Dynamic { code }
    }

    /// The parts of a call to `tag` written by `el`: the statements that precede it inside a block of its own, its props argument, the binding its item takes, and the statements placing that item.
    fn component_call(&mut self, el: &Element, tag: &str) -> ComponentCall {
        let var = self.next_variable_name("node");
        let pad = self.indent_str();

        let props_attrs: Vec<&Attr> = el
            .attributes
            .iter()
            .filter(|a| is_prop_attr(&a.key))
            .collect();
        let routed = route_children(&el.children);
        let placed = self.placement(el, &var, &pad);
        // A component drawn on a layer of its own has nothing to place, which `in_flow` refuses to compile; it takes the props the call built, so a generic component's instance is the one the call infers.
        let handed = |props_arg: String| match placed.is_empty() {
            true => props_arg,
            false => format!("::telar::__markup::in_flow({props_arg})"),
        };

        self.indent += 1;
        let inner_pad = self.indent_str();
        let mut before = String::new();
        for (line, message) in &routed.errors {
            let error = format!("{inner_pad}compile_error!({message:?});");
            let _ = writeln!(before, "{}", super::on_source_line(*line, &error));
        }
        let mut setters = String::new();
        for recipe in &routed.recipes {
            let built = self.emit_recipe(&recipe.nodes, recipe.binding.as_ref());
            // Handed in place rather than bound first, since the setter's `Fn(T)` bound is what types the closure's binding.
            if recipe.binding.is_some() {
                let _ = write!(
                    setters,
                    ".__template_{}(\n{built}\n{inner_pad})",
                    recipe.prop
                );
                continue;
            }
            let binding = format!("__recipe_{}", recipe.prop);
            let sink = match &recipe.handed {
                Some(handed) => format!("markup_if({handed},\n"),
                None => "markup(\n".to_string(),
            };
            let _ = writeln!(
                before,
                "{inner_pad}let {binding} = ::telar::__markup::{sink}{built}\n{inner_pad});"
            );
            let _ = write!(setters, ".{}({binding})", recipe.prop);
        }
        self.indent -= 1;
        let props = handed(self.component_props_arg(el, tag, &props_attrs, &setters));
        ComponentCall {
            before,
            props,
            var,
            placed,
        }
    }

    /// The statements placing the item a call returns, bound to `var`, after it: the placement keys its classes say, then its own, laid over the style the item declares and followed as they read, and the signal `track_node_id:` names told its node. Empty for a call that says neither.
    fn placement(&self, el: &Element, var: &str, pad: &str) -> String {
        let published = el
            .attributes
            .iter()
            .find(|attr| attr.key == telar_project::call_keys::TRACK_NODE_ID)
            .map(|attr| {
                let lines = match super::signals::written_handle(&attr.key, attr.value.text()) {
                    Ok(target) => super::signals::publish_id(
                        &target,
                        &format!("Some({var}.layout_node())"),
                        &format!("{pad}    "),
                    ),
                    Err(message) => format!("{pad}    compile_error!({message:?});\n"),
                };
                format!("\n{pad}{{\n{lines}{pad}}}")
            })
            .unwrap_or_default();
        let placing = |key: &str| telar_project::call_keys::PLACEMENT_KEYS.contains(&key);
        let mut calls = String::new();
        let mut raw: Vec<&str> = Vec::new();
        let written = self.classes_then_own(&el.classes, &el.attributes);
        for attr in in_application_order(&written, |attr| &attr.key) {
            if !placing(&attr.key) {
                continue;
            }
            let value = attr.value.text();
            if let PropCall::Call(call) = layout_prop_call(&attr.key, value, self.theme_access) {
                calls.push_str(&call);
                raw.push(value);
            }
        }
        if calls.is_empty() {
            return published;
        }
        let place = self.owning(&raw, &format!("move |__style: LayoutStyle| __style{calls}"));
        format!("\n{pad}place_item({var}.layout_node(), {place})?;{published}")
    }

    /// The closure is `Fn` rather than `FnOnce` — a dropdown remakes its rows on every open — so its body is a rebuilding region, which copies what it reads rather than moving it, exactly as a reactive `if`/`for` branch does.
    ///
    /// A prop whose children name no value takes them written as markup: the closure writes each child into the sink `markup` hands it, and the prop's type decides what that builds. For a `Template` prop the closure takes the value the component builds the children from, bound by the pattern their `with:` names, which the markup reads as a loop's item is read, cloned into every closure that takes it.
    fn emit_recipe(&mut self, nodes: &[ViewNode], binding: Option<&Binding>) -> String {
        let pad = self.indent_str();
        let mut body = String::new();
        self.indent += 2;
        let inner_pad = self.indent_str();
        let bound = binding.map_or_else(Vec::new, |binding| {
            crate::rust::arm_bindings(&binding.pattern)
        });
        let sole_loop = match binding {
            Some(_) => None,
            None => sole_loop(nodes),
        };
        let enclosing_sole_loop = std::mem::replace(&mut self.sole_markup_loop, sole_loop);
        let (parameter, returned) = self.with_loop_bindings(bound.clone(), |g| {
            g.in_reactive(|g| match binding {
                Some(binding) => {
                    let mode = Self::child_mode(nodes);
                    let emits: Vec<ChildEmit> = g.with_child_sink(mode, |g| {
                        nodes.iter().map(|node| g.emit_node(node)).collect()
                    });
                    let built = g.emit_item_children(&mut body, &emits, &inner_pad, mode);
                    let marker = expr_marker(binding.start, binding.pattern.len());
                    (
                        format!("{marker}{}", binding.pattern),
                        format!("Ok({built})"),
                    )
                }
                None => {
                    g.within_sink(ChildSink::Markup, |g| {
                        g.emit_branch_into_children(nodes, &mut body)
                    });
                    ("__m".to_string(), "Ok(())".to_string())
                }
            })
        });
        self.sole_markup_loop = enclosing_sole_loop;
        self.indent -= 2;

        let closure =
            format!("{pad}    move |{parameter}| {{\n{body}{inner_pad}{returned}\n{pad}    }}");
        let snippets = super::signals::scoped_snippets(nodes, &bound, self.classes);
        self.owning_subtree(&snippets, closure, &format!("{pad}    "))
    }

    /// Builds a component call's props argument: `NameProps::props()`, one setter per attribute the author wrote, the `recipes` setters, `.build()`.
    ///
    /// A builder rather than a `NameProps { … }` literal, so the emitter never needs the callee's field types: a setter answers all of it. `into` on the callee's field decides whether a literal coerces, the field's own type decides whether a `$signal` means the handle or a reading, `Option` needs no `Some(…)` because `From<T> for Option<T>` is std's, and a prop nobody set keeps its declared default. The emitter spells names it read from the markup and knows nothing else.
    ///
    /// The root of a preview reads each of its [`Self::implicit_args`] through the preview's args, so a control can change it, and every call to the component under preview logs the calls its callbacks receive.
    fn component_props_arg(
        &self,
        el: &Element,
        tag: &str,
        props_attrs: &[&Attr],
        recipes: &str,
    ) -> String {
        let root = self
            .preview_root
            .as_ref()
            .filter(|root| std::ptr::eq(root.element, el));
        let args = match root {
            Some(root) if root.implicit_args => self.implicit_args(el),
            _ => Vec::new(),
        };
        let mut setters: String = props_attrs
            .iter()
            .filter(|attr| class_list(&attr.value).is_none())
            .map(|attr| {
                let value = match self.baked_id_expr(tag, attr) {
                    Some(baked) => PropValue::Given(baked),
                    None => self.component_attr_value(attr),
                };
                let arg = args.iter().any(|arg| std::ptr::eq(*arg, *attr));
                value.setter(&attr.key, arg)
            })
            .collect();
        setters.push_str(&self.surface_setters(el, props_attrs));
        setters.push_str(recipes);
        if self.previewed == tag.rsplit("::").next() {
            setters.push_str(&format!(".__preview_actions(&{})", crate::preview::ACTIONS));
        }
        format!("{}::props(){setters}.build()", props_type(tag))
    }

    /// The attributes of a preview's root component call that its controls can change: each written as a literal (a string, a number, a flag or a bool, a hex color, a `Path::Variant`, a word of the vocabulary) and not an id the package bakes. A value reading `$state` or a closure stays as written, and so does anything else that is an expression.
    pub(crate) fn implicit_args<'e>(&self, el: &'e Element) -> Vec<&'e Attr> {
        el.attributes
            .iter()
            .filter(|attr| is_prop_attr(&attr.key))
            .filter(|attr| {
                crate::preview::is_literal(&attr.value)
                    || matches!(&attr.value, Value::Expr(text) if self.is_vocabulary_word(text.trim()))
            })
            .filter(|attr| self.baked_id_expr(&el.tag, attr).is_none())
            .collect()
    }

    /// The value of a prop that names an asset by id — `icon name:"mdi:home"` or `button icon:"mdi:home"` where `[telar.icons]` configures icons — or `None` for every other prop, which takes the ordinary emission.
    ///
    /// A literal becomes the `(id, Arc<data>, monochrome)` triple the artifact answers for it where the package bakes it, or the id spelled in full where it resolves at run time, so a bare name is read in the default set here and a bare name with none is a `compile_error!` on its line. A value that is not a literal is a `compile_error!` naming runtime mode where every id must be baked; anywhere else it reaches the component as written, for its runtime source.
    fn baked_id_expr(&self, tag: &str, attr: &Attr) -> Option<String> {
        let name = tag.rsplit("::").next().unwrap_or(tag);
        let assets = self.assets?;
        let resolved = match &attr.value {
            Value::Quoted(id) => assets.literal_id(name, &attr.key, id.as_str().trim())?,
            _ => match assets.id_baking(name, &attr.key)? {
                (kind, IdBaking::Required) => {
                    Err(AssetContext::dynamic_id_message(kind, name, &attr.key))
                }
                _ => return None,
            },
        };
        Some(resolved.unwrap_or_else(|message| format!("compile_error!({message:?})")))
    }

    /// Every class a component call hands the callee's surfaces, one setter per surface: `sidebar @flat` amends the **principal surface** through `.style(…)`, and `sidebar header_style:@flat` the header **part** through `.header_style(…)`. Several classes stack the same way in both places, the later winning — `sidebar @flat @dense`, `header_style:(@flat @dense)` — the parens being the value's delimiters, as any value holding a space takes them.
    ///
    /// A class list carrying none of the surface properties sets nothing: silently on the principal surface, and on a part with the error [`Self::paintless_part_errors`] gives.
    fn surface_setters(&self, el: &Element, props_attrs: &[&Attr]) -> String {
        let parts = props_attrs.iter().filter_map(|attr| {
            let classes = class_list(&attr.value)?.ok()?;
            crate::registry::is_part_style_key(&attr.key).then_some((attr.key.as_str(), classes))
        });
        std::iter::once(("style", el.classes.clone()))
            .chain(parts)
            .filter_map(|(setter, classes)| {
                let amendment = self.class_surface_style(&classes)?;
                Some(format!(".{setter}({amendment})"))
            })
            .collect()
    }

    /// Why a part would be handed nothing: its classes are all declared and none says anything a surface takes. The principal surface is not held to this, since a class on the call itself may be there for something else.
    pub(super) fn paintless_part_errors(&self, el: &Element) -> Vec<String> {
        if crate::registry::is_builtin_tag(&el.tag) {
            return Vec::new();
        }
        el.attributes
            .iter()
            .filter(|attr| crate::registry::is_part_style_key(&attr.key))
            .filter_map(|attr| Some((attr, class_list(&attr.value)?.ok()?)))
            .filter(|(_, classes)| {
                classes
                    .iter()
                    .all(|name| self.classes.iter().any(|class| &class.name == name))
            })
            .filter(|(_, classes)| self.class_surface_style(classes).is_none())
            .map(|(attr, classes)| {
                format!(
                    "`{}:{}` hands the part nothing: a part takes `{}` from its classes, and `{}` names none of them",
                    attr.key,
                    class_value(&classes),
                    SURFACE_PAINT.join("`, `"),
                    written_classes(&classes),
                )
            })
            .collect()
    }

    /// One surface's classes, compiled into the amendment its setter takes.
    ///
    /// An inline attr on a component call is a prop; a class reaches the component's principal surface, so `menu @squared` reshapes the menu as `box @squared` reshapes the box.
    ///
    /// Only the properties the class actually names are applied, as an amendment to the style the component worked out for itself. A class saying `radius:0` must not cost a menu its border, its shadow or its hover fill — rebuilding the whole `RectStyle` the way a `box` does would do exactly that, because a box's style has no author but the class.
    ///
    /// A component with no principal surface — a layout, a fragment, a thing that paints three boxes and can't say which one you meant — has nothing a class could honestly mean. The setter is emitted anyway, so rustc says there is no `style` prop, on the author's line, rather than the class being dropped silently.
    fn class_surface_style(&self, classes: &[String]) -> Option<String> {
        let attrs = self.class_attrs(classes);
        let find = |key: &str| {
            attrs
                .iter()
                .find(|attr| attr.key == key)
                .map(|attr| attr.value.text())
                .filter(|value| crate::gradient::split_call(value).is_none())
        };

        let mut chain = String::new();
        let gradient = self.gradient_of(&attrs, "fill");
        if let Some(gradient) = &gradient {
            let _ = write!(chain, ".with_fill(Paint::Gradient({gradient}))");
        } else if let Some(fill) = find("fill") {
            let _ = write!(chain, ".with_fill({})", self.color_expr(fill, None));
        }
        if let Some(stroke) = find("stroke") {
            let width = match find("stroke_width") {
                None => "1.0".to_string(),
                Some(w) if crate::edges::tokens(w).len() > 1 => {
                    let message = format!(
                        "`stroke_width:{w}` names one width per side, and a class on a component strokes its surface with one"
                    );
                    format!("compile_error!({message:?})")
                }
                Some(w) => crate::style::number_or_error(w, self.theme_access),
            };
            let _ = write!(
                chain,
                ".with_border(Border::uniform({}, {width}))",
                self.color_expr(stroke, None),
            );
        }
        if let Some(radius) = find("radius") {
            let _ = write!(
                chain,
                ".with_radius(BorderRadius::all({}))",
                crate::style::format_radius(radius, self.theme_access)
                    .unwrap_or_else(|message| format!("compile_error!({message:?})"))
            );
        }
        if chain.is_empty() {
            return None;
        }
        let raw: Vec<&str> = SURFACE_PAINT
            .iter()
            .filter_map(|key| attrs.iter().find(|attr| attr.key == *key))
            .map(|attr| attr.value.text())
            .collect();
        let rect = if gradient.is_some() { "r" } else { "_" };
        let closure = self.owning(
            &raw,
            &format!("move |__s: RectStyle, {rect}: Rect| __s{chain}"),
        );
        Some(closure)
    }

    /// Emits a `children` placeholder, `children props.header [with:value] [in:ctx | member_of:group]`: builds the `Children` its expression names where it stands, or the `Template` from the value `with:` names, and splices them into the enclosing container's child accumulator, with `ctx` readable to them when `in:` provides one, or as members of `group` when `member_of:` names one. Dynamic, so the container builds a child vec (see `forces_child_vec`).
    ///
    /// Built here rather than once up front, so the children are made under the owner of the node they are placed in and see that node's `theme:` and every context provided around it, exactly as a child written inline there would. Each placement builds its own.
    pub(super) fn emit_children_placeholder(&mut self, el: &Element) -> ChildEmit {
        let pad = self.indent_str();
        let recipe = match placeholder_recipe(el) {
            Ok(recipe) => self.named_value(&recipe.key, recipe.value_start),
            Err(message) => {
                return ChildEmit::Dynamic {
                    code: format!("{pad}compile_error!({message:?});"),
                };
            }
        };
        let provided = |key: &str| el.attributes.iter().find(|a| a.key == key);
        let value =
            provided(crate::registry::WITH_ATTR).map(|value| self.placeholder_context_arg(value));
        let arguments = |context: Option<&Attr>| {
            value
                .iter()
                .cloned()
                .chain(context.map(|context| self.placeholder_context_arg(context)))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let built = match (provided("in"), provided("member_of")) {
            (Some(_), Some(_)) => {
                return ChildEmit::Dynamic {
                    code: format!(
                        "{pad}compile_error!({:?});",
                        "`children` takes `in:` or `member_of:`, not both: a context the members read too can travel in the membership itself"
                    ),
                };
            }
            (Some(context), None) => {
                format!("{recipe}.build_with({})?", arguments(Some(context)))
            }
            (None, Some(group)) => {
                format!(
                    "{recipe}.build_with_membership({})?",
                    arguments(Some(group))
                )
            }
            (None, None) => format!("{recipe}.build({})?", arguments(None)),
        };
        let placed = match self.child_sinks.last() {
            Some(ChildSink::Markup | ChildSink::Runs) => {
                format!("::telar::__markup::MarkupNode::nodes(__m, {built});")
            }
            Some(ChildSink::Slots) => {
                format!("__slots.extend({built}.into_iter().map(ChildSlot::stat));")
            }
            _ => format!("__children.extend({built});"),
        };
        if el.children.is_empty() {
            return ChildEmit::Dynamic {
                code: format!("{pad}{placed}"),
            };
        }
        // The body stands in for what the call handed when it handed nothing.
        let mut code =
            format!("{pad}if {recipe}.is_handed() {{\n{pad}    {placed}\n{pad}}} else {{\n");
        self.indent += 1;
        self.emit_branch_into_children(&el.children, &mut code);
        self.indent -= 1;
        let _ = write!(code, "\n{pad}}}");
        ChildEmit::Dynamic { code }
    }

    /// `expr`, written at `start`, as the value it names, marked so a cursor on it maps to the generated code: the recipe a placeholder builds, the amendment a surface takes. A `$` would read it, which neither takes, so one is refused where it is written.
    pub(super) fn named_value(&self, expr: &str, start: usize) -> String {
        if expr.contains('$') {
            let message = format!(
                "`{expr}` reads a value, and what goes here is the value itself: write it without the `$`, as `{}`",
                expr.replace('$', "")
            );
            return format!("compile_error!({message:?})");
        }
        format!("{}{expr}", expr_marker(start, expr.len()))
    }

    /// The `in:` value a placeholder builds its children inside. A lone `[logic]` binding is cloned wherever the placement may run again or another placement still needs it, as a component prop is.
    fn placeholder_context_arg(&self, attr: &Attr) -> String {
        let text = attr.value.text();
        let lead = text.len() - text.trim_start().len();
        let value = text.trim();
        let (start, expr) = match super::redundant_parens(value) {
            Some(inner) => (attr.value_start + lead + 1, inner),
            None => (attr.value_start + lead, value),
        };
        let marker = expr_marker(start, expr.len());
        let written = format!("{marker}{expr}");
        self.by_value(expr, written.clone()).unwrap_or(written)
    }

    /// Converts a component attribute to what its setter is handed:
    /// - a quoted attr (`label:"text"`) becomes a string literal, a `t"…"` key a catalog lookup, and a string with `{…}` holes the closure formatting it;
    /// - a bare flag (`elevated`) or `true`/`false` becomes a `bool`;
    /// - a closure (`on_tap(|| $x += 1)`) becomes a `move` closure with `$signal`s cloned in, which the prop converts into what it holds; a callback prop's setter takes the closure itself, so its arguments are inferred from the [`Handler`](telar::Handler) it fills;
    /// - numbers become `Int`/`Float`, a hex color a `Color`;
    /// - a bare lowercase word no binding of the file is named (`size:small`) becomes that name in `telar::__markup::kw`, which is the value itself (`ControlSize::Small`);
    /// - a name (a binding, a `props` place, a path like `Variant::Ghost`) is handed over as it is, to the prop's `__forward_` setter, since the markup cannot say what it holds: a callback prop takes there a closure, a `Handler` or an `Option` of one;
    /// - anything else, a lone `$signal` included, is worked out by a closure handed to the prop's `__follow_` setter, so the prop's type decides whether it follows what the closure reads.
    fn component_attr_value(&self, attr: &Attr) -> PropValue {
        let v = match &attr.value {
            Value::Quoted(text) => return self.quoted_prop(text, attr.value_start),
            Value::Flag => return PropValue::Given("true".to_string()),
            value => value.text().trim(),
        };
        if v == "true" || v == "false" {
            return PropValue::Given(v.to_string());
        }
        // The delimiting parens come off first: they are the value's delimiters, not part of the closure.
        let (v, delimiters) = match super::redundant_parens(v) {
            Some(inner) => (inner, 1),
            None => (v, 0),
        };
        if v.starts_with('|') || v.starts_with("move |") {
            return PropValue::Given(self.emit_closure_value(attr));
        }
        if v.starts_with('#') {
            return PropValue::Color(hex_to_color_expr(v));
        }
        // Handed over untyped, since only the prop knows whether `3` is a `u8` or an `f32`: see `telar::__markup::PropNumber`.
        if let Ok(n) = v.parse::<i64>() {
            return PropValue::Given(format!("::telar::__markup::Int({n})"));
        }
        if let Ok(n) = v.parse::<f32>() {
            return PropValue::Given(format!("::telar::__markup::Float({})", format_f32(n)));
        }
        // Includes the delimiting paren stripped above: `value_start` still points at it, so a span built from `v` would start one byte early and end one short.
        let lead = attr.value.text().len() - attr.value.text().trim_start().len() + delimiters;
        // Cloned only where the clone is load-bearing, since cloning would demand `Clone` of every forwarded binding — which a `Box<dyn Fn() -> T>` prop can never satisfy.
        let written = format!("{}{v}", expr_marker(attr.value_start + lead, v.len()));
        if let Some(taken) = self.by_value(v, written.clone()) {
            return PropValue::Named(taken);
        }
        if self.is_vocabulary_word(v) {
            return PropValue::Given(vocabulary_word(v, attr.value_start + lead));
        }
        if v.split("::").all(telar_project::is_plain_identifier) {
            return PropValue::Named(written);
        }
        if crate::rust::is_const_expr(v) {
            return PropValue::Given(written);
        }
        let read = match v.contains('$') {
            true => substitute_reads(v, self.theme_access),
            false => written,
        };
        PropValue::Followed(self.owning(&[v], &format!("move || {read}")))
    }

    /// A quoted prop, read as text: a string literal while it has no `{…}` hole, and otherwise the closure formatting it, which the prop follows or takes once as its type says.
    fn quoted_prop(&self, text: &QuotedText, start: usize) -> PropValue {
        match self.interpolation(text, Some(start), false) {
            super::interp::Interpolated::Literal(text) => PropValue::Given(format!("{text:?}")),
            super::interp::Interpolated::Formatted { .. } => {
                PropValue::Followed(self.text_closure(text, start))
            }
        }
    }
}

/// What a component call hands one of its props.
enum PropValue {
    /// A value that reads nothing as it is written, handed to the prop's setter.
    Given(String),
    /// A value the markup names, handed to the prop's `__forward_` setter.
    Named(String),
    /// A closure working the value out, handed to the prop's `__follow_` setter.
    Followed(String),
    /// A color written as `#hex`: handed through the `__follow_` setter, since only that one converts it into what the prop holds (a color into a `Tone`), except as a preview's arg, which its control sets as the color it is.
    Color(String),
}

impl PropValue {
    /// The setter call handing this value to the prop `key`, read through the preview's args when it is one.
    fn setter(self, key: &str, arg: bool) -> String {
        let read_arg =
            |value: String| format!("::telar::__preview_arg!(__preview, {key:?}, {value})");
        match (self, arg) {
            (Self::Given(value) | Self::Color(value), true) => {
                format!(".{key}({})", read_arg(value))
            }
            (Self::Given(value), false) => format!(".{key}({value})"),
            (Self::Named(value), true) => format!(".__forward_{key}({})", read_arg(value)),
            (Self::Named(value), false) => format!(".__forward_{key}({value})"),
            (Self::Followed(read), _) => format!(".__follow_{key}({read})"),
            (Self::Color(color), false) => format!(".__follow_{key}(move || {color})"),
        }
    }
}

/// `word`, written at `start`, as the value of that name in `telar::__markup::kw`, its own text mapped back so a word no axis has is rustc's error on it.
pub(crate) fn vocabulary_word(word: &str, start: usize) -> String {
    format!(
        "::telar::__markup::kw::{}{word}",
        expr_marker(start, word.len())
    )
}

impl ViewGen<'_> {
    /// `canvas paint:(|rect| …) width:200 height:120` — a leaf the renderer hands its own rect to draw into.
    ///
    /// **This is the tag the `widget` escape existed for.** `Canvas` is a `ui-core` primitive with no tag of its own, so the only way to place one was to build it in `[logic]` and splice the binding — which is also why a `widget` could never sit inside anything that rebuilds: a built widget cannot be made twice. Named as a tag, it is constructed where it is placed, and the question stops arising.
    pub(super) fn emit_canvas(&mut self, el: &Element) -> ChildEmit {
        let var = self.next_variable_name("canvas");
        let pad = self.indent_str();
        let Some(paint) = el.attributes.iter().find(|a| a.key == "paint") else {
            let msg = "`canvas` needs a `paint:` closure — `canvas paint:(|rect| …)`";
            return ChildEmit::Simple {
                name: format!("compile_error!({msg:?})"),
                code: String::new(),
            };
        };
        let style = self.make_layout_style(&el.tag, &el.attributes);
        // Deliberately not the prop ladder: that resolves a bare lowercase name against the theme, so a drawing called `draw_paths` came out as a color constant.
        let (text, offset) = super::unparenthesized(paint);
        let closure = match text.starts_with('|') || text.starts_with("move |") {
            true => self.emit_closure_value(paint),
            false => {
                let written = format!(
                    "{}{text}",
                    expr_marker(paint.value_start + offset, text.len())
                );
                self.by_value(text, written.clone()).unwrap_or(written)
            }
        };
        let follows = self.style_follows_call(&var, &el.tag, &el.attributes, &style, &pad);
        let code = format!("{pad}let {var} = Canvas::new({style}, {closure})?;{follows}");
        ChildEmit::Simple { name: var, code }
    }
}

/// The `Props` type belonging to `tag`, which may be a path.
///
/// Only the last segment is the component's name, so `topbar::strip` wants `topbar::StripProps` — Pascal- casing the whole path would ask for a `TopbarstripProps` that exists nowhere. A bare tag keeps resolving however it did: through the crate root today, through an author's `use` once tags are paths.
pub(crate) fn props_type(tag: &str) -> String {
    match tag.rsplit_once("::") {
        Some((module, name)) => format!("{module}::{}Props", to_pascal_case(name)),
        None => to_pascal_case(tag) + "Props",
    }
}

/// A component call taken apart, so a markup sink can hold its props and build its item where the prop's type says.
struct ComponentCall {
    /// What precedes the call, inside a block of its own: the errors routing its children found, and the recipe each prop its children are routed to is bound to. Empty for a call with no children.
    before: String,
    /// The props argument, `TagProps::props()….build()`.
    props: String,
    /// The binding the item the call builds takes.
    var: String,
    /// The statements placing that item, each on a line of its own; empty for a call that places nothing.
    placed: String,
}

struct Routed {
    recipes: Vec<Recipe>,
    /// A child whose `slot:` names no field, or whose `with:` its prop's other children do not share, and the line it sits on.
    errors: Vec<(usize, String)>,
}

struct Recipe {
    prop: String,
    nodes: Vec<ViewNode>,
    /// The pattern its children name the value they are built from with, `with:node`, for a prop that is a `Template`; `None` for one that is `Children`.
    binding: Option<Binding>,
    /// Whether any of its children is handed, where each says so with `handed:`; `None` where one goes whatever the rest say.
    handed: Option<String>,
}

/// What a child handed through a `Template` prop names the value it is built from: the pattern, and where its text starts in the source.
#[derive(Clone, PartialEq)]
struct Binding {
    pattern: String,
    start: usize,
}

/// Bare children go to `children` and a child written with `slot:"header"` to `header`, its `slot:` consumed; the props come in the order they first appear. An `if`, a `for` or a `match`, and a placement of a view, goes whole where the elements it holds say, all of them the same. A view `let` goes into every recipe holding a child after it, since a later sibling in any of them may read it, and a comment into the recipe of the child it precedes.
///
/// A prop whose children write `with:` is a `Template` built from the value it names, its `with:` consumed too: every child handed through it names the same binding, since they are built in one closure taking one value.
fn route_children(children: &[ViewNode]) -> Routed {
    let mut errors = Vec::new();
    let props: Vec<Option<String>> = children
        .iter()
        .map(|child| match child {
            ViewNode::LetStmt(_) | ViewNode::Comment(_) => None,
            _ => handed_through(child).unwrap_or_else(|error| {
                errors.push(error);
                None
            }),
        })
        .collect();

    let mut order: Vec<&String> = Vec::new();
    for prop in props.iter().flatten() {
        if !order.contains(&prop) {
            order.push(prop);
        }
    }
    let next_prop = |from: usize| {
        children[from..]
            .iter()
            .zip(&props[from..])
            .find(|(node, _)| !matches!(node, ViewNode::LetStmt(_) | ViewNode::Comment(_)))
            .and_then(|(_, prop)| prop.as_ref())
    };
    let recipes = order
        .into_iter()
        .map(|prop| {
            let nodes: Vec<ViewNode> = children
                .iter()
                .enumerate()
                .filter_map(|(at, node)| match node {
                    ViewNode::LetStmt(_) => props[at..]
                        .iter()
                        .any(|later| later.as_ref() == Some(prop))
                        .then(|| node.clone()),
                    ViewNode::Comment(_) => (next_prop(at) == Some(prop)).then(|| node.clone()),
                    _ => (props[at].as_ref() == Some(prop)).then(|| node.clone()),
                })
                .collect();
            let binding = recipe_binding(prop, &nodes).unwrap_or_else(|(line, message)| {
                errors.push((line, message));
                None
            });
            let (handed, mut nodes) = settle_handed(nodes, binding.is_some(), &mut errors);
            for_each_handed(&mut nodes, &mut |el| {
                el.attributes.retain(|a| {
                    ![
                        crate::registry::SLOT_ATTR,
                        crate::registry::WITH_ATTR,
                        crate::registry::HANDED_ATTR,
                    ]
                    .contains(&a.key.as_str())
                });
            });
            Recipe {
                prop: prop.clone(),
                nodes,
                binding,
                handed,
            }
        })
        .collect();
    Routed { recipes, errors }
}

/// What the `handed:` of a prop's children comes to: whether any of them is handed, where every one says so, and the children, each one that may be left out beside others under an `if` of its own condition.
fn settle_handed(
    nodes: Vec<ViewNode>,
    templated: bool,
    errors: &mut Vec<(usize, String)>,
) -> (Option<String>, Vec<ViewNode>) {
    let is_child = |node: &ViewNode| !matches!(node, ViewNode::LetStmt(_) | ViewNode::Comment(_));
    let conditions: Vec<Option<HandedWhile>> = nodes
        .iter()
        .map(|node| {
            handed_while(node, templated).unwrap_or_else(|error| {
                errors.push(error);
                None
            })
        })
        .collect();
    let settled: Option<Vec<String>> = nodes
        .iter()
        .zip(&conditions)
        .filter(|(node, _)| is_child(node))
        .map(|(_, condition)| condition.as_ref().map(HandedWhile::marked))
        .collect();
    let alone = nodes.iter().filter(|node| is_child(node)).count() == 1;
    let nodes = nodes
        .into_iter()
        .zip(conditions)
        .map(|(node, condition)| match condition {
            Some(condition) if !alone => ViewNode::IfBlock(IfBlock {
                condition: condition.text,
                condition_start: condition.start,
                then_branch: vec![node],
                else_branch: None,
                else_note: None,
                line: condition.line,
            }),
            _ => node,
        })
        .collect();
    let settled = settled.map(|conditions| match conditions.as_slice() {
        [condition] => condition.clone(),
        several => format!("({})", several.join(") || (")),
    });
    (settled, nodes)
}

/// The condition a child of a call says with `handed:`, where it starts in the source and the line of the element saying it.
#[derive(Clone)]
struct HandedWhile {
    text: String,
    start: usize,
    line: usize,
}

impl HandedWhile {
    /// The condition as the call reads it, its own text mapped back to the source.
    fn marked(&self) -> String {
        format!("{}{}", expr_marker(self.start, self.text.len()), self.text)
    }
}

/// The condition `node` is handed under, `None` where it says none, or why what it says is no condition and the line saying it. A block goes whole, so each element in it says the same.
fn handed_while(node: &ViewNode, templated: bool) -> Result<Option<HandedWhile>, (usize, String)> {
    let mut said: Option<Option<HandedWhile>> = None;
    for el in handed(std::slice::from_ref(node)) {
        let attr = el
            .attributes
            .iter()
            .find(|a| a.key == crate::registry::HANDED_ATTR);
        let condition = match attr {
            None => None,
            Some(attr) => {
                let error = |message: &str| Err((el.line, message.to_string()));
                let Value::Expr(written) = &attr.value else {
                    return error(
                        "`handed:` takes a condition, `handed:clearable` or `handed:(…)`",
                    );
                };
                if templated {
                    return error(
                        "`handed:` goes with a child handed through a `Children` prop, and `with:` hands this one through a `Template`: write an `if` around it",
                    );
                }
                if written.contains('$') {
                    return error(
                        "whether a child is handed is settled once, as the call is built, so `handed:` reads no `$state`: write an `if` around the child for what comes and goes",
                    );
                }
                let (text, offset) = super::unparenthesized(attr);
                Some(HandedWhile {
                    text: text.to_string(),
                    start: attr.value_start + offset,
                    line: el.line,
                })
            }
        };
        match &said {
            Some(first)
                if first.as_ref().map(|c| &c.text) != condition.as_ref().map(|c| &c.text) =>
            {
                return Err((
                    el.line,
                    "a block is handed whole or not at all, so every element in it says the same `handed:`"
                        .to_string(),
                ));
            }
            Some(_) => {}
            None => said = Some(condition),
        }
    }
    Ok(said.flatten())
}

/// The binding the children handed through `prop` are built from, `None` when none of them names one, or why they disagree and the line of the first that does: one naming none, or another binding.
fn recipe_binding(prop: &str, nodes: &[ViewNode]) -> Result<Option<Binding>, (usize, String)> {
    let mut named: Option<Binding> = None;
    let mut unnamed: Option<usize> = None;
    for el in handed(nodes) {
        let Some(attr) = el
            .attributes
            .iter()
            .find(|a| a.key == crate::registry::WITH_ATTR)
        else {
            unnamed.get_or_insert(el.line);
            continue;
        };
        let binding = binding_of(attr).map_err(|message| (el.line, message))?;
        match &named {
            Some(first) if first.pattern != binding.pattern => {
                return Err((
                    el.line,
                    format!(
                        "every child handed through `{prop}` is built from one value, so each names it alike: `with:{}`, where this one writes `with:{}`",
                        first.pattern, binding.pattern
                    ),
                ));
            }
            Some(_) => {}
            None => named = Some(binding),
        }
    }
    match (named, unnamed) {
        (Some(binding), Some(line)) => Err((
            line,
            format!(
                "`{prop}` is built from a value its other children name with `with:{}`, so this child names it too",
                binding.pattern
            ),
        )),
        (named, _) => Ok(named),
    }
}

/// The pattern `with:` names, or why it names none: a binding is written bare, `with:node`, or as a pattern in parens.
fn binding_of(attr: &Attr) -> Result<Binding, String> {
    let Value::Expr(text) = &attr.value else {
        return Err(
            "`with:` names the value this child is built from as a binding, `with:node`, not as text or a flag"
                .to_string(),
        );
    };
    let lead = text.len() - text.trim_start().len();
    let written = text.trim();
    let (start, pattern) = match super::redundant_parens(written) {
        Some(inner) => (attr.value_start + lead + 1, inner),
        None => (attr.value_start + lead, written),
    };
    Ok(Binding {
        pattern: pattern.to_string(),
        start,
    })
}

/// The pattern a child of a component call names the value it is built from with, `with:node`, while that child is still in the markup; `None` for every other element, a `children` placeholder's `with:` being the value it builds with.
pub(super) fn template_binding(el: &Element) -> Option<&str> {
    if el.tag == "children" {
        return None;
    }
    let attr = el
        .attributes
        .iter()
        .find(|a| a.key == crate::registry::WITH_ATTR)?;
    let Value::Expr(text) = &attr.value else {
        return None;
    };
    let written = text.trim();
    Some(super::redundant_parens(written).unwrap_or(written))
}

/// The elements a call is handed by `nodes`: those standing there, and those the blocks among them build.
fn handed(nodes: &[ViewNode]) -> Vec<&Element> {
    let mut elements = Vec::new();
    for node in nodes {
        match node {
            ViewNode::Element(el) => elements.push(el),
            ViewNode::IfBlock(block) => {
                elements.extend(handed(&block.then_branch));
                elements.extend(handed(block.else_branch.as_deref().unwrap_or_default()));
            }
            ViewNode::ForBlock(block) => elements.extend(handed(&block.body)),
            ViewNode::MatchBlock(block) => {
                elements.extend(block.arms.iter().flat_map(|arm| handed(&arm.body)));
            }
            ViewNode::Placement(placement) => elements.extend(handed(&placement.body)),
            ViewNode::LetStmt(_) | ViewNode::Comment(_) => {}
        }
    }
    elements
}

/// Runs `change` on each element [`handed`] finds in `nodes`.
fn for_each_handed(nodes: &mut [ViewNode], change: &mut impl FnMut(&mut Element)) {
    for node in nodes {
        match node {
            ViewNode::Element(el) => change(el),
            ViewNode::IfBlock(block) => {
                for_each_handed(&mut block.then_branch, change);
                for_each_handed(block.else_branch.as_deref_mut().unwrap_or_default(), change);
            }
            ViewNode::ForBlock(block) => for_each_handed(&mut block.body, change),
            ViewNode::MatchBlock(block) => {
                for arm in &mut block.arms {
                    for_each_handed(&mut arm.body, change);
                }
            }
            ViewNode::Placement(placement) => for_each_handed(&mut placement.body, change),
            ViewNode::LetStmt(_) | ViewNode::Comment(_) => {}
        }
    }
}

/// The prop `child` is handed through: the one its `slot:` names, or that every element of a block names alike, and `children` where none is named. The error is the line of the element that names another, or no Rust field.
fn handed_through(child: &ViewNode) -> Result<Option<String>, (usize, String)> {
    let mut through: Option<String> = None;
    for el in handed(std::slice::from_ref(child)) {
        let slot = el
            .attributes
            .iter()
            .find(|a| a.key == crate::registry::SLOT_ATTR);
        let prop = match slot {
            Some(slot) => slot_prop(slot.value.text()).map_err(|message| (el.line, message))?,
            None => CHILDREN_PROP.to_string(),
        };
        match &through {
            Some(first) if *first != prop => {
                return Err((
                    el.line,
                    format!(
                        "a block is handed whole through one prop, so every element in it names it alike: the first goes through `{first}` and this one through `{prop}`. Write a block for each"
                    ),
                ));
            }
            Some(_) => {}
            None => through = Some(prop),
        }
    }
    Ok(Some(through.unwrap_or_else(|| CHILDREN_PROP.to_string())))
}

/// The pattern the elements of a block handed to a `Template` prop name its value with, which the block's own condition reads too.
pub(super) fn block_binding(block: &ViewNode) -> Option<&str> {
    handed(std::slice::from_ref(block))
        .into_iter()
        .find_map(template_binding)
}

const CHILDREN_PROP: &str = "children";

fn slot_prop(name: &str) -> Result<String, String> {
    let name = name.trim();
    match syn::parse_str::<syn::Ident>(name) {
        Ok(_) => Ok(name.to_string()),
        Err(_) => Err(format!(
            "`slot:\"{name}\"` names the prop this child is handed through, so it has to be a Rust field name"
        )),
    }
}

/// The positional expression a `children` placeholder places, or why the line is not one: a placeholder places one `Children` prop, named by its expression.
fn placeholder_recipe(el: &Element) -> Result<&Attr, String> {
    if let Some(name) = el.attributes.iter().find(|a| a.key == "name") {
        let field = name.value.text().trim();
        return Err(format!(
            "`children` places a `Children` prop: write `children props.{field}`, with `#[props(default)] pub {field}: Children` in `Props`"
        ));
    }
    let mut operands = el.attributes.iter().filter(|a| a.value.is_flag());
    match (operands.next(), operands.next()) {
        (Some(recipe), None) => Ok(recipe),
        (None, _) => Err(
            "`children` places a `Children` prop: write `children props.children`, with `#[props(default)] pub children: Children` in `Props`"
                .to_string(),
        ),
        (Some(_), Some(extra)) => Err(format!(
            "`children` places one `Children`, and `{}` is a second",
            extra.key
        )),
    }
}

/// The classes a value names, `@flat` or `(@flat @dense)`, or `None` for a value that names none. A value that starts as a class list and is not one is the `Err` saying so.
pub(super) fn class_list(value: &Value) -> Option<Result<Vec<String>, String>> {
    let Value::Expr(text) = value else {
        return None;
    };
    let text = text.trim();
    let listed = super::redundant_parens(text).unwrap_or(text).trim();
    if !listed.starts_with('@') {
        return None;
    }
    let names = listed.split_whitespace().map(|token| {
        token
            .strip_prefix('@')
            .filter(|name| {
                !name.is_empty()
                    && name
                        .chars()
                        .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
            })
            .map(str::to_string)
            .ok_or_else(|| {
                format!(
                    "`{text}` is no class list: a part takes `@name`, or `(@first @second)` for several, the later winning"
                )
            })
    });
    Some(names.collect())
}

/// The properties of a class that reach a component's surface.
const SURFACE_PAINT: &[&str] = &["fill", "stroke", "stroke_width", "radius"];

fn written_classes(classes: &[String]) -> String {
    classes
        .iter()
        .map(|name| format!("@{name}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// `classes` spelled as the value of a part's key.
fn class_value(classes: &[String]) -> String {
    match classes.len() {
        1 => written_classes(classes),
        _ => format!("({})", written_classes(classes)),
    }
}

/// Why each attribute of `el` whose value is a class list cannot hand it over: the list is malformed, its key names no part, or `el` is no component call.
pub(super) fn class_value_errors(el: &Element) -> Vec<String> {
    let component = !crate::registry::is_builtin_tag(&el.tag);
    el.attributes
        .iter()
        .filter_map(|attr| {
            let classes = match class_list(&attr.value)? {
                Ok(classes) => classes,
                Err(message) => return Some(message),
            };
            let written = written_classes(&classes);
            let as_value = class_value(&classes);
            let (key, tag) = (&attr.key, &el.tag);
            if component && crate::registry::STATE_STYLE_KEYS.contains(&key.as_str()) {
                None
            } else if !component {
                Some(format!(
                    "`{key}:@…` hands a class to a component's part, and `{tag}` is no component: its classes go on the element, `{tag} {written}`"
                ))
            } else if key == "style" {
                Some(format!(
                    "`style:@…` names the principal surface, which takes its classes on the call itself: `{tag} {written}`"
                ))
            } else if !crate::registry::is_part_style_key(key) {
                Some(format!(
                    "`{key}:@…` hands a class to a part, and a part's prop is named for it, `<part>_style`: `{key}_style:{as_value}`"
                ))
            } else {
                None
            }
        })
        .collect()
}

/// Whether `key` on a component call is one of the callee's props, rather than one the call keeps for itself, the same list `#[derive(Props)]` refuses a field of.
fn is_prop_attr(key: &str) -> bool {
    telar_project::call_keys::kept_by_the_call(key).is_none()
}

/// Why each key a component call once took under another name, `a11y_lang:` or a placement key's longer name, names nothing; a built-in tag's are among its unknown attributes.
pub(super) fn former_key_errors(el: &Element) -> Vec<String> {
    if crate::registry::is_builtin_tag(&el.tag) {
        return Vec::new();
    }
    el.attributes
        .iter()
        .filter_map(|attr| match attr.key.as_str() {
            crate::registry::FORMER_LANG_ATTR => Some(crate::registry::former_lang_error(&el.tag)),
            key => telar_project::call_keys::former_placement_key(key)
                .map(|now| crate::registry::former_key_error(key, now)),
        })
        .collect()
}

/// Why `handed:` on `el` says nothing: like `with:`, it reaches an element only where no component call routed the element and consumed it.
pub(super) fn stray_handed_error(el: &Element) -> Option<String> {
    el.attributes
        .iter()
        .any(|attr| attr.key == crate::registry::HANDED_ATTR)
        .then(|| {
            format!(
                "`handed:` says whether a component call hands over one of its children, and this `{}` is no child of a component call: write an `if` around it",
                el.tag
            )
        })
}

/// Why `with:` on `el` names nothing: it reaches an element only where no component call routed the element and consumed it, so the element is no child handed through a prop. A `children` placeholder's `with:` is the value it builds with, its own.
pub(super) fn stray_binding_error(el: &Element) -> Option<String> {
    let stray = el.tag != "children"
        && el
            .attributes
            .iter()
            .any(|attr| attr.key == crate::registry::WITH_ATTR);
    stray.then(|| {
        format!(
            "`with:` names the value a child handed through a component's `Template` prop is built from, and this `{}` is no child of a component call: write it on a child nested under the call, beside its `slot:`",
            el.tag
        )
    })
}

/// Why a state key on a component call names nothing: a component's states are its own, and a class reaches them through the surface it amends.
pub(super) fn state_key_errors(el: &Element) -> Vec<String> {
    if crate::registry::is_builtin_tag(&el.tag) {
        return Vec::new();
    }
    el.attributes
        .iter()
        .filter(|attr| crate::registry::STATE_STYLE_KEYS.contains(&attr.key.as_str()))
        .map(|attr| {
            format!(
                "`{}` paints a state of a `box`, and a component's states are its own: a class restyles them in every state, on the call, `{} @…`, or on a part, `<part>_style:@…`",
                attr.key, el.tag
            )
        })
        .collect()
}

/// `el` without its class-valued attributes, where it is a built-in tag that has some: [`class_value_errors`] reports them, and a `@` reaching the Rust would be a syntax error on no line of the markup.
pub(super) fn without_class_values(el: &Element) -> Option<Element> {
    let stray = |attr: &Attr| class_list(&attr.value).is_some();
    if !crate::registry::is_builtin_tag(&el.tag) || !el.attributes.iter().any(stray) {
        return None;
    }
    let mut stripped = el.clone();
    stripped.attributes.retain(|attr| !stray(attr));
    Some(stripped)
}

/// The classes `el` names in its attribute values, where it is a component call that hands them to its parts.
pub(super) fn part_class_names(el: &Element) -> Vec<String> {
    if crate::registry::is_builtin_tag(&el.tag) {
        return Vec::new();
    }
    el.attributes
        .iter()
        .filter_map(|attr| class_list(&attr.value)?.ok())
        .flatten()
        .collect()
}

/// Whether `attr` on a `children` placeholder is one [`placeholder_recipe`] reads, rather than a key the tag's attribute table answers for: its positional expression, or the retired `name:` it explains.
pub(super) fn is_placeholder_operand(attr: &Attr) -> bool {
    attr.value.is_flag() || attr.key == "name"
}

#[cfg(test)]
#[path = "component.test.rs"]
mod tests;

/// The values `el`'s own keys and its classes' are written with, as opposed to its props: what the statements applying those keys to the item it built read.
fn call_key_values<'e>(el: &'e Element, class_attrs: &'e [Attr]) -> Vec<&'e str> {
    el.attributes
        .iter()
        .chain(class_attrs)
        .filter(|attr| !is_prop_attr(&attr.key) && !attr.value.is_quoted())
        .map(|attr| attr.value.text())
        .collect()
}

/// The loop `nodes` hold and nothing else beside it but notes and `let`s, which build nothing.
fn sole_loop(nodes: &[ViewNode]) -> Option<*const ForBlock> {
    let mut built = nodes
        .iter()
        .filter(|node| !matches!(node, ViewNode::Comment(_) | ViewNode::LetStmt(_)));
    match (built.next(), built.next()) {
        (Some(ViewNode::ForBlock(block)), None) => Some(std::ptr::from_ref(block)),
        (Some(ViewNode::Placement(placement)), None) => sole_loop(&placement.body),
        _ => None,
    }
}
