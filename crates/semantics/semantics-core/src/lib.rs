//! What a thing in an interface *is*, as opposed to where it is or what it looks like.
//!
//! One vocabulary, three answers. A screen reader on the desktop is told a box is the navigation; a document backend makes it a `<nav>`; a terminal writes it into a plain-text reading of the screen. None of the three is the source: the widget said what it was, once, and each target says that in its own idiom.
//!
//! ## Why these words and not HTML's
//!
//! The names here are the ARIA roles, which is what HTML's sectioning elements are a shorthand *for* — `<header>` is `banner`, `<nav>` is `navigation`, `<main>` is `main`. Taking the roles rather than the tags is what keeps this from being a web vocabulary that native has to translate out of: AccessKit models the same set, so the desktop mapping is as exact as the document one, and an application never writes a tag.
//!
//! ## Why it is its own crate
//!
//! `platform-core` and `renderer-core` are siblings — neither may depend on the other — and both need this. It lived in both, differently, which is how a checkbox came to be announced as a checkbox on the desktop and drawn as an anonymous box in a browser.

#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![warn(rustdoc::broken_intra_doc_links)]

use std::sync::Arc;

mod chord;
mod colors;
mod destination;
mod direction;
mod entry;
mod facts;
mod ids;
mod key;
mod key_position;
mod key_press;
mod key_sets;
mod keys;
mod layer;
mod locale_tag;
mod location;
mod outline;
mod pointer;
mod reading;
mod uri;
pub mod wire;

pub use chord::{Chord, ChordError, KeySequence, KeySequenceError, KeyboardConvention};
pub use colors::ForcedColors;
#[doc(hidden)]
pub use icu_locale_core as __icu;

pub use destination::{CurrentKind, Destination};
pub use direction::Direction;
pub use entry::{Autofill, Characters, LetterCase, TextKind, decimal_digit};
pub use facts::{Fact, Needed};
pub use geometry_core::Axis;
pub use ids::{ElementId, SurfaceKey};
pub use key::{Delivery, Key, ModifiersState, NamedKey};
pub use key_position::KeyPosition;
pub use key_press::{KeyPress, KeyReading};
pub use key_sets::{consumes, key_member, member_keys, press_keys};
pub use keys::{ChordModifiers, ConsumedKeys};
pub use layer::{LayerMark, Modal};
pub use locale_tag::{LocaleTag, LocaleTagError};
pub use location::Location;
pub use outline::{HeadingLevel, Positioning, SetPosition};
pub use pointer::PointerReach;
pub use reading::{NumericValue, NumericValueError, SortDirection, Value};
pub use uri::{DEFAULT_URI_SCHEMES, DENIED_URI_SCHEMES, RouteAddress, Uri, UriError, UriSchemes};

