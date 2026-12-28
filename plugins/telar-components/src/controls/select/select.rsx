[logic]
use std::rc::Rc;
use telar::focus::{self, FocusId};
use telar::{HasPopup, Key, NodeId, untrack};

use crate::EmptyContent;
use crate::collections::list::list_box::Picking;
use crate::forms::field::context::MissingValue;
use crate::shared::collection::Mode;
use crate::shared::declared_rows::{RowCollection, RowId, Rows};
use crate::shared::dropdown::{self, Dropped, Dropping, Opener, SearchedBy};
use crate::shared::dropped_list::{DroppedListProps, dropped_list};
use crate::shared::field_member::FieldMember;
use crate::shared::rows::RowKey;
use crate::shared::search::Searching;
use crate::shared::selection::{Gesture, Selection};
use crate::shared::{self, Mark, MarkProps, mark};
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

/// A field that opens a list of choices and keeps the one picked: a framed box, as a [`text_input`](crate::text_input)'s, showing the choice held or the placeholder, and a list dropped under it while it is open. High-level sugar; lives in `telar-components`, not the kernel, so an app can drop it or ship its own.
///
/// A reader calls it by its [`label`](Self::label) and hears the choice held as its value. A press opens and shuts the list; from the keyboard, Down, Up, Enter and Space open it on the choice held, Home and End on the first and last choice, and a character on the first choice it starts. While it is open, the arrows move the cursor without choosing, Enter, Space, Alt+Up, Tab and a tap choose, and Escape shuts it with nothing changed.
///
/// Inside a [`field`](crate::field), it is described by the field's description and errors, announced invalid while there is an error and required while the field is, with the required mark after its caption, and its frame is drawn in the danger tone while invalid. Inside a [`field_group`](crate::field_group), it is disabled while the group is.
#[props(former(selected = value, on_select = on_change, color = tone))]
pub struct Props<T: RowKey> {
    /// The choice held, `None` inside the signal while there is none and the placeholder shows. Leaving the prop out makes the select uncontrolled: it owns a signal of its own, so it still keeps a choice, just not one the caller can read.
    #[props(some, into, default)]
    pub value: Option<Binding<Option<T>>>,
    /// A small caption stacked above the frame, and what a reader calls the select. With `label_hidden` it is not drawn and still names the select.
    #[props(into)]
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
    /// Muted text shown in the frame while nothing is chosen. `None` (the default) is "Select" in the language in force.
    #[props(some, into, default)]
    pub placeholder: Option<Reactive<String>>,
    /// How large the select and its list are drawn: the frame's height, padding and text, the caption, and the list's padding, width and offset, as [`ControlSize`] works them out. Its options take the same size, while a `group`'s heading and a `separator` are sized where they are written, as in a menu.
    #[props(default)]
    pub size: ControlSize,
    /// A color the washes of the rows of its list are tinted with: a named tone, or a color of the caller's (`tone:$theme.brand`). `ink` (the default) leaves them the theme's own washes, as every list and menu draws them.
    #[props(into)]
    pub tone: Reactive<Tone> = Reactive::default_to(|| Tone::Ink),
    /// What sits in the frame before the choice held, in the frame's ink: a mark, an `icon`. It stands as far from the frame's side as from its top and bottom, as a text input's `leading` does.
    #[props(default)]
    pub leading: telar::Children,
    /// What sits in the frame after the choice held, before the mark that says it drops a list, in the frame's ink: a mark, an `icon`, or a control such as a `button`, built as a member of the frame ([`FramedContext`](crate::FramedContext)), so a `button` there rounds its corners concentric with the frame's.
    #[props(default)]
    pub trailing: telar::Children,
    /// Whether the select is unavailable. While true, or while a [`field_group`](crate::field_group) it is in is disabled, it does not open, is skipped by Tab, is announced as disabled, and draws muted.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Whether the choices are being fetched: while true, the open list says so under its rows with a spinner, a status a reader hears, as a [`combobox`](crate::combobox)'s does.
    #[props(into, default)]
    pub loading: Reactive<bool>,
    /// Runs with the value of the choice picked, whenever one is.
    #[props(some, default)]
    pub on_change: Option<Handler<fn(T)>>,
    /// Puts a search field over the list, which takes the keyboard as the list opens and finds choices by typing: a choice shows while what was typed fuzzily matches its label, the matched characters drawn in its `tone` or the theme's accent, one of its `keywords`, or the label of a `group` it is in. Choices keep their order, a group's heading shows only while the group holds a choice shown, and a separator only between choices shown. The cursor goes to the first choice shown as the query changes; the arrows, Home and End walk only the choices shown, Enter and Tab choose, and Escape shuts the list with nothing changed. A character typed on the shut select opens it with the search started. While nothing matches, there is no list, only what `empty` shows under the field. What was typed is gone the next time it opens. Off by default: the choices are found by type-ahead, the keyboard staying on the select.
    #[props(default)]
    pub search: bool,
    /// The search field's hint. `None` (the default) uses the localized `telar_components.search_list` message, "Search…".
    #[props(some, into, default)]
    pub search_placeholder: Option<Reactive<String>>,
    /// What shows in place of the rows while the search finds none of them: the one [`empty_state`](crate::empty_state) written here, whose title a reader hears as a status as it appears. Nothing written (the default) shows one titled by the localized `telar_components.no_results` message. It goes with [`search`](Self::search), and is refused without it.
    #[props(default)]
    pub empty: EmptyContent,
    /// Amends the paint of the frame, the select's **principal surface**. See [`telar::amend_surface`] for when a theme token or [`TextInputTokens`](crate::TextInputTokens) is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// The choices, in the order the list shows them: [`option`](crate::option)s whose value is a `T`, which names each, under a [`group`](crate::group) where they share a heading, and parted by a [`separator`](crate::separator). Declared rather than built: the select reads the label of the choice it holds from them while its list is shut, and builds only the rows on screen while it is open.
    #[props(default)]
    pub children: Rows<T>,
}

