//! [`toggle_group`] and [`toggle_item`]: a set of buttons that stay pressed, one of them at a time or several, a row of swatches among them.

use std::cell::RefCell;
use std::rc::Rc;

use telar::{
    Accessible, AlignItems, Axis, Binding, Children, ControlSize, Handler, LayoutError,
    LayoutItem, LayoutStyle, Membership, Props, Reactive, RwSignal, SurfaceAmendment, Tone,
    Variant, box_item, focus::Role, on_cleanup, signal, use_membership,
};

use crate::forms::field::context::FieldContext;
use crate::forms::field_group::context::FieldGroupContext;
use crate::layout::joined::joined::JoinedContext;
use crate::layout::toolbar::toolbar::ToolbarContext;
use crate::{ButtonProps, CaptionedProps, LabelPlacement, Picture, button, captioned};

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
///
/// Found by the type of the value, so an item whose value is not the group's type is no member of it.
struct Group<T: 'static> {
    pressed: Pressed<T>,
    order: RefCell<Vec<T>>,
    size: ControlSize,
    tone: Reactive<Tone>,
    variant: Variant,
    disabled: Rc<dyn Fn() -> bool>,
    on_toggle: Option<Handler<fn(T, bool)>>,
}

struct ToggleGroupContext<T: 'static>(Rc<Group<T>>);

impl<T> Clone for ToggleGroupContext<T> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<T: 'static> Membership for ToggleGroupContext<T> {}

impl<T: Clone + PartialEq + 'static> ToggleGroupContext<T> {
    /// Counts `value` among the items in the order they are built, until the item is cleaned up, so several pressed values are held in that order.
    fn join(&self, value: &T) {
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
    fn binding(&self, value: T) -> Binding<bool> {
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
                            pressed.sort_by_key(|other| order.iter().position(|it| it == other));
                        }
                    },
                )
            }
        }
    }
}

/// A set of buttons that stay pressed, one of them at a time or several: text alignment, the marks on a run of text, a row of swatches a color is chosen from. Its items are the [`toggle_item`]s built in it, each a [`button`](crate::button) standing for a value.
///
/// One stop in the tab order: the arrows of its orientation, Home and End move a cursor along the items without pressing them, Enter and Space press the one it rests on, and a press on an item presses it. Pressing a pressed item releases it, in a group of one too, which is then left with none. Each item is a button a reader hears as pressed or not, and the group is named by its [`label`](Self::label).
///
/// Inside a [`field`](crate::field), it is described by the field's description and errors, and announced invalid while there is an error. Inside a [`field_group`](crate::field_group), it is disabled while the group is.
#[derive(Props)]
pub struct ToggleGroupProps<T: Clone + PartialEq + 'static> {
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
    /// Whether the whole group is unavailable. While true, or while a [`field_group`](crate::field_group) it is in is disabled, no item can be pressed, the group is skipped by Tab, and every item is announced as disabled and draws muted.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Runs with an item's value and whether a press left it pressed, whenever one is pressed or released by a press.
    #[props(some, default)]
    pub on_toggle: Option<Handler<fn(T, bool)>>,
    /// The items: [`toggle_item`]s whose value is a `T`.
    #[props(default)]
    pub children: Children,
}

/// A set of buttons that stay pressed, one of them at a time or several, a row of swatches among them.
pub fn toggle_group<T: Clone + PartialEq + 'static>(
    props: ToggleGroupProps<T>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let ToggleGroupProps {
        value,
        label,
        label_placement,
        label_note,
        label_hidden,
        size,
        tone,
        variant,
        orientation,
        spacing,
        disabled,
        on_toggle,
        children,
    } = props;
    let field = use_membership::<FieldContext>();
    let group_of = use_membership::<FieldGroupContext>();
    let unavailable: Rc<dyn Fn() -> bool> = Rc::new(move || {
        disabled.get() || group_of.as_ref().is_some_and(FieldGroupContext::disabled)
    });
    let context = ToggleGroupContext(Rc::new(Group {
        pressed: value.unwrap_or_else(|| Pressed::One(signal(None))),
        order: RefCell::new(Vec::new()),
        size,
        tone,
        variant,
        disabled: Rc::clone(&unavailable),
        on_toggle,
    }));
    let node = signal(None);
    let bar = ToolbarContext::new();
    let items = Children::new(move || children.build_with_membership(context.clone()));
    let items = match spacing <= 0.0 {
        true => {
            let joining = JoinedContext::new(orientation, move || node.get());
            Children::new(move || items.build_with_membership(joining.clone()))
        }
        false => items,
    };
    let items = items.build_with_membership(bar.clone())?;
    let layout = move || {
        let style = LayoutStyle::new()
            .flex_axis(orientation)
            .gap(spacing.max(0.0));
        match (orientation, spacing > 0.0) {
            (Axis::Horizontal, true) => style.align_items(AlignItems::CENTER).flex_wrap(),
            (Axis::Horizontal, false) => style.align_items(AlignItems::CENTER),
            (Axis::Vertical, _) => style.align_items(AlignItems::STRETCH),
        }
    };
    let named = label.clone();
    let set = bar
        .stop(Role::Group, orientation, layout, items)?
        .disabled(move || unavailable())
        .described({
            let field = field.clone();
            move || field.as_ref().and_then(FieldContext::description)
        })
        .invalid(move || field.as_ref().is_some_and(FieldContext::invalid))
        .a11y_label(move || named.get());
    node.set(Some(set.layout_node()));
    let set = std::cell::Cell::new(Some(box_item(set)));
    captioned(
        CaptionedProps::props()
            .size(size)
            .label(match label_hidden {
                true => Reactive::default(),
                false => label,
            })
            .placement(label_placement)
            .note(label_note)
            .children(Children::one(move || {
                Ok(set.take().expect("a toggle group's items are placed once"))
            }))
            .build(),
    )
}