/// What a box is.
///
/// Deliberately not open-ended. Each variant has to earn itself by changing what at least one target does with it — a role that lands on the same element with the same attributes and the same announcement is a role that does not exist.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub enum Role {
    /// A box that only groups. The overwhelming majority, and the right answer when nothing else fits: saying nothing is better than saying something wrong.
    #[default]
    Group,

    // The regions a screen is made of: what a reader jumps between and a document sections with.
    /// The screen's own banner: a title bar, a masthead, the row that identifies the application.
    Banner,
    /// A set of links or destinations.
    Navigation,
    /// The one region that is what this screen is *for*. At most one per screen.
    Main,
    /// Supporting content beside the main one — a sidebar, a table of contents, a properties panel.
    Complementary,
    /// The closing region: authorship, version, links away.
    ContentInfo,
    /// A self-contained piece that would still make sense lifted out of the screen it is on.
    Article,
    /// A thematic grouping, usually under a heading.
    Section,
    /// Controls that are filled in and submitted together.
    Form,
    /// A form whose purpose is searching.
    Search,
    /// A set of controls under one name, such as a form's field group or the rows of a list or a menu under their heading: a reader entering it hears its name and what describes it, and what it holds is read inside it. Never a region a reader jumps to.
    NamedGroup,
    /// A heading, and how deep.
    Heading(HeadingLevel),
    /// A list of comparable things, and one of them.
    List,
    /// One item of a [`List`](Self::List).
    ListItem,
    /// A region that scrolls its content.
    ScrollArea,
    /// A box whose content is drawn rather than laid out: a bitmap, vector art, an immediate-mode canvas.
    ///
    /// Everything under it is geometry in the box's own coordinates. A target that draws pixels ignores the distinction; one that builds a document cannot, because it can draw those but not place them.
    Drawing,
    /// A window within the screen that takes the interaction until it is dismissed.
    Dialog,
    /// A dialog that interrupts and asks for an answer before work goes on.
    AlertDialog,

    // The things a person operates.
    /// Something pressable, whatever it is drawn as. The right answer for anything whose whole meaning is "activating this does something".
    Button,
    /// A link, with where it goes: carried in the role rather than beside it, so nothing but a link can go somewhere.
    Link(Link),
    /// Carries a checked state that is part of what it is, not of what it looks like.
    CheckBox,
    /// The set [`Radio`](Self::Radio)s are chosen from, and what names the set: one stop in the tab order, walked with the arrows.
    RadioGroup,
    /// One of a set where choosing it unchooses the others.
    Radio,
    /// A checkbox that reads as a switch: on or off rather than ticked or not.
    Switch,
    /// The row a set of [`Tab`](Self::Tab)s sits in, and what names the set.
    TabList,
    /// Picks one of several panels.
    Tab,
    /// The panel a [`Tab`](Self::Tab) picks.
    TabPanel,
    /// The panel [`MenuItem`](Self::MenuItem)s are chosen from: a context menu, the list a menu button drops.
    Menu,
    /// A bar of menus, File, Edit and View: one Tab stop whose items are [`MenuItem`](Self::MenuItem)s that each open a [`Menu`](Self::Menu), walked with the arrows along the bar.
    MenuBar,
    /// A row of a menu: an action, run when it is chosen.
    MenuItem,
    /// A row of a menu that carries a tick of its own, toggled when it is chosen.
    MenuItemCheckBox,
    /// A row of a menu that is one of a set of mutually exclusive choices: choosing it unchooses the others.
    MenuItemRadio,
    /// The list [`Option`](Self::Option)s are chosen from: what a select opens, the results a search field filters.
    ListBox,
    /// A choice in a [`ListBox`](Self::ListBox), selected or not.
    Option,
    /// A continuous value dragged along a track.
    Slider,
    /// A discrete value with a step, typed or nudged.
    SpinButton,
    /// A single-line field.
    TextInput,
    /// A multi-line editor.
    MultilineTextInput,
    /// Opens a list of choices and names the current one.
    ComboBox,
    /// A field of one line whose text filters a list of choices it opens, the keyboard staying in the field while a cursor walks the list.
    EditableComboBox,
    /// A region that reads as one thing and can be collapsed.
    Disclosure,
    /// How far along something is.
    ProgressBar,
    /// How full something stands between two ends, with no work going on: the room taken on a disk, the charge of a battery.
    Meter,
    /// A hierarchy of rows that expand and collapse, such as a file or component tree. Its rows are [`TreeItem`](Self::TreeItem)s.
    Tree,
    /// Rows of cells read across as well as down and walked with all four arrows, one Tab stop whose cursor goes from cell to cell: data whose rows are chosen or acted on. Its rows are [`Row`](Self::Row)s holding [`GridCell`](Self::GridCell)s.
    Grid,
    /// Rows of cells read across as well as down, which a reader walks with its own table commands: data shown, no control. Its rows are [`Row`](Self::Row)s holding [`Cell`](Self::Cell)s.
    Table,
    /// A row of a [`Grid`](Self::Grid) or a [`Table`](Self::Table), holding its [`ColumnHeader`](Self::ColumnHeader)s or its cells, one of which may be its [`RowHeader`](Self::RowHeader); selected when the grid selects rows.
    Row,
    /// A run of the [`Row`](Self::Row)s of a [`Grid`](Self::Grid) or a [`Table`](Self::Table) under one name, as the rows a list shows under one heading: a reader entering it hears its name, and the rows in it keep their places among all the grid's.
    RowGroup,
    /// One cell of a [`Grid`](Self::Grid)'s [`Row`](Self::Row), read with the header of its column, which the grid's cursor rests on.
    GridCell,
    /// One cell of a [`Table`](Self::Table)'s [`Row`](Self::Row), read with the header of its column.
    Cell,
    /// The cell that names a column, and says which way the rows are sorted by it.
    ColumnHeader,
    /// The cell of a [`Row`](Self::Row) of a [`Grid`](Self::Grid) or a [`Table`](Self::Table) that names the row, read beside the others as a reader goes down their column.
    RowHeader,
    /// A row of a [`Tree`](Self::Tree): chosen, and expanded or collapsed when it has children.
    TreeItem,
    /// A hierarchy of rows that expand and collapse, read across as well as down: a tree whose rows hold more than one cell, such as an action beside each node, walked from cell to cell as a [`Grid`](Self::Grid) is. Its rows are [`TreeRow`](Self::TreeRow)s holding [`GridCell`](Self::GridCell)s.
    TreeGrid,
    /// A row of a [`TreeGrid`](Self::TreeGrid): chosen, expanded or collapsed when it has children, and placed at its level among its siblings as a [`TreeItem`](Self::TreeItem) is, holding its [`GridCell`](Self::GridCell)s.
    TreeRow,
    /// A row of controls that is one Tab stop and is walked with the arrows.
    Toolbar,
    /// The draggable divider between two panes, moved with the arrows as well as by pointer.
    Splitter,
    /// Text that reports the application's state and is announced when it changes without taking focus: "Saved", "3 results".
    Status,
    /// A feed of entries added over time, newest last, announced as they arrive without taking focus: a console, a build output.
    Log,
    /// A message that needs the reader's attention now, announced at once over whatever is being read without taking focus: an error, a warning that cannot wait.
    Alert,
    /// A rule between parts of what is shown, as between the groups of a menu or the sections of a panel: no control, holding nothing, said so a reader knows where one part ends. Its orientation says which way it runs. The rule a person drags is a [`Splitter`](Self::Splitter).
    Separator,
    /// Not a control at all: text the interface is showing. Never focusable — it is here because a reader given only the buttons cannot say what the buttons are for.
    Label,
    /// Keys a person presses, shown as a hint beside the command they run: `Ctrl+K`, a sequence of chords. Read as text, its name in place of what it draws; never focusable. A document writes it as `<kbd>`, which has no ARIA role of its own.
    KeyboardInput,
}

