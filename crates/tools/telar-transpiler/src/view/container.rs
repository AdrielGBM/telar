use std::collections::HashMap;
use std::fmt::Write;

use telar_parser::{Attr, Element, Value};

use crate::style::format_f32;
use crate::theme_access::ThemeAccess;
use telar_project::naming::to_pascal_case;

use super::signals::{
    Flag, closure_marker, emit_transition_prelude, has_paint, normalize_closure, substitute_reads,
};
use super::{ChildEmit, ChildMode, ViewGen, expr_marker};

const POINTER_HANDLERS: &[&str] = &[
    "on_press",
    "on_press_within",
    "on_press_away",
    "on_non_primary_press",
    "on_context_menu",
    "on_long_press",
    "on_hover",
    "on_pointer_move",
    "on_double_press",
    "on_press_start",
    "on_drag",
    "on_drag_end",
    "on_drag_cancel",
    "drag_item",
    "moves_window",
    "on_scroll",
    "on_focus",
    "hover_style",
    "active_style",
    "focus_style",
    "cursor",
    "to",
];

/// The keys that write whether someone is at the box into a signal. They watch the pointer as `on_hover:` does, yet are no handler the box answers it by, so a `look:` lays no hover or pressed fill on a box for them.
const ENGAGEMENT_KEYS: [&str; 2] = ["track_engaged", "track_revealed"];

/// Why `prefetch:` is refused without the `to:` it says something of.
pub(super) const PREFETCH_NEEDS_A_LINK: &str = "`prefetch:` says whether a link has its page prepared before it is followed: it needs the `to:` that makes it one";

/// What only a control says of itself, each with why a box no one operates has nothing to say there.
const OPERATED_ONLY: &[(&str, &str)] = &[
    (
        "expanded",
        "says whether a control shows what it opens or what is under it: it needs a role a person operates, such as `role:treeitem` or `role:button`",
    ),
    (
        "checked",
        "says whether a control is ticked apart from its own on/off state: it needs a role a person operates, such as `role:treeitem`",
    ),
    (
        "has_popup",
        "names what a control opens: it needs a role a person operates, such as `role:button`",
    ),
    (
        "multiselectable",
        "says a control lets several of its items be chosen at once: it needs a role a person operates, or `role:listbox`, `role:grid` or `role:tree` with the `active_descendant:` that makes the box the control",
    ),
    (
        "readonly",
        "says what a control holds can be read and not changed: it needs a role a person operates, such as `role:slider`",
    ),
    (
        "on_assign",
        "takes a value a reader sets whole: it needs a role a person operates that has one, such as `role:slider`",
    ),
    (
        "active_descendant",
        "names the item a control's cursor rests on while the control keeps the keyboard: it needs a role a person operates or walks, such as `role:listbox`, and not one that only describes, such as `role:navigation`",
    ),
];

/// The keys that make a box take focus whatever its role, or that need a role of their own to: a box with none of them, and no role a person operates, never holds the keyboard.
const TAKING_FOCUS: &[&str] = &[
    "to",
    "focus_style",
    "on_focus",
    "takes_focus",
    "reached_by",
    "active_descendant",
    "walks",
    "roving",
];

/// The keys that say something of a box only while it holds focus, each with what it needs.
const ONLY_WITH_FOCUS: &[(&str, &str)] = &[
    (
        "track_focus_id",
        "writes the id the box holds focus by: it needs a box that takes focus, through a role a person operates, `active_descendant:`, `reached_by:`, `to:`, `on_focus:`, `focus_style` or `takes_focus`",
    ),
    (
        "on_key",
        "hears keys only while the box holds focus, and nothing lets this one hold it: bind them to commands with `commands:` to answer them wherever focus is, or give the box a role a person operates, `to:`, `on_focus:`, `focus_style`, or `consumes_keys:` or `takes_focus` beside a role that only describes it",
    ),
    (
        "consumes_keys",
        "names the keys the box keeps while it holds focus, and nothing lets this one hold it: a table of `commands:` keeps its own by itself, so give the box a `role:`, `to:`, `on_focus:` or `focus_style`",
    ),
];

const GRID_NEEDS_COLS: &str = "a `grid` needs `cols:`, the columns its children are placed in: a count (`cols:3`), sizes (`cols(240 1fr)`) or `cols(fill 260)`; boxes that only run side by side are a `row`";

/// The input declarations one box cannot hold together, as compile errors: two answers to whether it takes the pointer, or a transparent box that also answers the pointer and so claims its rect. One that holds only under a condition contradicts nothing here.
fn input_contradictions(el: &Element, opaque: &Flag, transparent: &Flag) -> Vec<String> {
    let has = |key: &str| el.attributes.iter().any(|a| a.key == key);
    let mut errors = Vec::new();
    if opaque.always_holds() && transparent.always_holds() {
        errors.push(
            "`input_opaque` and `input_transparent` contradict each other: a box either claims the pointer or lets it through"
                .to_string(),
        );
    }
    if transparent.always_holds()
        && let Some(handler) = POINTER_HANDLERS
            .iter()
            .chain(&ENGAGEMENT_KEYS)
            .find(|key| has(key))
    {
        errors.push(format!(
            "`input_transparent` cannot be combined with `{handler}`: a box that answers the pointer claims its rect"
        ));
    }
    errors
}

/// The role `role:` names, as the variant path the box is emitted with and the role the runtime reads it as. `None` without one, or for a word nothing answers to.
pub(super) fn role_of(el: &Element) -> Option<(&'static str, semantics_core::Role)> {
    let spelling = el.attributes.iter().find(|a| a.key == "role")?.value.text();
    let spelling = spelling.trim();
    Some((
        crate::registry::role_variant(spelling)?,
        semantics_core::Role::parse(spelling)?,
    ))
}

/// The expression `role:` is when it is one, rather than a name: what it yields, a role or an `Option` of one, decides when the box is built whether it is a control.
fn computed_role(el: &Element, theme: ThemeAccess) -> Option<String> {
    let attr = el.attributes.iter().find(|a| a.key == "role")?;
    match crate::style::keyword_or_expression(
        "role",
        attr.value.text(),
        crate::registry::ROLE_VALUES,
        theme,
    ) {
        Ok(crate::style::Spelled::Expression(role)) => Some(role),
        _ => None,
    }
}

/// Whether the box answers the pointer through what it says: a handler, a state style, a cursor, a destination, or a role a person operates.
pub(super) fn answers_pointer(el: &Element) -> bool {
    el.attributes
        .iter()
        .any(|a| POINTER_HANDLERS.contains(&a.key.as_str()))
        || role_of(el).is_some_and(|(_, role)| role.is_control())
}

