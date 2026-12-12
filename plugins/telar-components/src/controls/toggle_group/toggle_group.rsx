[logic]
use std::cell::RefCell;
use std::rc::Rc;

use crate::forms::field::context::{FieldContext, MissingValue};
use crate::forms::field_group::context::FieldGroupContext;
use crate::layout::joined::joined::JoinedContext;
use crate::{LabelPlacement, shared};
use telar::{
    Axis, Binding, ControlSize, Handler, ItemCursor, Membership, NodeId, RectStyle,
    StyledContainer, Variant, focus::Role, on_cleanup, use_membership,
};

/// What a [`toggle_group`] holds pressed: one of its items or none, or any number of them.
///
/// Set from the signal itself, `.value(chosen)`: an `RwSignal<Option<T>>` makes a group of one, an `RwSignal<Vec<T>>` a group of several, so what the signal can hold is what the group lets be pressed.
pub enum Pressed<T: 'static> {
    /// One item at a time, `None` while none is: pressing another releases it, and pressing it again releases it too.
    One(RwSignal<Option<T>>),
    /// Any number of items, held in the order the group draws them.
    Several(RwSignal<Vec<T>>),
}

impl<T> Clone for Pressed<T> {
    fn clone(&self) -> Self {
        match *self {
            Self::One(signal) => Self::One(signal),
            Self::Several(signal) => Self::Several(signal),
        }
    }
}

impl<T> From<RwSignal<Option<T>>> for Pressed<T> {
    fn from(signal: RwSignal<Option<T>>) -> Self {
        Self::One(signal)
    }
}

impl<T> From<RwSignal<Vec<T>>> for Pressed<T> {
    fn from(signal: RwSignal<Vec<T>>) -> Self {
        Self::Several(signal)
    }
}

/// What an item learns from the [`toggle_group`] it is built in: whether its value is pressed, and how the group draws its items unless the item says otherwise.
pub(crate) struct Group<T: 'static> {
    pressed: Pressed<T>,
    order: RefCell<Vec<T>>,
    pub(crate) size: ControlSize,
    pub(crate) tone: Reactive<Tone>,
    pub(crate) variant: Variant,
    pub(crate) item_style: Option<SurfaceAmendment>,
    pub(crate) disabled: Rc<dyn Fn() -> bool>,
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
    /// Counts `value` among the items in the order they are built, until the item is cleaned up, so several pressed values are held in that order.
    pub(crate) fn join(&self, value: &T) {
        self.0.order.borrow_mut().push(value.clone());
        let (group, value) = (Rc::clone(&self.0), value.clone());
        on_cleanup(move || {
            let mut order = group.order.borrow_mut();
            if let Some(at) = order.iter().position(|held| *held == value) {
                order.remove(at);
            }
        });
    }

    /// Whether `value` is pressed, as a state a button reads and writes: writing it presses or releases `value`.
    pub(crate) fn binding(&self, value: T) -> Binding<bool> {
        match self.0.pressed {
            Pressed::One(signal) => {
                let held = value.clone();
                signal.bind(
                    move |pressed| pressed.as_ref() == Some(&held),
                    move |pressed, on| *pressed = on.then(|| value.clone()),
                )
            }
            Pressed::Several(signal) => {
                let held = value.clone();
                let group = Rc::clone(&self.0);
                signal.bind(
                    move |pressed| pressed.contains(&held),
                    move |pressed, on| {
                        pressed.retain(|other| *other != value);
                        if on {
                            pressed.push(value.clone());
                            let order = group.order.borrow();
                            pressed
                                .sort_by_key(|other| order.iter().position(|it| it == other));
                        }
                    },
                )
            }
        }
    }
}