impl Role {
    /// Whether this is one of the regions a screen is made of, rather than something operated or shown.
    ///
    /// The distinction a document backend needs to decide between a sectioning element and a `<div>`, and the one a reader needs to offer "jump to region".
    pub fn is_region(&self) -> bool {
        matches!(
            self,
            Self::Banner
                | Self::Navigation
                | Self::Main
                | Self::Complementary
                | Self::ContentInfo
                | Self::Article
                | Self::Section
                | Self::Form
                | Self::Search
        )
    }

    /// Whether a person operates this, as opposed to reading it.
    pub fn is_control(&self) -> bool {
        matches!(
            self,
            Self::Button
                | Self::Link(_)
                | Self::CheckBox
                | Self::Radio
                | Self::Switch
                | Self::Tab
                | Self::MenuItem
                | Self::MenuItemCheckBox
                | Self::MenuItemRadio
                | Self::Option
                | Self::Slider
                | Self::SpinButton
                | Self::TextInput
                | Self::MultilineTextInput
                | Self::ComboBox
                | Self::EditableComboBox
                | Self::Disclosure
                | Self::TreeItem
                | Self::GridCell
                | Self::Splitter
        )
    }

    /// Whether a box of this role can be the current one of its set: a control, a link among them, or a row of a list, a grid or a tree, as the chosen one of buttons that each open the same menu. A box no one operates and no row, a region, a group or a plain box, is the current one of nothing, and says so to no reader.
    pub fn takes_current(&self) -> bool {
        self.is_control() || matches!(self, Self::Row | Self::TreeRow | Self::ListItem)
    }

    /// Whether this is a dialog, one that asks for an answer or not: a window that takes the interaction until it is dismissed.
    pub fn is_dialog(&self) -> bool {
        matches!(self, Self::Dialog | Self::AlertDialog)
    }

    /// Whether an application may say a box is this from outside the widget that made it, as a component call's `role:` does.
    ///
    /// The roles that only describe the box and ask nothing of what it holds: a region, an article, a heading, a live region, an item of the list the call sits in, or a plain group. A role a person operates decides how the keyboard reaches the box and what pressing it does; a list, a grid, a menu or a tab list promises what the boxes inside it are; a dialog, a scroll area or a drawing changes how the box is reached or drawn. Only the widget can keep any of those, so laid over its box from outside each would be a lie.
    pub fn is_annotatable(&self) -> bool {
        self.is_region()
            || matches!(
                self,
                Self::Group
                    | Self::Heading(_)
                    | Self::ListItem
                    | Self::Status
                    | Self::Log
                    | Self::Alert
            )
    }

    /// What a box the widget made as this is once an application said it is `said`: `said` when that is [annotatable](Self::is_annotatable) and the box is no more than a group or a region itself, this otherwise. A control, a heading, a list or anything else the widget made it stays that, so what a reader is told never contradicts how the box behaves.
    pub fn annotated(self, said: Option<Role>) -> Role {
        match said {
            Some(said) if said.is_annotatable() && (self == Self::Group || self.is_region()) => {
                said
            }
            _ => self,
        }
    }

    /// Whether a named box with this role is read as its name in place of the words drawn inside it: a box with no role of its own, such as a counter showing "3" and named "3 unread comments", or keys shown as a hint, named "Ctrl+K, then S" over caps drawing each key, is one thing said once, so a run of text inside it that no control owns is not read on its own, and so is a cell of a table, or a column's header that is no control, named for what a reader should hear of it: a header named by its column alone though it holds the splitter that resizes it. The controls inside it keep their own names and stay reachable. A box with a role, such as a dialog or a list, holds what it draws under its name instead. Every target applies this one rule, so the same item is announced the same wherever it is read.
    pub fn name_replaces_content(&self) -> bool {
        matches!(
            self,
            Self::Group | Self::KeyboardInput | Self::Cell | Self::ColumnHeader | Self::RowHeader
        )
    }

    /// Whether the words drawn inside a control of this role say what it holds: a field's text, the choice a select shows. A reader is told them as the control's value, as a document reads the text inside such an element.
    pub fn draws_its_value(&self) -> bool {
        self.draws_what_was_typed() || *self == Self::ComboBox
    }

    /// Whether a control of this role is named by the words drawn inside it, as ARIA's "name from content" says: a button or a tab is called what it shows. The words inside a field, a select, a slider, a spin button or a splitter show what it holds instead, so they name such a control only while it has no [label](Semantics::label) of its own. Every target applies this one rule.
    pub fn is_named_by_its_content(&self) -> bool {
        !matches!(
            self,
            Self::Slider
                | Self::SpinButton
                | Self::TextInput
                | Self::MultilineTextInput
                | Self::ComboBox
                | Self::EditableComboBox
                | Self::Splitter
        )
    }

    /// Whether a control of this role, opening `popup`, names the box it [controls](Semantics::controls) when that box has no name of its own: the list a select opens is that select's choices and the menu a menu button or a submenu row opens is that control's, so a reader entering either hears whose. Every target applies this one rule, so the box is called the same wherever it is read.
    pub fn names_what_it_controls(&self, popup: Option<HasPopup>) -> bool {
        matches!(self, Self::ComboBox | Self::EditableComboBox) || popup == Some(HasPopup::Menu)
    }

