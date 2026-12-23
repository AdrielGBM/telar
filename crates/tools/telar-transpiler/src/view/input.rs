//! Editable-text `input` emitter: binds `value:$signal` to an `Input` widget with a text style.

use telar_parser::{Element, Value};

use crate::style::{PropCall, layout_prop_call};

use super::{ChildEmit, ViewGen};

impl ViewGen<'_> {
    /// `role:spinbutton` with its `valued:`, `stepped:` and `assigned:` as `.spin_button(…)`, the one role a field takes besides its own: a number typed as text. Any other role is refused, and so is a spin button missing one of the three.
    fn spin_call(&self, el: &Element, errors: &mut Vec<String>) -> String {
        let Some(role) = el.attributes.iter().find(|a| a.key == "role") else {
            return String::new();
        };
        if role.value.text().trim() != "spinbutton" {
            errors.push(format!(
                "an `input` is a text field, or a number typed as text with `role:spinbutton`; `role:{}` is neither",
                role.value.text().trim()
            ));
            return String::new();
        }
        let part = |key: &str| {
            el.attributes
                .iter()
                .find(|a| a.key == key && !a.value.is_flag())
        };
        let (Some(valued), Some(stepped), Some(assigned)) =
            (part("valued"), part("stepped"), part("assigned"))
        else {
            errors.push(
                "`role:spinbutton` on an `input` needs `valued:` (its reading), `stepped:` (how a step moves it) and `assigned:` (how it takes a value set whole)"
                    .to_string(),
            );
            return String::new();
        };
        let handler = |attr: &telar_parser::Attr| match attr.value.is_closure() {
            true => self.emit_closure_value(attr),
            false => self.forwarded_handler(attr),
        };
        format!(
            ".spin_button({}, {}, {})",
            self.reading_closure(valued),
            handler(stepped),
            handler(assigned)
        )
    }

    pub(super) fn emit_input(&mut self, el: &Element) -> ChildEmit {
        let var = self.next_variable_name("input");
        let pad = self.indent_str();

        // A clone, so the caller's binding stays usable.
        let value_expr = match el.attributes.iter().find(|a| a.key == "value") {
            Some(a) => match super::signals::written_handle("value", a.value.text()) {
                Ok(handle) => format!("{handle}.clone()"),
                Err(message) => format!("compile_error!({message:?})"),
            },
            None => "Default::default()".to_string(),
        };

        let mut hoists = Vec::new();
        let transitions = std::collections::HashMap::new();
        let mut modifiers = self.inheritable_modifiers(
            &el.attributes,
            &transitions,
            &mut hoists,
            super::text::StyleTarget::Text,
        );
        if el
            .attributes
            .iter()
            .any(|a| a.key == "font_size" && super::text::font_fit(a.value.text()).is_some())
        {
            modifiers.push_str(".with_font_size(::core::compile_error!(\"`font_size:fit(…)` fits the line of a `text`; an `input` takes a size\"))");
        }
        let style = self.owning(
            &super::text::raw_reactive_values(&el.attributes),
            &format!("move |__inherited: TextStyle| __inherited{modifiers}"),
        );
        let mut extra = String::new();
        for a in &el.attributes {
            if matches!(
                a.key.as_str(),
                "value"
                    | "font_size"
                    | "font_family"
                    | "color"
                    | "on_submit"
                    | "on_cancel"
                    | "focus_when_built"
                    | "focus_id"
                    | "placeholder"
                    | "secret"
                    | "text_kind"
                    | "undrawn"
                    | "select_on_focus"
                    | "select_on_press"
                    | "overwrites_when_full"
                    | "lines"
                    | "characters"
                    | "max_chars"
                    | "autofill"
                    | "letter_case"
                    | "on_key"
                    | "consumes_keys"
                    | "on_paste"
                    | "described"
                    | "invalid"
                    | "required"
                    | "active_descendant"
                    | "controls"
                    | "described_by"
                    | "accent"
                    | "track_text"
                    | "role"
                    | "valued"
                    | "stepped"
                    | "assigned"
                    | "scrubbed"
            ) {
                continue;
            }
            if let PropCall::Call(call) =
                layout_prop_call(&a.key, a.value.text(), self.theme_access)
            {
                extra.push_str(&call);
            }
        }
        let placeholder = el
            .attributes
            .iter()
            .find(|a| a.key == "placeholder")
            .map(|a| match &a.value {
                Value::Quoted(text) => format!("{text:?}.to_string()"),
                value => {
                    let value = value.text().trim();
                    super::redundant_parens(value).unwrap_or(value).to_string()
                }
            });

        let mut errors = Vec::new();
        let lines = match el.attributes.iter().find(|a| a.key == "lines") {
            Some(attr) if attr.value.is_flag() => {
                errors.push(
                    "`lines:` needs the lines the field holds: an expression yielding a `Lines`"
                        .to_string(),
                );
                "::telar::Lines::One".to_string()
            }
            Some(attr) => {
                let value = attr.value.text().trim();
                super::redundant_parens(value).unwrap_or(value).to_string()
            }
            None => "::telar::Lines::One".to_string(),
        };
        let layout_style = format!("LayoutStyle::new(){extra}");
        // Escape is eaten by a focused field, so without `on_cancel` an application cannot tell giving up from clicking away.
        let mut tail = [
            self.event_call(el, "on_submit"),
            self.event_call(el, "on_cancel"),
            self.hook_call(el, "on_key"),
            super::container::keys_call(self, el, "consumes_keys", &mut errors),
            self.hook_call(el, "on_paste"),
            self.hook_call(el, "scrubbed"),
            self.spin_call(el, &mut errors),
            self.reading_call(
                el,
                "described",
                "the description to read: an expression yielding an `Option<String>`",
                &mut errors,
            ),
            self.predicate_call(el, "invalid"),
            self.predicate_call(el, "required"),
            self.reading_call(
                el,
                "active_descendant",
                "the suggestion to read: an expression yielding an `Option<FocusId>`",
                &mut errors,
            ),
            self.reading_call(
                el,
                "controls",
                "the list to read: an expression yielding an `Option<FocusId>`",
                &mut errors,
            ),
            self.reading_call(
                el,
                "described_by",
                "the box to read: an expression yielding an `Option<NodeId>`",
                &mut errors,
            ),
            self.reading_call(
                el,
                "accent",
                "the color to read: an expression yielding a `Color`",
                &mut errors,
            ),
        ]
        .concat();
        match el.attributes.iter().find(|a| a.key == "track_text") {
            None => {}
            Some(attr) => match super::signals::written_handle("track_text", attr.value.text()) {
                Ok(target) if target.is_empty() => {}
                Ok(target) => tail.push_str(&format!(".following_text({target}.clone())")),
                Err(message) => errors.push(message),
            },
        }
        for (key, needs) in [
            (
                "characters",
                "the characters the field takes: an expression yielding a `Characters`",
            ),
            (
                "text_kind",
                "the kind of text the field holds: an expression yielding a `TextKind`",
            ),
            (
                "max_chars",
                "the most characters the field takes: an expression yielding a `usize`",
            ),
            (
                "autofill",
                "what the platform may offer to fill the field with: an expression yielding an `Autofill`",
            ),
            (
                "letter_case",
                "the case the field keeps letters in: an expression yielding a `LetterCase`",
            ),
        ] {
            match el.attributes.iter().find(|a| a.key == key) {
                None => {}
                Some(attr) if attr.value.is_flag() => {
                    errors.push(format!("`{key}:` needs {needs}"))
                }
                Some(attr) => {
                    let value = attr.value.text().trim();
                    let value = super::redundant_parens(value).unwrap_or(value);
                    tail.push_str(&format!(".{key}({value})"));
                }
            }
        }
        if let Some(p) = placeholder {
            tail.push_str(&format!(".placeholder({p})"));
        }
        if el
            .attributes
            .iter()
            .any(|a| a.key == "overwrites_when_full")
        {
            tail.push_str(".overwrites_when_full()");
        }
        if el.attributes.iter().any(|a| a.key == "undrawn") {
            tail.push_str(".undrawn()");
        }
        if el.attributes.iter().any(|a| a.key == "select_on_focus") {
            tail.push_str(".select_on_focus()");
        }
        if el.attributes.iter().any(|a| a.key == "select_on_press") {
            tail.push_str(".select_on_press()");
        }
        match el.attributes.iter().find(|a| a.key == "secret") {
            None => {}
            Some(attr) if attr.value.is_flag() => tail.push_str(".secret()"),
            Some(attr) => {
                let value = attr.value.text().trim();
                let value = super::redundant_parens(value).unwrap_or(value);
                let read = super::signals::substitute_reads(value, self.theme_access);
                let revealed = self.owning(&[value], &format!("move || !({read})"));
                tail.push_str(&format!(".secret().revealed({revealed})"));
            }
        }
        if el.attributes.iter().any(|a| a.key == "focus_when_built") {
            tail.push_str(".focus_when_built()");
        }
        // Published by the field itself, because the answer exists only once the widget does.
        let held = el
            .attributes
            .iter()
            .find(|a| a.key == "focus_id")
            .map(|a| super::signals::written_handle("focus_id", a.value.text()))
            .filter(|target| !matches!(target, Ok(target) if target.is_empty()));
        let errors: String = errors
            .iter()
            .map(|e| format!("{pad}compile_error!({e:?});\n"))
            .collect();
        let follows = self.style_follows_call(&var, &el.tag, &el.attributes, &layout_style, &pad);
        let code = match held {
            Some(Err(message)) => format!("{pad}let {var} = compile_error!({message:?});"),
            None => format!(
                "{errors}{pad}let {var} = Input::declaring({value_expr}, {lines}, {layout_style}, {style})?{tail};{follows}"
            ),
            Some(Ok(target)) => format!(
                "{errors}{pad}let {var} = {{\n\
                 {pad}    let __field = Input::declaring({value_expr}, {lines}, {layout_style}, {style})?{tail};\n\
                 {}\
                 {pad}    __field\n\
                 {pad}}};{follows}",
                super::signals::publish_id(
                    &target,
                    "Some(__field.focus_id())",
                    &format!("{pad}    ")
                )
            ),
        };
        ChildEmit::Simple { name: var, code }
    }
}