/// A set of buttons that stay pressed, one of them at a time or several: text alignment, the marks on a run of text, a row of swatches a color is chosen from. Its items are the [`toggle_item`](crate::toggle_item)s built in it, each a [`button`](crate::button) standing for a value.
///
/// One stop in the tab order: the arrows of its orientation, Home and End move a cursor along the items without pressing them, Enter and Space press the one it rests on, and a press on an item presses it. Pressing a pressed item releases it, in a group of one too, which is then left with none. Each item is a button a reader hears as pressed or not, and the group is named by its [`label`](Self::label).
///
/// Inside a [`field`](crate::field), it is described by the field's description and errors, and announced invalid while there is an error. Inside a [`field_group`](crate::field_group), it is disabled while the group is.
pub struct Props<T: Clone + PartialEq + 'static> {
    /// What is pressed: an `RwSignal<Option<T>>` for a group of one, an `RwSignal<Vec<T>>` for a group of several. Leaving it out makes a group of one that keeps its own state, starting with none pressed.
    #[props(some, into, default)]
    pub value: Option<Pressed<T>>,
    /// A small caption stacked above the items, and what a reader calls the group; omitted entirely, with no extra row, when empty.
    #[props(into, default)]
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
    /// What the items' color says unless an item says its own, which a pressed item is drawn in.
    #[props(into, default)]
    pub tone: Reactive<Tone>,
    /// How the items carry their color unless an item says its own, as a [`button`](crate::button)'s `variant` says: pressed in its variant and tone, released in a neutral frame.
    #[props(default = Variant::Outline)]
    pub variant: Variant,
    /// The way the items run: side by side from the inline start (`horizontal`, the default), or one under the other (`vertical`), stretched to one width.
    #[props(default = Axis::Horizontal)]
    pub orientation: Axis,
    /// Space between the items in px. At zero (the default) they are joined into one shape, square where they meet; above it each stands apart with its own corners, and a horizontal row wraps.
    #[props(default, control = range(0, 24).step(1))]
    pub spacing: f32,
    /// Whether items set apart share the group's width in even columns, each centered in its own: as many columns as fit, wrapping onto rows that keep them, and fewer items spread over the whole width rather than gathered at its start; a row of swatches. The group then takes the width of what holds it. The columns are as wide as an item drawn as an icon, so it suits items that are; off by default, a row that wraps where it runs out.
    #[props(default)]
    pub distribute: bool,
    /// Amends the surface of every item that amends none of its own, as a [`button`](crate::button)'s `style` does: the round shape a row of swatches takes.
    #[props(some, default)]
    pub item_style: Option<SurfaceAmendment>,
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
let spacing = props.spacing;
let distribute = props.distribute && spacing > 0.0 && orientation == Axis::Horizontal;
let field = use_membership::<FieldContext>();
let group_of = use_membership::<FieldGroupContext>();
let unavailable: Rc<dyn Fn() -> bool> = {
    let disabled = props.disabled.clone();
    Rc::new(move || {
        disabled.get() || group_of.as_ref().is_some_and(FieldGroupContext::disabled)
    })
};
let context = ToggleGroupContext(Rc::new(Group {
    pressed: props
        .value
        .clone()
        .unwrap_or_else(|| Pressed::One(signal(None))),
    order: RefCell::new(Vec::new()),
    size,
    tone: props.tone.clone(),
    variant: props.variant,
    item_style: props.item_style.clone(),
    disabled: Rc::clone(&unavailable),
    on_toggle: props.on_toggle.clone(),
}));
if let Some(field) = &field {
    let pressed = context.0.pressed.clone();
    field.missing_when(MissingValue::Choice, move || match &pressed {
        Pressed::One(one) => one.with(Option::is_none),
        Pressed::Several(several) => several.with(Vec::is_empty),
    });
}
let node: RwSignal<Option<NodeId>> = signal(None);
let set = {
    let (children, field, unavailable, label) = (
        props.children.clone(),
        field.clone(),
        Rc::clone(&unavailable),
        props.label.clone(),
    );
    Children::one(move || {
        let bar = ItemCursor::new(orientation);
        let items = {
            let (children, context) = (children.clone(), context.clone());
            Children::new(move || children.build_with_membership(context.clone()))
        };
        let items = match spacing <= 0.0 {
            true => {
                let joining = JoinedContext::new(orientation, move || node.get());
                Children::new(move || items.build_with_membership(joining.clone()))
            }
            false => items,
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
                    .grid_template_columns(vec![TemplateTrack::fit(column)])
                    .gap(spacing)
                    .justify_items(AlignItems::CENTER)
                    .align_items(AlignItems::CENTER);
            }
            let style = LayoutStyle::new()
                .flex_axis(orientation)
                .gap(spacing.max(0.0));
            match (orientation, spacing > 0.0) {
                (Axis::Horizontal, true) => style.align_items(AlignItems::CENTER).flex_wrap(),
                (Axis::Horizontal, false) => style.align_items(AlignItems::CENTER),
                (Axis::Vertical, _) => style.align_items(AlignItems::STRETCH),
            }
        };
        let (named, described, invalid, unavailable) = (
            label.clone(),
            field.clone(),
            field.clone(),
            Rc::clone(&unavailable),
        );
        let stop = StyledContainer::new(layout(), |_| RectStyle::default(), items)?
            .styled_by(layout)
            .stop(Role::Group)
            .walks(bar)
            .disabled(move || unavailable())
            .described(move || described.as_ref().and_then(FieldContext::description))
            .invalid(move || invalid.as_ref().is_some_and(FieldContext::invalid))
            .a11y_label(move || named.get());
        node.set(Some(stop.layout_node()));
        Ok(box_item(stop))
    })
};
let caption = match props.label_hidden {
    true => Reactive::default(),
    false => props.label.clone(),
};

[view]
captioned size:size label:caption placement:(props.label_placement) note:(props.label_note.clone())
    children set
