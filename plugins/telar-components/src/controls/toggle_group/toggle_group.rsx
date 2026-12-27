[logic]
use std::rc::Rc;

use crate::forms::field::context::MissingValue;
use crate::shared::field_member::FieldMember;
use crate::{LabelPlacement, Selection, shared};
use telar::{
    Axis, Binding, ControlSize, Handler, ItemCursor, Joined, Membership, NodeId, RectStyle,
    StyledContainer, Variant, focus::Role,
};

/// What an item learns from the [`toggle_group`] it is built in: whether its value is pressed, and how the group draws its items unless the item says otherwise.
pub(crate) struct Group<T: 'static> {
    pressed: Selection<T>,
    pub(crate) size: ControlSize,
    pub(crate) tone: Reactive<Tone>,
    pub(crate) variant: Variant,
    pub(crate) item_style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    pub(crate) disabled: Rc<dyn Fn() -> bool>,
    /// Whether the group is drawn invalid, which every item not pressed shows in the frame it draws in the danger tone.
    pub(crate) invalid: Rc<dyn Fn() -> bool>,
    pub(crate) on_toggle: Option<Handler<fn(T, bool)>>,
}

/// The membership a [`toggle_group`] gives its items, found by the type of their value, so an item whose value is not the group's type is no member of it.
#[derive(Membership)]
pub(crate) struct ToggleGroupContext<T: 'static>(pub(crate) Rc<Group<T>>);

impl<T> Clone for ToggleGroupContext<T> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<T: Clone + PartialEq + 'static> ToggleGroupContext<T> {
    /// Whether `value` is pressed, as a state a button reads and writes: writing it presses or releases `value`.
    pub(crate) fn binding(&self, value: T) -> Binding<bool> {
        self.0.pressed.clone().holds(value)
    }
}

/// A set of buttons that stay pressed, one of them at a time or several: text alignment, the marks on a run of text, a row of swatches a color is chosen from. Its items are the [`toggle_item`](crate::toggle_item)s built in it, each a [`button`](crate::button) standing for a value.
///
/// One stop in the tab order: the arrows of its orientation, Home and End move a cursor along the items without pressing them, Enter and Space press the one it rests on, and a press on an item presses it. Pressing a pressed item releases it, in a group of one too, which is then left with none. Each item is a button a reader hears as pressed or not, and the group is named by its [`label`](Self::label).
///
/// Inside a [`field`](crate::field), it is described by the field's description and errors, then announced invalid while there is an error, each item not pressed drawn with its frame in the danger tone; while the field is required, the mark stands after its caption and a reader hears "Required" first in what describes it, since a group is not filled in itself. Inside a [`field_group`](crate::field_group), it is disabled while the group is.
#[props(former(colors = "write a `toggle_item` for each, with a `Color` as its `value:`", names = "write each as the `label:` of its `toggle_item`", selected = value, on_select = on_toggle, diameter = "write `size:`", style = item_style))]
pub struct Props<T: Clone + PartialEq + 'static> {
    /// What is pressed, bound as a [`Selection`]: one item or none (an `RwSignal<Option<T>>`), or any number of them (an `RwSignal<Vec<T>>`, held in the order they were pressed); the active row a [`Selection::Many`] may bind is not used by a group. `None` (the default) is a group of one that keeps its own state, starting with none pressed.
    #[props(some, into, default)]
    pub value: Option<Selection<T>>,
    /// A small caption stacked above the items, and what a reader calls the group. With `label_hidden` it is not drawn and still names the group.
    #[props(into)]
    pub label: Reactive<String>,
    /// Where the caption stands: above the items (the default) or beside them, at their start.
    #[props(default)]
    pub label_placement: LabelPlacement,
    /// What qualifies the caption, drawn after it on its line. Not part of the name a reader calls the group by: heard after what describes it.
    #[props(default)]
    pub label_note: Children,
    /// Whether the caption is left undrawn, the group still called by it.
    #[props(default)]
    pub label_hidden: bool,
    /// How large the items are drawn, as [`ControlSize`] works them out for a [`button`](crate::button).
    #[props(default)]
    pub size: ControlSize,
    /// What the items' color says, which a pressed item is drawn in.
    #[props(into, default)]
    pub tone: Reactive<Tone>,
    /// How the items carry their color, as a [`button`](crate::button)'s `variant` says: pressed in its variant and tone, released in a neutral frame.
    #[props(default = Variant::Outline)]
    pub variant: Variant,
    /// The way the items run: side by side from the inline start (`horizontal`, the default), or one under the other (`vertical`), stretched to one width.
    #[props(default = Axis::Horizontal)]
    pub orientation: Axis,
    /// Space between the items in px, each standing apart with its own corners and a horizontal row wrapping. At zero (the default) there is none and they are joined into one shape, as a [`joined`](crate::joined) joins controls.
    #[props(default, control = range(0, 24).step(1))]
    pub gap: f32,
    /// Whether items set apart share the group's width in even columns, each centered in its own: as many columns as fit, wrapping onto rows that keep them, and fewer items spread over the whole width rather than gathered at its start; a row of swatches. The group then takes the width of what holds it. The columns are as wide as an item drawn as an icon, so it suits items that are; off by default, a row that wraps where it runs out.
    #[props(default)]
    pub distribute: bool,
    /// Amends the surface of every item that amends none of its own, as a [`button`](crate::button)'s `style` does: the round shape a row of swatches takes.
    #[props(some, default)]
    pub item_style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// Whether the whole group is unavailable. While true, or while a [`field_group`](crate::field_group) it is in is disabled, no item can be pressed, the group is skipped by Tab, and every item is announced as disabled and draws muted.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Runs with an item's value and whether a press left it pressed, whenever one is pressed or released by a press.
    #[props(some, default)]
    pub on_toggle: Option<Handler<fn(T, bool)>>,
    /// The items: [`toggle_item`](crate::toggle_item)s whose value is a `T`.
    #[props(default)]
    pub children: Children,
}

