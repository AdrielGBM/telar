//! [`accordion`]: a header that expands and collapses the body beneath it.

use telar::{
    Accessible, AlignItems, BorderRadius, Children, Clip, ClippedItem, Color, Container,
    HeadingLevel, JustifyContent, LayoutError, LayoutItem, LayoutStyle, Props, Reactive, RectStyle,
    RwSignal, ShapeStyle, StyledContainer, SurfaceAmendment, Text, amend_surface, box_item,
    children, focus::Role, signal,
};

use crate::shared;
use telar::ControlSize;

/// An accordion's own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the role named beside it, read when the header paints.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct AccordionTokens {
    /// Space between the header's edge and its title at the regular size, scaled with the accordion's own. `None` is [`metrics::control_pad_x`](crate::metrics::control_pad_x).
    #[token(or = shared::control_pad_x, scaled)]
    pub pad_x: Option<f32>,
    /// Corner radius of the header's wash. `None` is the theme's `radius_control`.
    #[token(or = shared::radius_control)]
    pub radius: Option<f32>,
}

/// A header is a row of a list, a control height with the step that parts one row's wash from the next, so a stack of accordions reads like one.
fn header_box(size: ControlSize) -> LayoutStyle {
    LayoutStyle::row()
        .align_items(AlignItems::CENTER)
        .justify_content(JustifyContent::SPACE_BETWEEN)
        .gap(shared::gap_md(size))
        .padding_horizontal(AccordionTokens::current().pad_x(size))
        .min_height(shared::row_height(size))
}

/// Which of its paints the header is showing.
#[derive(Clone, Copy)]
enum State {
    Rest,
    Hovered,
    Pressed,
}

fn header_surface(state: State) -> RectStyle {
    let rect =
        RectStyle::default().with_radius(BorderRadius::all(AccordionTokens::current().radius()));
    match state {
        State::Rest => rect,
        State::Hovered => rect.with_fill(shared::hover_wash()),
        State::Pressed => rect.with_fill(shared::pressed_wash()),
    }
}

/// A single collapsible section: a clickable header (title + caret) that toggles an `open` bool, and its `children` below it, present only while open. This is high-level sugar over the primitives; lives in `telar-components`, not the kernel, so an app can drop it or ship its own.
///
/// A reader meets the header as a heading of `heading_level` holding the disclosure that opens and closes the body, both named by the `title`; the title keeps the header's control size whatever its level.
///
/// The body is built ONCE from its `children`, then shown/hidden by toggling `display:none` on its layout node — the same mechanism the sandbox uses to switch doc sections — instead of a `ReactiveList` rebuild. Unlike `dialog`/`drawer`'s `Overlay`, this stays IN FLOW: collapsing the body's node to a zero rect pushes following siblings back up, and expanding it pushes them down again.
#[derive(Props)]
pub struct AccordionProps {
    /// Header label.
    #[props(into, default)]
    pub title: Reactive<String>,
    /// Where the title sits in the page's outline: 1 for the page's own title, down to 6; a number outside is the nearest of the two.
    #[props(default = 3, control = range(1, 6))]
    pub heading_level: u8,
    /// Bound open/closed state. `None` (the default) is uncontrolled — the widget owns its own `signal(false)`.
    #[props(some, into, default)]
    pub open: Option<RwSignal<bool>>,
    /// How large the header is drawn: its height, padding, title and caret, as [`ControlSize`] works them out. The body is sized where it is written.
    #[props(default)]
    pub size: ControlSize,
    /// Accent (the caret). `None` (the default) is the theme accent.
    #[props(some, into, default)]
    pub color: Option<Reactive<Color>>,
    /// Amends the paint of the header — the accordion's **principal surface** — at rest, hovered and pressed. See [`telar::SurfaceStyle`] for when a theme token or [`AccordionTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
    /// The body under the header.
    #[props(default)]
    pub children: Children,
}

/// A header that expands and collapses the body nested inside it.
pub fn accordion(props: AccordionProps) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let AccordionProps {
        title,
        heading_level,
        open,
        size,
        color,
        style,
        children,
    } = props;
    let open = open.unwrap_or_else(|| signal(false));
    let body_children = children.build()?;

    let caret_open = open;
    let caret_color = color.clone();
    let caret = shared::mark(
        size,
        move || match caret_open.get() {
            true => shared::Mark::ChevronDown,
            false => shared::Mark::ChevronForward,
        },
        move |_| shared::resolve(&caret_color, shared::accent).into(),
    )?;

    let heading_name = title.clone();
    let title_widget = Text::declaring(
        move || title.get(),
        LayoutStyle::new(),
        move |t| shared::control_text(size, t, 1.0),
    )?;

    let announced_open = open;
    let toggle_open = open;
    let paint = std::rc::Rc::new(move |state: State| amend_surface(header_surface(state), &style));
    let (rest, hover, press) = (paint.clone(), paint.clone(), paint);
    let header = StyledContainer::new(
        header_box(size),
        move |_r| rest(State::Rest),
        vec![box_item(title_widget), caret],
    )?
    .styled_by(move || header_box(size))
    .hover_style(move |_r| hover(State::Hovered))
    .active_style(move |_r| press(State::Pressed))
    .control(Role::Disclosure)
    .toggled(move || announced_open.get())
    .on_press(move || toggle_open.update(|o| *o = !*o));
    // The words a control draws name only the control, so the heading around it is given the title as its own name.
    let heading = Container::column(vec![box_item(header)])?
        .a11y_role(Role::Heading(HeadingLevel::nearest(heading_level)))
        .a11y_label(move || heading_name.get());

    // Built once from its children, and clipped to its own rect so a collapsed body draws nothing even if a child paints at fixed coordinates.
    let body = Container::column(body_children)?;
    let body_node = body.layout_node();
    let clipped_body = ClippedItem::new(box_item(body), Clip::both());

    let root = Container::column(children![heading, clipped_body])?;

    shared::displayed_while(body_node, move || open.get());

    Ok(box_item(root))
}

#[cfg(test)]
#[path = "accordion.test.rs"]
mod tests;