/// What a role cannot be said together with, or what cannot be said without one, as compile errors: a destination the box always reads, which makes it a link whatever else it claimed, an on/off state on a role that has none to carry it in, a control's state or shortcut on a box no one operates, a presented item without the role it is announced with, and what is said only of a box that holds focus on one that never takes it.
///
/// `hands_target` is a `to:` written as a bare handle: a target the box may not be handed, so a control role says what the box is without one.
fn role_contradictions(
    el: &Element,
    role: Option<(&'static str, semantics_core::Role)>,
    computed: bool,
    hands_target: bool,
) -> Vec<String> {
    let has = |key: &str| el.attributes.iter().any(|a| a.key == key);
    let role = role.map(|(_, role)| role);
    // Whether a person operates the box: by its role, or as what the keyboard or a cursor reaches whatever its role says.
    let operated = computed
        || role.as_ref().is_some_and(|role| role.is_control())
        || role.is_some() && ["walks", "reached_by"].into_iter().any(has)
        || role.is_some() && keeps_keys(el)
        || has("active_descendant") && role.as_ref().is_some_and(|role| !role.is_annotatable());
    let mut errors = Vec::new();
    if computed {
        for (key, why) in [
            (
                "to",
                "a box with a destination it always reads is a link whatever the role says. A target handed bare, `to:target`, makes it a link only when it is handed one",
            ),
            (
                "input_transparent",
                "the role may be one a person operates, which answers the pointer and claims its rect",
            ),
        ] {
            if has(key) && !(key == "to" && hands_target) {
                errors.push(format!(
                    "`role:` worked out when the box is built cannot be combined with `{key}:`: {why}"
                ));
            }
        }
    }
    if let Some(role) = &role
        && role.is_control()
        && role.link().is_none()
        && has("to")
        && !hands_target
    {
        errors.push(format!(
            "`role:{}` cannot be combined with a `to:` destination the box always has: a box with a destination is a link. A target handed bare, `to:target`, makes it a link only when it is handed one",
            role.as_str()
        ));
    }
    if has("toggled") && !computed && role.as_ref().and_then(|role| role.toggle_kind()).is_none() {
        errors.push(
            "`toggled:` needs a role with an on/off state: `role:switch`, `role:checkbox` or `role:radio` (checked), `role:button` (pressed), `role:tab` or `role:gridcell` (selected) or `role:disclosure` (expanded)"
                .to_string(),
        );
    }
    if has("current")
        && !computed
        && !has("to")
        && !role.as_ref().is_some_and(|role| role.takes_current())
    {
        errors.push(
            "`current:` marks the current one of a set, which a reader hears only on a link, a control or a row: it needs `to:`, a role a person operates, such as `role:button`, or `role:row` or `role:listitem`. A plain box, a region or a group is the current one of nothing"
                .to_string(),
        );
    }
    if has("prefetch") && !has("to") {
        errors.push(PREFETCH_NEEDS_A_LINK.to_string());
    }
    if has("busy") && !operated {
        errors.push(
            "`busy:` says a control is at work on what it was last asked: it needs a role a person operates, such as `role:button`"
                .to_string(),
        );
    }
    if has("required") && !operated {
        errors.push(
            "`required:` says a control must be filled in: it needs a role a person operates, such as `role:checkbox`. A group one of whose controls must be chosen says so in its `described:`"
                .to_string(),
        );
    }
    if has("command") && !operated {
        errors.push(
            "`command:` makes the box a control that runs the command: it needs a role a person operates, such as `role:button`"
                .to_string(),
        );
    }
    if has("controls") && !operated {
        errors.push(
            "`controls:` names the box whose content a control decides: it needs a role a person operates, such as `role:tab`"
                .to_string(),
        );
    }
    for (key, says) in OPERATED_ONLY {
        if has(key) && !operated {
            errors.push(format!("`{key}:` {says}"));
        }
    }
    if has("announces") && !role.as_ref().is_some_and(|role| role.live().is_some()) {
        errors.push(
            "`announces:` makes the box a live region that says what it reads: it needs a live role named when the box is built, `role:status`, `role:log` or `role:alert`"
                .to_string(),
        );
    }
    if has("announces") && !el.children.is_empty() {
        errors.push(
            "`announces:` says what it reads as the box's name, so the box holds nothing else: a live region with content of its own announces that content as it changes"
                .to_string(),
        );
    }
    if has("reached_by") && !has("role") {
        errors.push(
            "`reached_by:` announces the box as an item its owner's cursor reaches, or as a part of the control it is built inside: it needs the `role:` it is announced with"
                .to_string(),
        );
    }
    if !operated && !TAKING_FOCUS.iter().any(|key| has(key)) {
        for (key, says) in ONLY_WITH_FOCUS {
            if has(key) {
                errors.push(format!("`{key}:` {says}"));
            }
        }
    }
    if has("takes_focus") {
        if !computed && !role.as_ref().is_some_and(|role| !role.is_control()) {
            errors.push(
                "`takes_focus` lets a box that is no control hold the keyboard without being a Tab stop: it needs a `role:` a person does not operate, such as `role:dialog`, or an expression yielding such a role"
                    .to_string(),
            );
        }
        for key in [
            "to",
            "active_descendant",
            "reached_by",
            "focus_style",
            "on_focus",
        ] {
            if has(key) {
                errors.push(format!(
                    "`takes_focus` holds the keyboard without being a Tab stop, so it cannot be combined with `{key}:`, which makes the box a stop or an item another control drives"
                ));
            }
        }
    }
    errors
}

/// Whether a box with a role names keys it keeps, which makes it a stop of the keyboard whatever its role says of itself: a list item stepped among its siblings. One that `takes_focus` keeps them without being one.
fn keeps_keys(el: &Element) -> bool {
    let has = |key: &str| el.attributes.iter().any(|a| a.key == key);
    has("consumes_keys") && !has("takes_focus")
}

/// `.walks(…)` for a box that walks an `ItemCursor` over its items, the cursor handed by value.
fn walks_call(el: &Element) -> String {
    el.attributes
        .iter()
        .find(|a| a.key == "walks")
        .map(|attr| {
            let written = attr.value.text().trim();
            let cursor = crate::view::redundant_parens(written).unwrap_or(written);
            format!(".walks(::core::clone::Clone::clone(&{cursor}))")
        })
        .unwrap_or_default()
}

/// `.joins(…)` for a box that joins the controls it holds into one shape, the `Joined` handed by value.
fn joins_call(el: &Element) -> String {
    el.attributes
        .iter()
        .find(|a| a.key == "joins")
        .map(|attr| {
            let written = attr.value.text().trim();
            let joined = crate::view::redundant_parens(written).unwrap_or(written);
            format!(".joins({joined})")
        })
        .unwrap_or_default()
}

/// The `.maybe_roving(…)` call `roving:` makes, decided when the box is built: an expression yielding an `Option` of the group the control is an item of and its place in it.
fn roving_call(el: &Element) -> String {
    el.attributes
        .iter()
        .find(|a| a.key == "roving")
        .map(|attr| {
            let written = attr.value.text().trim();
            let item = crate::view::redundant_parens(written).unwrap_or(written);
            format!(".maybe_roving({item})")
        })
        .unwrap_or_default()
}

/// The `.maybe_drag_item(…)` call `drag_item:` makes, decided when the box is built: an expression yielding the session that carries the item and the item, the two as one `CarriedItem`, or an `Option` of either.
fn drag_item_call(el: &Element, errors: &mut Vec<String>) -> String {
    const KEY: &str = "drag_item";
    let Some(attr) = el.attributes.iter().find(|a| a.key == KEY) else {
        return String::new();
    };
    if attr.value.is_flag() {
        errors.push(format!(
            "`{KEY}:` needs the session that carries the item and the item: an expression yielding a `(DragSession<P>, DragItem<P>)`, a `CarriedItem` or an `Option` of one"
        ));
        return String::new();
    }
    if let Some(own) = [
        "on_drag",
        "on_drag_end",
        "drag_threshold",
        "drag_transaction",
    ]
    .into_iter()
    .find(|key| el.attributes.iter().any(|a| a.key == *key))
    {
        errors.push(format!(
            "`{KEY}:` hands the box's drag to its session, which sets `{own}:` itself: a box is one or the other"
        ));
    }
    let written = attr.value.text().trim();
    let item = crate::view::redundant_parens(written).unwrap_or(written);
    format!(".maybe_drag_item({item})")
}

/// The signal `key:` writes into, such as the box's focus id for `track_focus_id:`, `None` without one; written with `$` it would read the signal rather than name it, which is a build error.
pub(super) fn written_target(el: &Element, key: &str, errors: &mut Vec<String>) -> Option<String> {
    let attr = el.attributes.iter().find(|a| a.key == key)?;
    if attr.value.is_flag() {
        errors.push(format!(
            "`{key}:` needs the signal it writes into, named bare: `{key}:held`"
        ));
        return None;
    }
    match super::signals::written_handle(key, attr.value.text()) {
        Ok(target) if target.is_empty() => None,
        Ok(target) => Some(target),
        Err(message) => {
            errors.push(message);
            None
        }
    }
}

/// The string an `external("…")` destination is written with, when it is a plain literal.
fn external_literal(value: &str) -> Option<&str> {
    value
        .strip_prefix("external(")?
        .strip_suffix(')')?
        .trim()
        .strip_prefix('"')?
        .strip_suffix('"')
}

/// Why a `to:` whose value is an `external("…")` literal can never open, when it cannot: what a runtime string is refused for, reported at build time. A scheme that is only missing from the defaults is left to the surface the link is shown on, whose app may allow it.
pub(super) fn refused_external(value: &str) -> Option<String> {
    let literal = external_literal(value)?;
    semantics_core::Uri::parse(literal)
        .err()
        .map(|error| format!("`to:external(\"{literal}\")` is refused: {error}"))
}

impl ViewGen<'_> {
    /// A box that never takes part in layout given a key only a box laid out reads, as a compile error.
    fn contents_contradiction(&self, el: &Element) -> Option<String> {
        el.attributes
            .iter()
            .any(|a| a.key == "contents" && a.value.is_flag())
            .then_some(())?;
        el.attributes
            .iter()
            .find_map(|a| crate::registry::idle_with_contents_error(&a.key))
    }

    pub(super) fn emit_container(&mut self, el: &Element) -> ChildEmit {
        self.emit_styled_container(el, false)
    }

    pub(super) fn emit_box(&mut self, el: &Element) -> ChildEmit {
        self.emit_styled_container(el, true)
    }

    /// Emits a `col`/`row`/`grid` or a `box` Container, collecting children and wiring declarative paint, transform, hover and event closures. `box` (`always_style`) is always a StyledContainer so it can carry a background; a `col`/`row` only upgrades from a plain Container when it carries paint (inline or class-borne) or one of the styling attrs below.
    fn emit_styled_container(&mut self, el: &Element, always_style: bool) -> ChildEmit {
        let var = self.next_variable_name(&el.tag);
        let pad = self.indent_str();
        let style = self.make_layout_style(&el.tag, &el.attributes);
        // A computed layout prop makes the whole style reactive: `LayoutStyle` is a value handed to the tree once, not a closure the renderer re-runs, so the node keeps an effect that re-resolves it.
        let reactive = self.reactive_layout_values(&el.tag, &el.attributes);
        // A box that reads its own text keeps a signal of it, which its layout, paint and states read as they read any other state.
        let reads_text = crate::style::reads_box_text(&style)
            || el
                .attributes
                .iter()
                .any(|a| super::signals::reads_box_text(a.value.text()));
        let styled_by = if reactive.is_empty() && !reads_text {
            String::new()
        } else {
            self.styled_by_call(&reactive, &style)
        };
        let styled_by = match reads_text {
            true => format!(".track_text({}){styled_by}", crate::style::BOX_TEXT_BINDING),
            false => styled_by,
        };
        let styled_by = match el.attributes.iter().find(|a| a.key == "track_text") {
            None => styled_by,
            Some(attr) => match super::signals::written_handle("track_text", attr.value.text()) {
                Ok(target) if target.is_empty() => styled_by,
                Ok(target) => format!("{styled_by}.track_text({target}.clone())"),
                Err(message) => format!("{styled_by}.track_text(compile_error!({message:?}))"),
            },
        };
        // `cursor:pointer` names a variant; anything else is the expression it is, and a reactive value becomes a reading so the shape follows it the way a color does.
        let cursor = el
            .attributes
            .iter()
            .find(|a| a.key == "cursor")
            .map(|a| {
                let raw = a.value.text();
                let value = super::redundant_parens(raw.trim()).unwrap_or(raw.trim());
                match crate::registry::keyword(crate::registry::CURSOR_VALUES, value) {
                    Some(variant) => format!(".cursor({variant})"),
                    None => format!(
                        ".maybe_cursor({})",
                        self.followed_option(value, &substitute_reads(value, self.theme_access))
                    ),
                }
            })
            .unwrap_or_default();
        // Commas are separators too, for the `drag_button:secondary,auxiliary` spelling predating the paren form.
        let drag_button = el
            .attributes
            .iter()
            .find(|a| a.key == "drag_button")
            .map(|a| {
                a.value
                    .text()
                    .split([',', ' '])
                    .filter(|b| !b.trim().is_empty())
                    .map(|b| format!(".drag_button(PointerButton::{})", to_pascal_case(b.trim())))
                    .collect::<String>()
            })
            .unwrap_or_default();
        let drag_threshold = el
            .attributes
            .iter()
            .find(|a| a.key == "drag_threshold")
            .map(|a| a.value.text().trim().to_string())
            .filter(|value| !value.is_empty())
            .map(|value| {
                let px = crate::style::format_number(&value, self.theme_access)
                    .unwrap_or_else(|_| "0.0".to_string());
                let written = super::redundant_parens(&value).unwrap_or(&value);
                match crate::rust::is_const_expr(written) {
                    true => format!(".drag_threshold({px})"),
                    false => {
                        format!(
                            ".maybe_drag_threshold({})",
                            self.followed_option(written, &px)
                        )
                    }
                }
            })
            .unwrap_or_default();
        // Only meaningful on a `StyledContainer`, so a plain `col`/`row` this promotes still gets it: `has_paint` (see `signals.rs`) counts `blend` among what forces the upgrade.
        let blend = el
            .attributes
            .iter()
            .find(|a| a.key == "blend")
            .and_then(|a| {
                crate::registry::keyword(crate::registry::BLEND_VALUES, a.value.text().trim())
            })
            .map(|variant| format!(".blend(|| {variant})"))
            .unwrap_or_default();
        let (specs, mut errors) = self.parse_transitions(el);
        if el.tag == "grid" && !el.attributes.iter().any(|a| a.key == "cols") {
            errors.push(GRID_NEEDS_COLS.to_string());
        }
        errors.extend(self.contents_contradiction(el));
        let opaque = self.flag(el, "input_opaque");
        let transparent = self.flag(el, "input_transparent");
        let when_faded = self.flag(el, "reachable_when_faded");
        errors.extend(input_contradictions(el, &opaque, &transparent));
        errors.extend(super::look::flag_error(el));
        let has = |key: &str| el.attributes.iter().any(|a| a.key == key);
        if when_faded.is_written() && !has("opacity") {
            errors.push(
                "`reachable_when_faded` keeps a box reachable while its `opacity:` is 0: it needs `opacity:` on the same box".to_string(),
            );
        }
        let input = [
            opaque.chained(".input_opaque()"),
            transparent.chained(".input_transparent()"),
            when_faded.chained(".reachable_when_faded()"),
        ]
        .concat();
        let inert = self.predicate_call(el, "inert");
        let presence = self.presence_call(el, &mut errors);
        let on_arrived = self.event_call(el, "on_arrived");
        if !on_arrived.is_empty() && !has("presence") {
            errors.push(
                "`on_arrived:` runs once the box's entrance has played, so it needs `presence:` on the same box".to_string(),
            );
        }
        let presence = format!("{presence}{on_arrived}");
        let ringed = self.predicate_call(el, "ringed_by_frame");
        let roving = roving_call(el);
        let walks = walks_call(el);
        let joins = joins_call(el);
        if !joins.is_empty() && el.attributes.iter().any(|a| a.key == "gap") {
            errors.push(
                "`joins:` lays what the box holds edge to edge, so it takes no `gap:`".to_string(),
            );
        }
        let to = self.destination_call(el, &mut errors);
        let current = self.predicate_call(el, "current");
        let role = role_of(el);
        let computed = computed_role(el, self.theme_access);
        errors.extend(role_contradictions(
            el,
            role.clone(),
            computed.is_some(),
            self.hands_target(el),
        ));
        // A box that walks a cursor, or names the item one rests on, is the stop its items are reached from, whatever its role says of itself: a toolbar, or a list.
        let keeps_keyboard = has("active_descendant") || !walks.is_empty();
        let operated = role
            .as_ref()
            .is_some_and(|(_, role)| role.is_control() || keeps_keyboard || keeps_keys(el));
        let focus_flag = self.flag(el, "takes_focus");
        let takes_focus = focus_flag.is_written();
        // The one chain either way, since `takes_focus` says the role as `role` does and only adds that the box may hold the keyboard.
        let focused_as = |role: &str| match &focus_flag {
            Flag::Set => format!(".takes_focus({role})"),
            Flag::Unset => format!(".role({role})"),
            Flag::When(condition) => format!(
                ".declaring_if(Some({condition}), |__s, __held| match __held {{ true => __s.takes_focus({role}), false => __s.role({role}) }})"
            ),
        };
        if !walks.is_empty() && role.is_none() {
            errors.push(
                "`walks:` makes the box the one stop its items are reached from, so it needs the `role:` a reader hears it by, such as `toolbar` or `group`".to_string(),
            );
        }
        // A described role is emitted on a plain `Container` too, so calling a `col` the navigation does not turn it into a styled box.
        let (role_value, role_call) = match role {
            Some((variant, _)) => {
                let value = format!("::telar::Role::{variant}");
                let call = match operated {
                    true => format!(".stop({value})"),
                    false => focused_as(&value),
                };
                (value, call)
            }
            None => match &computed {
                Some(computed) if takes_focus => (String::new(), focused_as(computed)),
                _ => (String::new(), String::new()),
            },
        };
        // A role worked out that takes focus is emitted whole on the styled box, as a named one is: only a role that merely describes the box drops what a control keeps.
        let split_role = computed.as_ref().filter(|_| !takes_focus);
        // A missing or misspelled role is a build error of its own, and leaves nothing to present the box as.
        let reach = self
            .reach_handler(el, &mut errors)
            .filter(|_| !role_value.is_empty() || split_role.is_some());
        let toggled = self.state_call(el, "toggled");
        let expanded = self.state_call(el, "expanded");
        let checked = self.state_call(el, "checked");
        let has_popup = self.popup_call(el, &mut errors);
        let multiselectable = self
            .flag(el, "multiselectable")
            .chained(".multiselectable()");
        let readonly = self.predicate_call(el, "readonly");
        let assigned = self.passed_call(el, "on_assign");
        let active_descendant = self.reading_call(
            el,
            "active_descendant",
            "the item the cursor rests on: an expression yielding an `Option<FocusId>`",
            &mut errors,
        );
        let operated_only = format!(
            "{expanded}{checked}{has_popup}{multiselectable}{readonly}{assigned}{active_descendant}"
        );
        let sorted = self.reading_call(
            el,
            "sorted",
            "the way the rows are sorted: an expression yielding an `Option<SortDirection>`",
            &mut errors,
        );
        let busy = self.predicate_call(el, "busy");
        let command = self.command_call(el, &mut errors);
        let controls = self.reading_call(
            el,
            "controls",
            "the box to read: an expression yielding an `Option<FocusId>`",
            &mut errors,
        );
        let keyboard_cursor = self.reading_call(
            el,
            "keyboard_cursor",
            "the ring to read: an expression yielding an `Option<FocusRing>`",
            &mut errors,
        );
        let frames_focus_of = self.reading_call(
            el,
            "frames_focus_of",
            "the control to read: an expression yielding an `Option<FocusId>`",
            &mut errors,
        );
        let valued = self.reading_call(
            el,
            "valued",
            "the value to read: an expression yielding an `Option` of a `NumericValue` or a `Value`",
            &mut errors,
        );
        let described = self.reading_call(
            el,
            "described",
            "the description to read: an expression yielding an `Option<String>`",
            &mut errors,
        );
        let described_by = self.reading_call(
            el,
            "described_by",
            "the box to read: an expression yielding an `Option<NodeId>`",
            &mut errors,
        );
        let positioned = self.reading_call_as(
            el,
            ("positioned", "positioned_by"),
            "the place to read: an expression yielding a `SetPosition`",
            &mut errors,
        );
        let announces = self.reading_call(
            el,
            "announces",
            "what it says: an expression yielding an `Announcement`",
            &mut errors,
        );
        let invalid = self.predicate_call(el, "invalid");
        let oriented = self.axis_call(
            el,
            "oriented",
            "maybe_oriented",
            crate::registry::ORIENTED_VALUES,
            &mut errors,
        );
        let required = self.predicate_call(el, "required");
        let loading = self.predicate_call(el, "skeleton");
        let help = format!(
            "{described}{described_by}{announces}{invalid}{required}{oriented}{positioned}{sorted}"
        );
        let focus_target = written_target(el, "track_focus_id", &mut errors);
        let node_target = written_target(el, "track_node_id", &mut errors);
        let engagement = ENGAGEMENT_KEYS
            .into_iter()
            .filter_map(|key| {
                written_target(el, key, &mut errors)
                    .map(|target| format!(".{}({target}.clone())", key))
            })
            .collect::<String>();
        let hit_outset = self.hit_outset_call(el);
        let holds_stroke = self.flag(el, "holds_stroke").chained(".holds_stroke()");
        let moves_window = self.flag(el, "moves_window").chained(".moves_window(true)");
        let on_press = self.event_call(el, "on_press");
        let presses = self.reading_call(
            el,
            "presses",
            "the control to pass a tap to: an expression yielding an `Option<FocusId>`",
            &mut errors,
        );
        let focuses = self.reading_call(
            el,
            "focuses",
            "the control to focus on a tap: an expression yielding an `Option<FocusId>`",
            &mut errors,
        );
        if !focuses.is_empty() && !(on_press.is_empty() && presses.is_empty()) {
            errors.push(
                "`focuses:` passes the box's tap to a control, so it cannot also run `on_press:` or `presses:`"
                    .to_string(),
            );
        }
        if !presses.is_empty() && !on_press.is_empty() {
            errors.push(
                "`presses:` passes the box's tap to a control, so it cannot also run `on_press:`"
                    .to_string(),
            );
        }

        let attrs = el.attributes.as_slice();
        let surface = attrs.iter().find(|a| a.key == "surface");
        let principal = match surface {
            Some(_) => ".principal_surface()",
            None => "",
        };
        let hover_call = self.state_style_call(el, "hover_style", attrs, surface);
        let active_call = self.state_style_call(el, "active_style", attrs, surface);
        let disabled_call = self.state_style_call(el, "disabled_style", attrs, surface);
        let disabled = self.predicate_call(el, "disabled");
        // Not amended: the ring is composed over whichever state won, which already was, and an amendment restroking it would hide where the keyboard is.
        let focus_ring = self.state_style_call(el, "focus_style", &[], None);
        let on_hover = self.event_call(el, "on_hover");
        let on_pointer_move = self.event_call(el, "on_pointer_move");
        let on_press_within = self.event_call(el, "on_press_within");
        let on_press_away = self.press_away_call(el, &mut errors);
        let commands = el
            .attributes
            .iter()
            .find(|attr| attr.key == "commands")
            .map(|attr| format!(".commands({})", self.forwarded_handler(attr)))
            .unwrap_or_default();
        let on_key = self.hook_call(el, "on_key");
        let on_double_press = self.event_call(el, "on_double_press");
        let on_press_start = self.event_call(el, "on_press_start");
        if !on_press_start.is_empty() && (has("on_drag") || has("on_drag_end")) {
            errors.push(
                "`on_press_start:` is told by the box's drag as it begins, so the box has no `on_drag:` or `on_drag_end:` of its own beside it".to_string(),
            );
        }
        let on_leave = self.event_call(el, "on_leave");
        let on_drag = self.event_call(el, "on_drag");
        let on_drag_end = self.event_call(el, "on_drag_end");
        let on_drag_cancel = self.event_call(el, "on_drag_cancel");
        let drag_axis = self.axis_call(
            el,
            "drag_axis",
            "maybe_drag_axis",
            crate::registry::DRAG_AXIS_VALUES,
            &mut errors,
        );
        let drag_transaction = self.passed_call(el, "drag_transaction");
        let drag_within = self.reading_call(
            el,
            "drag_within",
            "the bounds to keep the drag inside: an expression yielding a `Rect`",
            &mut errors,
        );
        let drag_item = drag_item_call(el, &mut errors);
        let stepped = self.passed_call(el, "on_step");
        let on_scroll = self.event_call(el, "on_scroll");
        let on_focus = self.event_call(el, "on_focus");
        let on_long_press = self.event_call(el, "on_long_press");
        let on_non_primary_press = self.event_call(el, "on_non_primary_press");
        let on_context_menu = self.event_call(el, "on_context_menu");
        let consumes_keys = keys_call(self, el, &mut errors);
        let anchored = self.reading_call(
            el,
            "anchored",
            "where the box is set: an expression yielding an `Anchored`",
            &mut errors,
        );
        let side_target = written_target(el, "track_side", &mut errors);
        if side_target.is_some() && anchored.is_empty() {
            errors.push(
                "`track_side` writes which side of its target a box is set on: it needs `anchored:` on the same box".to_string(),
            );
        }
        let track_side = side_target
            .map(|target| format!(".track_side({target}.clone())?"))
            .unwrap_or_default();
        let anchored = match anchored.is_empty() {
            true => anchored,
            false => format!("{anchored}?{track_side}"),
        };
        let transitions: HashMap<String, String> = specs.into_iter().collect();
        let mut hoists: Vec<String> = Vec::new();
        let transform_call = self.transform_call(el, &transitions, &mut hoists);
        if !anchored.is_empty() && !transform_call.is_empty() {
            errors.push(
                "`anchored:` moves the box beside what it is set by, so it takes no `rotate`, `scale` or `translate` of its own".to_string(),
            );
        }
        // What the container says about the text below it: `col font_size:11` draws no text, it names the size everything under it starts from.
        let declaring = self.declaring_call(attrs, &transitions, &mut hoists);

        // `on_press` is excluded because a plain Container answers it in either form; `operated`, `takes_focus`, a role worked out and `reach` make a box that takes focus or a presented item, which only a StyledContainer can be.
        let chained_before_press = format!(
            "{hover_call}{active_call}{disabled_call}{focus_ring}{keyboard_cursor}{frames_focus_of}{ringed}{disabled}"
        );
        let chained_after_press = format!(
            "{presses}{focuses}{transform_call}{anchored}{on_hover}{engagement}{on_pointer_move}{commands}{on_key}{on_double_press}{on_press_start}{on_press_within}{on_press_away}{on_leave}{on_drag}{on_drag_end}{on_drag_cancel}{drag_axis}{drag_within}{drag_transaction}{drag_item}{on_scroll}{on_focus}{on_long_press}{on_non_primary_press}{on_context_menu}{cursor}{drag_button}{drag_threshold}{moves_window}{input}{inert}{consumes_keys}{hit_outset}{holds_stroke}{loading}{presence}{principal}{joins}"
        );
        let styling = format!(
            "{chained_before_press}{chained_after_press}{roving}{walks}{to}{valued}{stepped}{help}{current}"
        );
        let painted =
            always_style || has_paint(attrs) || !transform_call.is_empty() || surface.is_some();
        let pieces = if always_style
            || has_paint(attrs)
            || !styling.is_empty()
            || operated
            || takes_focus
            || computed.is_some()
            || reach.is_some()
            || surface.is_some()
        {
            Some(self.rect_style_pieces(attrs, &transitions, &mut hoists, surface))
        } else {
            None
        };

        let mode = Self::child_mode(&el.children);

        self.indent += 1;
        let inner_pad = self.indent_str();
        let child_emits: Vec<ChildEmit> = self.with_child_sink(mode, |g| {
            el.children.iter().map(|child| g.emit_node(child)).collect()
        });
        self.indent -= 1;

        let mut code = String::new();
        let _ = writeln!(code, "{pad}let {var} = {{");

        let children = self.emit_children_collection(&mut code, &child_emits, &inner_pad, mode);
        // Routing through `from_slots` lets the children interleave in this node and inherit its flex direction.
        let ctor = if mode == ChildMode::Slots {
            "from_slots"
        } else {
            "new"
        };
        emit_transition_prelude(&mut code, &inner_pad, &errors, &hoists);
        // `track_rect:sig` and `track_focus_id:sig` need the built widget, so what they write is emitted after the constructor.
        let node_tail = node_target
            .map(|target| {
                super::signals::publish_id(&target, "Some(__built.layout_node())", &inner_pad)
            })
            .unwrap_or_default();
        let rect_tail = format!("{}{node_tail}", self.track_rect_tail(el, &inner_pad));
        let focus_tail = focus_target
            .map(|target| super::signals::publish_id(&target, "__built.focus_id()", &inner_pad))
            .unwrap_or_default();
        let tail = format!("{rect_tail}{focus_tail}");
        let (bind, terminator) = match tail.is_empty() {
            true => ("", ""),
            false => ("let __built = ", ";"),
        };
        if reads_text {
            let _ = writeln!(
                code,
                "{inner_pad}let {} = signal(BoxText::initial());",
                crate::style::BOX_TEXT_BINDING
            );
        }
        match pieces {
            Some((closure, layer_calls)) => {
                let built = format!(
                    "StyledContainer::{ctor}({style}, {closure}, {children})?{layer_calls}{blend}{chained_before_press}{on_press}{chained_after_press}"
                );
                let states = format!(
                    "{toggled}{operated_only}{roving}{walks}{busy}{command}{controls}{valued}{stepped}{help}{to}{current}{styled_by}{declaring}"
                );
                match reach {
                    reach if let Some(computed_role) = split_role => {
                        let controlled = match reach {
                            Some(reach) => format!(
                                "(match {reach} {{ ::core::option::Option::Some(__reach) => __built.presented(__role, __reach), ::core::option::Option::None => __built.stop(__role) }})"
                            ),
                            None => "__built.stop(__role)".to_string(),
                        };
                        let kept = format!(
                            "{anchored}{keyboard_cursor}{frames_focus_of}{disabled}{commands}{on_focus}{engagement}{input}{inert}{consumes_keys}{loading}{presence}"
                        );
                        let styled_kept = [
                            &anchored,
                            &keyboard_cursor,
                            &disabled,
                            &commands,
                            &on_focus,
                            &engagement,
                            &input,
                            &inert,
                            &loading,
                            &presence,
                            &consumes_keys,
                            &holds_stroke,
                            &moves_window,
                            &presses,
                            &focuses,
                            &valued,
                            &help,
                            &joins,
                            &to,
                        ]
                        .iter()
                        .any(|call| !call.is_empty());
                        let uncontrolled = match painted || styled_kept {
                            true => format!(
                                "StyledContainer::{ctor}({style}, {closure}, {children})?{layer_calls}{blend}{transform_call}{kept}{holds_stroke}{moves_window}{on_press}{presses}{focuses}{principal}{joins}.maybe_described_role(__role)"
                            ),
                            false => format!(
                                "Container::{ctor}({style}, {children})?{on_press}.maybe_described_role(__role)"
                            ),
                        };
                        // A row of a grid is no control, but a cursor reaches it as it does one.
                        let is_operated = match (keeps_keyboard, has("reached_by")) {
                            (true, _) => "",
                            (false, true) => " if __role.takes_current()",
                            (false, false) => " if __role.is_control()",
                        };
                        let _ = writeln!(
                            code,
                            "{inner_pad}let __role = ::telar::IntoRole::into_role({computed_role});\n\
                             {inner_pad}match __role {{\n\
                             {inner_pad}    ::core::option::Option::Some(__role){is_operated} => {{\n\
                             {inner_pad}        let __built = {built};\n\
                             {inner_pad}        let __built = {controlled}{states};\n\
                             {tail}{inner_pad}        box_item(__built)\n\
                             {inner_pad}    }}\n\
                             {inner_pad}    __role => {{\n\
                             {inner_pad}        let __built = {uncontrolled}{valued}{help}{to}{styled_by}{declaring};\n\
                             {rect_tail}{inner_pad}        box_item(__built)\n\
                             {inner_pad}    }}\n\
                             {inner_pad}}}"
                        );
                    }
                    None => {
                        let _ = writeln!(
                            code,
                            "{inner_pad}{bind}{built}{role_call}{states}{terminator}"
                        );
                    }
                    Some(reach) => {
                        let _ = writeln!(
                            code,
                            "{inner_pad}let __presented = {built};\n\
                             {inner_pad}let __presented = match {reach} {{\n\
                             {inner_pad}    ::core::option::Option::Some(__reach) => __presented.presented({role_value}, __reach),\n\
                             {inner_pad}    ::core::option::Option::None => __presented{role_call},\n\
                             {inner_pad}}};\n\
                             {inner_pad}{bind}__presented{states}{terminator}"
                        );
                    }
                }
            }
            None => {
                let _ = writeln!(
                    code,
                    "{inner_pad}{bind}Container::{ctor}({style}, {children})?{on_press}{role_call}{styled_by}{declaring}{terminator}"
                );
            }
        }
        if !tail.is_empty() && split_role.is_none() {
            let _ = writeln!(code, "{tail}{inner_pad}__built");
        }

        let _ = write!(code, "{pad}}};");
        ChildEmit::Simple { name: var, code }
    }

    /// Emits an `overlay` as an `Overlay` widget: a top-layer, out-of-flow layer (see `ui_core::Overlay`). Children are collected like a container; layout attrs (`align`/`justify`/`pad`) position the content within the viewport-filling layer.
    pub(super) fn emit_overlay(&mut self, el: &Element) -> ChildEmit {
        self.emit_hoisted(el, "overlay", "Overlay")
    }

    /// Emits a `layer` as a `FixedLayer`: a non-modal layer fixed to the surface over the page (see `ui_core::FixedLayer`). Laid out like an `overlay`, against the whole surface, but it takes the pointer only over its own boxes and keeps its place in the Tab order.
    pub(super) fn emit_layer(&mut self, el: &Element) -> ChildEmit {
        self.emit_hoisted(el, "layer", "FixedLayer")
    }

    /// A container whose content is laid out against the surface rather than where it is declared: `ty::new(style, || Ok(children))`, its children collected inside the builder it runs, so they are built where no membership is in force.
    fn emit_hoisted(&mut self, el: &Element, tag: &str, ty: &str) -> ChildEmit {
        let var = self.next_variable_name(tag);
        let pad = self.indent_str();
        let style = self.make_layout_style(tag, &el.attributes);

        let mode = Self::child_mode(&el.children);
        self.indent += 1;
        let inner_pad = self.indent_str();
        self.indent += 1;
        let build_pad = self.indent_str();
        let child_emits: Vec<ChildEmit> = self.with_child_sink(mode, |g| {
            el.children.iter().map(|child| g.emit_node(child)).collect()
        });
        self.indent -= 2;

        let dismiss = el
            .attributes
            .iter()
            .find(|a| a.key == "on_dismiss")
            .map(|attr| match attr.value.is_closure() {
                true => format!(
                    "::telar::__markup::on_dismiss({})",
                    self.emit_closure_value(attr)
                ),
                false => self.forwarded_handler(attr),
            });
        let owned_by = el
            .attributes
            .iter()
            .find(|a| a.key == "owned_by")
            .map(|attr| {
                let (value, _) = super::unparenthesized(attr);
                if crate::rust::is_place(value) {
                    return format!(".owned_by({value})");
                }
                let owner = substitute_reads(value, self.theme_access);
                let read = format!(
                    "Reactive::of(move || ::telar::IntoOverlayOwner::overlay_owner(&({owner})))"
                );
                format!(".owned_by({})", self.owning(&[value], &read))
            })
            .unwrap_or_default();
        let mut errors = Vec::new();
        let disclosed = self.flag(el, "disclosed");
        if disclosed.is_written() && dismiss.is_none() {
            errors.push(
                "`disclosed` is an overlay something asks to close: it needs the `on_dismiss:` that closes it".to_string(),
            );
        }
        if disclosed.is_written() && owned_by.is_empty() {
            errors.push(
                "`disclosed` holds what a control discloses, walked by Tab right after it: it needs the `owned_by:` that names that control".to_string(),
            );
        }
        let mut bound_modality = None;
        let modality = match el.attributes.iter().find(|a| a.key == "modality") {
            None => "::telar::Modality::Modal".to_string(),
            Some(attr) => {
                if disclosed.always_holds() {
                    errors.push(
                        "`disclosed` is always modeless, leaving the page usable around it: it takes no `modality:`".to_string(),
                    );
                }
                if dismiss.is_none() {
                    errors.push(
                        "`modality:` says what an overlay something asks to close does to the page around it: it needs the `on_dismiss:` that closes it".to_string(),
                    );
                }
                match crate::style::keyword_or_expression(
                    "modality",
                    attr.value.text(),
                    crate::registry::MODALITY_VALUES,
                    self.theme_access,
                ) {
                    Ok(crate::style::Spelled::Keyword(modality)) => modality.to_string(),
                    Ok(crate::style::Spelled::Expression(modality)) => {
                        let name = format!("{var}_modality");
                        bound_modality =
                            Some(format!("let {name}: ::telar::Modality = {modality};"));
                        name
                    }
                    Err(message) => {
                        errors.push(message);
                        "::telar::Modality::Modal".to_string()
                    }
                }
            }
        };
        let press_away = self.press_away(el, &mut errors);
        if press_away.is_some() && dismiss.is_none() {
            errors.push(
                "`press_away:` says what a press away from what the overlay holds does: it needs the `on_dismiss:` that press would run".to_string(),
            );
        }
        let reactive = self.reactive_layout_values(tag, &el.attributes);
        let follows = match reactive.is_empty() {
            true => String::new(),
            false => self.styled_by_call(&reactive, &style),
        };
        let click_through = self.flag(el, "click_through");
        if click_through.always_holds() && dismiss.is_some() {
            errors.push(
                "`click_through` takes no pointer and holds no keyboard, so nothing closes it but the view taking it out: it cannot take `on_dismiss:`".to_string(),
            );
        }
        if click_through.always_holds() && disclosed.always_holds() {
            errors.push(
                "`click_through` takes no pointer and `disclosed` takes the presses on its own boxes: an overlay is one or the other".to_string(),
            );
        }
        let opened = match &dismiss {
            Some(dismiss) => disclosed.either(
                format!(
                    "{ty}::disclosed({style}, {dismiss}, {}, __build)",
                    press_away
                        .as_deref()
                        .unwrap_or("::telar::PressAway::DismissesOnPress")
                ),
                format!(
                    "{ty}::dismissable({style}, {dismiss}, {modality}, {}, __build)",
                    press_away
                        .clone()
                        .unwrap_or_else(|| format!("{modality}.press_away()"))
                ),
            ),
            None => format!("{ty}::new({style}, __build)"),
        };
        let constructor =
            click_through.either(format!("{ty}::click_through({style}, __build)"), opened);

        let mut code = String::new();
        let _ = writeln!(code, "{pad}let {var} = {{");
        for error in &errors {
            let _ = writeln!(code, "{inner_pad}compile_error!({error:?});");
        }
        if let Some(bound) = &bound_modality {
            let _ = writeln!(code, "{inner_pad}{bound}");
        }
        let mut built = String::from("|| {\n");
        let children = self.emit_item_children(&mut built, &child_emits, &build_pad, mode);
        let _ = writeln!(built, "{build_pad}Ok({children})");
        let _ = write!(built, "{inner_pad}}}");
        // Handed in place where one constructor takes it, so the closure's type is the one its parameter gives it.
        let chosen = [&click_through, &disclosed]
            .iter()
            .any(|flag| matches!(flag, Flag::When(_)));
        let constructor = match chosen {
            true => {
                let _ = writeln!(code, "{inner_pad}let __build = {built};");
                format!("({constructor})")
            }
            false => constructor.replace("__build", &built),
        };
        let _ = writeln!(code, "{inner_pad}{constructor}?{owned_by}{follows}");
        let _ = write!(code, "{pad}}};");
        ChildEmit::Simple { name: var, code }
    }

    /// Builds one trailing `.on_X_style(...)` from an `X_style(...)` attribute — the paint swap for a state, written as a mini list of paint props (`hover_style(fill:x stroke:y)`). Reuses `rect_style_pieces`, so a `$signal` color is cloned into the closure just like the base style. Transitions are deliberately not applied to a state variant.
    ///
    /// `base` is prepended to the overrides so `rect_style_pieces`. first-match `find` picks the state value over the base one. The focus ring passes an empty `base`: what the ring does not name comes from whichever state won underneath it at paint time, not from the base style at build time.
    fn state_style_call(
        &mut self,
        el: &Element,
        key: &str,
        base: &[Attr],
        surface: Option<&Attr>,
    ) -> String {
        let Some(attr) = el.attributes.iter().find(|a| a.key == key) else {
            return String::new();
        };
        let mut merged = parse_inline_paint_attrs(attr.value.text(), attr.value_start);
        merged.extend(base.iter().cloned());
        let mut hoists: Vec<String> = Vec::new();
        let (closure, _opacity) =
            self.rect_style_pieces(&merged, &HashMap::new(), &mut hoists, surface);
        format!(".{key}({closure})")
    }

    /// `hit_outset:` and its per-edge names as `.hit_outset(…)`, re-read on every event and query so it follows the theme or the size it is worked out from.
    ///
    /// A closure rather than a value, so a `$signal` is re-read instead of frozen at construction — the same treatment a reactive color or string prop gets, and deliberately *not* the layout path: `width:$sig` re-runs the whole `LayoutStyle`, and whether a box is usable is not a layout property.
    fn hit_outset_call(&self, el: &Element) -> String {
        let Some(insets) = crate::edges::insets(&el.attributes, "hit_outset", self.theme_access)
        else {
            return String::new();
        };
        let raw: Vec<&str> = el
            .attributes
            .iter()
            .filter(|a| {
                a.key == "hit_outset"
                    || a.key
                        .strip_prefix("hit_outset_")
                        .is_some_and(|suffix| crate::edges::inset_target(suffix).is_some())
            })
            .map(|a| a.value.text())
            .collect();
        format!(
            ".hit_outset(::telar::Reactive::of({}))",
            self.owning(&raw, &format!("move || {insets}"))
        )
    }

    /// `toggled:`, `expanded:` or `checked:` as the reading `predicate_call` makes of it, or, for a handle written bare (`toggled:selected`, `expanded:props.open`), as `.maybe_toggled(…)`, whose `IntoToggled` argument takes a signal or a reading the box follows, or an `Option` of one whose `None` leaves the box with no such state, decided when it is built.
    fn state_call(&self, el: &Element, key: &str) -> String {
        let handle = el
            .attributes
            .iter()
            .find(|a| a.key == key)
            .and_then(|attr| self.bare_handle(attr));
        match handle {
            Some(handle) => format!(".maybe_{key}({handle})"),
            None => self.predicate_call(el, key),
        }
    }

    /// `has_popup:` as `.has_popup(…)`, by the name of what the control opens or by an expression yielding a `HasPopup`, or an `Option` of one whose `None` opens nothing.
    fn popup_call(&self, el: &Element, errors: &mut Vec<String>) -> String {
        const KEY: &str = "has_popup";
        let Some(attr) = el.attributes.iter().find(|a| a.key == KEY) else {
            return String::new();
        };
        match crate::style::keyword_or_expression(
            KEY,
            attr.value.text(),
            crate::registry::HAS_POPUP_VALUES,
            self.theme_access,
        ) {
            Ok(crate::style::Spelled::Keyword(popup)) => format!(".{KEY}({popup})"),
            Ok(crate::style::Spelled::Expression(popup)) => format!(
                ".declaring_if((&::telar::__markup::Handed({popup})).declared(), |__s, __v| __s.{KEY}(__v))"
            ),
            Err(message) => {
                errors.push(message);
                String::new()
            }
        }
    }

    /// `command:` as `.command(…)`: a command of any kind, or an `Option` of one whose `None` runs none.
    fn command_call(&self, el: &Element, errors: &mut Vec<String>) -> String {
        const KEY: &str = "command";
        let Some(attr) = el.attributes.iter().find(|a| a.key == KEY) else {
            return String::new();
        };
        if attr.value.is_flag() {
            errors.push(format!(
                "`{KEY}:` needs the command a press runs: a command, or an `Option` of one"
            ));
            return String::new();
        }
        let command = self.forwarded_handler(attr);
        format!(
            ".declaring_if((&::telar::__markup::Handed({command})).declared(), |__s, __v| __s.{KEY}(__v))"
        )
    }

    /// `presence:` as `.presence(…)`: `fade`, the default fade, or an expression yielding a `Transition`, or an `Option` of one whose `None` declares none.
    fn presence_call(&self, el: &Element, errors: &mut Vec<String>) -> String {
        let Some(attr) = el.attributes.iter().find(|a| a.key == "presence") else {
            return String::new();
        };
        match crate::style::keyword_or_expression(
            "presence",
            attr.value.text(),
            crate::registry::PRESENCE_VALUES,
            self.theme_access,
        ) {
            Ok(crate::style::Spelled::Keyword(transition)) => format!(".presence({transition})"),
            Ok(crate::style::Spelled::Expression(transition)) => {
                format!(".maybe_presence((&::telar::__markup::Handed({transition})).declared())")
            }
            Err(message) => {
                errors.push(message);
                String::new()
            }
        }
    }

    pub(super) fn predicate_call(&self, el: &Element, key: &str) -> String {
        let Some(attr) = el.attributes.iter().find(|a| a.key == key) else {
            return String::new();
        };
        let value = attr.value.text().trim();
        if attr.value.is_flag() {
            return format!(".{}(|| true)", key);
        }
        let value = super::redundant_parens(value).unwrap_or(value);
        let read = substitute_reads(value, self.theme_access);
        format!(
            ".{}({})",
            key,
            self.owning(&[value], &format!("move || {read}"))
        )
    }

    /// `key:` as `.key(move || …)`, for `valued:` and `keyboard_cursor:`: a closure, so a reading built from `$state` follows it. Written bare it reads nothing, which is a build error saying what it `needs`.
    pub(super) fn reading_call(
        &self,
        el: &Element,
        key: &str,
        needs: &str,
        errors: &mut Vec<String>,
    ) -> String {
        self.reading_call_as(el, (key, key), needs, errors)
    }

    /// [`reading_call`](Self::reading_call) for an attribute `key:` that calls the box's `method`.
    fn reading_call_as(
        &self,
        el: &Element,
        (key, method): (&str, &str),
        needs: &str,
        errors: &mut Vec<String>,
    ) -> String {
        let Some(attr) = el.attributes.iter().find(|a| a.key == key) else {
            return String::new();
        };
        if attr.value.is_flag() {
            errors.push(format!("`{key}:` needs {needs}"));
            return String::new();
        }
        format!(".{method}({})", self.reading_closure(attr))
    }

    /// The closure that reads what `attr` says, as it changes: `move || …`, with what it reads cloned in.
    pub(super) fn reading_closure(&self, attr: &Attr) -> String {
        let value = attr.value.text().trim();
        let value = super::redundant_parens(value).unwrap_or(value);
        let read = substitute_reads(value, self.theme_access);
        self.owning(&[value], &format!("move || {read}"))
    }

    /// The `Option<ReachedBy>` a `reached_by:` hands over, through `IntoReachedBy`: a closure, the way an owner's cursor reaches the box, a `ReachedBy`, or an `Option` of one a caller may have left unset. `None` without the attribute.
    fn reach_handler(&self, el: &Element, errors: &mut Vec<String>) -> Option<String> {
        let attr = el.attributes.iter().find(|a| a.key == "reached_by")?;
        if attr.value.is_flag() {
            errors.push(
                "`reached_by:` needs what reaches the box: a closure, a `ReachedBy` or an `Option<ReachedBy>`"
                    .to_string(),
            );
            return None;
        }
        let reach = match attr.value.is_closure() {
            true => self.emit_closure_value(attr),
            false => self.forwarded_handler(attr),
        };
        Some(format!("::telar::IntoReachedBy::into_reached_by({reach})"))
    }

    /// `to:` as `.to(move || …)`: a closure, so a destination built from `$state` follows it. A handle written bare (`to:target`, `to:props.to`) is `.maybe_to(…)` instead, whose `IntoLinkTarget` argument takes a `LinkTarget` or an `Option` of one whose `None` leaves the box what its role makes it, decided when it is built. An `external("…")` literal the URI policy refuses is a build error here rather than a link that goes nowhere.
    fn destination_call(&self, el: &Element, errors: &mut Vec<String>) -> String {
        let Some(attr) = el.attributes.iter().find(|a| a.key == "to") else {
            return String::new();
        };
        let prefetch = self.predicate_call(el, "prefetch");
        if let Some(handle) = self.bare_handle(attr) {
            return format!(".maybe_to({handle}){prefetch}");
        }
        let value = attr.value.text().trim();
        let value = super::redundant_parens(value).unwrap_or(value);
        errors.extend(refused_external(value));
        let read = substitute_reads(value, self.theme_access);
        let read = self.owning(&[value], &format!("move || {read}"));
        format!(".to({read}){prefetch}")
    }

    /// Whether `to:` is written as a bare handle, which hands the box a target it may not have rather than a destination it always reads.
    fn hands_target(&self, el: &Element) -> bool {
        el.attributes
            .iter()
            .find(|a| a.key == "to")
            .is_some_and(|attr| self.bare_handle(attr).is_some())
    }

    /// Builds a trailing `.{event}(...)` from an event attribute (`on_press`, `on_hover`, `on_drag`, …), or an empty string when the attribute is absent: a closure as `.{event}(move …)`, with `$name` signals cloned in and a `$`-free closure keeping its source span, and anything else as `.maybe_{event}(…)` through `IntoHandler`, so a forwarded closure binding, `Handler` or `Option<Handler>` each type-check without the markup saying which it is, and one left unset leaves the box untouched.
    pub(super) fn event_call(&self, el: &Element, event: &str) -> String {
        let Some(attr) = el.attributes.iter().find(|a| a.key == event) else {
            return String::new();
        };
        if attr.value.is_closure() {
            return format!(".{}({})", event, self.emit_closure_value(attr));
        }
        format!(
            ".maybe_{}(::telar::IntoHandler::into_handler({}))",
            event,
            self.forwarded_handler(attr)
        )
    }

    /// `press_away:` as the `PressAway` it names or works out, when `el` says one.
    fn press_away(&self, el: &Element, errors: &mut Vec<String>) -> Option<String> {
        let attr = el.attributes.iter().find(|a| a.key == "press_away")?;
        match crate::style::keyword_or_expression(
            "press_away",
            attr.value.text(),
            crate::registry::PRESS_AWAY_VALUES,
            self.theme_access,
        ) {
            Ok(crate::style::Spelled::Keyword(press_away)) => Some(press_away.to_string()),
            Ok(crate::style::Spelled::Expression(press_away)) => Some(press_away),
            Err(message) => {
                errors.push(message);
                None
            }
        }
    }

    /// `on_press_away:` with the `press_away:` that says when it runs, as the box declares both at once. Empty without the handler.
    fn press_away_call(&self, el: &Element, errors: &mut Vec<String>) -> String {
        let when = self.press_away(el, errors);
        let Some(attr) = el.attributes.iter().find(|a| a.key == "on_press_away") else {
            if when.is_some() {
                errors.push(
                    "`press_away:` says when a press away from what the box holds is heard: it needs the `on_press_away:` that press would run".to_string(),
                );
            }
            return String::new();
        };
        let when = when.unwrap_or_else(|| "::telar::PressAway::DismissesOnRelease".to_string());
        match attr.value.is_closure() {
            true => format!(".on_press_away({when}, {})", self.emit_closure_value(attr)),
            false => format!(
                ".maybe_on_press_away({when}, ::telar::IntoHandler::into_handler({}))",
                self.forwarded_handler(attr)
            ),
        }
    }

    /// `key:` as `.key(…)`, handed what it is written as: a closure, or the value an expression yields. Empty without the attribute.
    fn passed_call(&self, el: &Element, key: &str) -> String {
        let Some(attr) = el.attributes.iter().find(|a| a.key == key) else {
            return String::new();
        };
        match attr.value.is_closure() {
            true => format!(".{}({})", key, self.emit_closure_value(attr)),
            false => format!(".{}({})", key, self.forwarded_handler(attr)),
        }
    }

    /// A hook `key:` as `.key(move …)` for a closure, and for anything else as `.maybe_key(…)`: a hook answers something, whether it took a key or what becomes of a paste, so it is no [`Handler`](telar::Handler), and what is forwarded is the `Option` of one.
    pub(super) fn hook_call(&self, el: &Element, key: &str) -> String {
        let Some(attr) = el.attributes.iter().find(|a| a.key == key) else {
            return String::new();
        };
        if attr.value.is_closure() {
            return format!(".{}({})", key, self.emit_closure_value(attr));
        }
        format!(".maybe_{}({})", key, self.forwarded_handler(attr))
    }

    /// `key:` as `.key(…)` by one of `values`' names, or as `.maybe(…)` with the `Option` an expression declares, followed as what it reads changes.
    fn axis_call(
        &self,
        el: &Element,
        key: &str,
        maybe: &str,
        values: &'static [(&'static str, &'static str)],
        errors: &mut Vec<String>,
    ) -> String {
        let Some(attr) = el.attributes.iter().find(|a| a.key == key) else {
            return String::new();
        };
        match crate::style::keyword_or_expression(key, attr.value.text(), values, self.theme_access)
        {
            Ok(crate::style::Spelled::Keyword(axis)) => format!(".{key}({axis})"),
            Ok(crate::style::Spelled::Expression(axis)) => {
                let (written, _) = super::unparenthesized(attr);
                format!(".{maybe}({})", self.followed_option(written, &axis))
            }
            Err(message) => {
                errors.push(message);
                String::new()
            }
        }
    }

    /// The handle an attribute names bare: a binding or a `props` place, with no `$` and with or without redundant parentheses, marked so a cursor on it maps to the generated code and cloned where it is still needed after. `None` for anything else, which is read as it changes.
    fn bare_handle(&self, attr: &Attr) -> Option<String> {
        if attr.value.is_flag() || attr.value.text().contains('$') {
            return None;
        }
        let (inner, offset) = super::unparenthesized(attr);
        let marker = expr_marker(attr.value_start + offset, inner.len());
        self.by_value(inner, format!("{marker}{inner}"))
    }

    /// The expression a non-closure event attribute forwards, marked so a cursor on it maps to the generated code, and cloned where it is still needed after.
    pub(super) fn forwarded_handler(&self, attr: &Attr) -> String {
        self.bare_handle(attr).unwrap_or_else(|| {
            let (inner, offset) = super::unparenthesized(attr);
            let marker = expr_marker(attr.value_start + offset, inner.len());
            format!("{marker}{inner}")
        })
    }

    /// Desugars a closure-valued attribute into a `move` closure: what it reads with `$` is read where it runs and cloned in, a handle it writes is named bare, and a `$`-free closure keeps its source span (so LSP completion works inside it). Shared by `event_call` (element event attrs) and the component closure-prop arm, which hand the result to `.method(..)` and to the prop's setter respectively.
    pub(super) fn emit_closure_value(&self, attr: &Attr) -> String {
        let closure = substitute_reads(&normalize_closure(attr.value.text()), self.theme_access);
        // A `$` substitution breaks the byte-for-byte span, so only a `$`-free closure carries a marker.
        let marker = if attr.value.text().contains('$') {
            String::new()
        } else {
            closure_marker(Some(attr))
        };
        self.owning(&[attr.value.text()], &format!("move {marker}{closure}"))
    }

    /// Builds the trailing `.transform(...)` from a box's declarative transform attributes (`rotate` in degrees, `scale`/`scale_x`/`scale_y`, `translate_x`/`translate_y`), or an empty string when there are none. `scale` sets both axes unless an axis-specific value overrides it. Values may be `$signal` reads (a `rotate:$angle` animates), so they are substituted and their signals cloned into the closure; every value is cast to `f32` so integer and float literals both type-check. `track_rect:sig` — mirror this element's laid-out rect into `sig`, so a sibling can be positioned or painted from where this one ended up.
    ///
    /// `layout_signal` hands back the node's own rect signal; this copies it into the author's signal, which is what makes the value reachable from the rest of their `[view]` and `[logic]`. The mirroring effect belongs to the owner the view is built in, so it stops when that view is disposed rather than firing at a node that is gone.
    ///
    /// The copy is guarded, which is the difference between a rect somebody can build on and one nothing can afford to read: a signal notifies on every write, so an unguarded mirror wakes each of its readers on every frame the layout runs, whether or not the rectangle moved.
    fn track_rect_tail(&self, el: &Element, pad: &str) -> String {
        let Some(attr) = el.attributes.iter().find(|a| a.key == "track_rect") else {
            return String::new();
        };
        let target = match super::signals::written_handle("track_rect", attr.value.text()) {
            Ok(target) if target.is_empty() => return String::new(),
            Ok(target) => target,
            Err(message) => return format!("{pad}compile_error!({message:?});\n"),
        };
        format!(
            "{pad}let __rect = layout_signal(__built.layout_node()).expect(\"a container registers its rect\");\n\
             {pad}let {target} = {target}.clone();\n\
             {pad}effect(move || {{\n\
             {pad}    let __now = __rect.get();\n\
             {pad}    // Guarded, and not as an optimization: a signal notifies on every write, and the layout\n\
             {pad}    // runs every frame something moves — so an unguarded copy would wake every reader of\n\
             {pad}    // this rect sixty times a second for a rectangle that did not change.\n\
             {pad}    if {target}.peek() != __now {{\n\
             {pad}        {target}.set(__now);\n\
             {pad}    }}\n\
             {pad}}});\n"
        )
    }

    fn transform_call(
        &mut self,
        el: &Element,
        transitions: &HashMap<String, String>,
        hoists: &mut Vec<String>,
    ) -> String {
        if !el
            .attributes
            .iter()
            .any(|a| crate::registry::is_transform_attr(&a.key))
        {
            return String::new();
        }
        let raw = |key: &str| {
            el.attributes
                .iter()
                .find(|a| a.key == key)
                .map(|a| a.value.text().trim().to_string())
        };
        let scale = raw("scale");
        let rotate = raw("rotate").unwrap_or_else(|| "0".into());
        let scale_x = raw("scale_x")
            .or_else(|| scale.clone())
            .unwrap_or_else(|| "1".into());
        let scale_y = raw("scale_y").or(scale).unwrap_or_else(|| "1".into());
        let tx = raw("translate_x").unwrap_or_else(|| "0".into());
        let ty = raw("translate_y").unwrap_or_else(|| "0".into());
        // `scale` stands in for both axes when neither was given its own value, matching how the value resolves.
        let axis_prop = |own: &'static str| match transitions.contains_key(own) {
            true => own,
            false => "scale",
        };
        let values = [
            (rotate, "rotate", "0.0"),
            (scale_x, axis_prop("scale_x"), "1.0"),
            (scale_y, axis_prop("scale_y"), "1.0"),
            (tx, "translate_x", "0.0"),
            (ty, "translate_y", "0.0"),
        ];
        let mut args = Vec::new();
        for (value, prop, unset) in &values {
            let read = crate::style::cast_or(substitute_reads(value, self.theme_access), unset);
            args.push(match transitions.get(*prop) {
                Some(curve) => self.wrap_transition(curve, &read, hoists),
                None => read,
            });
        }
        let args = args.join(", ");
        let refs: Vec<&str> = values.iter().map(|(v, ..)| v.as_str()).collect();
        let (call, origin_refs) = match raw("transform_origin") {
            Some(origin) => (
                format!(
                    "box_transform_about(__r, {}, {args})",
                    origin_expr(&origin, self.theme_access)
                ),
                origin_operands(&origin),
            ),
            None => (format!("box_transform(__r, {args})"), Vec::new()),
        };
        let refs: Vec<&str> = refs
            .into_iter()
            .chain(origin_refs.iter().map(String::as_str))
            .collect();
        let call = self.owning(&refs, &format!("move |__r: Rect| {call}"));
        format!(".transform({call})")
    }

    /// The `Paint::Gradient(…)` a `fill:linear(…)` or `fill:radial(…)` builds, or `None` for a fill that is a plain color.
    pub(super) fn box_gradient_paint(&self, attrs: &[Attr]) -> Option<String> {
        self.gradient_of(attrs, "fill")
            .map(|gradient| format!("Paint::Gradient({gradient})"))
    }

    /// The `Gradient` the `key:linear(…)` or `key:radial(…)` among `attrs` builds, or `None` when `key` is a plain color or absent. Uses the closure's `r` for the absolute points a gradient needs; see [`crate::gradient`] for the value's own shape.
    pub(super) fn gradient_of(&self, attrs: &[Attr], key: &str) -> Option<String> {
        let value = attrs.iter().find(|a| a.key == key)?.value.text().trim();
        let (kind, args) = crate::gradient::split_call(value)?;
        let parts = crate::gradient::parse(kind, args)?;
        let stops: Vec<String> = parts
            .stops
            .iter()
            .map(|(pos, color)| format!("({}, {})", format_f32(*pos), self.color_expr(color, None)))
            .collect();
        let stops = format!("&[{}]", stops.join(", "));
        Some(match parts.shape {
            crate::gradient::Shape::Linear(line) => format!("Gradient::linear({line}, {stops})"),
            crate::gradient::Shape::Radial(radius) => format!(
                "Gradient::radial(Point::new(r.x + r.width * 0.5, r.y + r.height * 0.5), {radius}, {stops})"
            ),
        })
    }
}

