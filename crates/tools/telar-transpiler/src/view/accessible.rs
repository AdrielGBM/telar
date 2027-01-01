//! `a11y_label:`, `lang:`, `selectable:`, `copies:`, `copied_as:`, `kept_with_word:`, `a11y:`, `color_content`, `silent:`, `role_description:`, `page_anchor:` and `track_view_progress:` on any built-in tag, and `dir:` on a box: what the box is called, what language it is in, whether a reader skips it, whether its colors are what it shows, whether what changes in it is announced, what kind of box a reader calls it, the name a link reaches it by, how far it has scrolled through the view, which direction it is laid out and read in, and what a person copies of it.

use telar_parser::{Attr, Element, Value};

use super::signals::substitute_reads;
use super::{ChildEmit, ViewGen, expr_marker};

impl ViewGen<'_> {
    /// Chains the annotations an element carries onto the widget it built, through `telar::Accessible`, which every widget with a layout node takes. A built-in tag and a component call both name it with `a11y_label` and say its language with `lang`; a component call may also say what the item it returns is with a `role:` that only describes it.
    pub(super) fn accessible_tail(&mut self, el: &Element, emit: ChildEmit) -> ChildEmit {
        let find = |key: &str| el.attributes.iter().find(|a| a.key == key);
        let builtin = crate::registry::is_builtin_tag(&el.tag);
        let mut calls = String::new();
        if let Some(label) = find(crate::registry::A11Y_LABEL_ATTR) {
            // The name of a `scroll` that is no control is the one a reader hears while it is a Tab stop of its own; `a11y_label` there would name a region that fits as well, said again on the way into it.
            let method = match el.tag.as_str() {
                "scroll" if find("role").is_none() => "stop_label",
                _ => "a11y_label",
            };
            calls.push_str(&format!(".{method}({})", self.annotation_words(label)));
        }
        if let Some(lang) = find(crate::registry::LANG_ATTR) {
            calls.push_str(&format!(".lang({})", self.lang_value(lang)));
        }
        match autofocuses_as_fallback(el) {
            true => calls.push_str(".autofocus_fallback()"),
            false => calls.push_str(&self.predicate_call(el, telar_project::call_keys::AUTOFOCUS)),
        }
        if !builtin {
            calls.push_str(
                &self.role_annotation(find("role"), crate::registry::COMPONENT_ROLE_VALUES),
            );
            calls.push_str(&self.a11y_keyword_call(find("a11y")));
            calls.push_str(&self.class_authored_text(&el.classes));
            return self.chain_calls(emit, &calls);
        }
        calls.push_str(&self.a11y_keyword_call(find("a11y")));
        calls.push_str(&self.flag(el, "color_content").chained(".color_content()"));
        calls.push_str(&self.predicate_call(el, crate::registry::SILENT_ATTR));
        if let Some(described) = find("role_description") {
            calls.push_str(&format!(
                ".role_description({})",
                self.annotation_words(described)
            ));
        }
        match find("dir").map(|a| {
            let spelled = crate::style::keyword_or_expression(
                "dir",
                a.value.text(),
                crate::registry::DIR_VALUES,
                self.theme_access,
            );
            (a, spelled)
        }) {
            Some((_, Ok(crate::style::Spelled::Keyword(crate::registry::AUTO_DIR)))) => {
                calls.push_str(".dir_auto()");
            }
            Some((_, Ok(crate::style::Spelled::Keyword(direction)))) => {
                calls.push_str(&format!(".dir(::telar::Direction::{direction})"));
            }
            Some((attr, Ok(crate::style::Spelled::Expression(direction)))) => {
                let (written, _) = super::unparenthesized(attr);
                let read = match crate::rust::is_fixed_expr(written) {
                    true => direction,
                    false => format!(
                        "::core::convert::Into::<Option<::telar::Direction>>::into({direction})"
                    ),
                };
                calls.push_str(&format!(".dir({})", self.followed(written, &read)));
            }
            Some((_, Err(message))) => {
                calls.push_str(&format!(".dir(compile_error!({message:?}))"))
            }
            None => {}
        }
        if el.tag == "text" {
            calls.push_str(&self.role_annotation(find("role"), crate::registry::TEXT_ROLE_VALUES));
        }
        calls.push_str(&self.predicate_call(el, crate::registry::SELECTABLE_ATTR));
        calls.push_str(&self.predicate_call(el, crate::registry::KEPT_WITH_WORD_ATTR));
        if let Some(copies) = find(crate::registry::COPIES_ATTR) {
            calls.push_str(&format!(".copies({})", self.annotation_words(copies)));
        }
        calls.push_str(&self.predicate_call(el, crate::registry::COPIED_AS_ATTR));
        if let Some(anchor) = find("page_anchor") {
            calls.push_str(&format!(".page_anchor({})", self.annotation_words(anchor)));
        }
        if let Some(progress) = find("track_view_progress") {
            let target = match super::signals::written_handle(
                "track_view_progress",
                progress.value.text(),
            ) {
                Ok(target) => target,
                Err(message) => format!("compile_error!({message:?})"),
            };
            let range = find("view_range")
                .and_then(|a| {
                    crate::registry::keyword(
                        crate::registry::VIEW_RANGE_VALUES,
                        a.value.text().trim(),
                    )
                })
                .unwrap_or("Cover");
            calls.push_str(&format!(
                ".track_view_progress(ViewRange::{range}, {target}.clone())"
            ));
        }
        self.chain_calls(emit, &calls)
    }

    /// The `.authored_text(…)` a component call's classes put on the item it returns: their text properties, applied over what the component says about its own text, where an inline attribute there is a prop. Nothing when they name none.
    fn class_authored_text(&mut self, classes: &[String]) -> String {
        let attrs: Vec<Attr> = self
            .class_attrs(classes)
            .into_iter()
            .filter(|attr| crate::registry::is_inheritable_text_attr(&attr.key))
            .collect();
        let mut hoists = Vec::new();
        let modifiers = self.inheritable_modifiers(
            &attrs,
            &std::collections::HashMap::new(),
            &mut hoists,
            super::text::StyleTarget::Declared,
        );
        if modifiers.is_empty() {
            return String::new();
        }
        let closure = format!("move || Declared::default(){modifiers}");
        format!(
            ".authored_text({})",
            self.owning(&super::text::raw_reactive_values(&attrs), &closure)
        )
    }

    /// A `role:` that only describes what it is written on, by one of `table`'s names or as an expression yielding the `Role`. A value that is neither emits nothing here: the value check has already said why.
    fn role_annotation(
        &self,
        attr: Option<&Attr>,
        table: &'static [(&'static str, &'static str)],
    ) -> String {
        let Some(attr) = attr else {
            return String::new();
        };
        match crate::style::keyword_or_expression(
            "role",
            attr.value.text(),
            table,
            self.theme_access,
        ) {
            Ok(crate::style::Spelled::Keyword(variant)) => {
                format!(".a11y_role(::telar::Role::{variant})")
            }
            Ok(crate::style::Spelled::Expression(role)) => {
                let (written, _) = super::unparenthesized(attr);
                let read = match crate::rust::is_fixed_expr(written) {
                    true => role,
                    false => format!("::std::clone::Clone::clone(&({role}))"),
                };
                format!(".a11y_role({})", self.followed(written, &read))
            }
            Err(_) => String::new(),
        }
    }

    fn a11y_keyword_call(&self, attr: Option<&Attr>) -> String {
        let Some(attr) = attr else {
            return String::new();
        };
        let value = attr.value.text();
        match crate::style::keyword_or_expression(
            "a11y",
            value,
            crate::registry::A11Y_VALUES,
            self.theme_access,
        ) {
            Ok(crate::style::Spelled::Keyword(_)) => ".a11y_hidden()".to_string(),
            Ok(crate::style::Spelled::Expression(read)) => {
                let read = format!(
                    "move || {} == Some(::telar::A11y::Hidden)",
                    crate::style::declared(&read)
                );
                format!(
                    ".a11y_hidden_while({})",
                    self.owning(&[value.trim()], &read)
                )
            }
            // The key's own check already refuses the word.
            Err(_) => String::new(),
        }
    }

    fn chain_calls(&self, emit: ChildEmit, calls: &str) -> ChildEmit {
        if calls.is_empty() {
            return emit;
        }
        match emit {
            ChildEmit::Simple { name, code } => {
                let pad = self.indent_str();
                let code = format!("{code}\n{pad}let {name} = {name}{calls};");
                ChildEmit::Simple { name, code }
            }
            // A control-flow block has no attributes and a fragment no single node, so neither is reachable.
            other => other,
        }
    }

    /// `lang:` as the closure `Accessible::lang` takes: a quoted tag, checked here and written in canonical form, or an expression that is a `LocaleTag`.
    fn lang_value(&self, attr: &Attr) -> String {
        if let Value::Quoted(text) = &attr.value {
            let text = text.as_str();
            return match semantics_core::LocaleTag::parse(text) {
                Ok(tag) => format!("|| ::telar::i18n::locale_tag!({:?})", tag.to_string()),
                Err(error) => {
                    let message = format!("`lang:\"{text}\"`: {error}");
                    format!("|| ::core::compile_error!({message:?})")
                }
            };
        }
        let value = attr.value.text().trim();
        self.owning(
            &[value],
            &format!(
                "move || {}",
                crate::style::declared(&format!(
                    "::std::clone::Clone::clone(&({}))",
                    self.expression_read(attr, value)
                ))
            ),
        )
    }

    /// [`Self::annotation_text`] for a key that may be handed an `Option`, whose `None` says nothing.
    fn annotation_words(&self, attr: &Attr) -> String {
        self.said_closure(attr, "")
    }

    /// [`Self::annotation_text`] for a field's `placeholder:`, which shows no hint for a `None`.
    pub(super) fn hint_text(&self, attr: &Attr) -> String {
        self.said_closure(attr, ".unwrap_or_default()")
    }

    /// A closure yielding the `Option` of words the attribute's expression says, `then` chained onto it, or the text it was written as.
    fn said_closure(&self, attr: &Attr, then: &str) -> String {
        if attr.value.is_quoted() {
            return self.annotation_text(attr);
        }
        let value = attr.value.text().trim();
        let said = crate::style::said(&self.expression_read(attr, value));
        self.owning(&[value], &format!("move || {said}{then}"))
    }

    /// A closure yielding the attribute's text, re-read when what it reads changes, so a name built from `t!(…)` follows the locale. A quoted one interpolates `{…}` as a `text` does.
    pub(super) fn annotation_text(&self, attr: &Attr) -> String {
        let value = match &attr.value {
            Value::Quoted(text) => return self.text_closure(text, attr.value_start),
            value => value.text().trim(),
        };
        self.owning(
            &[value],
            &format!(
                "move || ::std::string::ToString::to_string(&({}))",
                self.expression_read(attr, value)
            ),
        )
    }

    /// An attribute's expression `value` as the closure reads it: its `$` reads substituted, or else marked with its span in the source.
    fn expression_read(&self, attr: &Attr, value: &str) -> String {
        let inner = super::redundant_parens(value).unwrap_or(value);
        if inner.contains('$') {
            return substitute_reads(inner, self.theme_access);
        }
        let lead = attr.value.text().len() - attr.value.text().trim_start().len()
            + usize::from(inner.len() != value.len());
        format!(
            "{}{inner}",
            expr_marker(attr.value_start + lead, inner.len())
        )
    }
}

