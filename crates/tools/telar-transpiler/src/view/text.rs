//! The `text` emitter, plus the child-collection and signal-clone helpers the other emitters share.

use std::collections::HashMap;
use std::fmt::Write;

use telar_parser::{Attr, Element, QuotedText, Value};

use crate::registry;
use crate::theme_access::ThemeAccess;

use super::signals::emit_transition_prelude;
use super::{ChildEmit, ChildMode, ViewGen};

/// The size a `font_size:` value falls back to when it cannot be resolved. A `text` naming no size takes the inherited one instead, so this only ever stands in for a value already reported as an error.
const DEFAULT_SIZE: &str = "14.0";

impl ViewGen<'_> {
    pub(super) fn emit_text(&mut self, el: &Element) -> ChildEmit {
        if !el.children.is_empty() {
            return self.emit_text_runs(el);
        }
        let var = self.next_variable_name(&el.tag);
        let pad = self.indent_str();
        let content = el.content.clone().unwrap_or_default();
        let (content_fn, content_clones) = if el.content_i18n {
            (
                format!("move || {}", self.i18n_lookup(content.as_str())),
                Vec::new(),
            )
        } else {
            match self.interpolation(&content, Some(el.content_start), true) {
                super::interp::Interpolated::Formatted { format, clones, .. } => {
                    (format!("move || {format}"), clones)
                }
                literal => (
                    literal.closure(|text| format!("{text:?}.to_string()")),
                    Vec::new(),
                ),
            }
        };
        let (specs, mut errors) = self.parse_transitions(el);
        let transitions: HashMap<String, String> = specs.into_iter().collect();
        let mut hoists: Vec<String> = Vec::new();
        // Regression: the class reached a container and stopped there, so `@heading { font_size: 22 }` compiled and did nothing.
        let attrs = el.attributes.as_slice();
        let style = self.text_style(attrs, &transitions, &mut hoists, &mut errors);
        let fit = fit_closure(self, attrs, &mut errors);
        let spans = attrs.iter().find(|a| a.key == "spans").map(|attr| {
            let value = attr.value.text().trim();
            let value = super::redundant_parens(value).unwrap_or(value);
            let closure = format!(
                "move || {}",
                super::signals::substitute_reads(value, self.theme_access)
            );
            self.owning(&[value], &closure)
        });
        let (constructor, fit_arg) = match (&spans, fit) {
            (Some(_), Some(_)) => {
                errors.push(
                    "`spans:` and a fitted size cannot meet on one `text`: a fitted text is shaped without its spans".to_string(),
                );
                ("Text::spanned_declaring", String::new())
            }
            (Some(_), None) => ("Text::spanned_declaring", String::new()),
            (None, fit) => fit_constructor("Text::declaring", "Text::fitting", fit, &pad),
        };
        let spans_arg = spans
            .as_ref()
            .map_or_else(String::new, |spans| format!("{pad}        {spans},\n"));

        let layout_style = self.make_layout_style("text", attrs);
        let styled_by = self.text_styled_by(attrs, &layout_style);
        let styled_by = format!(
            "{styled_by}{}{}",
            self.text_gradient_call(attrs),
            self.predicate_call(el, "shimmer")
        );

        // The content closure takes copies of its own: block locals it moved would be gone before the style closure, built after it, clones them.
        let content_fn = match content_clones.is_empty() {
            true => content_fn,
            false => format!("{{ {} {content_fn} }}", content_clones.join(" ")),
        };
        let clones = self.clone_bindings(
            &[style.as_str(), spans.as_deref().unwrap_or_default()],
            &pad,
            "    ",
        );
        let inner_pad = format!("{pad}    ");
        let prelude = {
            let mut p = String::new();
            emit_transition_prelude(&mut p, &inner_pad, &errors, &hoists);
            p
        };

        let code = format!(
            "{pad}let {var} = {{\n\
             {clones}\
             {prelude}\
             {pad}    {constructor}(\n\
             {pad}        {content_fn},\n\
             {spans_arg}\
             {pad}        {layout_style},\n\
             {fit_arg}\
             {pad}        {style},\n\
             {pad}    )?{styled_by}\n\
             {pad}}};"
        );
        ChildEmit::Simple { name: var, code }
    }

    /// A `text` with children: one paragraph written as runs, each `span` its own string and anything else a box set among the words, an `if`, a `match` or a `for` holding as many of both as it says now. The text's own quoted content, if any, is the first run.
    fn emit_text_runs(&mut self, el: &Element) -> ChildEmit {
        let var = self.next_variable_name(&el.tag);
        let pad = self.indent_str();
        let (specs, mut errors) = self.parse_transitions(el);
        let transitions: HashMap<String, String> = specs.into_iter().collect();
        let mut hoists: Vec<String> = Vec::new();
        let attrs = el.attributes.as_slice();
        let style = self.text_style(attrs, &transitions, &mut hoists, &mut errors);
        let layout_style = self.make_layout_style("text", attrs);
        let styled_by = self.text_styled_by(attrs, &layout_style);
        let styled_by = format!(
            "{styled_by}{}{}",
            self.text_gradient_call(attrs),
            self.predicate_call(el, "shimmer")
        );
        let fit = fit_closure(self, attrs, &mut errors);
        let (constructor, fit_arg) = fit_constructor("Text::runs", "Text::runs_fitting", fit, &pad);
        if attrs.iter().any(|a| a.key == "spans") {
            errors.push(
                "`spans:` styles one string by byte range, and a `text` written as `span` runs is several: use one or the other".to_string(),
            );
        }

        let runs = self.emit_runs(el);
        let clones = self.clone_bindings(&[style.as_str()], &pad, "    ");
        let inner_pad = format!("{pad}    ");
        let mut prelude = String::new();
        emit_transition_prelude(&mut prelude, &inner_pad, &errors, &hoists);
        let code = format!(
            "{pad}let {var} = {{\n\
             {clones}\
             {prelude}\
             {pad}    {constructor}(\n\
             {pad}        ::telar::__markup::text_runs(|__m| {{\n\
             {runs}\
             {pad}            Ok(())\n\
             {pad}        }})?,\n\
             {pad}        {layout_style},\n\
             {fit_arg}\
             {pad}        {style},\n\
             {pad}    )?{styled_by}\n\
             {pad}}};"
        );
        ChildEmit::Simple { name: var, code }
    }

    /// The statements writing the runs of `el` into `__m`, its own quoted content first.
    fn emit_runs(&mut self, el: &Element) -> String {
        self.indent += 3;
        let pad = self.indent_str();
        let mut runs = String::new();
        if let Some(content) = el.content.as_ref().filter(|c| !c.as_str().is_empty()) {
            let content = self.run_content(content, el.content_start, el.content_i18n);
            let _ = writeln!(runs, "{pad}__m.say(TextRun::new({content}));");
        }
        self.within_sink(super::ChildSink::Runs, |g| {
            g.emit_branch_into_children(&el.children, &mut runs)
        });
        self.indent -= 3;
        runs
    }

    /// A `span`, one run of the paragraph whose runs are being written: its string, restyled by the text properties it names, drawn on the ground `fill:` gives it, made a link by `to:` and read by `ruby:`.
    pub(super) fn emit_span(&mut self, span: &Element) -> ChildEmit {
        let pad = self.indent_str();
        let allowed = crate::registry::tag_attr_keys("span");
        let mut errors: Vec<String> = span
            .attributes
            .iter()
            .filter(|attr| !allowed.contains(&attr.key.as_str()))
            .map(|attr| format!("`{}` is not an attribute of `span`", attr.key))
            .collect();
        errors.extend(
            span.attributes
                .iter()
                .filter_map(|attr| self.refused_value("span", attr)),
        );
        errors.extend(self.class_messages(span));
        let span = self.with_classes_written(span);
        let content = span.content.clone().unwrap_or_default();
        let mut run = format!(
            "TextRun::new({})",
            self.run_content(&content, span.content_start, span.content_i18n)
        );
        let span_attrs = span.attributes.as_slice();
        let mut hoists = Vec::new();
        let modifiers = self.inheritable_modifiers(
            span_attrs,
            &HashMap::new(),
            &mut hoists,
            StyleTarget::Declared,
        );
        if !modifiers.is_empty() {
            let closure = format!("move || Declared::default(){modifiers}");
            let _ = write!(
                run,
                ".declaring({})",
                self.owning(&raw_reactive_values(span_attrs), &closure)
            );
        }
        if let Some(fill) = span_attrs.iter().find(|a| a.key == "fill") {
            let color = self.color_expr(fill.value.text(), Some(fill.value_start));
            let closure = format!("move || {color}");
            let _ = write!(
                run,
                ".fill({})",
                self.owning(&[fill.value.text()], &closure)
            );
        }
        if let Some(to) = span_attrs.iter().find(|a| a.key == "to") {
            let (value, _) = super::unparenthesized(to);
            errors.extend(super::container::refused_external(value));
            let read = super::signals::substitute_reads(value, self.theme_access);
            let _ = write!(
                run,
                ".to({})",
                self.owning(&[value], &format!("move || {read}"))
            );
            run.push_str(&self.predicate_call(&span, "prefetch"));
        } else if span_attrs.iter().any(|a| a.key == "prefetch") {
            errors.push(super::container::PREFETCH_NEEDS_A_LINK.to_string());
        }
        if let Some(ruby) = span_attrs.iter().find(|a| a.key == "ruby") {
            let reading = match &ruby.value {
                Value::Quoted(text) => self.text_closure(text, ruby.value_start),
                value => {
                    let value = value.text().trim();
                    let inner = super::redundant_parens(value).unwrap_or(value);
                    let read = super::signals::substitute_reads(inner, self.theme_access);
                    self.owning(&[value], &format!("move || {read}"))
                }
            };
            let _ = write!(run, ".ruby({reading})");
        }
        let mut code = String::new();
        emit_transition_prelude(&mut code, &pad, &errors, &hoists);
        let _ = write!(code, "{pad}__m.say({run});");
        ChildEmit::Dynamic { code }
    }

    /// A run's string as the closure `TextRun::new` takes, with the signals it interpolates cloned in, so runs reading the same signal each own their copy.
    fn run_content(&self, content: &QuotedText, start: usize, i18n: bool) -> String {
        match i18n {
            true => format!("move || {}", self.i18n_lookup(content.as_str())),
            false => self
                .interpolation(content, Some(start), true)
                .closure(|text| format!("{text:?}.to_string()")),
        }
    }

    /// The `.gradient(…)` a `text` wears when its `color` is a `linear(…)` or `radial(…)`, laid over the box its lines are drawn in as a box's `fill` is over the box: nothing for a plain color.
    fn text_gradient_call(&self, attrs: &[Attr]) -> String {
        let Some(gradient) = self.gradient_of(attrs, "color") else {
            return String::new();
        };
        let raw = attrs
            .iter()
            .find(|a| a.key == "color")
            .map_or("", |a| a.value.text());
        format!(
            ".gradient({})",
            self.owning(&[raw], &format!("move |r: Rect| {gradient}"))
        )
    }

    /// The `.styled_by(…)` a `text` wears when a layout value it is given reads state, as a box does: nothing when every one is a literal.
    fn text_styled_by(&self, attrs: &[Attr], layout_style: &str) -> String {
        let reactive = self.reactive_layout_values("text", attrs);
        match reactive.is_empty() {
            true => String::new(),
            false => self.styled_by_call(&reactive, layout_style),
        }
    }

    /// Emits the children of a container-like element into `code` and returns the expression to pass as the constructor's children argument. The `mode` (from [`ViewGen::child_mode`]) picks the shape: [`ChildMode::Slots`] builds a `Vec<ChildSlot>` (`__slots`, for `from_slots`) when a reactive fragment is present, [`ChildMode::Vec`] a `Vec<Box<dyn LayoutItem>>` (`__children`, for `new`) where a `let` or a placed run stands among them, and [`ChildMode::Literal`] a `children![...]`. The caller must have wrapped child emission in the matching [`ViewGen::with_child_sink`] so any `if`/`for` bodies pushed the same shape.
    pub(super) fn emit_children_collection(
        &self,
        code: &mut String,
        child_emits: &[ChildEmit],
        inner_pad: &str,
        mode: ChildMode,
    ) -> String {
        match mode {
            ChildMode::Slots => {
                let _ = writeln!(
                    code,
                    "{inner_pad}let mut __slots: Vec<ChildSlot> = Vec::new();"
                );
                for emit in child_emits {
                    match emit {
                        ChildEmit::Simple { name, code: c } => {
                            let _ = writeln!(code, "{c}");
                            let _ = writeln!(
                                code,
                                "{inner_pad}__slots.push(ChildSlot::stat(box_item({name})));"
                            );
                        }
                        ChildEmit::Dynamic { code: c } => {
                            let _ = writeln!(code, "{c}");
                        }
                    }
                }
                "__slots".to_string()
            }
            ChildMode::Vec => {
                let _ = writeln!(
                    code,
                    "{inner_pad}let mut __children: Vec<Box<dyn LayoutItem>> = Vec::new();"
                );
                for emit in child_emits {
                    match emit {
                        ChildEmit::Simple { name, code: c } => {
                            let _ = writeln!(code, "{c}");
                            let _ = writeln!(code, "{inner_pad}__children.push(box_item({name}));");
                        }
                        ChildEmit::Dynamic { code: c } => {
                            let _ = writeln!(code, "{c}");
                        }
                    }
                }
                "__children".to_string()
            }
            ChildMode::Literal => {
                let mut names: Vec<String> = Vec::new();
                for emit in child_emits {
                    match emit {
                        ChildEmit::Simple { name, code: c } => {
                            let _ = writeln!(code, "{c}");
                            names.push(name.clone());
                        }
                        ChildEmit::Dynamic { code: c } => {
                            let _ = writeln!(code, "{c}");
                        }
                    }
                }
                format!("children![{}]", names.join(", "))
            }
        }
    }

    /// [`ViewGen::emit_children_collection`] for a holder that takes items rather than slots: a region among them stands in a box taken out of layout, so the holder still lays out what it holds.
    pub(super) fn emit_item_children(
        &self,
        code: &mut String,
        child_emits: &[ChildEmit],
        inner_pad: &str,
        mode: ChildMode,
    ) -> String {
        let children = self.emit_children_collection(code, child_emits, inner_pad, mode);
        match mode {
            ChildMode::Slots => format!("::telar::__markup::slots_as_items({children})?"),
            ChildMode::Vec | ChildMode::Literal => children,
        }
    }

    /// Emits `let name = name.clone();` for every signal (`$name`) referenced in the *raw* `snippets` — still carrying the `$` sigil, so captures are detected before substitution — plus any loop variable in scope they use. Indented under `pad + extra`.
    pub(super) fn clone_bindings(&self, snippets: &[&str], pad: &str, extra: &str) -> String {
        let mut out = String::new();
        let scoped = super::signals::unscoped(snippets);
        for name in self.captured_names(&scoped) {
            let _ = writeln!(
                out,
                "{pad}{extra}{}",
                super::signals::clone_statement(&name)
            );
        }
        out
    }

    fn text_style(
        &mut self,
        attrs: &[Attr],
        transitions: &HashMap<String, String>,
        hoists: &mut Vec<String>,
        errors: &mut Vec<String>,
    ) -> String {
        let mut modifiers =
            self.inheritable_modifiers(attrs, transitions, hoists, StyleTarget::Text);
        let ellipsis = match attrs.iter().find(|a| a.key == "ellipsis") {
            None => "false".to_string(),
            Some(attr) if attr.value.is_flag() => "true".to_string(),
            Some(attr) => {
                let (read, _) = super::unparenthesized(attr);
                super::substitute_reads(read, self.theme_access)
            }
        };
        // One call, because they are one decision: `ellipsis` without `max_lines` did nothing, the clamp returning first. Not inheritable — clamping a subtree to two lines means nothing.
        if let Some(lines) = attrs
            .iter()
            .find(|a| a.key == "max_lines")
            .map(|a| a.value.text().trim().to_string())
            .filter(|value| !value.is_empty())
        {
            match clamp_lines(&lines, self.theme_access) {
                Ok(max) => modifiers.push_str(&match max.starts_with("const {") {
                    true => format!(".with_clamp({max}, {ellipsis})"),
                    false => format!(
                        ".declaring_if({}, |__s, __v| __s.with_clamp(__v, {ellipsis}))",
                        crate::style::declared(&max)
                    ),
                }),
                Err(message) => errors.push(message),
            }
        }

        let closure = format!("move |__inherited: TextStyle| __inherited{modifiers}");
        // The raw value, not the substituted expression, so a signal-backed color clones itself into this closure.
        self.owning(&raw_reactive_values(attrs), &closure)
    }

    /// The builder calls for the text properties that flow down a tree, in the spelling both `TextStyle` and `Declared` answer to — which is what lets a `text` and the container above it be written the same way and mean the same thing at different reaches.
    pub(super) fn inheritable_modifiers(
        &mut self,
        attrs: &[Attr],
        transitions: &HashMap<String, String>,
        hoists: &mut Vec<String>,
        target: StyleTarget,
    ) -> String {
        // Amends what the tree declared rather than building a style from nothing; baking a literal here is why a theme could not say "make the body text 11px".
        let mut modifiers = String::new();
        if let Some(size) = attrs.iter().find(|a| a.key == "font_size") {
            match (font_fit(size.value.text()), target) {
                (Some(_), StyleTarget::Text) => {}
                (Some(_), StyleTarget::Declared) => modifiers.push_str(
                    ".with_font_size(::core::compile_error!(\"`font_size:fit(…)` fits one line to a width, so it goes on a `text`, not on what holds or runs inside one\"))",
                ),
                (None, _) => modifiers.push_str(&crate::style::declared_when_handed(length_modifier(
                    "with_font_size",
                    size.value.text(),
                    DEFAULT_SIZE,
                    target,
                    self.theme_access,
                ))),
            }
        }
        let color_attr = attrs
            .iter()
            .find(|a| a.key == "color")
            .filter(|a| !is_gradient(a));
        if let Some(a) = color_attr {
            let mut color = self.color_expr(a.value.text(), Some(a.value_start));
            if let Some(curve) = transitions.get("color") {
                color = self.wrap_transition(curve, &color, hoists);
            }
            modifiers.push_str(&handed_color(
                a.value.text(),
                format!(".with_color({color})"),
            ));
        }
        if let Some(family) = attrs.iter().find(|a| a.key == "font_family") {
            let call = format!(
                ".with_font_family({})",
                font_family_expr(family, self.theme_access)
            );
            modifiers.push_str(&match names_a_font_family(family) {
                true => call,
                false => crate::style::declared_when_handed(call),
            });
        }
        if let Some(w) = attrs.iter().find(|a| a.key == "font_weight").and_then(|a| {
            crate::style::keyword_or_number(
                "font_weight",
                a.value.text(),
                registry::FONT_WEIGHT_VALUES,
                self.theme_access,
            )
            .ok()
        }) {
            modifiers.push_str(&crate::style::declared_when_handed(format!(
                ".with_font_weight({w})"
            )));
        }
        if let Some(variant) = attrs
            .iter()
            .find(|a| a.key == "font_style")
            .and_then(|a| registry::keyword(registry::FONT_STYLE_VALUES, a.value.text().trim()))
        {
            modifiers.push_str(&format!(".with_font_style({variant})"));
        }
        for (key, values) in [
            ("text_align", registry::TEXT_ALIGN_VALUES),
            ("text_wrap", registry::TEXT_WRAP_VALUES),
        ] {
            let Some(written) = attrs.iter().find(|a| a.key == key).and_then(|a| {
                let value = a.value.text();
                crate::style::keyword_or_expression(key, value, values, self.theme_access).ok()
            }) else {
                continue;
            };
            modifiers.push_str(&match written {
                crate::style::Spelled::Keyword(variant) => format!(".with_{key}({variant})"),
                crate::style::Spelled::Expression(expr) => {
                    crate::style::declared_when_handed(format!(".with_{key}({expr})"))
                }
            });
        }
        if let Some(lh) = attrs
            .iter()
            .find(|a| a.key == "line_height")
            .map(|a| a.value.text().trim().to_string())
            .filter(|value| !value.is_empty())
        {
            modifiers.push_str(&crate::style::declared_when_handed(format!(
                ".with_line_height({})",
                crate::style::format_number(&lh, self.theme_access)
                    .unwrap_or_else(|_| "1.0".to_string())
            )));
        }
        if let Some(ls) = attrs
            .iter()
            .find(|a| a.key == "letter_spacing")
            .map(|a| a.value.text().trim().to_string())
            .filter(|value| !value.is_empty())
        {
            modifiers.push_str(&crate::style::declared_when_handed(length_modifier(
                "with_letter_spacing",
                &ls,
                "0.0",
                target,
                self.theme_access,
            )));
        }
        if let Some(attr) = attrs.iter().find(|a| a.key == "font_variation") {
            let mut value = font_settings_expr(attr, FontSetting::Variations, self.theme_access);
            if let Some(curve) = transitions.get("font_variation") {
                value = self.wrap_transition(curve, &value, hoists);
            }
            let _ = write!(modifiers, ".with_font_variations({value})");
        }
        if let Some(attr) = attrs.iter().find(|a| a.key == "font_features") {
            let value = font_settings_expr(attr, FontSetting::Features, self.theme_access);
            let _ = write!(modifiers, ".with_font_features({value})");
        }
        if let Some(variant) = attrs
            .iter()
            .find(|a| a.key == "raster")
            .and_then(|a| registry::keyword(registry::RASTER_VALUES, a.value.text().trim()))
        {
            modifiers.push_str(&format!(".with_raster({variant})"));
        }
        if let Some(variant) = attrs
            .iter()
            .find(|a| a.key == "text_case")
            .and_then(|a| registry::keyword(registry::TEXT_CASE_VALUES, a.value.text().trim()))
        {
            modifiers.push_str(&format!(".with_text_case({variant})"));
        }
        for line in ["underline", "strikethrough"] {
            let Some(attr) = attrs.iter().find(|a| a.key == line) else {
                continue;
            };
            let value = attr.value.text().trim();
            let drawn = if value.is_empty() {
                "true".to_string()
            } else {
                super::signals::substitute_reads(value, self.theme_access)
            };
            modifiers.push_str(&crate::style::declared_when_handed(format!(
                ".with_{line}({drawn})"
            )));
        }
        if let Some(style) = attrs
            .iter()
            .find(|a| a.key == "decoration_style")
            .and_then(|a| {
                registry::keyword(registry::DECORATION_STYLE_VALUES, a.value.text().trim())
            })
        {
            modifiers.push_str(&format!(".with_decoration_style({style})"));
        }
        for (key, method) in [
            ("underline_offset", "with_underline_offset"),
            ("decoration_thickness", "with_decoration_thickness"),
        ] {
            let Some(value) = attrs
                .iter()
                .find(|a| a.key == key)
                .map(|a| a.value.text().trim().to_string())
                .filter(|value| !value.is_empty())
            else {
                continue;
            };
            if value.contains('$') {
                let read = super::signals::substitute_reads(&value, self.theme_access);
                let _ = write!(
                    modifiers,
                    ".declaring_if({}, |__s, __v| __s.{method}(__v as f32))",
                    crate::style::declared(&read)
                );
            } else {
                modifiers.push_str(&crate::style::declared_when_handed(length_modifier(
                    method,
                    &value,
                    "0.0",
                    target,
                    self.theme_access,
                )));
            }
        }
        if let Some(a) = attrs.iter().find(|a| a.key == "decoration_color") {
            let color = self.color_expr(a.value.text(), Some(a.value_start));
            modifiers.push_str(&handed_color(
                a.value.text(),
                format!(".with_decoration_color({color})"),
            ));
        }
        modifiers
    }

    /// The `.declaring(…)` a container wears, or nothing at all when it names no property that inherits.
    pub(super) fn declaring_call(
        &mut self,
        attrs: &[Attr],
        transitions: &HashMap<String, String>,
        hoists: &mut Vec<String>,
    ) -> String {
        let modifiers =
            self.inheritable_modifiers(attrs, transitions, hoists, StyleTarget::Declared);
        if modifiers.is_empty() {
            return String::new();
        }
        let closure = format!("move || Declared::default(){modifiers}");
        format!(
            ".declaring({})",
            self.owning(&raw_reactive_values(attrs), &closure)
        )
    }
}