/// Parses a `hover(...)` inner value — a whitespace-separated list of `key:value` paint props — into `Attr`s. A token without a `:` (a bare flag) is ignored: hover overrides are always keyed paint props.
///
/// `base` is where `value` begins in the `.rsx`, so each prop carries its real position. Standing in a `0` here made every one of these read as an attribute at the start of the file: a rename inside `hover_style(…)` then edited whatever bytes sat there, which in a file with a `[logic]` header meant corrupting an unrelated line.
pub(super) fn parse_inline_paint_attrs(value: &str, base: usize) -> Vec<Attr> {
    split_outside_delimiters(value)
        .into_iter()
        .filter_map(|(at, tok)| {
            let (key, val) = tok.split_once(':')?;
            Some(Attr {
                key: key.to_string(),
                value: Value::Expr(val.to_string()),
                value_start: base + at + key.len() + 1,
            })
        })
        .collect()
}

/// Splits a directive's mini attribute list on whitespace **at delimiter depth 0** — the rule the view parser
/// already applies to a top-level `key:value`, so `fill:(f(a, b))` reads whole in both places. Each token comes
/// with its byte offset within `value`.
///
/// A flat `split_whitespace` cut that value at the space after the comma and dropped every piece without a
/// colon, so the emitted Rust carried an unclosed paren. It reached the author as a delimiter error inside
/// generated code, naming neither the attribute nor the `.rsx` line that wrote it.
fn split_outside_delimiters(value: &str) -> Vec<(usize, &str)> {
    let mut tokens = Vec::new();
    let mut depth = 0i32;
    let mut start = 0usize;
    for (i, c) in value.char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            _ if c.is_whitespace() && depth == 0 => {
                if start < i {
                    tokens.push((start, &value[start..i]));
                }
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    if start < value.len() {
        tokens.push((start, &value[start..]));
    }
    tokens
}

/// `.consumes_keys(..)` for a box that names the keys it keeps while focused or a field the keys its hook answers on top of its own: a list of names checked here, so a misspelled key is a compile error rather than a key silently handed back to the page, or a `$`-reading expression re-read every render.
pub(super) fn keys_call(generator: &ViewGen, el: &Element, errors: &mut Vec<String>) -> String {
    let theme = generator.theme_access;
    let Some(attr) = el.attributes.iter().find(|a| a.key == "consumes_keys") else {
        return String::new();
    };
    let raw = attr.value.text().trim();
    let value = super::redundant_parens(raw).unwrap_or(raw).trim();
    // Key names are written bare, a chord's modifiers and a group's words joined to them by `+` and `-`; anything else is an expression yielding the set, followed as it reads.
    let names = value
        .split([',', ' '])
        .filter(|part| !part.trim().is_empty())
        .all(|part| {
            part.trim()
                .split(['+', '-'])
                .all(telar_project::is_plain_identifier)
        });
    if !names {
        let read = substitute_reads(value, theme);
        return format!(
            ".consumes_keys({})",
            generator.owning(&[value], &format!("move || {read}"))
        );
    }
    let mut constants = Vec::new();
    for name in value
        .split([',', ' '])
        .map(str::trim)
        .filter(|name| !name.is_empty())
    {
        match crate::registry::key_expression(name) {
            Some(keys) => constants.push(keys),
            None => {
                let known: Vec<&str> = crate::registry::KEY_VALUES
                    .iter()
                    .map(|(name, _)| *name)
                    .collect();
                let modifiers: Vec<&str> = crate::registry::MODIFIER_VALUES
                    .iter()
                    .map(|(name, _)| *name)
                    .collect();
                errors.push(format!(
                    "`consumes_keys` does not know the key `{name}`; expected one of: {}, a letter, a digit as `digit1`, a function key as `f5`, punctuation by its word (`slash`, `equals`, `plus`), or one held after modifiers joined by `+` ({})",
                    known.join(", "),
                    modifiers.join(", ")
                ));
            }
        }
    }
    if constants.is_empty() {
        constants.push("::telar::ConsumedKeys::EMPTY".to_string());
    }
    format!(".consumes_keys(|| {})", constants.join(" | "))
}

const ORIGIN_KEYWORDS: &[(&str, &str)] = &[("start", "0.0"), ("center", "0.5"), ("end", "1.0")];

/// The operands of a `transform_origin:` value: the two coordinates of `(x y)`, or a lone keyword.
fn origin_operands(value: &str) -> Vec<String> {
    let inner = value
        .strip_prefix('(')
        .and_then(|rest| rest.strip_suffix(')'))
        .unwrap_or(value);
    crate::transition::split_top_level_ws(inner)
}

/// `transform_origin:start`, `transform_origin:(start end)` or `transform_origin:( 0.25)` as the `TransformOrigin` it builds. A lone keyword places the pivot on the inline axis and keeps it vertically centered; a pair is horizontal then vertical, each a keyword or a fraction of the box that may read state. Anything else is a build error.
fn origin_expr(value: &str, theme: ThemeAccess) -> String {
    let operands = origin_operands(value);
    let keyword = |operand: &str| {
        ORIGIN_KEYWORDS
            .iter()
            .find(|(name, _)| *name == operand)
            .map(|(_, v)| v.to_string())
    };
    let fraction = |operand: &str| {
        keyword(operand).unwrap_or_else(|| format!("({}) as f32", substitute_reads(operand, theme)))
    };
    match (value.starts_with('('), operands.as_slice()) {
        (false, [only]) if keyword(only).is_some() => {
            format!("TransformOrigin::new({}, 0.5)", fraction(only))
        }
        (true, [x, y]) => format!("TransformOrigin::new({}, {})", fraction(x), fraction(y)),
        _ => "::core::compile_error!(\"`transform_origin:` takes start, center, end or a pair such as (start end)\")".to_string(),
    }
}

#[cfg(test)]
#[path = "container.test.rs"]
mod tests;