#[cfg(test)]
#[path = "accessible.test.rs"]
mod tests;

impl ViewGen<'_> {
    /// `theme:` builds the element inside a scope that provides the theme it names, so the element's own `$theme` reads and everything under it resolve that theme. A value worked out rather than named is followed with `follow_theme`.
    pub(super) fn theme_scope(&self, el: &Element, emit: ChildEmit) -> ChildEmit {
        if !crate::registry::is_builtin_tag(&el.tag) {
            return emit;
        }
        let Some(theme) = el.attributes.iter().find(|a| a.key == "theme") else {
            return emit;
        };
        let ChildEmit::Simple { name, code } = emit else {
            return emit;
        };
        let raw = theme.value.text().trim();
        let value = super::redundant_parens(raw).unwrap_or(raw);
        // A name is a theme value; anything worked out is followed as it reads.
        let named = value.split("::").all(telar_project::is_plain_identifier);
        let provided = if !named {
            let read = substitute_reads(value, self.theme_access);
            format!(
                "follow_theme({})",
                self.owning(&[value], &format!("move || {read}"))
            )
        } else {
            value.to_string()
        };
        let pad = self.indent_str();
        let code = format!(
            "{pad}let {name} = provide_theme({provided}, || {{\n\
             {code}\n\
             {pad}    Ok(Box::new({name}) as Box<dyn LayoutItem>)\n\
             {pad}}})?;"
        );
        ChildEmit::Simple { name, code }
    }
}

/// Whether an element says `autofocus:fallback`: where the keyboard starts when no box inside its layer is marked with the plain `autofocus`, which `Accessible::autofocus_fallback` marks on whatever the element built, a box or the item a component returns.
fn autofocuses_as_fallback(el: &Element) -> bool {
    el.attributes.iter().any(|a| {
        a.key == telar_project::call_keys::AUTOFOCUS && a.value.text().trim() == "fallback"
    })
}
