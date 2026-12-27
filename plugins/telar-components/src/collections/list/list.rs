//! The rows a list, a select and a menu are written with — [`item`] and [`group`], beside [`separator`](crate::separator), [`option`](crate::option) and [`submenu`](crate::submenu) — which their host lists from their props and draws itself, and the [`ListTokens`] those rows are drawn with.

use std::rc::Rc;

use telar::{
    AlignItems, Binding, Children, Color, Container, ControlSize, Handler, KeySequence,
    LayoutError, LayoutStyle, LinkTarget, Press, Props, Reactive, RectStyle, StyledContainer, Text,
    TextWrap, Tone, box_item, focus::Role,
};

use crate::shared::declared_rows::{DeclaredRow, Rows, Unkeyed};
use crate::shared::rows::RowKey;
use crate::shared::{self, Wash};

/// A row's detail and a group's heading, as shares of the label they sit with, at the alpha that makes them read as secondary without becoming a second color a theme has to answer for.
pub(crate) const DETAIL_RATIO: f32 = 0.9;
const HEADING_RATIO: f32 = 0.85;

/// The tokens of the rows a list draws — the rows of a `list`, a menu, a select and a command menu — which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the role named beside it, read when the row is laid out or painted, so every list in an application keeps one row height and one corner unless its theme says otherwise.
#[derive(Clone, Copy, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct ListTokens {
    /// Height of a row at the regular size, scaled with the row's own. `None` is [`metrics::row_height`](crate::metrics::row_height).
    pub row_height: Option<f32>,
    /// Corner of the wash behind a row. `None` is the theme's `radius_item`.
    #[token(or = shared::radius_item)]
    pub radius: Option<f32>,
    /// Space between a row's edge and what it says at the regular size, scaled with the row's own. `None` is [`metrics::gap_md`](crate::metrics::gap_md).
    #[token(or = shared::gap_md, scaled)]
    pub pad_x: Option<f32>,
}

impl ListTokens {
    /// The height of a row of `size`, in whole pixels: a list stands the rows it has not built at it, and a fractional height drifts off the pixels layout snaps the built ones to.
    pub fn row_height(&self, size: ControlSize) -> f32 {
        scaled_row_height(self.row_height, size)
    }
}

/// A row height `token` names at the regular size, scaled to `size`, else [`metrics::row_height`](crate::metrics::row_height) at `size`; in whole pixels either way.
pub(crate) fn scaled_row_height(token: Option<f32>, size: ControlSize) -> f32 {
    token
        .map_or_else(|| shared::row_height(size), |height| height * size.scale())
        .round()
}

/// The color `tone` tints a list's washes, the ring round its cursor and the characters a search matched with: none for [`Tone::Ink`], which leaves the theme's own washes and ring and its accent for the matches.
pub(crate) fn tint(tone: &Reactive<Tone>) -> Option<Color> {
    match tone.get() {
        Tone::Ink => None,
        tone => Some(tone.color(telar::use_theme_tokens().ink())),
    }
}

/// `wash` as a list drawn in `tone` lays it: the theme's own wash for [`Tone::Ink`], else the tone's color at the wash's strength, so a tinted list is as light or as strong as the theme's hover and selection.
pub(crate) fn tinted(tone: &Reactive<Tone>, wash: Wash) -> Color {
    tint(tone).map_or_else(|| wash.color(), |color| wash.tint(color))
}

/// The tone a row is drawn in: its `own`, or the tone of the `host` it stands in where its own is [`Tone::Ink`], the ink of the place it sits in.
pub(crate) fn row_tone(own: Reactive<Tone>, host: Reactive<Tone>) -> Reactive<Tone> {
    match (own.constant_value(), host.constant_value()) {
        (Some(Tone::Ink), _) => host,
        (_, Some(Tone::Ink)) => own,
        _ => Reactive::of(move || match own.get() {
            Tone::Ink => host.get(),
            tone => tone,
        }),
    }
}

