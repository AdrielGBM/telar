[logic]
use crate::forms::field::context::MissingValue;
use crate::forms::form::context::FormContext;
use crate::layout::control_part::control_part::PartMember;
use crate::shared;
use crate::shared::field_member::FieldMember;
use crate::strings;
use crate::{LabelPlacement, TextInputTokens, captioned};
use std::cell::Cell;
use std::rc::Rc;
use telar::focus::{AccessAction, TextSelection};
use telar::{
    Autofill, BorderRadius, Characters, ControlSize, FocusId, LetterCase, RectStyle, TextKind,
    Tone, focus, untrack, use_membership,
};

/// The bullet a secret cell draws in place of what was typed.
const BULLET: char = '•';

/// A one-time code or a PIN typed into a row of cells, a character to each, read as one field.
///
/// It is one field underneath: typing fills the cell the caret is on and moves to the next, over what that cell held, Backspace takes away the character before the caret, the arrows walk the cells, and a paste, an input method or the platform's offer of a code it received fills them all at once; only the [`characters`](Self::characters) it takes go in, and never more than it has cells. A reader hears one text field named by its `label`, holding what was typed; a phone raises its keyboard of digits for a code of digits and its full keyboard for any other, and the platform offers a code it received by text message.
///
/// The cell the next character goes into is drawn in the accent while the field holds the keyboard, with the focus ring round it, outside its frame so the frame's color still shows, when the keyboard brought focus there. A press on a filled cell puts the caret on it, so the next character typed replaces it; a press anywhere else on the code goes to the first empty cell. Leaving every cell filled runs [`on_complete`](Self::on_complete) with the whole code; nothing is submitted by itself, and Enter inside a [`form`](crate::form) submits it.
///
/// In a [`toolbar`](crate::toolbar) it is one item, as a [`text_input`](crate::text_input) is: Enter or a press on a cell hands it the keyboard, its arrows with it, and Escape gives the keyboard back.
///
/// Inside a [`field`](crate::field), it is described by the field's description and errors, announced invalid while the field shows an error and required while it is, and its cells are framed in the danger tone while invalid. Inside a form, a code with cells left empty is wrong ("Enter all 6 digits."), as an empty one is while required. Inside a [`field_group`](crate::field_group), it is disabled while the group is.
pub struct Props {
    /// What the code is called: the caption over the cells, and its name to assistive technology.
    #[props(into)]
    pub label: Reactive<String>,
    /// Where the caption stands: above the cells (the default) or beside them, at their start. Beside them inside a [`field_group`](crate::field_group), every such caption takes the widest one's width, so the controls line up.
    #[props(default)]
    pub label_placement: LabelPlacement,
    /// What qualifies the caption, drawn after it on its line: a `tag` saying the field is recommended, or in beta. Not part of the name a reader calls the code by: heard after what describes it.
    #[props(default)]
    pub label_note: Children,
    /// Leaves the caption undrawn while it stays the name a reader hears.
    #[props(default)]
    pub label_hidden: bool,
    /// How many cells there are, in one group. Cannot be set with `groups`, which says it as the sum of its groups.
    #[props(default = 6, excludes(groups))]
    pub length: usize,
    /// The cells in groups, as many in each as each number says, with a dash between one group and the next (`groups:(vec![3, 3])` reads "123–456"). Cannot be set with `length`.
    #[props(some, default)]
    pub groups: Option<Vec<usize>>,
    /// What was typed, a signal or a part of a value one holds ([`RwSignal::bind`](telar::RwSignal::bind)), bound both ways. `None` (the default) keeps it inside the field, starting empty.
    #[props(some, into, default)]
    pub value: Option<Binding<String>>,
    /// The characters the cells take: digits (the default), or letters and digits.
    #[props(default = Characters::Digits)]
    pub characters: Characters,
    /// The case the cells keep letters in: as typed (the default), or capitals, a letter typed or pasted in lowercase going in as its capital.
    #[props(default)]
    pub letter_case: LetterCase,
    /// Draws a dot in each filled cell in place of its character, for a PIN.
    #[props(default)]
    pub secret: bool,
    /// Runs with the whole code each time the person changes it, by typing or pasting, and leaves every cell filled: as the last empty cell is filled, and as a character of a whole code is corrected. Not for a code the application writes, nor one pasted over itself.
    #[props(some, default)]
    pub on_complete: Option<Handler<fn(String)>>,
    /// Fires with what the cells hold each time the person changes it, by typing, deleting or pasting.
    #[props(some, default)]
    pub on_change: Option<Handler<fn(String)>>,
    /// What the code's color says: a named tone, or a color of the caller's (`tone:$theme.brand`), which the cell the next character goes into is framed in while the code holds the keyboard. The characters keep the ink of the region around them.
    #[props(into, default)]
    pub tone: Reactive<Tone>,
    /// How large the cells and their characters are drawn.
    #[props(default)]
    pub size: ControlSize,
    /// Whether the code is unavailable: it takes no keys or presses, is skipped by Tab, is announced as disabled, and draws muted.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Amends the paint of every cell, the code's **principal surface**: at rest, framing the next character, invalid and disabled. See [`telar::amend_surface`] for when a theme token or [`TextInputTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

let size = props.size;
let groups: Vec<usize> = props.groups.clone().unwrap_or_else(|| vec![props.length]);
let length: usize = groups.iter().sum();
let mut first = 0;
let cells: Vec<Vec<usize>> = groups
    .iter()
    .map(|&count| {
        let group = (first..first + count).collect();
        first += count;
        group
    })
    .collect();
let value: Binding<String> = props
    .value
    .clone()
    .unwrap_or_else(|| signal(String::new()).into());
let completed: RwSignal<Option<String>> = signal(None);
let value = {
    let on_change = props.on_change.clone();
    let changed = Rc::new(Cell::new(false));
    let differs = Rc::clone(&changed);
    value
        .bind(String::clone, move |code: &mut String, typed: String| {
            differs.set(*code != typed);
            *code = typed;
        })
        .on_set(move |code: &String| {
            if !changed.get() {
                return;
            }
            if let Some(on_change) = &on_change {
                on_change.run(code.clone());
            }
            if code.chars().count() == length {
                completed.set(Some(code.clone()));
            }
        })
};
// Told once the write is over, so a handler may write the code it hears, as one that refuses it clears the cells.
if let Some(on_complete) = props.on_complete.clone() {
    effect(move || {
        if let Some(code) = completed.get() {
            untrack(|| on_complete.run(code));
        }
    });
}
let line: RwSignal<Option<FocusId>> = signal(None);
let note: RwSignal<Option<telar::NodeId>> = signal(None);
let member = FieldMember::find();
let disabled: Rc<dyn Fn() -> bool> = Rc::new(member.disabled(props.disabled.clone()));
let around: RwSignal<Option<telar::NodeId>> = signal(None);
{
    let disabled = Rc::clone(&disabled);
    PartMember::find().entered(line, around, move || !disabled());
}
let filled = {
    let value = value.clone();
    move || value.with(|code| code.chars().count())
};
{
    let (value, empty) = (value.clone(), filled.clone());
    member.holds(move || value.get());
    member.missing_when(MissingValue::Text, move || empty() == 0);
    let characters = props.characters;
    let filled = filled.clone();
    member.unfinished_when(move || {
        let count = filled();
        (count > 0 && count < length).then(|| {
            let key = match characters {
                Characters::Digits => strings::ENTER_ALL_DIGITS,
                Characters::Any | Characters::LettersAndDigits | Characters::Hex => {
                    strings::ENTER_ALL_CHARACTERS
                }
            };
            strings::text_with(key, &[("count", &length.to_string())])
        })
    });
}
let required = member.required();
let invalid: Rc<dyn Fn() -> bool> = Rc::new(member.invalid());
let described = member.description();
let submit = use_membership::<FormContext>().map(|form| Handler::from(move || form.submit()));
let focused = move || line.get().is_some_and(focus::is_focused);
let active = move |cell: usize| {
    let Some(selection) = line.get().and_then(focus::text_selection_state) else {
        return false;
    };
    match (
        selection.anchor.min(selection.focus),
        selection.anchor.max(selection.focus),
    ) {
        (from, to) if from != to => (from..to).contains(&cell),
        (at, _) => at.min(length - 1) == cell,
    }
};
let shown = {
    let (secret, value) = (props.secret, value.clone());
    move |cell: usize| {
        value
            .with(|code| code.chars().nth(cell))
            .map(|c| match secret {
                true => BULLET,
                false => c,
            })
    }
};
let pick: Handler<fn(usize)> = {
    let value = value.clone();
    Handler::from(move |cell: usize| {
        let Some(id) = line.peek() else {
            return;
        };
        focus::request_from_pointer(id);
        let at = cell.min(value.peek_with(|code| code.chars().count()));
        focus::perform(
            id,
            AccessAction::SetSelection(TextSelection {
                anchor: at,
                focus: at,
            }),
        );
    })
};
let edge_ink = {
    let (disabled, invalid, tone) = (
        Rc::clone(&disabled),
        Rc::clone(&invalid),
        props.tone.clone(),
    );
    move |cell: usize| match (disabled(), invalid(), focused() && active(cell)) {
        (true, _, _) => shared::muted(),
        (false, true, _) => shared::error_ink(),
        (false, false, true) => tone.get().color(telar::use_theme_tokens().ink()),
        (false, false, false) => shared::control_border(),
    }
};
let caption_mark = member.caption_mark();
let ring_depth = move || {
    let ring = shared::focus_ring();
    ring.width + ring.hairline_width()
};
let ring_corner = {
    let style = props.style.clone();
    move |radius: f32| {
        let side = shared::control_height(size);
        let cell = telar::amend_surface(
            RectStyle::default().with_radius(BorderRadius::all(radius)),
            Rect::new(0.0, 0.0, side, side),
            &style,
        )
        .radius;
        let around = |corner: f32| match corner > 0.0 {
            true => corner + ring_depth(),
            false => 0.0,
        };
        BorderRadius {
            top_left: around(cell.top_left),
            top_right: around(cell.top_right),
            bottom_right: around(cell.bottom_right),
            bottom_left: around(cell.bottom_left),
        }
    }
};
let kind = match props.characters {
    Characters::Digits => TextKind::Digits,
    Characters::Any | Characters::LettersAndDigits | Characters::Hex => TextKind::Text,
};
let tokens = memo(TextInputTokens::current);
let caption = match props.label_hidden {
    true => Reactive::default(),
    false => props.label.clone(),
};

[view]
captioned size:size label:caption placement:(props.label_placement) note:(props.label_note.clone()) track_note_id:note required:caption_mark
    row align_self:start align:center disabled:(disabled()) track_node_id:around
        input value:value lines:Lines::One a11y_label:$props.label track_focus_id:line content_hidden absolute:fill
                characters:(props.characters) text_kind:kind max_chars:length overwrites_when_full letter_case:(props.letter_case) autofill:(Autofill::OneTimeCode)
                on_submit:submit
                described:(described()) described_by:(note.get()) invalid:(invalid()) required:(required())
        row gap:(shared::gap_sm(size)) align:center dir:ltr a11y:hidden
                on_press:(|_| if !disabled() { pick.run(length) })
            for (at, group) in cells.clone().into_iter().enumerate()
                if at > 0
                    text "–" color:(shared::muted())
                row gap:(shared::gap_sm(size))
                    for cell in group
                        col width:(shared::control_height(size)) height:(shared::control_height(size))
                                font_size:(size.text_scale() * 1.25)em
                                fill:(shared::surface_alt()) stroke:(edge_ink(cell))
                                surface:props.style
                                stroke_width:($tokens.border_width()) radius:($tokens.radius())
                                color:(if disabled() { shared::muted() } else { $text.ink })
                                on_press:(move |_| if !disabled() { pick.run(cell) })
                            if let Some(c) = shown(cell)
                                text "{c}" grow:1 text_align:center
                            box absolute inset_top:(-ring_depth()) inset_bottom:(-ring_depth()) inset_start:(-ring_depth()) inset_end:(-ring_depth())
                                    radius_top_left:(ring_corner($tokens.radius()).top_left) radius_top_right:(ring_corner($tokens.radius()).top_right)
                                    radius_bottom_right:(ring_corner($tokens.radius()).bottom_right) radius_bottom_left:(ring_corner($tokens.radius()).bottom_left)
                                    frames_focus_of:(if active(cell) { line.get() } else { None }) input_transparent