/// The values of the inheritable properties that may read state, as the author wrote them: scanned for `$ident` so each signal they read clones itself into the style closure.
pub(super) fn raw_reactive_values(attrs: &[Attr]) -> Vec<&str> {
    [
        "color",
        "font_size",
        "font_family",
        "font_weight",
        "font_variation",
        "font_features",
        "letter_spacing",
        "line_height",
        "text_align",
        "text_wrap",
        "underline",
        "strikethrough",
        "underline_offset",
        "decoration_thickness",
        "decoration_color",
        "ellipsis",
    ]
    .iter()
    .filter_map(|key| attrs.iter().find(|a| a.key == *key))
    .filter(|a| !is_gradient(a) && !is_fit(a))
    .map(|a| a.value.text())
    .collect()
}

/// Whether `attr` is a `font_size:fit(…)`, which a text reads in a closure of its own rather than through its style.
fn is_fit(attr: &Attr) -> bool {
    attr.key == "font_size" && font_fit(attr.value.text()).is_some()
}

/// Whether `attr` is a `linear(…)` or `radial(…)`, which a text paints with `.gradient(…)` rather than through its style.
fn is_gradient(attr: &Attr) -> bool {
    crate::gradient::split_call(attr.value.text()).is_some()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum FontSetting {
    Variations,
    Features,
}

/// `font_variation:(wght 650, wdth $w)` or `font_features:(liga 0, tnum)` as the `FontVariations` or `FontFeatures` it builds: each clause a four-letter tag, then its value, which may read state. A feature named alone is turned on. A tag that is not four letters, or an axis with no value, is a build error naming it.
pub(super) fn font_settings_expr(attr: &Attr, kind: FontSetting, theme: ThemeAccess) -> String {
    let text = match &attr.value {
        Value::Quoted(text) => text.as_str(),
        value => value.text().trim(),
    };
    let inner = text
        .strip_prefix('(')
        .and_then(|inner| inner.strip_suffix(')'))
        .unwrap_or(text);
    let (ty, cast) = match kind {
        FontSetting::Variations => ("FontVariations", "f32"),
        FontSetting::Features => ("FontFeatures", "u32"),
    };
    let mut expr = format!("{ty}::new()");
    for clause in crate::transition::split_top_level(inner, ',')
        .iter()
        .map(|clause| clause.trim())
        .filter(|clause| !clause.is_empty())
    {
        let (tag, value) = clause
            .split_once(char::is_whitespace)
            .unwrap_or((clause, ""));
        let tag = tag.trim_matches(|c| c == '"' || c == '\'');
        let value = value.trim();
        if tag.len() != 4 || !tag.bytes().all(|b| b.is_ascii_graphic()) {
            let message = format!(
                "`{}:` names `{tag}`, which is not a four-letter tag",
                attr.key
            );
            return format!("::core::compile_error!({message:?})");
        }
        let value = match (value.is_empty(), kind) {
            (true, FontSetting::Features) => "1".to_string(),
            (true, FontSetting::Variations) => {
                let message = format!("`font_variation:` gives the axis `{tag}` no value");
                return format!("::core::compile_error!({message:?})");
            }
            (false, _) => super::signals::substitute_reads(value, theme),
        };
        let _ = write!(expr, ".with({tag:?}, ({value}) as {cast})");
    }
    expr
}

/// The family a `font_family:` names, as an expression `TextStyle::with_font_family` accepts.
///
/// A bare or quoted generic (`monospace`, `"monospace"`) names its `FontFamily` variant either way — the DSL's names are Telar's own vocabulary, not CSS text kept apart by quoting. A quoted comma list (`"Inter, sans_serif"`) is an ordered fallback, [`registry::FONT_FAMILY_VALUES`] resolving each name that is one and `FontFamily::named` carrying the rest through as faces. Anything else — an unquoted expression that names no generic — is the author's own Rust: a `theme.font()` read, a `[logic]` binding, carried through because the families an application has are its own vocabulary and not one the DSL can enumerate.
pub(super) fn font_family_expr(attr: &Attr, theme: ThemeAccess) -> String {
    match &attr.value {
        Value::Quoted(text) => quoted_font_family_expr(text.as_str()),
        value => {
            let raw = value.text().trim();
            registry::keyword(registry::FONT_FAMILY_VALUES, raw)
                .map(str::to_string)
                .unwrap_or_else(|| {
                    super::signals::substitute_reads(super::unparenthesized(attr).0, theme)
                })
        }
    }
}

/// Whether a `font_family:` is written as names, rather than as an expression that may be an `Option`.
fn names_a_font_family(attr: &Attr) -> bool {
    attr.value.is_quoted()
        || registry::keyword(registry::FONT_FAMILY_VALUES, attr.value.text().trim()).is_some()
}

/// A quoted `font_family:` value split on commas, CSS's own separator for a fallback list: one name is that face (or its generic), several become an ordered `FontFamily::stack(…)`.
fn quoted_font_family_expr(text: &str) -> String {
    let names: Vec<&str> = text
        .split(',')
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .collect();
    match names.as_slice() {
        [] => format!(
            "::core::compile_error!({:?})",
            "`font_family:\"\"` names no family: write a generic, a face, or a comma list of them"
        ),
        [one] => registry::keyword(registry::FONT_FAMILY_VALUES, one)
            .map(str::to_string)
            .unwrap_or_else(|| format!("FontFamily::named({one:?})")),
        many => {
            let pieces: Vec<String> = many
                .iter()
                .map(|name| font_family_stack_piece(name))
                .collect();
            format!("FontFamily::stack([{}])", pieces.join(", "))
        }
    }
}

/// One entry of a fallback list: a generic's constant, or a face called by its name.
fn font_family_stack_piece(name: &str) -> String {
    match registry::keyword(registry::FONT_FAMILY_VALUES, name) {
        Some(variant) => variant.to_string(),
        None => format!("FontFamily::named({name:?})"),
    }
}

/// Which of the two style types a run of text-property modifiers is chained onto: a `text`'s own `TextStyle`, which resolves a length where it stands, or the `Declared` a container or a span says for what lies beneath it, which the tree resolves.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum StyleTarget {
    Text,
    Declared,
}

