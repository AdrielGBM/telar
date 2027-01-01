//! [`disclosure_chevron`], and the place the mark of anything that opens stands in, whether it is the catalog's or what a call hands an `open_mark` slot.

use telar::{
    Accessible, AlignItems, BoxText, Children, Container, ControlSize, Declared, LayoutError,
    LayoutItem, LayoutStyle, Reactive, Template, box_item, signal,
};

use super::trigger::TriggerContext;
use super::{Mark, MarkBeside, QUIET_ALPHA, drawn_mark};

/// What [`disclosure_chevron`] draws.
#[derive(telar::Props)]
pub struct DisclosureChevronProps {
    /// Whether what the control opens is open now.
    #[props(into)]
    pub open: Reactive<bool>,
    /// How large it is drawn: an icon of this size, as [`ControlSize`] works it out.
    #[props(default)]
    pub size: ControlSize,
    /// Which words it stands beside: a control's own (the default), or a caption's, as a tag's are, at whose smaller share of the icon size it is then drawn.
    #[props(default)]
    pub beside: MarkBeside,
}

/// The mark a control that shows and hides content in place draws after itself, as a member of a [`collapsible`](crate::collapsible)'s trigger does through [`TriggerMember::mark`](crate::TriggerMember::mark): a chevron pointing down while what it opens is shut and up while it is open, in a quiet shade of the ink around it, centered on the control's first line. Hidden from readers, who hear whether the control is expanded instead.
///
/// The catalog's members draw it, a `button`, a `tag`, a `list`'s rows and an accordion item's header, and a plugin's own member draws the same one, so every disclosure points alike. A control that shows its content itself, a member of no trigger, places this one.
pub fn disclosure_chevron(
    props: DisclosureChevronProps,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let DisclosureChevronProps { open, size, beside } = props;
    let point = move || match open.get() {
        true => Mark::ChevronUp,
        false => Mark::ChevronDown,
    };
    let chevron = drawn_mark(size, beside, point, |text| text.color)?;
    mark_place(true, vec![chevron])
}

/// Where the mark of a control that opens something stands: centered on the control's first line, in the ink around it or, `quiet`, a quiet shade of that.
fn mark_place(
    quiet: bool,
    mark: Vec<Box<dyn LayoutItem>>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let text = signal(BoxText::initial());
    let alpha = if quiet { QUIET_ALPHA } else { 1.0 };
    let style = move || {
        LayoutStyle::row()
            .shrink(0.0)
            .min_height(text.get().lh)
            .align(AlignItems::CENTER)
    };
    let place = Container::new(style(), mark)?
        .track_text(text)
        .styled_by(style)
        .declaring(move || {
            let ink = text.get().ink;
            Declared::default().with_color(ink.with_alpha(ink.a * alpha))
        })
        .a11y_hidden();
    Ok(box_item(place))
}

/// The mark at the start of a row that opens rows of its own, a tree's or a table's: a chevron pointing down while it is `open` and the way the line reads on while it is shut, in a quiet shade of the ink around it.
pub(crate) fn row_mark(size: ControlSize, open: Reactive<bool>) -> Children {
    Children::one(move || {
        let point = move || match open.get() {
            true => Mark::ChevronDown,
            false => Mark::ChevronForward,
        };
        drawn_mark(size, MarkBeside::Control, point, |text| {
            text.color.faded(QUIET_ALPHA)
        })
    })
}

/// What a component draws to say something opens: what a call hands its `open_mark` slot, built from whether that is `open` and set where such a mark stands, or the component's `own` mark, `quiet` or not, where the call hands none. A slot handed and building nothing takes no room.
pub(crate) fn open_mark_or(
    open_mark: Template<Reactive<bool>>,
    open: Reactive<bool>,
    quiet: bool,
    own: Children,
) -> Children {
    if !open_mark.is_handed() {
        return own;
    }
    let handed =
        Children::new(move || open_mark.build(open)).without_membership::<TriggerContext>();
    Children::new(move || match handed.build()? {
        mark if mark.is_empty() => Ok(Vec::new()),
        mark => Ok(vec![mark_place(quiet, mark)?]),
    })
}

#[cfg(test)]
#[path = "disclosure_chevron.test.rs"]
mod tests;