    /// Whether what a control of this role draws is the text typed into it, which is its value and never its name: a field nobody named stays unnamed on every target, as a document leaves an `<input>` with no label unnamed.
    pub fn draws_what_was_typed(&self) -> bool {
        matches!(
            self,
            Self::TextInput | Self::MultilineTextInput | Self::EditableComboBox
        )
    }

    /// Whether a box of this role stands somewhere between bounds, which a reader is told as a number or as the words given for it: a slider, a spin button, a splitter, a progress bar, a meter. A field's or a select's value is the text it shows instead.
    pub fn is_range(&self) -> bool {
        matches!(
            self,
            Self::Slider | Self::SpinButton | Self::ProgressBar | Self::Meter | Self::Splitter
        )
    }

    /// The name this role goes by in markup and in a stylesheet — the ARIA role, which is also what an application writes in `.rsx`.
    ///
    /// One table rather than one per target: a name that parses and a name that is announced must be the same word, or an author has learned two vocabularies for one idea.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Group => "group",
            Self::Banner => "banner",
            Self::Navigation => "navigation",
            Self::Main => "main",
            Self::Complementary => "complementary",
            Self::ContentInfo => "contentinfo",
            Self::Article => "article",
            Self::Section => "section",
            Self::Form => "form",
            Self::Search => "search",
            Self::NamedGroup => "namedgroup",
            Self::Heading(_) => "heading",
            Self::List => "list",
            Self::ListItem => "listitem",
            Self::ScrollArea => "scrollarea",
            Self::Drawing => "drawing",
            Self::Dialog => "dialog",
            Self::AlertDialog => "alertdialog",
            Self::Button => "button",
            Self::Link(_) => "link",
            Self::CheckBox => "checkbox",
            Self::RadioGroup => "radiogroup",
            Self::Radio => "radio",
            Self::Switch => "switch",
            Self::TabList => "tablist",
            Self::Tab => "tab",
            Self::TabPanel => "tabpanel",
            Self::Menu => "menu",
            Self::MenuBar => "menubar",
            Self::MenuItem => "menuitem",
            Self::MenuItemCheckBox => "menuitemcheckbox",
            Self::MenuItemRadio => "menuitemradio",
            Self::ListBox => "listbox",
            Self::Option => "option",
            Self::Slider => "slider",
            Self::SpinButton => "spinbutton",
            Self::TextInput => "textbox",
            Self::MultilineTextInput => "textbox",
            Self::ComboBox | Self::EditableComboBox => "combobox",
            Self::Disclosure => "button",
            Self::ProgressBar => "progressbar",
            Self::Meter => "meter",
            Self::Tree => "tree",
            Self::TreeItem => "treeitem",
            Self::TreeGrid => "treegrid",
            Self::TreeRow => "row",
            Self::Grid => "grid",
            Self::Table => "table",
            Self::Row => "row",
            Self::RowGroup => "rowgroup",
            Self::GridCell => "gridcell",
            Self::Cell => "cell",
            Self::ColumnHeader => "columnheader",
            Self::RowHeader => "rowheader",
            Self::Toolbar => "toolbar",
            Self::Splitter => "splitter",
            Self::Status => "status",
            Self::Log => "log",
            Self::Alert => "alert",
            Self::Separator => "separator",
            Self::Label => "label",
            Self::KeyboardInput => "keyboardinput",
        }
    }

    /// How urgently a reader announces a change inside a box of this role, or `None` for a role whose changes it is not told of unasked.
    ///
    /// Read through the role rather than set beside it, so an alert can never be announced politely nor a status interrupt.
    pub fn live(&self) -> Option<Live> {
        match self {
            Self::Status | Self::Log => Some(Live::Polite),
            Self::Alert => Some(Live::Assertive),
            _ => None,
        }
    }

    /// What [`Semantics::toggled`] means on this role, or `None` for a role that carries no on/off state.
    ///
    /// One flag read through the role, as AccessKit models it, rather than a flag per meaning: a pressed checkbox or a checked tab is a state no target can say, and a single flag cannot be set to one.
    pub fn toggle_kind(&self) -> Option<ToggleKind> {
        match self {
            Self::CheckBox
            | Self::Radio
            | Self::Switch
            | Self::MenuItemCheckBox
            | Self::MenuItemRadio => Some(ToggleKind::Checked),
            Self::Button => Some(ToggleKind::Pressed),
            Self::Tab
            | Self::TreeItem
            | Self::Option
            | Self::Row
            | Self::TreeRow
            | Self::GridCell
            | Self::RowHeader
            | Self::ColumnHeader => Some(ToggleKind::Selected),
            Self::Disclosure => Some(ToggleKind::Expanded),
            _ => None,
        }
    }

    /// Whether a box of this role carries a check apart from its own on/off state, in [`Semantics::checked`]: a tree row or an option is chosen, as its [`toggle_kind`](Self::toggle_kind) says, and at once ticked, unticked or partly ticked. `false` for a role whose own state is the check, which [`Semantics::toggled`] says, and for every role a reader has no word for a check on.
    pub fn checks_apart(&self) -> bool {
        matches!(self, Self::TreeItem | Self::Option)
    }

    /// Which numbers of a [`SetPosition`] an item of this role says, or `None` for a role that says none: a heading's level is its role, and a box that is no item of a set has no place in one.
    pub fn positioning(&self) -> Option<Positioning> {
        match self {
            Self::TreeItem | Self::TreeRow | Self::ListItem => Some(Positioning::Nested),
            Self::Option
            | Self::MenuItem
            | Self::MenuItemCheckBox
            | Self::MenuItemRadio
            | Self::Radio
            | Self::Tab
            | Self::Article => Some(Positioning::InSet),
            Self::Row => Some(Positioning::GridRow),
            _ => None,
        }
    }

    /// The link this role is, or `None` for every role but [`Link`](Self::Link).
    pub fn link(&self) -> Option<&Link> {
        match self {
            Self::Link(link) => Some(link),
            _ => None,
        }
    }

    /// Whether `other` is the same role as this one, whatever either link goes to: what a reader is told a box is, not where it leads.
    pub fn is_same_role(&self, other: &Role) -> bool {
        match (self, other) {
            (Self::Link(_), Self::Link(_)) => true,
            _ => self == other,
        }
    }

    /// The role a name spells, for the one place a name arrives as text: what an application wrote.
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "group" => Self::Group,
            "banner" => Self::Banner,
            "navigation" => Self::Navigation,
            "main" => Self::Main,
            "complementary" => Self::Complementary,
            "contentinfo" => Self::ContentInfo,
            "article" => Self::Article,
            "section" => Self::Section,
            "form" => Self::Form,
            "search" => Self::Search,
            "namedgroup" => Self::NamedGroup,
            "h1" => Self::Heading(HeadingLevel::One),
            "h2" => Self::Heading(HeadingLevel::Two),
            "h3" => Self::Heading(HeadingLevel::Three),
            "h4" => Self::Heading(HeadingLevel::Four),
            "h5" => Self::Heading(HeadingLevel::Five),
            "h6" => Self::Heading(HeadingLevel::Six),
            "list" => Self::List,
            "listitem" => Self::ListItem,
            "scrollarea" => Self::ScrollArea,
            "drawing" => Self::Drawing,
            "dialog" => Self::Dialog,
            "alertdialog" => Self::AlertDialog,
            "button" => Self::Button,
            "link" => Self::Link(Link::default()),
            "checkbox" => Self::CheckBox,
            "radiogroup" => Self::RadioGroup,
            "radio" => Self::Radio,
            "switch" => Self::Switch,
            "tablist" => Self::TabList,
            "tab" => Self::Tab,
            "tabpanel" => Self::TabPanel,
            "menu" => Self::Menu,
            "menubar" => Self::MenuBar,
            "menuitem" => Self::MenuItem,
            "menuitemcheckbox" => Self::MenuItemCheckBox,
            "menuitemradio" => Self::MenuItemRadio,
            "listbox" => Self::ListBox,
            "option" => Self::Option,
            "slider" => Self::Slider,
            "spinbutton" => Self::SpinButton,
            "textbox" => Self::TextInput,
            "multilinetextbox" => Self::MultilineTextInput,
            "combobox" => Self::ComboBox,
            "disclosure" => Self::Disclosure,
            "progressbar" => Self::ProgressBar,
            "meter" => Self::Meter,
            "tree" => Self::Tree,
            "treeitem" => Self::TreeItem,
            "treegrid" => Self::TreeGrid,
            "grid" => Self::Grid,
            "table" => Self::Table,
            "row" => Self::Row,
            "rowgroup" => Self::RowGroup,
            "gridcell" => Self::GridCell,
            "cell" => Self::Cell,
            "columnheader" => Self::ColumnHeader,
            "rowheader" => Self::RowHeader,
            "toolbar" => Self::Toolbar,
            "splitter" => Self::Splitter,
            "status" => Self::Status,
            "log" => Self::Log,
            "alert" => Self::Alert,
            "separator" => Self::Separator,
            "label" => Self::Label,
            "keyboardinput" => Self::KeyboardInput,
            _ => return None,
        })
    }
}