/// A `font_size:` or `letter_spacing:` value written with a unit (`22sw`, `1.5em`), as the `TextLength` it names, and whether it is a fraction of the surface.
fn text_length(value: &str, theme: ThemeAccess) -> Option<(String, bool)> {
    let value = value.trim();
    if let Some((variant, n)) = crate::style::surface_fraction(value) {
        let fraction = crate::style::format_f32(n / 100.0);
        return Some((format!("TextLength::{variant}({fraction})"), true));
    }
    if let Some(em) = value
        .strip_suffix("em")
        .and_then(|n| n.trim().parse::<f32>().ok())
    {
        return Some((
            format!("TextLength::Em({})", crate::style::format_f32(em)),
            false,
        ));
    }
    computed_text_length(value, theme)
}

/// A length whose number is worked out, written as a parenthesized expression before its unit (`(scale)em`, `($share)sw`), the way a literal is written before one.
fn computed_text_length(value: &str, theme: ThemeAccess) -> Option<(String, bool)> {
    const UNITS: [(&str, &str, bool); 5] = [
        ("smin", "SurfaceMin", true),
        ("smax", "SurfaceMax", true),
        ("sw", "SurfaceWidth", true),
        ("sh", "SurfaceHeight", true),
        ("em", "Em", false),
    ];
    UNITS.iter().find_map(|(unit, variant, surface)| {
        let inner = super::redundant_parens(value.strip_suffix(unit)?)?;
        let n = super::signals::substitute_reads(inner, theme);
        let n = match surface {
            true => format!("({n}) / 100.0"),
            false => n,
        };
        Some((format!("TextLength::{variant}({n})"), *surface))
    })
}