let size = props.size;
let label_placement = props.label_placement;
let label = props.label;
let label_note = props.label_note;
let label_hidden = props.label_hidden;
let placeholder = props.placeholder;
let tone = props.tone;
let disabled = props.disabled;
let leading = FieldMember::slot(&props.leading);
let leads = leading.is_handed();
let trailing = FieldMember::slot(&props.trailing);
let loading = props.loading;
let on_change = props.on_change;
let style = props.style;
let search = Searching::when(
    props.search,
    "select",
    props.search_placeholder,
    props.empty,
)?;
let value = props.value.unwrap_or_else(|| signal(None).into());
let note: RwSignal<Option<telar::NodeId>> = signal(None);
let declared = props.children.declared(Mode::Picking);
untrack(|| declared.get())?;
let rows: Rc<dyn Fn() -> RowCollection<T>> = Rc::new(move || {
    declared
        .get()
        .unwrap_or_else(|refused| panic!("{}", telar::LayoutError::from(refused)))
});
let member = FieldMember::find();
{
    let (held, chosen) = (value.clone(), value.clone());
    member.holds(move || held.get());
    member.missing_when(MissingValue::Choice, move || chosen.with(Option::is_none));
}

let held = {
    let (rows, value) = (Rc::clone(&rows), value.clone());
    move || {
        value.with(|value| {
            let id = RowId::Keyed(value.clone()?);
            rows()
                .iter()
                .find(|row| row.id == id)
                .map(|row| row.text.clone())
        })
    }
};

let placeholder =
    placeholder.unwrap_or_else(|| Reactive::of(|| strings::text(strings::SELECT)));
let shown = {
    let held = held.clone();
    move || held().unwrap_or_else(|| placeholder.get())
};
let unavailable = member.disabled(disabled.clone());
let invalid = member.invalid();
let described = member.description();
let required = member.required();
let name = {
    let label = label.clone();
    move || label.get()
};
let is_held = held.clone();
let said = move || held().map(|label| telar::Value::Text(label.into()));

let dropped = Dropped::shut();
let opener = Opener::new(dropped);
let landing = Rc::clone(&opener.landing);
let picked = Handler::from(move |key: T| {
    if let Some(on_change) = &on_change {
        on_change.run(key);
    }
    dropped.open.set(false);
});
let keys = {
    let opener = opener.clone();
    move |key: &Key| opener.on_key(key)
};
let dropping = Dropping {
    size,
    rows,
    tone,
    selection: Selection::One(value),
    picking: Picking {
        picked,
        gesture: Gesture::Only,
        create: None,
    },
    width: SelectTokens::current_width,
    offset: SelectTokens::current_offset,
    searched: match search {
        Some(searching) => SearchedBy::Field {
            searching,
            keys: Rc::new(keys.clone()),
        },
        None => SearchedBy::Nothing,
    },
    loading,
};
let focus: RwSignal<Option<FocusId>> = signal(None);
effect(move || {
    if let Some(control) = focus.get() {
        focus::set_pressed_as_it_goes_down(control);
    }
});
let frame: RwSignal<Option<NodeId>> = signal(None);

member.prefers_width(move || SelectTokens::current_width(size));
let has_caption = !label_hidden;
let caption = match label_hidden {
    true => Reactive::default(),
    false => label.clone(),
};
let preferred = || Reactive::of(move || SelectTokens::current_width(size));
let caption_width = (!member.in_field() && has_caption).then(preferred);
let frame_width = (!member.in_field() && !has_caption).then(preferred);
let caption_mark = member.caption_mark();

[view]
captioned size:size label:caption placement:label_placement note:label_note track_note_id:note required:caption_mark preferred_width:caption_width
    input_frame size:size focus:focus disabled:(unavailable()) invalid:(invalid()) preferred_width:frame_width style:style track_node_id:frame
        children leading slot:"leading" handed:leads
        col grow:1 min_width:0
            row role:combobox a11y_label:(name()) has_popup:(HasPopup::ListBox) expanded:(dropped.shows_list())
                    controls:(dropped.controlled()) active_descendant:(opener.pointed())
                    disabled:(unavailable()) described_by:(note.get()) valued:(said()) described:(described()) invalid:(invalid()) required:(required())
                    on_press:(|_| opener.toggle()) on_key:(|key: &Key| opener.on_key(key)) consumes_keys:(opener.keys()) ringed_by_frame:true track_focus_id:focus
                    align:center min_height:(shared::control_height(size)) grow:1 min_width:0
                    color:(if is_held().is_some() { $text.ink } else { $text.ink.with_alpha($text.ink.a * shared::QUIET_ALPHA) })
                // The choice is one line, cut at the frame's edge rather than broken to make room.
                text "{shown()}" min_width:0 clip:(Clip::x()) text_wrap:nowrap font_size:(size.text_scale())em
            dropped_list dropping:dropping dropped:dropped landing:landing modal:true control:focus frame:frame
        children trailing slot:"trailing"
        row slot:"trailing" color:($text.ink.with_alpha($text.ink.a * shared::QUIET_ALPHA))
            mark name:Mark::ChevronDown size:size