/// What a [`Role::Link`] says beyond being one: where it goes.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct Link {
    /// Where the link goes. `None` while it has nowhere to go: its destination reads none right now, or this side's policy refused it.
    pub destination: Option<Destination>,
}

impl Link {
    /// A link to `destination`.
    pub fn to(destination: Destination) -> Self {
        Self {
            destination: Some(destination),
        }
    }
}

/// What a control's on/off state is, as its [`Role::toggle_kind`] decides.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ToggleKind {
    /// A checkbox ticked, a radio chosen, a switch on, a menu row ticked or chosen.
    Checked,
    /// A toggle button held down: a button that stays pressed until pressed again, such as bold in a toolbar.
    Pressed,
    /// The tab whose panel is showing, the chosen row of a tree, or the chosen option of a list box.
    Selected,
    /// A disclosure whose content is showing.
    Expanded,
}

/// The on/off state a control is in, read through its role's [`Role::toggle_kind`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Toggled {
    /// Not on.
    Off,
    /// On.
    On,
    /// Partly on: a checkbox standing for a set of which some are ticked, a toggle button whose selection is partly bold. Said only by a checked or a pressed state; a selection or an expansion is there or not, so a mixed one is said as off.
    Mixed,
}

impl From<bool> for Toggled {
    fn from(on: bool) -> Self {
        if on { Self::On } else { Self::Off }
    }
}