/// The inside of a `font_size:fit(…)`, or `None` when the size is not a fit.
pub(super) fn font_fit(value: &str) -> Option<&str> {
    value.trim().strip_prefix("fit(")?.strip_suffix(')')
}

/// The `FontFit` a `fit(…)` builds: a width — a percentage of the box holding the text, a text length, or an expression yielding a `FitWidth` — and an optional `max_height:` length.
fn font_fit_expr(inner: &str, theme: ThemeAccess) -> Result<String, String> {
    let clauses: Vec<String> = crate::transition::split_top_level(inner, ',')
        .into_iter()
        .map(|clause| clause.trim().to_string())
        .filter(|clause| !clause.is_empty())
        .collect();
    let Some((width, rest)) = clauses.split_first() else {
        return Err("`fit()` names no width: write `fit(60%)`, `fit(480)` or `fit(40sw)`".into());
    };
    let mut expr = match width.strip_suffix('%') {
        Some(percent) => match percent.trim().parse::<f32>() {
            Ok(n) => format!(
                "FontFit::containing({})",
                crate::style::format_f32(n / 100.0)
            ),
            Err(_) => return Err(format!("`fit({width})`: `{width}` is not a percentage")),
        },
        None => format!("FontFit::new({})", fit_length(width, theme)?),
    };
    for clause in rest {
        match clause.split_once(':') {
            Some((key, value)) if key.trim() == "max_height" => {
                let _ = write!(
                    expr,
                    ".with_max_height({})",
                    fit_length(value.trim(), theme)?
                );
            }
            _ => {
                return Err(format!(
                    "`fit(…)` takes a width and then `max_height:`, not `{clause}`"
                ));
            }
        }
    }
    Ok(expr)
}

