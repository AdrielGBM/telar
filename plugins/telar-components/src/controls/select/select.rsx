[logic]
use std::cell::RefCell;
use std::rc::Rc;
use telar::{
    AlignItems, Clip, ClippedItem, Membership, StyledContainer, TextWrap, on_cleanup,
    use_membership,
};

use crate::forms::field::context::FieldContext;
use crate::forms::field_group::context::FieldGroupContext;
use crate::shared;
use crate::shared::dropdown::{self, ListBox, Opening};
use crate::shared::search::Searching;
use crate::strings;
use crate::{InputFrameProps, LabelPlacement, input_frame};

/// A select's own tokens, which an application's theme supplies through a `#[theme(extension)]` field. Its frame's paint and spacing are a text input's ([`TextInputTokens`](crate::TextInputTokens)), and the rows of the list it opens follow [`ListTokens`](crate::ListTokens).
#[derive(Clone, Copy, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct SelectTokens {
    /// The width the select takes where what holds it leaves the room, and the least the list it opens takes, at the regular size and scaled with the select's own: narrower where the room is less, and as its call places it (`width:100%`). `None` is 13 ems of the document's text.
    pub width: Option<f32>,
    /// Space between the list and the frame it drops from, at the regular size and scaled with the select's own. `None` is [`metrics::popup_offset`](crate::metrics::popup_offset).
    pub offset: Option<f32>,
}

impl SelectTokens {
    /// The width a select of `size` takes where it has the room, and the least the list it opens takes.
    pub fn width(&self, size: ControlSize) -> f32 {
        dropdown::width(size, self.width)
    }

    /// The space between the list and the frame of a select of `size`.
    pub fn offset(&self, size: ControlSize) -> f32 {
        dropdown::offset(size, self.offset)
    }

    fn current_width(size: ControlSize) -> f32 {
        Self::current().width(size)
    }

    fn current_offset(size: ControlSize) -> f32 {
        Self::current().offset(size)
    }
}

/// The rows are built only while the list is open, so the select also keeps an unseen build beside its frame to learn what each option is called.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Pass {
    Written,
    Listed,
}

struct Choices<T: 'static> {
    size: ControlSize,
    written: RwSignal<Vec<Option<(T, Reactive<String>)>>>,
    listed: RefCell<Vec<(usize, T)>>,
}

impl<T: Clone + PartialEq + 'static> Choices<T> {
    fn label_of(&self, value: &T) -> Option<String> {
        self.written.with(|written| {
            written
                .iter()
                .flatten()
                .find(|(of, _)| of == value)
                .map(|(_, label)| label.get())
        })
    }

    fn row_of(&self, value: &T) -> Option<usize> {
        self.listed
            .borrow()
            .iter()
            .find(|(_, of)| of == value)
            .map(|(row, _)| *row)
    }

    fn value_at(&self, row: usize) -> Option<T> {
        self.listed
            .borrow()
            .iter()
            .find(|(at, _)| *at == row)
            .map(|(_, value)| value.clone())
    }
}

/// The membership a [`select`] gives the [`option`](crate::option)s written in it, found by the type of their value, so an option whose value is not the select's type is no option of it.
pub(crate) struct SelectContext<T: 'static> {
    choices: Rc<Choices<T>>,
    pub(crate) pass: Pass,
}

impl<T> Clone for SelectContext<T> {
    fn clone(&self) -> Self {
        Self {
            choices: Rc::clone(&self.choices),
            pass: self.pass,
        }
    }
}

impl<T: 'static> Membership for SelectContext<T> {}

impl<T: Clone + PartialEq + 'static> SelectContext<T> {
    pub(crate) fn size(&self) -> ControlSize {
        self.choices.size
    }

    pub(crate) fn write(&self, value: T, label: Reactive<String>) {
        let written = self.choices.written;
        let mut at = 0;
        written.update(|written| {
            at = written.len();
            written.push(Some((value, label)));
        });
        on_cleanup(move || {
            written.update(|written| {
                if let Some(slot) = written.get_mut(at) {
                    *slot = None;
                }
            })
        });
    }

    pub(crate) fn list(&self, row: usize, value: T) {
        self.choices.listed.borrow_mut().push((row, value));
    }
}