/// How urgently a reader announces a change inside a live region, as ARIA's `aria-live` says it; see [`Role::live`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Live {
    /// Once the reader has finished what it is saying.
    Polite,
    /// At once, cutting off what it is saying.
    Assertive,
}

impl Live {
    /// The value ARIA's `aria-live` takes for it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Polite => "polite",
            Self::Assertive => "assertive",
        }
    }
}

/// The value ARIA's `aria-live` takes for a box of `role`, `off` where it is `silent`, and `None` where it says neither.
pub fn aria_live(role: &Role, silent: bool) -> Option<&'static str> {
    match silent {
        true => Some("off"),
        false => role.live().map(Live::as_str),
    }
}

/// Which saying of its words a live region is at, counted by the region: every target announces a region whose saying moves on, even when the words are the ones it said last, as a list says "Position 4 of 4" again when a step past its end is refused.
///
/// The words alone cannot say it: a reader is told of a change, and the same words said twice are no change.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Utterance(u32);

impl Utterance {
    /// The first thing a region says.
    pub const FIRST: Self = Self(0);

    /// The saying after this one, wrapping after the last a `u32` counts, which is still a saying unlike the one before it.
    pub fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }

    /// How many sayings came before this one, wrapped as [`next`](Self::next) wraps: what a target that names each saying apart builds its name from.
    pub fn count(self) -> u32 {
        self.0
    }

    /// The saying [`count`](Self::count) gave as `count`.
    pub fn from_count(count: u32) -> Self {
        Self(count)
    }
}

/// What a control opens, as ARIA's `aria-haspopup` says it: a reader names the kind before the control is pressed, so the user knows what Enter is about to put in front of them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum HasPopup {
    /// A menu of commands: what a menu button drops and a submenu row opens.
    Menu,
    /// A list of options to choose one from: what a select's combobox opens.
    ListBox,
    /// A panel of controls of its own, which takes the keyboard while it is open: what a popover's trigger opens.
    Dialog,
}

impl HasPopup {
    /// The value ARIA's `aria-haspopup` takes for it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Menu => "menu",
            Self::ListBox => "listbox",
            Self::Dialog => "dialog",
        }
    }
}

