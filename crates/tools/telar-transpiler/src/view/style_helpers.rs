//! Paint/layout style helpers shared across the styled emitters: classes written onto the element that names them, paint-attr merging, `RectStyle` assembly, opacity/transition closures, and `LayoutStyle` building.

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::Write;

use telar_parser::{Attr, Element, StyleClass, Value};

use crate::registry::ValueKind;
use crate::style::{PropCall, format_f32, in_application_order, layout_prop_call};

use super::ViewGen;
use super::signals::{build_rect_style, is_paint_key, substitute_reads};

impl ViewGen<'_> {
    /// `el` as if the author had written its classes' properties on it: those of each class in the order the classes are named, then the element's own. A key the element writes keeps the element's value and a key a later class gives replaces an earlier class's, so every key is written once and every emitter reads the element alone. A component call keeps its classes, which amend the surfaces it paints, since an attribute on a call is a prop.
    pub(super) fn with_classes_written<'e>(&self, el: &'e Element) -> Cow<'e, Element> {
        if el.classes.is_empty() || super::is_component_tag(&el.tag) {
            return Cow::Borrowed(el);
        }
        Cow::Owned(Element {
            attributes: self.classes_then_own(&el.classes, &el.attributes),
            classes: Vec::new(),
            ..el.clone()
        })
    }

    /// The attributes `classes` carry that `own` does not write, then `own`: every key once, the element's own value winning.
    pub(super) fn classes_then_own(&self, classes: &[String], own: &[Attr]) -> Vec<Attr> {
        let mut attrs = self.class_attrs(classes);
        attrs.retain(|attr| !own.iter().any(|written| written.key == attr.key));
        attrs.extend(own.iter().cloned());
        attrs
    }

    /// The properties `classes` carry, as attributes in the order the classes are named, a key a later class gives again replacing the earlier one's. A property has no position in this file's source (an imported one is written in another), so its value maps back to the line of the element naming it.
    pub(super) fn class_attrs(&self, classes: &[String]) -> Vec<Attr> {
        let mut attrs: Vec<Attr> = Vec::new();
        for prop in classes
            .iter()
            .filter_map(|name| self.class(name))
            .flat_map(|class| &class.props)
        {
            attrs.retain(|attr| attr.key != prop.key);
            attrs.push(Attr {
                key: prop.key.clone(),
                value: Value::Expr(prop.value.clone()),
                value_start: 0,
            });
        }
        attrs
    }

    /// The class this file declares or imports under `name`.
    pub(super) fn class(&self, name: &str) -> Option<&StyleClass> {
        self.classes.iter().find(|class| class.name == name)
    }

    /// The `Some(Shadow::new(...))` the `shadow_*` attrs ask for, or `None` when there are none. Each value is emitted as written, so `shadow_blur:$theme.elevation` follows the theme like any other paint value; only an unwritten one takes its default.
    fn shadow_expr(&self, attrs: &[Attr]) -> Option<String> {
        if !attrs.iter().any(|a| a.key.starts_with("shadow")) {
            return None;
        }
        let number = |key: &str, unwritten: &str| {
            attrs
                .iter()
                .find(|a| a.key == key)
                .map(|a| crate::style::number_or(a.value.text(), unwritten, self.theme_access))
                .unwrap_or_else(|| unwritten.to_string())
        };
        const SHADE: &str = "Color::rgba(0.0, 0.0, 0.0, 0.25)";
        let color = match attrs.iter().find(|a| a.key == "shadow_color") {
            None => SHADE.to_string(),
            Some(a) => {
                let color = self.color_expr(a.value.text(), Some(a.value_start));
                match crate::style::color_may_be_absent(a.value.text()) {
                    true => crate::style::declared_or(color, SHADE),
                    false => color,
                }
            }
        };
        Some(format!(
            "Some(Shadow::new({}, {}, {}, {color}))",
            number("shadow_x", "0.0"),
            number("shadow_y", "4.0"),
            number("shadow_blur", "8.0"),
        ))
    }

    /// Builds the `(styling closure, .opacity(..) suffix)` for a styled container from paint attributes. The closure's param is `r` only when a gradient or a `surface:` amendment needs the rendered bounds. `transitions` maps an animated property to its `motion::` curve; any `fill`/`stroke`/`opacity` it names is wrapped in the animation retarget+get block and its `Animated` handle appended to `hoists`. Any `$ident` among the paint attrs (see `color_attr_keys`) is cloned into the closure so the outer signal binding stays usable elsewhere.
    ///
    /// `surface` is a `surface:` amendment, which the finished style passes through last, so the caller's say comes after the box's own; written bare it marks the box as a principal surface and amends nothing.
    ///
    /// Each `props` place the closure reads is copied in, since the base paint and every state of one box are closures of their own reading the same props.
    pub(super) fn rect_style_pieces(
        &mut self,
        pattrs: &[Attr],
        transitions: &HashMap<String, String>,
        hoists: &mut Vec<String>,
        surface: Option<&Attr>,
    ) -> (String, String) {
        let shadow = self.shadow_expr(pattrs);
        let gradient = self.box_gradient_paint(pattrs);
        let mut solid_fill = pattrs
            .iter()
            .find(|a| a.key == "fill")
            .filter(|_| gradient.is_none())
            .map(|a| self.color_expr(a.value.text(), Some(a.value_start)));
        let mut stroke = pattrs
            .iter()
            .find(|a| a.key == "stroke")
            .map(|a| self.color_expr(a.value.text(), Some(a.value_start)));
        if let Some(curve) = transitions.get("fill")
            && let Some(fill) = solid_fill.take()
        {
            solid_fill = Some(self.wrap_transition(curve, &fill, hoists));
        }
        if let Some(curve) = transitions.get("stroke")
            && let Some(s) = stroke.take()
        {
            stroke = Some(self.wrap_transition(curve, &s, hoists));
        }
        // A color that may be absent is laid on only when present, after the rest of the paint.
        let handed = |key: &str| {
            pattrs
                .iter()
                .any(|a| a.key == key && crate::style::color_may_be_absent(a.value.text()))
                && !transitions.contains_key(key)
        };
        let absent_fill = solid_fill.take_if(|_| handed("fill"));
        let absent_stroke = stroke.take_if(|_| handed("stroke"));
        let border_widths = self.border_widths_expr(pattrs);
        let radius = self.radius_expr(pattrs);
        let gradient_needs_rect = gradient.is_some();
        let mut rect_style = build_rect_style(
            gradient,
            solid_fill,
            stroke,
            border_widths.clone(),
            shadow,
            &radius,
        );
        if let Some(fill) = absent_fill {
            rect_style.push_str(&crate::style::declared_when_handed(format!(
                ".with_fill({fill})"
            )));
        }
        if let Some(stroke) = absent_stroke {
            rect_style.push_str(&format!(
                ".declaring_if((&::telar::__markup::Handed({stroke})).declared(), |__s, __v| __s.with_border(Border::new(Paint::Solid(__v), {border_widths})))"
            ));
        }
        let surface = surface.filter(|surface| !surface.value.is_flag());
        let param = if gradient_needs_rect || surface.is_some() {
            "r"
        } else {
            "_"
        };
        if let Some(surface) = surface {
            rect_style = format!(
                "amend_surface({rect_style}, r, &{})",
                self.surface_expr(surface)
            );
        }
        let mut layer_calls = String::new();
        for (key, unset) in [("opacity", "1.0"), ("backdrop_blur", "0.0")] {
            if let Some(a) = pattrs.iter().find(|a| a.key == key) {
                let closure = self.scalar_closure(a, unset, transitions, hoists);
                let _ = write!(layer_calls, ".{key}({closure})");
            }
        }
        // Every paint value the closure reads, not just colors: a `$signal` reaching it through a radius or a border side has to be cloned in for the same reason a fill does. Opacity and backdrop blur are closures of their own.
        let raw_values: Vec<&str> = pattrs
            .iter()
            .filter(|a| {
                is_paint_key(&a.key) && !matches!(a.key.as_str(), "opacity" | "backdrop_blur")
            })
            .chain(surface)
            .map(|a| a.value.text())
            .collect();
        let closure = self.owning(&raw_values, &format!("move |{param}| {rect_style}"));
        (closure, layer_calls)
    }

    /// The amendment a `surface:` names, as the value rather than a reading of it.
    fn surface_expr(&self, attr: &Attr) -> String {
        let text = attr.value.text();
        let lead = text.len() - text.trim_start().len();
        match super::redundant_parens(text.trim()) {
            Some(inner) => self.named_value(inner, attr.value_start + lead + 1),
            None => self.named_value(text.trim(), attr.value_start + lead),
        }
    }

    /// The four border thicknesses for a box: the one width on every side while that is all the author wrote, the four sides once one is named on its own, and the hairline a `stroke` draws when no width is written at all.
    ///
    /// The one width is emitted as written, never parsed: `stroke_width:$theme.border_width` is a read the closure re-runs, where parsing it as a literal had it drawn one pixel wide whatever the theme said.
    pub(super) fn border_widths_expr(&self, pattrs: &[Attr]) -> String {
        let edges = crate::edges::collect(
            pattrs,
            "stroke_width",
            "stroke_width_",
            crate::edges::side_target,
            self.theme_access,
        );
        if let Some(all) = edges.uniform {
            return format!("[{all}; 4]");
        }
        if edges.is_empty() {
            return format!("[{}; 4]", crate::edges::HAIRLINE);
        }
        let [top, right, bottom, left] = edges.resolved("0.0");
        if edges.has_logical() {
            let (start, end) = edges.logical_args();
            format!(
                "::telar::__markup::logical_border_widths({top}, {right}, {bottom}, {left}, {start}, {end})"
            )
        } else {
            format!("[{top}, {right}, {bottom}, {left}]")
        }
    }

    /// The `BorderRadius` for a box: the one-value form while that is all the author wrote, and the four corners `BorderRadius` has always had as soon as one of them is named on its own.
    pub(super) fn radius_expr(&self, pattrs: &[Attr]) -> String {
        let edges = crate::edges::collect(
            pattrs,
            "radius",
            "radius_",
            crate::edges::corner_target,
            self.theme_access,
        );
        if let Some(all) = edges.uniform {
            return format!("BorderRadius::all({all})");
        }
        if edges.is_empty() {
            return "BorderRadius::zero()".to_string();
        }
        let [top_left, top_right, bottom_right, bottom_left] = edges.resolved("0.0");
        if edges.has_logical() {
            let (start, end) = edges.logical_args();
            return format!(
                "::telar::__markup::logical_border_radius({top_left}, {top_right}, {bottom_right}, {bottom_left}, {start}, {end})"
            );
        }
        format!(
            "BorderRadius {{ top_left: {top_left}, top_right: {top_right}, bottom_right: {bottom_right}, bottom_left: {bottom_left} }}"
        )
    }

    /// Resolves the closure a `StyledContainer` re-reads a number through, `.opacity(..)` or `.backdrop_blur(..)`: a `$signal` becomes `move || sig.get()` (cloning captured signals), a bare number stays a static `|| 0.5`, and a `transition(<key> …)` wraps the value in the animation retarget+get block backed by a hoisted `Animated`.
    fn scalar_closure(
        &mut self,
        attr: &Attr,
        unset: &str,
        transitions: &HashMap<String, String>,
        hoists: &mut Vec<String>,
    ) -> String {
        let value = attr.value.text().trim();
        let value = super::redundant_parens(value).unwrap_or(value).trim();
        let is_reactive = value.contains('$');
        let is_static = !is_reactive && value.parse::<f32>().is_ok();
        let expr = if is_reactive {
            substitute_reads(value, self.theme_access)
        } else if is_static {
            format_f32(value.parse::<f32>().unwrap())
        } else {
            value.to_string()
        };
        let expr = crate::style::declared_or(expr, unset);
        if let Some(curve) = transitions.get(attr.key.as_str()) {
            let name = self.next_transition_name();
            hoists.push(format!(
                "let {name} = motion::Animated::new({expr}, {curve});"
            ));
            self.owning(
                &[value],
                &format!("move || {{ {name}.retarget({expr}); {name}.get() }}"),
            )
        } else if is_static {
            format!("|| {expr}")
        } else {
            self.owning(&[value], &format!("move || {expr}"))
        }
    }

    /// Wraps a paint value expression in a `transition(…)` animation: hoists a persistent `Animated` seeded with the current value and returns the `{ h.retarget(value); h.get() }` block that re-targets it (a no-op when the target is unchanged) and reads the interpolated value. The `Animated` lives in the component's setup scope (built once per instance), so it persists across `view()` re-runs — the continuity requirement in F7 of the design doc.
    pub(super) fn wrap_transition(
        &mut self,
        curve: &str,
        value_expr: &str,
        hoists: &mut Vec<String>,
    ) -> String {
        let name = self.next_transition_name();
        hoists.push(format!(
            "let {name} = motion::Animated::new({value_expr}, {curve});"
        ));
        format!("{{ {name}.retarget({value_expr}); {name}.get() }}")
    }

    fn next_transition_name(&mut self) -> String {
        let name = format!("__transition_{}", self.transition_count);
        self.transition_count += 1;
        name
    }

    /// Parses every `transition(…)` attribute on `el` into `(property, curve)` pairs plus error messages surfaced as `compile_error!`. Errors: an unsupported/unparseable clause, or a property with no matching value attribute to animate.
    pub(super) fn parse_transitions(&self, el: &Element) -> (Vec<(String, String)>, Vec<String>) {
        let mut specs = Vec::new();
        let mut errors = Vec::new();
        let has_transition = el.attributes.iter().any(|a| a.key == "transition");
        if !has_transition {
            return (specs, errors);
        }
        // No loop-depth gate: a `for` here is a construction loop, so the `Animated` hoisted per iteration is already a distinct handle.
        let has_value = |prop: &str| el.attributes.iter().any(|a| a.key == prop);
        for attr in el.attributes.iter().filter(|a| a.key == "transition") {
            let (parsed, errs) = crate::transition::parse_transition_value(attr.value.text());
            errors.extend(errs);
            for spec in parsed {
                if !has_value(&spec.prop) {
                    errors.push(format!(
                        "transition `{}` has no matching `{}:` value on this element to animate",
                        spec.prop, spec.prop
                    ));
                    continue;
                }
                specs.push((spec.prop, spec.curve));
            }
        }
        (specs, errors)
    }

    /// Builds the `LayoutStyle` expression for a container: the tag's own direction, then its attributes chained on, a later one overriding an earlier.
    pub(super) fn make_layout_style(&self, tag: &str, attrs: &[Attr]) -> String {
        // A box with `contents` lays nothing out, so its tag's direction would be one more thing it cannot apply.
        let contents = attrs.iter().find(|a| a.key == "contents");
        if let Some(contents) = contents.filter(|a| !a.value.is_flag()) {
            let (condition, _) = super::unparenthesized(contents);
            let without: Vec<Attr> = attrs
                .iter()
                .filter(|a| a.key != "contents")
                .cloned()
                .collect();
            let shown: Vec<Attr> = without
                .iter()
                .filter(|a| a.key == "shown")
                .cloned()
                .chain([Attr {
                    value: telar_parser::Value::Flag,
                    ..contents.clone()
                }])
                .collect();
            return format!(
                "match {} {{ true => {}, false => {} }}",
                super::substitute_reads(condition, self.theme_access),
                self.make_layout_style(tag, &shown),
                self.make_layout_style(tag, &without)
            );
        }
        let mut expr = match tag {
            _ if contents.is_some() => "LayoutStyle::new()".to_string(),
            "row" => "LayoutStyle::new().flex_row()".to_string(),
            // Regression: `lazy` became flex only as a side effect of `set_display(true)` forcing `Display::Flex`, which stopped once that call began restoring the node's declared display.
            "col" | "box" | "overlay" | "layer" | "lazy" | "outlet" => {
                "LayoutStyle::new().flex_column()".to_string()
            }
            _ => "LayoutStyle::new()".to_string(),
        };
        // A value the key cannot mean is dropped here and reported by `value_errors` instead.
        for attr in in_application_order(attrs, |attr| &attr.key) {
            if let PropCall::Call(call) =
                layout_prop_call(&attr.key, attr.value.text(), self.theme_access)
            {
                expr.push_str(&call);
            }
        }
        // `stroke` stays a paint key everywhere else — the registry offers it as one and `rect_style_pieces` emits it as one. It is added here rather than through `layout_prop_call` for exactly that reason: what a stroke costs is a property of the surface, not of the attribute, and only `LayoutStyle::bordered` knows the surface.
        if attrs.iter().any(|a| a.key == "stroke") {
            expr.push_str(".bordered()");
        }
        expr
    }

    /// Whether `attr` of `tag` is a literal, which cannot change.
    pub(super) fn is_fixed_value(&self, tag: &str, attr: &Attr) -> bool {
        attr.value.is_quoted() || is_literal_value(tag, &attr.key, attr.value.text())
    }

    /// The raw values of this element's layout attributes that are not literals, so the caller can wrap the style expression in an effect. Empty means the style is a constant and the node needs none.
    ///
    /// **A literal is the only thing that cannot change**, and that is the whole of the test. The `$` sigil is sugar, not the reactivity rule, so `pad:gutter()` follows a theme switch as `pad:$theme.gutter` does: the runtime already tracks what a closure reads, and the closure is all it needs to be given.
    pub(super) fn reactive_layout_values(&self, tag: &str, attrs: &[Attr]) -> Vec<String> {
        attrs
            .iter()
            .filter(|a| !self.is_fixed_value(tag, a))
            .filter(|a| {
                matches!(
                    layout_prop_call(&a.key, a.value.text(), self.theme_access),
                    PropCall::Call(_)
                )
            })
            .map(|a| a.value.text().to_string())
            .collect()
    }

    /// The `.styled_by(…)` that keeps a box's or a text's layout at `style`, re-resolved whenever what the `reactive` values read changes.
    pub(super) fn styled_by_call(&self, reactive: &[String], style: &str) -> String {
        let raw: Vec<&str> = reactive.iter().map(String::as_str).collect();
        format!(
            ".styled_by({})",
            self.owning(&raw, &format!("move || {style}"))
        )
    }

    /// The `.styled_by(…)` that keeps a widget's layout at `style` while it reads a value worked out at run time: empty when every layout value is a literal.
    pub(super) fn styled_by_read(&self, tag: &str, attrs: &[Attr], style: &str) -> String {
        let reactive = self.reactive_layout_values(tag, attrs);
        match reactive.is_empty() {
            true => String::new(),
            false => self.styled_by_call(&reactive, style),
        }
    }

    /// The statement that keeps `var`'s layout at `style` while it reads a value worked out at run time, for a widget built from a style it is handed once, as a field and a path are: empty when every layout value is a literal.
    pub(super) fn style_follows_call(
        &self,
        var: &str,
        tag: &str,
        attrs: &[Attr],
        style: &str,
        pad: &str,
    ) -> String {
        let reactive = self.reactive_layout_values(tag, attrs);
        if reactive.is_empty() {
            return String::new();
        }
        let raw: Vec<&str> = reactive.iter().map(String::as_str).collect();
        format!(
            "\n{pad}::telar::style_follows({var}.layout_node(), {});",
            self.owning(&raw, &format!("move || {style}"))
        )
    }
}

