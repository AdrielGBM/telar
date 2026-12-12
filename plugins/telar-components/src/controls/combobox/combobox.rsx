[logic]
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use telar::{
    ConsumedKeys, FocusId, Input, Key, Lines, ModifiersState, NamedKey, TextLength, TextStyle, Variant,
    untrack, use_membership,
};

use crate::display::tag::tag;
use crate::forms::field::context::{FieldContext, MissingValue};
use crate::forms::field_group::context::FieldGroupContext;
use crate::layout::control_part::control_part::ControlPartContext;
use crate::layout::list::list_box::Picking;
use crate::shared;
use crate::shared::collection::Mode;
use crate::shared::declared_rows::{RowCollection, RowId, Rows};
use crate::shared::dropdown::{self, Anchor, Beside, Dropped, Dropping, Landing, Layer};
use crate::shared::rows::RowKey;
use crate::shared::search::{self, Searched};
use crate::shared::selection::{Gesture, RowSelection, Selection};
use crate::strings;
use crate::{ButtonProps, InputFrameProps, LabelPlacement, TagProps, input_frame};

/// A combobox's own tokens, which an application's theme supplies through a `#[theme(extension)]` field. Its frame's paint and spacing are a text input's ([`TextInputTokens`](crate::TextInputTokens)), and the rows of the list it opens follow [`ListTokens`](crate::ListTokens).
#[derive(Clone, Copy, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct ComboboxTokens {
    /// The width the combobox takes where what holds it leaves the room, and the least the list it opens takes, at the regular size and scaled with the combobox's own: narrower where the room is less, and as its call places it (`width:100%`). `None` is 13 ems of the document's text.
    pub width: Option<f32>,
    /// Space between the list and the frame it drops from, at the regular size and scaled with the combobox's own. `None` is [`metrics::popup_offset`](crate::metrics::popup_offset).
    pub offset: Option<f32>,
}

impl ComboboxTokens {
    /// The width a combobox of `size` takes where it has the room, and the least the list it opens takes.
    pub fn width(&self, size: ControlSize) -> f32 {
        dropdown::width(size, self.width)
    }