/// A length inside `fit(…)`: pixels, `em` or a fraction of the surface as `font_size:` spells them, or an expression.
fn fit_length(value: &str, theme: ThemeAccess) -> Result<String, String> {
    if value.is_empty() {
        return Err("`fit(…)` is missing a length".into());
    }
    if let Some((length, _)) = text_length(value, theme) {
        return Ok(length);
    }
    if let Ok(px) = value.parse::<f32>() {
        return Ok(format!("TextLength::Px({})", crate::style::format_f32(px)));
    }
    Ok(super::signals::substitute_reads(value, theme))
}

/// The line count `max_lines:` clamps to, as the `NonZeroU16` a clamp takes: a whole number written out is checked here, so a clamp to no line is the build's error rather than no clamp, and anything else is an expression that yields one.
fn clamp_lines(value: &str, theme: ThemeAccess) -> Result<String, String> {
    if !value.chars().all(|c| c.is_ascii_digit()) {
        return Ok(crate::style::format_integer(value, theme));
    }
    match value.parse::<u16>() {
        Ok(0) => Err(
            "`max_lines:0` clamps the text to no line: count at least one, or leave `max_lines` off"
                .to_string(),
        ),
        Ok(lines) => Ok(format!(
            "const {{ ::core::num::NonZeroU16::new({lines}).unwrap() }}"
        )),
        Err(_) => Err(format!(
            "`max_lines:{value}` is more lines than a clamp counts, {} at most",
            u16::MAX
        )),
    }
}