/// Which way this container lays its children out, resolved the way [`ViewGen::make_layout_style`] resolves the direction: its `axis:` wins, then the tag's own default. An `axis:` written as an expression is read when the box is built.
pub(super) fn container_axis(tag: &str, attrs: &[Attr]) -> HostAxis {
    let Some(axis) = attrs.iter().find(|a| a.key == "axis") else {
        return match tag {
            "row" => HostAxis::Row,
            _ => HostAxis::Column,
        };
    };
    match axis.value.text().trim() {
        "row" => HostAxis::Row,
        "col" | "column" | "row_reverse" => HostAxis::Column,
        _ => HostAxis::Read,
    }
}

/// Which way the container a node sits directly inside lays its children out, as a cell or a list built apart from it has to know to run the same way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HostAxis {
    Row,
    Column,
    /// Worked out when the box is built, from an `axis:` expression, which nothing built apart from the box can follow.
    Read,
}

impl HostAxis {
    /// The `LayoutStyle` call laying a cell or a list out the same way, or the build error saying why it cannot be.
    pub(crate) fn call(self) -> Result<&'static str, &'static str> {
        match self {
            Self::Row => Ok("flex_row"),
            Self::Column => Ok("flex_column"),
            Self::Read => Err(READ_AXIS_CANNOT_HOST),
        }
    }
}

