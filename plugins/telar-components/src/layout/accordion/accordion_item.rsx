[logic]
use crate::layout::accordion::accordion::AccordionContext;
use crate::layout::accordion::accordion_header::{AccordionHeaderProps, accordion_header};
use crate::shared;
use telar::focus::FocusId;
use telar::{ControlSize, Handler, HeadingLevel, use_membership};

/// An accordion's own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the theme measure named beside it, read when an item lays out and paints.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct AccordionTokens {
    /// Space above and below a header's title, and under what an open item holds, at the regular size, scaled with the accordion's own. `None` is [`metrics::gap_md`](crate::metrics::gap_md).
    #[token(or = shared::gap_md, scaled)]
    pub pad_y: Option<f32>,
    /// Width of the rule between one item and the next. `None` is the theme's `border_width`.
    #[token(or = shared::border_width)]
    pub border_width: Option<f32>,
}

/// One item of an [`accordion`](crate::accordion): a [`collapsible`](crate::collapsible) whose trigger is a header holding its `title`, which a press, Enter or Space opens and closes, and which holds its `children` under the header while it is open. A rule stands above every item but the first. Built outside an accordion, it opens and closes by itself, at the regular size, its title a third-level heading.
///
/// The header draws what is `leading` it, the title with its `description` quiet under it, and at its end a chevron that points down while it is shut and up while it is open, or what its `open_mark` holds in the chevron's place; the title is underlined while the pointer is over it. A reader meets it as a heading of the accordion's `heading_level` holding the disclosure that opens the item, named by the title, described by the description, expanded or not, and pointing at what the item holds while it is open.
pub struct Props {
    /// What the header says, and the name a reader hears it by.
    #[props(into)]
    pub title: Reactive<String>,
    /// A line on what the item holds, drawn under the title in the quieter ink of a caption, and what a reader hears the header described by. `None` (the default) says nothing.
    #[props(into, default)]
    pub description: Reactive<Option<String>>,
    /// Whether it is open, a signal or a part of a value one holds ([`RwSignal::bind`](telar::RwSignal::bind)), which a press on its header flips. `None` (the default) keeps its own state, starting shut.
    #[props(some, into, default)]
    pub open: Option<Binding<bool>>,
    /// Runs with whether it is open each time the person opens or shuts it: by its header, or by opening another item of an accordion that keeps one open at a time, which shuts this one. A change written through `open` by the app does not run it.
    #[props(some, default)]
    pub on_change: Option<Handler<fn(bool)>>,
    /// Whether it cannot be opened or shut now: its header takes no press, is passed over by Tab and the arrows, is announced as disabled, and draws muted.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// What stands before the title, level with its first line: an `icon` or a `picture`. Nothing by default.
    #[props(default)]
    pub leading: Children,
    /// What stands in place of the mark saying the item opens, built from whether that is open now: an `icon` that is one while it is and another while it is not (`slot:"open_mark" with:open`), set where the mark stands and hidden from readers as it is. Not handed (the default), the mark is the catalog's; [`Template::empty`](telar::Template::empty) leaves it out.
    #[props(default)]
    pub open_mark: Template<Reactive<bool>>,
    /// Amends the paint of the header, the item's **principal surface**. See [`telar::amend_surface`] for when a theme token or [`AccordionTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// What the item holds, under its header while it is open.
    #[props(default)]
    pub children: Children,
}

let group = use_membership::<AccordionContext>();
let size = group
    .as_ref()
    .map_or(ControlSize::default(), |group| group.0.size);
let heading_level = group
    .as_ref()
    .map_or(HeadingLevel::Three, |group| group.0.heading_level);
let open = props.open.unwrap_or_else(|| signal(false).into());
let open = match props.on_change.clone() {
    Some(on_change) => open.on_set(move |open: &bool| on_change.run(*open)),
    None => open,
};
let header = signal(None::<FocusId>);
let roving = group.as_ref().map(|group| group.join(header, open.clone()));
let member = roving.as_ref().map(|(_, member)| *member);
let ruled = {
    let group = group.clone();
    Reactive::of(move || {
        group
            .as_ref()
            .zip(member)
            .is_some_and(|(group, member)| !group.leads(member))
    })
};
let opening = group
    .zip(member)
    .map(|(group, member)| Handler::from(move || group.opening(member)));
let tokens = memo(AccordionTokens::current);

[view]
collapsible open:open disabled:props.disabled
    accordion_header slot:"trigger" title:props.title description:props.description heading_level:heading_level size:size
            ruled:ruled held:header roving:roving on_open:opening leading:(props.leading.clone()) open_mark:props.open_mark style:props.style
    col pad_bottom:($tokens.pad_y(size))
        children props.children