    /// The space between the list and the frame of a combobox of `size`.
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

/// A field typed into that opens a list of choices under it and narrows it to what was typed, keeping the choices picked: a framed box, as a [`text_input`](crate::text_input)'s, and the list dropped under it while it is open. High-level sugar; lives in `telar-components`, not the kernel, so an app can drop it or ship its own.
///
/// Its value is always among its options: typing only finds them, a choice found by its label, one of its `keywords` or the label of a `group` it is in, the matched characters drawn strong. Leaving the field with text that picked nothing puts back the label of the choice held, or empties the field while there is none; leaving it emptied lets the choice of a combobox of one go. [`on_create`](Self::on_create) adds a row after the options that creates one of what was typed.
///
/// Bound to a [`Selection::Many`], it keeps several choices, each drawn as a tag before the text with a button that takes it away; picking a row puts it in or takes it out and leaves the list open, and Backspace in an empty field takes the last away.
///
/// A reader hears it as a combobox typed into, called by its [`label`](Self::label), or with none by a box that holds it alone, and failing that by its [`placeholder`](Self::placeholder), that opens a list box, and hears the row the cursor rests on while the keyboard stays in the field. A press on it opens the list; from the keyboard, Down and Alt+Down open it, Up opens it on the last row, and typing opens it narrowed to what was typed, the cursor on the first row found so Enter takes it. Open, Up and Down move the cursor, Enter picks the row under it, Escape and Alt+Up shut the list, Tab leaves the field, and Home and End stay in the text. Escape on the shut list puts back what the field showed before anything was typed.
///
/// Inside a [`field`](crate::field), it is described by the field's description and errors, announced invalid while there is an error and required while the field is, with the required mark after its caption, and its frame is drawn in the danger tone while invalid. Inside a [`field_group`](crate::field_group), it is disabled while the group is.
pub struct Props<T: RowKey> {
    /// The choices held, by value, and how many can be: one ([`Selection::One`]) or any number ([`Selection::Many`]). `None` (the default) holds one, kept by the combobox itself.
    #[props(some, default)]
    pub selection: Option<Selection<T>>,
    /// A small caption stacked above the frame, and what a reader calls the combobox; omitted entirely, with no extra row, when empty.
    #[props(into, default)]
    pub label: Reactive<String>,
    /// Where the caption stands: above the frame (the default) or beside it, at its start. Beside it inside a [`field_group`](crate::field_group), every such caption takes the widest one's width, so the frames line up.
    #[props(default)]
    pub label_placement: LabelPlacement,
    /// What qualifies the caption, drawn after it on its line: a `tag` saying the field is recommended, or in beta. Not part of the name a reader calls it by: heard after what describes it.
    #[props(default)]
    pub label_note: telar::Children,
    /// Leaves the caption undrawn while it stays the name a reader hears, for a combobox whose meaning the place around it already shows. A component that takes a `label` and this flag means the same by it.
    #[props(default)]
    pub label_hidden: bool,
    /// Muted text shown in the field while nothing is typed into it, and what a reader calls the combobox when it has no `label` and no box around it names it.
    #[props(into, default)]
    pub placeholder: Reactive<String>,
    /// How large the combobox and its list are drawn: the frame's height, padding and text, its tags, the caption, and the list's padding, width and offset, as [`ControlSize`] works them out. Its options take the same size, while a `group`'s heading and a `separator` are sized where they are written.
    #[props(default)]
    pub size: ControlSize,
    /// A color the washes of the rows of its list are tinted with: a named tone, or a color of the caller's (`tone:$theme.brand`). `None` (the default) leaves them the theme's own washes.
    #[props(some, into, default)]
    pub tone: Option<Reactive<Tone>>,
    /// What sits in the frame before the tags and the text, in the frame's ink: a glyph, an `icon`. It stands as far from the frame's side as from its top and bottom, as a text input's `leading` does.
    #[props(default)]
    pub leading: telar::Children,
    /// Whether the combobox is unavailable. While true, or while a [`field_group`](crate::field_group) it is in is disabled, it takes no typing, does not open, is skipped by Tab, is announced as disabled, and draws muted.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Whether the options are being fetched for what was typed: while true, the open list says so under its rows with a spinner, a status a reader hears, in place of saying nothing matches.
    #[props(into, default)]
    pub loading: Reactive<bool>,
    /// Runs with the value of the option picked from the list, whenever one is; in a combobox of several, whether picking it put it in or took it out, as the selection then says.
    #[props(some, default)]
    pub on_select: Option<Handler<fn(T)>>,
    /// Runs with what the list is narrowed by whenever it changes: the text typed, or nothing once a choice fills the field or the field is emptied. What an application fetching its options as they are typed for listens to.
    #[props(some, default)]
    pub on_query: Option<Handler<fn(String)>>,
    /// Offers to create an option of what was typed: while the text, the spaces at its ends left out, is the label of no option, a row after the options, called "Create “…”" in the language in force, runs this with that text when it is picked. The application adds the option and holds its value; the combobox then shows it as any other. `None` (the default) offers nothing: only a listed option is ever held.
    #[props(some, default)]
    pub on_create: Option<Handler<fn(String)>>,
    /// Gives the combobox a way to be emptied: while it holds a choice or text, a small `button` with the Close mark named "Clear" at the end of the frame, which lets every choice go, empties the field, runs this, and leaves the keyboard in the field. A part of the combobox rather than a Tab stop, as a text input's is. `None` (the default) draws none.
    #[props(some, default)]
    pub on_clear: Option<Handler>,
    /// What the list says in place of its rows while what was typed finds none of them. `None` (the default) uses the localized `telar_components.no_results` message.
    #[props(some, into, default)]
    pub empty_label: Option<Reactive<String>>,
    /// Amends the paint of the frame, the combobox's **principal surface**. See [`telar::SurfaceStyle`] for when a theme token or [`TextInputTokens`](crate::TextInputTokens) is the right instrument instead.
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
    /// The choices, in the order the list shows them and the tags of a combobox of several stand in: [`option`](crate::option)s whose value is a `T`, under a [`group`](crate::group) where they share a heading, and parted by a [`separator`](crate::separator). Declared rather than built: the combobox reads the labels of the choices it holds from them, and builds only the rows on screen while its list is open.
    #[props(default)]
    pub children: Rows<T>,
}

/// The choices held among `rows`, by value and label, in the order the rows are declared.
fn chosen_of<T: RowKey>(
    rows: &RowCollection<T>,
    held: &RowSelection<RowId<T>, T>,
) -> Vec<(T, String)> {
    rows.iter()
        .filter(|row| held.is_selected(&row.id))
        .filter_map(|row| match &row.id {
            RowId::Keyed(value) => Some((value.clone(), row.text.clone())),
            RowId::At(_) | RowId::Query => None,
        })
        .collect()
}

/// Lets every choice of `selection` go.
fn emptied<T: RowKey>(selection: Selection<T>) {
    match selection {
        Selection::One(value) => {
            value.set_if_changed(None);
        }
        Selection::Many { rows, .. } => {
            if rows.with(|rows| !rows.is_empty()) {
                rows.set(HashSet::new());
            }
        }
    }
}

/// A choice of a combobox of several, drawn as a tag called `label` at `size` with a button named "Remove `label`" that runs `remove` and leaves the keyboard in the field `line` names. The button is a part of the combobox ([`ControlPartContext`]): Backspace and the list take a choice away from the keyboard.
fn chip(
    size: ControlSize,
    label: String,
    remove: Handler,
    line: RwSignal<Option<FocusId>>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let named = {
        let label = label.clone();
        Reactive::of(move || strings::text_with(strings::REMOVE, &[("label", &label)]))
    };
    let action = telar::Children::new(move || {
        let (remove, named) = (remove.clone(), named.clone());
        telar::Children::one(move || {
            let remove = remove.clone();
            crate::button(
                ButtonProps::props()
                    .label(named.clone())
                    .icon(shared::Mark::Close)
                    .size(ControlSize::Small)
                    .variant(Variant::Ghost)
                    .tone(Tone::Ink)
                    .on_press(move || {
                        remove.run();
                        if let Some(id) = line.peek() {
                            telar::focus::pass_to(id);
                        }
                    })
                    .build(),
            )
        })
        .build_with_membership(ControlPartContext)
    });
    let tag = crate::tag(
        TagProps::props()
            .label(label)
            .size(size)
            .action(action)
            .build(),
    )?;
    Ok(box_item(tag))
}

/// The clear button, shown while `holding` reads true: a small ghost `button` with the Close mark, named "Clear", which runs `clear`. A part of the combobox ([`ControlPartContext`]), as a text input's is.
fn clear_button(
    holding: impl Fn() -> bool + 'static,
    clear: Handler,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    shared::shown_while(holding, LayoutStyle::row(), move || {
        let clear = clear.clone();
        let mut built = telar::Children::one(move || {
            let clear = clear.clone();
            crate::button(
                ButtonProps::props()
                    .label(Reactive::of(|| strings::text(strings::CLEAR)))
                    .icon(shared::Mark::Close)
                    .size(ControlSize::Small)
                    .variant(Variant::Ghost)
                    .tone(Tone::Ink)
                    .on_press(move || clear.run())
                    .build(),
            )
        })
        .build_with_membership(ControlPartContext)?;
        Ok(built.remove(0))
    })
}

let size = props.size;
let label = props.label;
let label_placement = props.label_placement;
let label_note = props.label_note;
let label_hidden = props.label_hidden;
let placeholder = props.placeholder;
let tone = props.tone;
let leading = props.leading;
let disabled = props.disabled;
let loading = props.loading;
let style = props.style;
let empty = props
    .empty_label
    .unwrap_or_else(|| Reactive::of(|| strings::text(strings::NO_RESULTS)));
let selection = props
    .selection
    .unwrap_or_else(|| Selection::One(signal(None)));
let many = match selection {
    Selection::Many { rows, .. } => Some(rows),
    Selection::One(_) => None,
};
let line_height = match many {
    Some(_) => tag::body_height(size, false),
    None => shared::control_height(size),
};
let declared = props.children.declared(Mode::Choosing);
untrack(|| declared.get())?;
let rows: Rc<dyn Fn() -> RowCollection<T>> = Rc::new(move || {
    declared
        .get()
        .unwrap_or_else(|refused| panic!("{}", telar::LayoutError::from(refused)))
});
let field = use_membership::<FieldContext>();
let group_of = use_membership::<FieldGroupContext>();
let note: RwSignal<Option<telar::NodeId>> = signal(None);

let chosen = {
    let (rows, held) = (Rc::clone(&rows), RowSelection::new(Some(selection)));
    memo(move || chosen_of(&rows(), &held))
};
if let Some(field) = &field {
    field.missing_when(MissingValue::Choice, move || chosen.with(Vec::is_empty));
}
let text = signal(String::new());
let query = signal(String::new());
// What the combobox itself last put in the field, so a change to anything else is typing.
let written = Rc::new(RefCell::new(String::new()));
let fill = {
    let written = Rc::clone(&written);
    Rc::new(move |shown: String| {
        written.replace(shown.clone());
        query.set_if_changed(String::new());
        text.set_if_changed(shown);
    })
};
let restore = {
    let fill = Rc::clone(&fill);
    Rc::new(move || {
        let resting = match many {
            Some(_) => String::new(),
            None => {
                untrack(|| chosen.with(|chosen| chosen.first().map(|(_, label)| label.clone())))
                    .unwrap_or_default()
            }
        };
        fill(resting);
    })
};
if many.is_none() {
    let restore = Rc::clone(&restore);
    effect(move || {
        chosen.with(|_| ());
        untrack(|| restore());
    });
}

let unavailable = {
    let (own, group_of) = (disabled.clone(), group_of.clone());
    move || own.get() || group_of.as_ref().is_some_and(FieldGroupContext::disabled)
};
let dropped = Dropped::<T>::shut();
let landing = Rc::new(Cell::new(Landing::Chosen));
let line: RwSignal<Option<FocusId>> = signal(None);
let focused = move || line.get().is_some_and(telar::focus::is_focused);
let open_at = {
    let (landing, unavailable) = (Rc::clone(&landing), unavailable.clone());
    Rc::new(move |at: Landing| {
        if !unavailable() {
            landing.set(at);
            dropped.open.set(true);
        }
    })
};
{
    let (written, open_at) = (Rc::clone(&written), Rc::clone(&open_at));
    effect(move || {
        let now = text.get();
        untrack(|| {
            let typed = *written.borrow() != now;
            query.set_if_changed(if typed { now } else { String::new() });
            if typed && !dropped.open.peek() && focused() {
                open_at(Landing::First);
            }
        });
    });
}
if let Some(on_query) = props.on_query {
    let first = Cell::new(true);
    effect(move || {
        let now = query.get();
        if !first.replace(false) {
            untrack(|| on_query.run(now));
        }
    });
}
{
    let (restore, was) = (Rc::clone(&restore), Cell::new(false));
    effect(move || {
        let now = focused();
        if was.replace(now) && !now {
            untrack(|| {
                dropped.open.set(false);
                if many.is_none() && text.with(String::is_empty) {
                    emptied(selection);
                }
                restore();
            });
        }
    });
}

let after_pick: Rc<dyn Fn()> = {
    let (fill, restore) = (Rc::clone(&fill), Rc::clone(&restore));
    Rc::new(move || match many {
        Some(_) => fill(String::new()),
        None => {
            dropped.open.set(false);
            restore();
        }
    })
};
let picked = {
    let (after_pick, on_select) = (Rc::clone(&after_pick), props.on_select);
    Handler::from(move |value: T| {
        if let Some(on_select) = &on_select {
            on_select.run(value);
        }
        after_pick();
    })
};
let create = props.on_create.map(|on_create| {
    let after_pick = Rc::clone(&after_pick);
    Handler::from(move |typed: String| {
        on_create.run(typed);
        after_pick();
    })
});
let clear = props.on_clear.map(|on_clear| {
    let fill = Rc::clone(&fill);
    Handler::from(move || {
        emptied(selection);
        fill(String::new());
        on_clear.run();
        if let Some(id) = line.peek() {
            telar::focus::pass_to(id);
        }
    })
});
let remove = move |value: &T| {
    if let Some(rows) = many {
        rows.update(|rows| {
            rows.remove(value);
        });
    }
};

let on_key = {
    let (written, open_at, restore) = (
        Rc::clone(&written),
        Rc::clone(&open_at),
        Rc::clone(&restore),
    );
    move |key: &Key, modifiers: ModifiersState| -> bool {
        let options = dropped.shown.peek().filter(|_| dropped.open.peek());
        let typed = || *written.borrow() != text.peek();
        match (key, options) {
            (Key::Named(NamedKey::Backspace), _)
                if many.is_some() && text.with(String::is_empty) =>
            {
                match untrack(|| chosen.get()).last() {
                    Some((value, _)) => {
                        remove(value);
                        true
                    }
                    None => false,
                }
            }
            (Key::Named(NamedKey::ArrowDown), None)
                if modifiers.is_plain() || modifiers == shared::ALT =>
            {
                let nothing_held = untrack(|| chosen.with(Vec::is_empty));
                open_at(match (modifiers.is_alt, nothing_held) {
                    (false, true) => Landing::First,
                    _ => Landing::Chosen,
                });
                true
            }
            (Key::Named(NamedKey::ArrowUp), None) if modifiers.is_plain() => {
                open_at(Landing::Last);
                true
            }
            (Key::Named(NamedKey::Escape), None) => {
                let undone = typed();
                if undone {
                    restore();
                }
                undone
            }
            (Key::Named(NamedKey::Escape), Some(_)) => {
                dropped.open.set(false);
                true
            }
            (Key::Named(NamedKey::ArrowUp), Some(_)) if modifiers == shared::ALT => {
                dropped.open.set(false);
                true
            }
            (Key::Named(NamedKey::ArrowDown | NamedKey::ArrowUp), Some(options)) => {
                dropdown::steer(&options, key)
            }
            (Key::Named(NamedKey::Enter), Some(options)) => {
                match options.state.cursor_control() {
                    Some(row) => {
                        telar::focus::press_with_key(row, telar::ConsumedKeys::ENTER);
                    }
                    None => dropped.open.set(false),
                }
                true
            }
            (Key::Named(NamedKey::Tab), Some(_)) => {
                dropped.tab_on(modifiers.is_shift);
                dropped.open.set(false);
                true
            }
            _ => false,
        }
    }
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
    let label = label.clone();
    move || label.get()
};
let opener = {
    let open_at = Rc::clone(&open_at);
    Handler::from(move || {
        if !dropped.open.peek() {
            open_at(Landing::Chosen);
        }
    })
};
let input = Input::declaring(
    text,
    Lines::One,
    LayoutStyle::new()
        .height(line_height)
        .flex_grow(1.0)
        .min_width(shared::icon_size(size) * 3.0),
    move |inherited: TextStyle| {
        inherited.with_font_size_in(TextLength::Em(size.text_scale()), telar::Size::ZERO)
    },
)?
.combo_box(move || dropped.open.get(), opener)
.on_key(on_key)
.consumes_keys(move || match dropped.open.get() {
    true => ConsumedKeys::TAB,
    false => ConsumedKeys::EMPTY,
})
.active_descendant(move || {
    dropped
        .open
        .get()
        .then(|| {
            dropped
                .shown
                .with(|options| options.as_ref()?.state.cursor_control())
        })
        .flatten()
})
.controls(move || {
    let shows_any = dropped
        .shown
        .with(|options| options.as_ref().is_some_and(|options| options.shows_any()));
    shows_any.then(|| dropped.list.get()).flatten()
})
.described(described)
.invalid(invalid.clone())
.required(required.clone())
.described_by(move || note.get())
.placeholder(placeholder.get());
let input = telar::Accessible::a11y_label(input, name);
let input = telar::Accessible::a11y_fallback_label(input, {
    let placeholder = placeholder.clone();
    move || placeholder.get()
});
line.set(Some(input.focus_id()));

let anchor = Anchor::default();
let holder = dropdown::drop_list(
    Dropping {
        size,
        rows,
        color: tone.map(|tone| {
            Reactive::of(move || tone.get().color(telar::use_theme_tokens().ink()))
        }),
        selection,
        picking: Picking {
            picked,
            gesture: match many {
                Some(_) => Gesture::Toggle,
                None => Gesture::Only,
            },
            create,
        },
        width: ComboboxTokens::current_width,
        offset: ComboboxTokens::current_offset,
    },
    dropped,
    Layer::Beside,
    anchor.clone(),
    move || Some(query),
    move |options, row_height, _list| {
        let shows_any = {
            let options = options.clone();
            Rc::new(move || options.shows_any())
        };
        let status = search::typed(
            Searched {
                query,
                matches: shows_any,
                pointed: {
                    let options = options.clone();
                    Rc::new(move || options.state.cursor_control())
                },
                lead: {
                    let options = options.clone();
                    Rc::new(move || options.lead(size))
                },
                row_height,
            },
            empty.clone(),
            loading.clone(),
            size,
        )?;
        Ok(Beside {
            search: Some(status),
            keyboard: line
                .peek()
                .expect("the field is built before its list opens"),
        })
    },
    {
        let landing = Rc::clone(&landing);
        move |options| {
            dropdown::land(options, landing.get());
            dropdown::follow_query(options);
        }
    },
)?;

let chips = match many {
    Some(_) => {
        let list = telar::ReactiveList::with_style(
            LayoutStyle::row()
                .flex_wrap()
                .align_items(AlignItems::CENTER)
                .gap(shared::gap_xs(size)),
            move || chosen.get(),
            |(value, _)| value.clone(),
            move |(value, label)| {
                chip(size, label, Handler::from(move || remove(&value)), line)
            },
        )?;
        let shown = move || {
            LayoutStyle::row()
                .min_width(0.0)
                .shown(chosen.with(|chosen| !chosen.is_empty()))
        };
        let chips = telar::Container::new(shown(), vec![box_item(list)])?.styled_by(shown);
        Some(box_item(chips))
    }
    None => None,
};
let holding =
    move || text.with(|text| !text.is_empty()) || chosen.with(|chosen| !chosen.is_empty());
let trailing = telar::Children::one(move || {
    shared::mark(
        size,
        || shared::Mark::ChevronDown,
        |text| text.color.faded(shared::QUIET_ALPHA),
    )
});

if let Some(field) = &field {
    field.prefers_width(move || ComboboxTokens::current_width(size));
}
let has_caption = !label_hidden && shared::is_captioned(&label);
let caption = match label_hidden {
    true => Reactive::default(),
    false => label.clone(),
};
let preferred = || Reactive::of(move || ComboboxTokens::current_width(size));
let caption_width = (field.is_none() && has_caption).then(preferred);
let frame_width = (field.is_none() && !has_caption).then(preferred);
let caption_mark = field.is_some().then(|| Reactive::of(required));
let control = Rc::new(Cell::new(Some((chips, input, holder))));

let frame = telar::Children::one(move || {
    let (chips, input, holder) = control.take().expect("a combobox's frame is built once");
    let typed = telar::Container::new(
        LayoutStyle::row()
            .flex_wrap()
            .align_items(AlignItems::CENTER)
            .gap(shared::gap_md(size))
            .gap_y(shared::gap_xs(size))
            .padding_vertical((shared::control_height(size) - line_height) / 2.0)
            .flex_grow(1.0)
            .min_width(0.0),
        chips.into_iter().chain([box_item(input)]).collect(),
    )?;
    let mut line_and_clear = vec![box_item(typed)];
    if let Some(clear) = &clear {
        line_and_clear.push(clear_button(holding, clear.clone())?);
    }
    let typed = telar::Container::new(
        LayoutStyle::row()
            .align_items(AlignItems::CENTER)
            .gap(shared::gap_xs(size))
            .min_width(0.0),
        line_and_clear,
    )?;
    let held = box_item(telar::Container::new(
        LayoutStyle::column().flex_grow(1.0).min_width(0.0),
        children![typed, holder],
    )?);
    let frame = input_frame(
        InputFrameProps::props()
            .size(size)
            .focus(line)
            .disabled(Reactive::of(unavailable.clone()))
            .invalid(Reactive::of(invalid.clone()))
            .maybe_preferred_width(frame_width.clone())
            .maybe_style(style.clone())
            .leading(leading.clone())
            .trailing(trailing.clone())
            .children(telar::Children::one({
                let held = Cell::new(Some(held));
                move || Ok(held.take().expect("a combobox's field is placed once"))
            }))
            .build(),
    )?;
    anchor.set(frame.layout_node());
    Ok(frame)
});

[view]
captioned size:size label:caption placement:label_placement note:label_note note_id:note required:caption_mark preferred_width:caption_width
    children frame