const READ_AXIS_CANNOT_HOST: &str = "a box whose `axis:` is worked out when it is built lays out only what it holds directly: a branch of several boxes or a list of rows inside it is built apart from it and cannot follow its axis, so wrap them in a `row` or a `col`";

/// Whether `value` under `key` cannot change — a number, a percentage, a list of tracks, a spelling from the key's own closed set, or arithmetic on constants (`WORKBENCH_GRID * 2.0`). Everything else names something, and a name can answer differently the next time it is asked.
fn is_literal_value(tag: &str, key: &str, value: &str) -> bool {
    let v = value.trim();
    let number = |s: &str| {
        s.parse::<f32>().is_ok()
            || s.strip_suffix('%')
                .is_some_and(|pct| pct.trim().parse::<f32>().is_ok())
            || crate::rust::is_const_expr(s)
    };
    match crate::registry::value_kind(tag, key) {
        Some(ValueKind::Keywords(table) | ValueKind::KeywordsOrExpression(table)) => {
            table.iter().any(|(name, _)| *name == v)
        }
        Some(ValueKind::KeywordsOrNumber(table)) => {
            number(v) || table.iter().any(|(name, _)| *name == v)
        }
        Some(ValueKind::Number) => {
            number(v)
                || crate::style::surface_fraction(v).is_some()
                || v == "content" && crate::style::takes_content_size(key)
        }
        // The three spellings that cannot change; anything else is read, and a style that reads follows.
        Some(ValueKind::Boolean) => v.is_empty() || v == "true" || v == "false",
        Some(ValueKind::Edges) => crate::edges::tokens(v)
            .into_iter()
            .all(|token| number(token) || crate::edges::is_radius_key(key) && token == "full"),
        Some(ValueKind::Columns) => crate::rust::is_const_expr(v) || crate::style::is_track_list(v),
        // A color is paint, already a closure the renderer re-runs; anything else is a key with no schema.
        Some(ValueKind::Color) | None => true,
    }
}