/// One row of a list, a select's list or a menu, declared in its host's markup: what it says, what finds it, and, in a menu, what committing it does.
#[derive(Props)]
#[props(former(checked = selected, radio = "write `toggle:ItemToggle::Radio`", switch = "write `toggle:ItemToggle::Switch`, its state in `selected:`", hint = detail, children = "write `label:`, and what stands around it in the `leading`, `trailing` and `action` slots"))]
pub struct ItemProps<K: Clone + 'static = Unkeyed> {
    /// What the row is named by among the rows of the list, the select or the menu holding it: what its selection, its cursor and what it reports name it by. [`Unkeyed`] (the default) leaves it to the loop it is written in, whose `key` names it, or to where it stands, for a row of a menu whose place cannot change.
    #[props(default, retypes)]
    pub key: K,
    /// What the row says, and what a reader, type-ahead and a search field know it by.
    #[props(into)]
    pub label: Reactive<String>,
    /// Other words a list's search field finds the row by, which its label does not say: `"theme"` for "Toggle dark mode". Never shown. Empty (the default) leaves the row found by its label alone.
    #[props(into, default)]
    pub keywords: Reactive<Vec<String>>,
    /// How large the row is drawn in a menu: its height, padding, tick, switch and text, as [`ControlSize`] works them out. A menu's rows are sized by whoever writes them; a list's and a select's take the size of their host.
    #[props(default)]
    pub size: ControlSize,
    /// Grays the row, takes it out of the keyboard's path, and stops it committing anything.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// What the row's color says: [`Tone::Danger`](telar::Tone::Danger) for what cannot be undone, or another tone, its label, its icons and the wash under the cursor drawn in it. `ink` (the default) is the ink and the washes of the list, the select or the menu it stands in.
    #[props(into, default = Reactive::default_to(|| Tone::Ink))]
    pub tone: Reactive<Tone>,
    /// What sits before the label, in its ink: an `icon`. Every row of the list keeps the column it stands in once one row has something there, so the labels line up.
    #[props(default)]
    pub leading: Children,
    /// What sits after the label and its detail, in its ink: an `icon`, a `tag`.
    #[props(default)]
    pub trailing: Children,
    /// A control the caller acts on the row with, at its end, in a [`list`](crate::list): a remove button, an "Open in a new tab" one. A list holding one is a grid, each row a row of its item's cell and its action's, and stays the one Tab stop: the arrows reach the action, which a reader hears by its own name and Enter or Space presses. It brings its own name, behavior and pointer target, the whole of its cell pressing it; a press on it neither chooses the row nor moves the cursor. A menu, a select and a combobox refuse an item that has one, where it is written: their rows are reached through the control that keeps the keyboard.
    #[props(default)]
    pub action: Children,
    /// Makes the row of a [`list`](crate::list) a link to where it goes, followed on a press or on Enter as a [`link`](crate::link) is, after it is chosen. A list with one is a grid, as one holding an action is, since an option of a list box can hold no link: a reader hears a link named by its label, one that leaves the application named an external link and drawn with an arrow after what it holds, and the chosen one as the current link of its set. A menu, a select, a combobox and a list set in a `trigger` slot refuse an item that has one, where it is written: their rows are chosen, run or opened from, never followed.
    #[props(some, into, default)]
    pub to: Option<LinkTarget>,
    /// Makes the row of a menu a toggle bound to this state, a signal or a part of a value one holds ([`RwSignal::bind`](telar::RwSignal::bind)), which a commit flips, drawn as a tick at its start while on: for a menu of toggles, where the row is a *state* rather than an action. Every row of the panel keeps the tick's column once one row has one, because a column that appeared with the first tick would shift every label beside it. `None` with an `on_toggle` is a toggle that keeps its own state while the menu is open, starting off.
    #[props(some, into, default)]
    pub selected: Option<Binding<bool>>,
    /// Makes the row of a menu a toggle too, and fires with the new state on every commit that changes it.
    #[props(some, default)]
    pub on_toggle: Option<Handler<fn(bool)>>,
    /// What a row that is a toggle is: a tick of its own (the default), one of a set, or a switch.
    #[props(default)]
    pub toggle: ItemToggle,
    /// Trailing text, quiet: a count, a units suffix, the value a setting holds.
    #[props(some, into, default)]
    pub detail: Option<Reactive<String>>,
    /// The keys that run the row's command without the menu, written portably as [`KeySequence`] reads them (`"Mod+Z"`, `"Mod+K S"`) and shown trailing, quiet, as the platform writes it: `⌘Z` on a Mac, `Ctrl+Z` elsewhere. Only shown: the application binds the keys itself.
    #[props(some, into, default)]
    pub shortcut: Option<KeySequence>,
    /// Fired when the row of a menu is committed, after the menu has closed and told its `on_activate` of the row, handed a [`Press`] that opens nothing, as a menu row is no link.
    #[props(some, default)]
    pub on_press: Option<Handler<fn(Press)>>,
}

/// What the row of a menu that is a toggle is drawn as and heard as, once it has a [`selected`](ItemProps::selected) or an [`on_toggle`](ItemProps::on_toggle).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, telar::PreviewArg)]
pub enum ItemToggle {
    /// A state of its own, which a commit flips, drawn as a tick at the row's start while on.
    #[default]
    Tick,
    /// One of a set of choices only one of which is on — a mode, a size — each bound to one value's [`is`](telar::RwSignal::is) (`selected:(theme.is(Theme::Dark))`): a commit turns it on rather than flipping it, and a reader is told it is one of a set.
    Radio,
    /// A switch at the end of the row instead of a tick at its start — for a setting that is on or off rather than an action, where a tick's column would indent every label of the panel. The row does not claim the tick column, is announced as a checkbox of the menu, and keeps one name whether it is on or off. Unlike every other row, committing it (click, Enter or Space) leaves a menu open, because a setting is changed and looked at, not chosen; Escape and a press outside still close it. Without `selected` or `on_toggle` it keeps its own state while the menu is open, starting off.
    Switch,
}