/// What a box is, and what should be said about it.
///
/// Carried alongside geometry rather than inside it: two boxes with the same rect can mean entirely different things, and the thing that draws them needs both.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct Semantics {
    /// What the box is.
    pub role: Role,
    /// What a reader calls the kind of box it is, in place of the word its role carries, for a box the role says too little about: a region that is a carousel, a group that is one of its slides. `None` leaves the role's own word.
    pub role_description: Option<Arc<str>>,
    /// The name assistive technology reads, when the box's own content is not it — an icon-only button.
    ///
    /// Left `None` wherever the drawn text already says it, which is the common case and the one that cannot fall out of step with what is on screen.
    pub label: Option<Arc<str>>,
    /// What a reader says after the name, role and state, as help rather than identity: the hint under a field, the message that says why it is invalid, a tooltip's text. `None` where nothing more is said.
    pub description: Option<Arc<str>>,
    /// Whether the box is where the keyboard currently is.
    ///
    /// A target that draws its own focus ring does not need telling; one that hands the box to a document does, because the document has a focus of its own and the two must be the same box.
    pub focused: bool,
    /// The on/off state a control that carries one is in — on, off or mixed; what that state is — checked, pressed, selected, expanded — is its role's [`Role::toggle_kind`]. `None` for the roles that have no such state — never a default of [`Toggled::Off`] for the ones that do, which announces every checkbox as unticked.
    pub toggled: Option<Toggled>,
    /// Whether the box is present but not operable. Announced rather than hidden: a control that is genuinely not there is absent instead.
    pub disabled: bool,
    /// Whether what a field holds fails its checks, so a reader says so before the person moves on.
    pub invalid: bool,
    /// Whether a field must be filled in before what it belongs to can be submitted.
    pub required: bool,
    /// Whether a field shows a value the person can read, select and copy but not change. Unlike [`disabled`](Self::disabled), it still takes focus.
    pub readonly: bool,
    /// Whether the control is at work on what it was last asked and does not take another press until it is done, as a button showing a spinner.
    pub busy: bool,
    /// What the box does with the pointer over it.
    pub pointer: PointerReach,
    /// How the keyboard reaches the box. `None` for a box that cannot hold focus.
    pub focusable: Option<Focusable>,
    /// The language the box and everything under it is written in, where it differs from the one around it. `None` inherits.
    pub lang: Option<LocaleTag>,
    /// The direction the box and everything under it is laid out and read in, where it says one of its own. `None` inherits.
    pub direction: Option<Direction>,
    /// Whether assistive technology skips the box and everything under it. Still drawn and still operable by pointer: this is what a reader is told, not what is on screen.
    pub hidden: bool,
    /// The name a [`Destination::PageAnchor`] reaches this box by: a place on the page.
    pub page_anchor: Option<Arc<str>>,
    /// What a control shows as its value: where a slider stands, what a field holds, the choice a select has made. `None` for a box that carries none.
    pub value: Option<Value>,
    /// The axis a splitter, slider or other oriented control runs along. `None` where the role has no axis or none was declared.
    pub orientation: Option<Axis>,
    /// Whether a row that has rows under it shows them; apart from [`toggled`](Self::toggled) because a tree row is selected and expanded at once. `None` for a leaf and for every role that does not expand this way.
    pub expanded: Option<bool>,
    /// Whether a row that is chosen or not also carries a check, and whether it is ticked, unticked or partly ticked; apart from [`toggled`](Self::toggled) because a tree row is selected and checked at once. Said only on a role that [`checks_apart`](Role::checks_apart); `None` for a row without a check and for every other role.
    pub checked: Option<Toggled>,
    /// Where an item sits in its hierarchy and among its siblings. `None` where a reader can count that for itself.
    pub position: Option<SetPosition>,
    /// The box under this one, that the keyboard's cursor rests on while focus stays here: the row of a tree, the item of a toolbar. `None` where there is no cursor, or its box is not built.
    pub active_descendant: Option<ElementId>,
    /// The box whose content this one decides: the list a combobox opens, the panel a menu button drops. Its [`active_descendant`](Self::active_descendant) may rest inside that box rather than under this one. `None` where it controls nothing, or that box is not built.
    pub controls: Option<ElementId>,
    /// The box whose words say more of this one, after its own description: a note drawn beside a field's label, such as a tag saying it is recommended. Read as the words drawn inside it now, wherever in the frame it is. `None` where nothing else describes it, or that box is not built.
    pub described_by: Option<ElementId>,
    /// What the box opens: the menu a menu button drops, the list a combobox opens. `None` where it opens nothing.
    pub has_popup: Option<HasPopup>,
    /// The chord that runs the same command as the box, in `aria-keyshortcuts` syntax. `None` where it declared none.
    pub keyboard_shortcut: Option<Arc<str>>,
    /// Which way the rows of a grid are sorted by the column a [`ColumnHeader`](Role::ColumnHeader) names. `None` on the header of every column they are not sorted by, and on every other role.
    pub sort: Option<SortDirection>,
    /// Whether a list box, a grid or a tree lets more than one of its items be chosen at once, so a reader says so and expects every item to say whether it is chosen. `false` for every other box.
    pub multiselectable: bool,
    /// Whether the box is the current one of its set: the page being shown among links to pages, the place on the page the reader is at, the chosen one of buttons that each open the same menu. Read through [`current_kind`](Self::current_kind), since what a link is the current one of is its destination's to say.
    pub current: bool,
    /// Set on each box a layer drawn over the page is made of, and says which kind. `None` on every other box, those inside it included.
    pub layer: Option<LayerMark>,
    /// Which saying of its name a live region is at, where the region [counts its sayings](Annotation::utterance): a new one is announced even when the name is the same. `None` on a region announced only as its words change, and on every other box.
    pub utterance: Option<Utterance>,
    /// Whether changes inside the box are kept from being announced, whatever live region it is in: what it holds is still read where it stands. The nearest box saying either way decides, so a live region inside it still speaks.
    pub silent: bool,
}

/// What an application said about a box, laid over what the widget derived.
///
/// Apart from [`Semantics`] because it is authored rather than derived: a widget knows it is a checkbox and whether it is ticked, but only the application knows the word a row of drawn letters spells, which paragraph is in another language, or which box a link to "contact" means.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct Annotation {
    /// The name a reader says for the box, in place of what the widget derived. `None` leaves the widget's own.
    pub label: Option<Arc<str>>,
    /// What the box is, laid over what the widget made it as [`Role::annotated`] allows.
    pub role: Option<Role>,
    /// What a reader calls the kind of box it is, as [`Semantics::role_description`] says it. `None` leaves the role's own word.
    pub role_description: Option<Arc<str>>,
    /// The language the box and everything under it is written in. `None` leaves the one around it.
    pub lang: Option<LocaleTag>,
    /// The direction the box and everything under it is laid out and read in. `None` leaves the one around it.
    pub direction: Option<Direction>,
    /// Whether each text under the box reads in the direction its own first strong letter is written in ([`Direction::of_text`]), and in the one around it where it has none, while the boxes keep the one around them. `false` leaves the one around it.
    pub direction_from_text: bool,
    /// Whether readers skip the box and everything under it, as [`Semantics::hidden`] says it.
    pub hidden: bool,
    /// Skipped by readers while it goes by no `label`: artwork that only decorates until whoever places it says what it means.
    pub decorative: bool,
    /// The name a [`Destination::PageAnchor`] reaches the box by.
    pub page_anchor: Option<Arc<str>>,
    /// Said by the overlay the box is the top of rather than by the application: the box is a layer over the page, and which kind.
    pub layer: Option<LayerMark>,
    /// Said of a box that is color content, whatever the widget that made it is.
    pub forced_colors: ForcedColors,
    /// Which saying of its [`label`](Self::label) a live region is at, as [`Semantics::utterance`] says it. `None` leaves the region announced only as its words change.
    pub utterance: Option<Utterance>,
    /// Whether changes inside the box are kept from being announced, as [`Semantics::silent`] says it.
    pub silent: bool,
}