/// A field that opens a list of choices and keeps the one picked: a framed box, as a [`text_input`](crate::text_input)'s, showing the choice held or the placeholder, and a list dropped under it while it is open. High-level sugar; lives in `telar-components`, not the kernel, so an app can drop it or ship its own.
///
/// A reader calls it by its [`label`](Self::label), or by its [`placeholder`](Self::placeholder) when it has none, and hears the choice held as its value. A press opens and shuts the list; from the keyboard, Down, Up, Enter and Space open it on the choice held, Home and End on the first and last choice, and a character on the first choice it starts. While it is open, the arrows move the cursor without choosing, Enter, Space, Alt+Up, Tab and a tap choose, and Escape shuts it with nothing changed.
///
/// Inside a [`field`](crate::field), it is described by the field's description and errors, announced invalid while there is an error and required while the field is, with the required mark after its caption, and its frame is drawn in the danger tone while invalid. Inside a [`field_group`](crate::field_group), it is disabled while the group is.
pub struct Props<T: Clone + PartialEq + 'static> {
    /// The choice held, `None` inside the signal while there is none and the placeholder shows. Leaving the prop out makes the select uncontrolled: it owns a signal of its own, so it still keeps a choice, just not one the caller can read.
    #[props(some, into, default)]
    pub value: Option<RwSignal<Option<T>>>,
    /// A small caption stacked above the frame, and what a reader calls the select; omitted entirely, with no extra row, when empty.
    #[props(into, default)]
    pub label: Reactive<String>,
    /// Where the caption stands: above the frame (the default) or beside it, at its start. Beside it inside a [`field_group`](crate::field_group), every such caption takes the widest one's width, so the frames line up.
    #[props(default)]
    pub label_placement: LabelPlacement,
    /// What qualifies the caption, drawn after it on its line: a `tag` saying the field is recommended, or in beta. Not part of the name a reader calls it by: heard after what describes it.
    #[props(default)]
    pub label_note: telar::Children,
    /// Leaves the caption undrawn while it stays the name a reader hears, for a select whose meaning the place around it already shows. A component that takes a `label` and this flag means the same by it.
    #[props(default)]
    pub label_hidden: bool,
    /// Muted text shown in the frame while nothing is chosen, and what a reader calls the select when it has no `label`. `None` (the default) is "Select" in the language in force.
    #[props(some, into, default)]
    pub placeholder: Option<Reactive<String>>,
    /// How large the select and its list are drawn: the frame's height, padding and text, the caption, and the list's padding, width and offset, as [`ControlSize`] works them out. Its options take the same size, while a `group`'s heading and a `separator` are sized where they are written, as in a menu.
    #[props(default)]
    pub size: ControlSize,
    /// A color the washes of the rows of its list are tinted with: a named tone, or a color of the caller's (`tone:$theme.brand`). `None` (the default) leaves them the theme's own washes, as every list and menu draws them.
    #[props(some, into, default)]
    pub tone: Option<Reactive<Tone>>,
    /// Whether the select is unavailable. While true, or while a [`field_group`](crate::field_group) it is in is disabled, it does not open, is skipped by Tab, is announced as disabled, and draws muted.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Runs with the value of the choice picked, whenever one is.
    #[props(some, default)]
    pub on_select: Option<Handler<fn(T)>>,
    /// Puts a search field over the list, which takes the keyboard as the list opens and finds choices by typing: a choice shows while what was typed fuzzily matches its label, the matched characters drawn in its `tone` or the theme's accent, one of its `keywords`, or the label of a `group` it is in. Choices keep their order, and a group whose choices are all hidden is hidden with its heading and rule. The cursor goes to the first choice shown as the query changes; the arrows, Home and End walk only the choices shown, Enter and Tab choose, and Escape shuts the list with nothing changed. A character typed on the shut select opens it with the search started. While nothing matches, there is no list, only `empty_label` under the field. What was typed is gone the next time it opens. Off by default: the choices are found by type-ahead, the keyboard staying on the select.
    #[props(default)]
    pub search: bool,
    /// The search field's hint. `None` (the default) uses the localized `telar_components.search_list` message, "Search…".
    #[props(some, into, default)]
    pub search_placeholder: Option<Reactive<String>>,
    /// What shows in place of the list while the search finds none of its choices. `None` (the default) uses the localized `telar_components.no_results` message.
    #[props(some, into, default)]
    pub empty_label: Option<Reactive<String>>,
    /// Amends the paint of the frame, the select's **principal surface**. See [`telar::SurfaceStyle`] for when a theme token or [`TextInputTokens`](crate::TextInputTokens) is the right instrument instead.
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
    /// The choices, in the order the list shows them: [`option`](crate::option)s whose value is a `T`, under a [`group`](crate::group) where they share a heading, and parted by a [`separator`](crate::separator).
    #[props(default)]
    pub children: telar::Children,
}

let size = props.size;
let label_placement = props.label_placement;
let label = props.label;
let label_note = props.label_note;
let label_hidden = props.label_hidden;
let placeholder = props.placeholder;
let tone = props.tone;
let disabled = props.disabled;
let on_select = props.on_select;
let style = props.style;
let search = props
    .search
    .then(|| Searching::new(props.search_placeholder, props.empty_label, strings::SEARCH_LIST));
let value = props.value.unwrap_or_else(|| signal(None));
let note: RwSignal<Option<telar::NodeId>> = signal(None);
let choices = Rc::new(Choices {
    size,
    written: signal(Vec::new()),
    listed: RefCell::new(Vec::new()),
});
let in_pass = {
    let choices = Rc::clone(&choices);
    move |pass: Pass| SelectContext {
        choices: Rc::clone(&choices),
        pass,
    }
};
let children = props.children;
let written = telar::Container::new(
    LayoutStyle::new().shown(false),
    children.build_with_membership(in_pass(Pass::Written))?,
)?;
let field = use_membership::<FieldContext>();
let group_of = use_membership::<FieldGroupContext>();