impl<K: Clone + 'static> ItemProps<K> {
    /// The same props without their key: what a host that names its rows itself draws a row from.
    pub(crate) fn unkeyed(self) -> ItemProps {
        let Self {
            key: _,
            label,
            keywords,
            size,
            disabled,
            tone,
            leading,
            trailing,
            action,
            to,
            selected,
            on_toggle,
            toggle,
            detail,
            shortcut,
            on_press,
        } = self;
        ItemProps {
            key: Unkeyed,
            label,
            keywords,
            size,
            disabled,
            tone,
            leading,
            trailing,
            action,
            to,
            selected,
            on_toggle,
            toggle,
            detail,
            shortcut,
            on_press,
        }
    }
}

/// One row of a [`list`](crate::list), a [`menu`](crate::menu) or a [`context_menu`](crate::context_menu), written in its host's markup: the host lists it from its props and draws it, so it is never built where it is written, and it does not compile anywhere else.
pub fn item<K: Clone + 'static>(_: ItemProps<K>) -> Result<DeclaredRow, LayoutError> {
    DeclaredRow::written()
}

/// Rows of a list, a select or a menu that belong together, under a heading that names them.
#[derive(Props)]
pub struct GroupProps<K: RowKey> {
    /// What the rows have in common: drawn as a quiet heading over them, and the name of the group a reader hears around them. `None` (the default) draws no heading and says nothing, for rows counted apart from the ones around them and no more.
    #[props(some, into, default)]
    pub label: Option<Reactive<String>>,
    /// How large the heading is drawn: its text, padding and the columns it lines up with, as [`ControlSize`] works them out, written to match the rows in it.
    #[props(default)]
    pub size: ControlSize,
    /// The rows: [`item`]s, [`submenu`](crate::submenu)s in a menu, and [`option`](crate::option)s in a select, keyed by a `K` as their host's others are.
    #[props(default)]
    pub children: Rows<K>,
}

/// Rows of a list, a select or a menu that belong together, under a heading where the group has a `label`. The heading never takes the keyboard cursor, the rows are walked as the host's others are, and a reader hears them inside a group named by the heading, each counted among the group's rows alone, however few of them the host has built. A group holds rows, never another group, which is refused where it is written. A group adds no rule of its own: a [`separator`](crate::separator) written before it sets it apart. In a host searched by typing, a query matching its `label` finds every row of it, and its heading shows only while the query finds one of them. Written in its host's markup, it is never built where it is written, and it does not compile anywhere else.
pub fn group<K: RowKey>(_: GroupProps<K>) -> Result<DeclaredRow, LayoutError> {
    DeclaredRow::written()
}

/// A heading over rows of `size`: `label`, quiet, its start lined up with the rows' labels, `lead` px past the start of a row's own padding, where the columns the rows keep for a tick and for what sits before them end.
pub(crate) fn heading(
    size: ControlSize,
    label: impl Fn() -> String + 'static,
    lead: impl Fn() -> f32 + 'static,
) -> Result<Container, LayoutError> {
    let text = Text::declaring(label, LayoutStyle::new(), move |t| {
        shared::quiet(size, t, HEADING_RATIO).with_text_wrap(TextWrap::NoWrap)
    })?;
    let heading_box =
        move || lined_up(size, lead(), LayoutStyle::row()).pad_y(shared::gap_xs(size));
    Ok(Container::new(heading_box(), vec![box_item(text)])?.styled_by(heading_box))
}

/// How far in from a row's padding the labels of rows of `size` start when `columns` columns, a tick's and what sits before the label, stand before them.
pub(crate) fn lead_of(size: ControlSize, columns: usize) -> f32 {
    columns as f32 * (shared::icon_size(size) + shared::gap_md(size))
}

/// `row` padded at the sides as a row of `size` is, its start `lead` px further in, so what it holds lines up with the rows' labels.
fn lined_up(size: ControlSize, lead: f32, row: LayoutStyle) -> LayoutStyle {
    let pad = ListTokens::current().pad_x(size);
    row.align(AlignItems::CENTER)
        .pad_start(pad + lead)
        .pad_end(pad)
}

/// What a list searched by typing says among its rows, as a row of its own, while more of them are on their way: `label`, quiet, after what `marker` builds, `height` px tall and lined up with the labels the rows would show, `lead` px past a row's padding, and announced as a status as it appears.
pub(crate) fn status_row(
    size: ControlSize,
    label: Reactive<String>,
    marker: Children,
    lead: Rc<dyn Fn() -> f32>,
    height: f32,
) -> Result<StyledContainer, LayoutError> {
    let text = Text::declaring(
        move || label.get(),
        LayoutStyle::new(),
        move |t| shared::quiet(size, t, 1.0).with_text_wrap(TextWrap::NoWrap),
    )?;
    let mut said = marker.build()?;
    said.push(box_item(text));
    let status = move || {
        lined_up(size, lead(), LayoutStyle::row())
            .height(height)
            .gap(shared::gap_md(size))
    };
    Ok(
        StyledContainer::new(status(), |_| RectStyle::default(), said)?
            .styled_by(status)
            .role(Role::Status),
    )
}