let size = props.size;
let orientation = props.orientation;
let spacing = props.gap;
let distribute = props.distribute && spacing > 0.0 && orientation == Axis::Horizontal;
let member = FieldMember::find();
let unavailable: Rc<dyn Fn() -> bool> = Rc::new(member.disabled(props.disabled.clone()));
let context = ToggleGroupContext(Rc::new(Group {
    pressed: props.value.clone().unwrap_or_else(Selection::own),
    size,
    tone: props.tone.clone(),
    variant: props.variant,
    item_style: props.item_style.clone(),
    disabled: Rc::clone(&unavailable),
    invalid: Rc::new(member.shows_invalid()),
    on_toggle: props.on_toggle.clone(),
}));
{
    let (held, pressed) = (context.0.pressed.clone(), context.0.pressed.clone());
    member.holds(move || held.chosen());
    member.missing_when(MissingValue::Choice, move || match &pressed {
        Selection::One(one) => one.with(Option::is_none),
        Selection::Many { rows, .. } => rows.with(Vec::is_empty),
    });
}
let note: RwSignal<Option<NodeId>> = signal(None);
let toolbar = use_membership::<ItemCursor>();
let set = {
    let (children, member, unavailable, label) = (
        FieldMember::slot(&props.children),
        member.clone(),
        Rc::clone(&unavailable),
        props.label.clone(),
    );
    Children::one(move || {
        let bar = toolbar
            .clone()
            .unwrap_or_else(|| ItemCursor::new(orientation));
        let items = {
            let (children, context) = (children.clone(), context.clone());
            Children::new(move || children.build_with_membership(context.clone()))
        };
        let items = items.build_with_membership(bar.clone())?;
        let layout = move || {
            if distribute {
                let column = TemplateTrack::minmax(
                    TemplateTrack::px(shared::control_height(size)),
                    TemplateTrack::fr(1.0),
                );
                return LayoutStyle::new()
                    .width(SizeDimension::Percent(1.0))
                    .display_grid()
                    .col_tracks(vec![TemplateTrack::fit(column)])
                    .gap(spacing)
                    .justify_items(AlignItems::CENTER)
                    .align(AlignItems::CENTER);
            }
            let style = LayoutStyle::new()
                .flex_axis(orientation)
                .gap(spacing.max(0.0));
            match (orientation, spacing > 0.0) {
                (Axis::Horizontal, true) => style.align(AlignItems::CENTER).wrap(),
                _ => style.align(AlignItems::STRETCH),
            }
        };
        let (named, described, invalid, unavailable) = (
            label.clone(),
            member.group_description(),
            member.invalid(),
            Rc::clone(&unavailable),
        );
        let stop = StyledContainer::new(layout(), |_| RectStyle::default(), items)?;
        let stop = match spacing <= 0.0 {
            true => stop.joins(Joined::new(orientation)),
            false => stop,
        };
        let stop = match toolbar.is_some() {
            true => stop.role(Role::Group).oriented(orientation),
            false => stop.stop(Role::Group).walks(bar),
        };
        let stop = stop
            .styled_by(layout)
            .disabled(move || unavailable())
            .described(described)
            .described_by(move || note.get())
            .invalid(invalid)
            .a11y_label(move || named.get());
        Ok(box_item(stop))
    })
};
let caption = match props.label_hidden {
    true => Reactive::default(),
    false => props.label.clone(),
};
let caption_mark = member.caption_mark();

[view]
captioned size:size label:caption placement:(props.label_placement) note:(props.label_note.clone()) track_note_id:note required:caption_mark
    children set
