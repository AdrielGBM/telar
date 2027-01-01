//! Editable-text `input` emitter: binds `value:$signal` to an `Input` widget with a text style.

use telar_parser::{Element, Value};

use super::interp::Interpolated;
use super::{ChildEmit, ViewGen};

impl ViewGen<'_> {
    /// A field's `role:`, one it takes besides its own, with what the role needs said of it: `spinbutton` with its `valued:`, `on_step:` and `on_assign:` as `.spin_button(…)`, a number typed as text, and `combobox` with its `expanded:` and `on_open:` as `.combo_box(…)`, a field that filters the list it opens. One missing any of them is refused, and so is any other role.
    fn role_call(&self, el: &Element, errors: &mut Vec<String>) -> String {
        let Some(role) = el.attributes.iter().find(|a| a.key == "role") else {
            return String::new();
        };
        let part = |key: &str| {
            el.attributes
                .iter()
                .find(|a| a.key == key && !a.value.is_flag())
        };
        let handler = |attr: &telar_parser::Attr| match attr.value.is_closure() {
            true => self.emit_closure_value(attr),
            false => self.forwarded_handler(attr),
        };
        match crate::registry::keyword(crate::registry::INPUT_ROLE_VALUES, role.value.text().trim())
        {
            Some("SpinButton") => {
                let (Some(valued), Some(stepped), Some(assigned)) =
                    (part("valued"), part("on_step"), part("on_assign"))
                else {
                    errors.push(
                        "`role:spinbutton` on an `input` needs `valued:` (its reading), `on_step:` (how a step moves it) and `on_assign:` (how it takes a value set whole)"
                            .to_string(),
                    );
                    return String::new();
                };
                format!(
                    ".spin_button({}, {}, {})",
                    self.reading_closure(valued),
                    handler(stepped),
                    handler(assigned)
                )
            }
            Some("EditableComboBox") => {
                let (Some(expanded), Some(opened)) = (part("expanded"), part("on_open")) else {
                    errors.push(
                        "`role:combobox` on an `input` needs `expanded:` (whether its list shows) and `on_open:` (what opens it)"
                            .to_string(),
                    );
                    return String::new();
                };
                format!(
                    ".combo_box({}, {})",
                    self.reading_closure(expanded),
                    handler(opened)
                )
            }
            // Any other role is refused as a value the key does not take.
            _ => String::new(),
        }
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
        let placeholder = el
            .attributes
            .iter()
            .find(|a| a.key == "placeholder")
            .map(|a| {
                let fixed = match &a.value {
                    Value::Quoted(text) => match self.interpolation(text, None, false) {
                        Interpolated::Literal(text) => Some(format!("{text:?}.to_string()")),
                        Interpolated::Formatted { .. } => None,
                    },
                    _ => Some(super::unparenthesized(a).0)
                        .filter(|written| crate::rust::is_fixed_expr(written))
                        .map(str::to_string),
                };
                fixed.unwrap_or_else(|| format!("Reactive::follow({})", self.hint_text(a)))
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
                let (value, _) = super::unparenthesized(attr);
                match crate::rust::is_fixed_expr(value) {
                    true => value.to_string(),
                    false => crate::style::declared_or(value.to_string(), "::telar::Lines::One"),
                }
            }
            None => "::telar::Lines::One".to_string(),
        };
        let layout_style = self.make_layout_style(&el.tag, &el.attributes);
        // Escape is eaten by a focused field, so without `on_cancel` an application cannot tell giving up from clicking away.
        let mut tail = [
            self.event_call(el, "on_submit"),
            self.event_call(el, "on_cancel"),
            self.hook_call(el, "on_key"),
            super::container::keys_call(self, el, &mut errors),
            self.hook_call(el, "on_paste"),
            self.hook_call(el, "on_scrub"),
            self.role_call(el, &mut errors),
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
                Ok(target) => tail.push_str(&format!(".track_text({target}.clone())")),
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
                    let (value, _) = super::unparenthesized(attr);
                    let read = super::signals::substitute_reads(value, self.theme_access);
                    let followed = match key {
                        "max_chars" => self.followed_option(value, &read),
                        _ => self.followed_or_default(value, &read),
                    };
                    tail.push_str(&format!(".{key}({followed})"));
                }
            }
        }
        if let Some(p) = placeholder {
            tail.push_str(&format!(".placeholder({p})"));
        }
        for key in [
            "overwrites_when_full",
            "content_hidden",
            "select_on_focus",
            "select_on_press",
            "focus_when_built",
        ] {
            tail.push_str(&self.flag(el, key).chained(&format!(".{key}()")));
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
        // Published by the field itself, because the answer exists only once the widget does.
        let held = el
            .attributes
            .iter()
            .find(|a| a.key == "track_focus_id")
            .map(|a| super::signals::written_handle("track_focus_id", a.value.text()))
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