/// One item of a [`toggle_group`]: a [`button`](crate::button) standing for `value`, pressed while the group holds it.
///
/// Drawn as a button is, in the group's size, and in the group's tone and variant unless it says its own: its label as words, or what its `icon` or its children are in their place, the label then shown in a tooltip and still its name. A row of swatches is items whose children are discs of their colors.
#[derive(Props)]
pub struct ToggleItemProps<T: Clone + PartialEq + 'static> {
    /// The value the item stands for, which the group holds while it is pressed.
    pub value: T,
    /// What the item is called: the words drawn on it, or with an `icon` or children the words its tooltip shows, and always its name to assistive technology.
    #[props(into)]
    pub label: Reactive<String>,
    /// Drawn in place of the label, as a [`button`](crate::button)'s `icon` is.
    #[props(some, into, default, excludes(children))]
    pub icon: Option<Picture>,
    /// What sits before the label, in the label's ink.
    #[props(default)]
    pub leading: Children,
    /// What sits after the label, in the label's ink.
    #[props(default)]
    pub trailing: Children,
    /// Its own tone, in place of the group's.
    #[props(some, into, default)]
    pub tone: Option<Reactive<Tone>>,
    /// Its own variant, in place of the group's.
    #[props(some, default)]
    pub variant: Option<Variant>,
    /// Whether it cannot be pressed now, besides while its group cannot: drawn muted, and passed over by the arrows.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Amends the paint of its surface, as a [`button`](crate::button)'s `style` does: a swatch's round shape.
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
    /// Drawn in place of the label, centered where an icon stands: a disc of the color a swatch offers.
    #[props(default)]
    pub children: Children,
}

/// One item of a [`toggle_group`]: a button standing for a value, pressed while the group holds it. Built outside a group of its value's type, it is a toggle button that keeps its own state.
pub fn toggle_item<T: Clone + PartialEq + 'static>(
    props: ToggleItemProps<T>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let ToggleItemProps {
        value,
        label,
        icon,
        leading,
        trailing,
        tone,
        variant,
        disabled,
        style,
        children,
    } = props;
    let icon = match children.is_handed() {
        true => Some(Picture::drawn(children)),
        false => icon,
    };
    let group = use_membership::<ToggleGroupContext<T>>();
    let button_props = ButtonProps::props()
        .label(label)
        .maybe_icon(icon)
        .leading(leading)
        .trailing(trailing)
        .maybe_style(style);
    let props = match group {
        Some(group) => {
            group.join(&value);
            let on_toggle = group.0.on_toggle.clone().map(|on_toggle| {
                let value = value.clone();
                Handler::from(move |on: bool| on_toggle.run(value.clone(), on))
            });
            let unavailable = Rc::clone(&group.0.disabled);
            button_props
                .size(group.0.size)
                .tone(tone.unwrap_or_else(|| group.0.tone.clone()))
                .variant(variant.unwrap_or(group.0.variant))
                .selected(group.binding(value))
                .maybe_on_toggle(on_toggle)
                .disabled(Reactive::of(move || unavailable() || disabled.get()))
                .build()
        }
        None => button_props
            .tone(tone.unwrap_or_default())
            .variant(variant.unwrap_or_default())
            .selected(signal(false))
            .disabled(disabled)
            .build(),
    };
    button(props)
}

#[cfg(test)]
#[path = "toggle_group.test.rs"]
mod tests;