impl Annotation {
    /// Whether the annotation says nothing, so laying it over a box changes nothing.
    pub fn is_empty(&self) -> bool {
        self.label.is_none()
            && self.role.is_none()
            && self.role_description.is_none()
            && self.lang.is_none()
            && self.direction.is_none()
            && !self.direction_from_text
            && !self.hidden
            && !self.decorative
            && self.page_anchor.is_none()
            && self.layer.is_none()
            && self.forced_colors == ForcedColors::Adjust
            && self.utterance.is_none()
            && !self.silent
    }

    /// Whether a reader skips the box and everything under it: hidden outright, or decorative and named by nothing.
    pub fn hides(&self) -> bool {
        self.hidden || (self.decorative && self.label.is_none())
    }

    /// The saying a box of `role` is at by this annotation: its [`utterance`](Self::utterance) on a live region ([`Role::live`]), where a reader is told of it, and none on any other box, where it would mean nothing.
    pub fn utterance_of(&self, role: &Role) -> Option<Utterance> {
        self.utterance.filter(|_| role.live().is_some())
    }
}

/// How the keyboard reaches a focusable box, and what it keeps once there.
///
/// Carried on the box because a target that shares the keyboard with its host decides from it synchronously, before the app has seen the key: whether the host's own Tab order stops here, and which keys the host must not act on while the box is focused.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Focusable {
    /// Whether Tab stops here right now: registered as a stop, enabled, and reachable.
    pub tab_stop: bool,
    /// The keys the box keeps from the host while it has focus.
    pub consumes: ConsumedKeys,
}

impl Semantics {
    /// A plain grouping box: the default role, with nothing said.
    pub fn group() -> Self {
        Self::default()
    }

    /// A box of `role` with nothing else said.
    pub fn of(role: Role) -> Self {
        Self {
            role,
            ..Self::default()
        }
    }

    /// A box whose content is drawn rather than laid out, with the [`Role::Drawing`] role.
    pub fn drawing() -> Self {
        Self::of(Role::Drawing)
    }

    /// What the box is the current one of, once it is marked [`current`](Self::current): for a link, what its destination says, and nothing while it has nowhere to go; for any other box whose role [takes it](Role::takes_current), plainly the current one of its set; for one whose role does not, nothing.
    pub fn current_kind(&self) -> Option<CurrentKind> {
        match &self.role {
            _ if !self.current => None,
            Role::Link(link) => link.destination.as_ref().map(Destination::current_kind),
            role if role.takes_current() => Some(CurrentKind::Item),
            _ => None,
        }
    }

    /// Replaces the box's role.
    pub fn with_role(mut self, role: Role) -> Self {
        self.role = role;
        self
    }

    /// Sets the name a reader says for the box.
    pub fn with_label(mut self, label: impl Into<Arc<str>>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Sets the language the box is written in.
    pub fn with_lang(mut self, lang: LocaleTag) -> Self {
        self.lang = Some(lang);
        self
    }

    /// Makes readers skip the box and everything under it.
    pub fn hidden_from_readers(mut self) -> Self {
        self.hidden = true;
        self
    }

    /// Sets the name a [`Destination::PageAnchor`] reaches the box by.
    pub fn with_page_anchor(mut self, anchor: impl Into<Arc<str>>) -> Self {
        self.page_anchor = Some(anchor.into());
        self
    }

    /// What the widget derived, with what the application said on top: its label, role description, language and direction win, hiding and silence can only be added, its role is taken only where [`Role::annotated`] allows and the keyboard does not reach the box, which keeps the role the widget made it as, and its utterance only by a live region, as [`Annotation::utterance_of`] says.
    pub fn annotated(mut self, annotation: &Annotation) -> Self {
        if let Some(label) = &annotation.label {
            self.label = Some(label.clone());
        }
        if self.focusable.is_none() {
            self.role = self.role.annotated(annotation.role.clone());
        }
        if let Some(described) = &annotation.role_description {
            self.role_description = Some(described.clone());
        }
        if let Some(lang) = &annotation.lang {
            self.lang = Some(lang.clone());
        }
        if annotation.direction.is_some() {
            self.direction = annotation.direction;
        }
        self.hidden |= annotation.hides();
        if let Some(anchor) = &annotation.page_anchor {
            self.page_anchor = Some(anchor.clone());
        }
        if annotation.layer.is_some() {
            self.layer = annotation.layer;
        }
        if let Some(utterance) = annotation.utterance_of(&self.role) {
            self.utterance = Some(utterance);
        }
        self.silent |= annotation.silent;
        self
    }

    /// The value ARIA's `aria-live` takes for the box: how urgently its role [announces](Role::live) what changes in it, `off` where it is [silent](Self::silent), and `None` where it says neither.
    pub fn aria_live(&self) -> Option<&'static str> {
        aria_live(&self.role, self.silent)
    }

    /// Sets how the keyboard reaches the box.
    pub fn focusable(mut self, focusable: Focusable) -> Self {
        self.focusable = Some(focusable);
        self
    }

    /// The state a control is in, as the thing operating it reports it.
    pub fn in_state(mut self, focused: bool, toggled: Option<Toggled>, disabled: bool) -> Self {
        self.focused = focused;
        self.toggled = toggled;
        self.disabled = disabled;
        self
    }
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