let held = {
    let choices = Rc::clone(&choices);
    move || value.with(|value| choices.label_of(value.as_ref()?))
};
let chosen = {
    let choices = Rc::clone(&choices);
    Reactive::of(move || value.with(|value| choices.row_of(value.as_ref()?)))
};
let pick = {
    let choices = Rc::clone(&choices);
    Handler::from(move |row: usize| {
        let Some(picked) = choices.value_at(row) else {
            return;
        };
        value.set(Some(picked.clone()));
        if let Some(on_select) = &on_select {
            on_select.run(picked);
        }
    })
};
let list_rows = {
    let choices = Rc::clone(&choices);
    telar::Children::new(move || {
        choices.listed.borrow_mut().clear();
        children.build_with_membership(in_pass(Pass::Listed))
    })
};

let placeholder =
    placeholder.unwrap_or_else(|| Reactive::of(|| strings::text(strings::SELECT)));
let shown = {
    let (held, placeholder) = (held.clone(), placeholder.clone());
    move || held().unwrap_or_else(|| placeholder.get())
};
let is_held = held.clone();
let shown_text = Text::declaring(
    shown,
    LayoutStyle::new().min_width(0.0),
    // `NoWrap`: the choice is one line, cut at the frame's edge rather than broken to make room.
    move |text| {
        match is_held().is_some() {
            true => shared::control_text(size, text, 1.0),
            false => shared::quiet(size, text, 1.0),
        }
        .with_text_wrap(TextWrap::NoWrap)
    },
)?;
let shown_text = ClippedItem::new(box_item(shown_text), Clip::x());
let trigger_box = move || {
    LayoutStyle::row()
        .align_items(AlignItems::CENTER)
        .min_height(shared::control_height(size))
        .flex_grow(1.0)
        .min_width(0.0)
};

let unavailable = {
    let (own, group_of) = (disabled.clone(), group_of.clone());
    move || own.get() || group_of.as_ref().is_some_and(FieldGroupContext::disabled)
};
let invalid = {
    let field = field.clone();
    move || field.as_ref().is_some_and(FieldContext::invalid)
};
let described = {
    let field = field.clone();
    move || field.as_ref().and_then(FieldContext::description)
};
let required = {
    let field = field.clone();
    move || field.as_ref().is_some_and(FieldContext::required)
};
let name = {
    let (label, placeholder) = (label.clone(), placeholder);
    move || match label.get() {
        named if !named.is_empty() => named,
        _ => placeholder.get(),
    }
};
let said = move || held().map(|label| telar::Value::Text(label.into()));

let trigger = StyledContainer::new(
    trigger_box(),
    |_r| RectStyle::default(),
    children![shown_text],
)?
.styled_by(trigger_box);
let Opening {
    trigger,
    holder,
    anchor,
} = dropdown::list_box(
    ListBox {
        size,
        rows: list_rows,
        color: tone.map(|tone| {
            Reactive::of(move || tone.get().color(telar::use_theme_tokens().ink()))
        }),
        chosen,
        pick,
        width: SelectTokens::current_width,
        offset: SelectTokens::current_offset,
        search,
    },
    trigger,
)?;
let trigger = telar::Accessible::a11y_label(trigger.ringed_by_frame(|| true), name)
    .disabled(unavailable.clone())
    .described_by(move || note.get())
    .valued(said)
    .described(described)
    .invalid(invalid.clone())
    .required(required.clone());
let focus = signal(trigger.focus_id());
let control = Rc::new(std::cell::Cell::new(Some((trigger, holder, written))));

if let Some(field) = &field {
    field.prefers_width(move || SelectTokens::current_width(size));
}
let has_caption = !label_hidden && shared::is_captioned(&label);
let caption = match label_hidden {
    true => Reactive::default(),
    false => label.clone(),
};
let preferred = || Reactive::of(move || SelectTokens::current_width(size));
let caption_width = (field.is_none() && has_caption).then(preferred);
let frame_width = (field.is_none() && !has_caption).then(preferred);
let caption_mark = field.is_some().then(|| Reactive::of(required));

let frame = telar::Children::one(move || {
    let (trigger, holder, written) = control.take().expect("a select's frame is built once");
    let held = box_item(telar::Container::new(
        LayoutStyle::column().flex_grow(1.0).min_width(0.0),
        children![trigger, holder, written],
    )?);
    let frame = input_frame(
        InputFrameProps::props()
            .size(size)
            .focus(focus)
            .disabled(Reactive::of(unavailable.clone()))
            .invalid(Reactive::of(invalid.clone()))
            .maybe_preferred_width(frame_width.clone())
            .maybe_style(style.clone())
            .children(telar::Children::one({
                let held = std::cell::Cell::new(Some(held));
                move || Ok(held.take().expect("a select's control is placed once"))
            }))
            .trailing(telar::Children::one(move || {
                shared::mark(
                    size,
                    || shared::Mark::ChevronDown,
                    |text| text.color.faded(shared::QUIET_ALPHA),
                )
            }))
            .build(),
    )?;
    anchor.set(frame.layout_node());
    Ok(frame)
});

[view]
captioned size:size label:caption placement:label_placement note:label_note note_id:note required:caption_mark preferred_width:caption_width
    children frame