/// The closure a fitted `text` is built with, or `None` when it names no fit (or a fit that is an error, pushed onto `errors`).
fn fit_closure(generator: &ViewGen, attrs: &[Attr], errors: &mut Vec<String>) -> Option<String> {
    let theme = generator.theme_access;
    let raw = attrs.iter().find(|a| a.key == "font_size")?.value.text();
    match font_fit_expr(font_fit(raw)?, theme) {
        Ok(expr) => Some(generator.owning(&[raw], &format!("move || {expr}"))),
        Err(message) => {
            errors.push(message);
            None
        }
    }
}

/// The constructor a `text` calls and the extra argument line a fit adds to it.
fn fit_constructor(
    plain: &'static str,
    fitting: &'static str,
    fit: Option<String>,
    pad: &str,
) -> (&'static str, String) {
    match fit {
        Some(closure) => (fitting, format!("{pad}        {closure},\n")),
        None => (plain, String::new()),
    }
}

/// `.{method}(…)` for a length: pixels as they always were, a length with a unit resolved where the target resolves it. A `text` reads the surface reactively only for a fraction of it, so a resize re-styles just the text that depends on it.
fn length_modifier(
    method: &str,
    value: &str,
    fallback: &str,
    target: StyleTarget,
    theme: ThemeAccess,
) -> String {
    match (text_length(value, theme), target) {
        (Some((length, _)), StyleTarget::Declared) => format!(".{method}({length})"),
        (Some((length, surface)), StyleTarget::Text) => {
            let on = if surface {
                "use_surface_size()"
            } else {
                "Size::ZERO"
            };
            format!(".{method}_in({length}, {on})")
        }
        (None, _) => {
            let number =
                crate::style::format_number(value, theme).unwrap_or_else(|_| fallback.to_string());
            format!(".{method}({number})")
        }
    }
}

/// `call`, a color attribute's `.with_…(color)`, applied only when the color declares something: a color written as `#hex`, a keyword or a `$theme`/`$text` read is one, and stays as written; any other expression may be an `Option`.
fn handed_color(raw: &str, call: String) -> String {
    match crate::style::color_may_be_absent(raw) {
        true => crate::style::declared_when_handed(call),
        false => call,
    }
}
