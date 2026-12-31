//! What the UI tells the platform about itself, for whatever is listening on the other side.
//!
//! Here rather than in the UI layer for the same reason [`Event`](crate::Event) is: it is the vocabulary the two ends share. The UI declares roles and names; the platform's accessibility API — AccessKit on the desktop — is what turns them into something a screen reader can read. Neither end owns the words.

use std::num::NonZeroU64;

use geometry_core::Rect;
use semantics_core::{Direction, ElementId, LocaleTag, SurfaceKey};

/// The vocabulary itself lives a layer down, where a renderer can reach it too: the desktop announcing a checkbox and a document drawing one have to be describing the same box.
pub use semantics_core::{
    Axis, CurrentKind, Fact, HasPopup, HeadingLevel, LayerMark, Link, Live, Modal, Needed,
    NumericValue, NumericValueError, Positioning, Role, SetPosition, SortDirection, ToggleKind,
    Toggled, Utterance, Value,
};

/// An opaque focus identity, one per focusable widget, as the surface that registered the widget numbers it.
///
/// Here rather than in the UI layer because it is what a snapshot names a control by, and so what a screen reader's request names it by on its way back.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct FocusId(pub u64);

/// Names a control in a snapshot: its [`FocusId`] in the surface that holds it, and the key of that surface when it is one nested in the frame the snapshot was read from.
///
/// Every surface numbers its controls from its own counter, so a focus id alone names a control of the window as readily as one of a nested surface; the key is what tells them apart. A surface nested deeper is named by its own key, so the struct stays flat however deep the nesting goes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AccessId {
    /// The surface the control belongs to; `None` for one of the surface the snapshot was read from.
    pub surface: Option<SurfaceKey>,
    /// The control's focus id in that surface.
    pub id: FocusId,
}

impl AccessId {
    const ID_BITS: u32 = 32;
    const ID_MASK: u64 = (1 << Self::ID_BITS) - 1;

    /// A control of the surface the snapshot was read from.
    pub fn own(id: FocusId) -> Self {
        Self { surface: None, id }
    }

    /// The id as one integer, for a platform whose accessibility layer names a node by one: the surface key above the low 32 bits, the focus id in them.
    ///
    /// Both are counters that stay far below `1 << 31`, so the top bit is always clear and a platform may keep it for nodes of its own.
    pub fn to_bits(self) -> u64 {
        let surface = self.surface.map_or(0, |key| key.0.get());
        (surface << Self::ID_BITS) | (self.id.0 & Self::ID_MASK)
    }

    /// The id [`to_bits`](Self::to_bits) wrote as `bits`.
    pub fn from_bits(bits: u64) -> Self {
        Self {
            surface: NonZeroU64::new(bits >> Self::ID_BITS).map(SurfaceKey),
            id: FocusId(bits & Self::ID_MASK),
        }
    }
}

/// What a node of a snapshot was read from: the box it is about, or the words or the link that box draws. The same one for as long as it is on screen, wherever it comes to stand and whatever it comes to say, so what a platform shows a reader for it stays the one the reader knows, a control and a line of text alike.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AccessOrigin {
    /// The surface that drew it; `None` for the surface the snapshot was read from.
    pub surface: Option<SurfaceKey>,
    /// The box in that surface; `None` for what is drawn in no box.
    pub element: Option<ElementId>,
    /// What of the box it is.
    pub part: AccessPart,
    /// Its place among the same parts of the box, from zero: the second link among its words is 1.
    pub nth: u32,
}

/// What of a box an [`AccessOrigin`] names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AccessPart {
    /// The box itself.
    Whole,
    /// Words it draws: a paragraph, or one stretch of a paragraph with boxes set among its words.
    Words,
    /// A link among the words it draws.
    Link,
}

/// One thing a screen reader can land on.
///
/// A snapshot is a list of these that is also a tree: each node names the one it sits in by [`parent`](Self::parent), and comes after it and before that one's next sibling. Read in order, the list is the reading order a reader walks; read by its parents, it is the nesting a reader steps into — a grid's rows and their cells, a list box's options, a dialog's content.
#[derive(Debug, Clone, PartialEq)]
pub struct AccessNode {
    /// What a request names the node by, for as long as the control it is lives. `None` for text and the rest of what is no control, which nothing is asked of.
    pub id: Option<AccessId>,
    /// What the node was read from, which tells it from every other of the snapshot and names it again in the next one.
    pub origin: AccessOrigin,
    /// The node this one sits in, by its place in the same snapshot, which is always before this one. `None` for a node the window holds directly.
    pub parent: Option<usize>,
    /// What kind of thing the node is, which decides how a reader announces it and what actions it takes.
    pub role: Role,
    /// What a reader calls the kind of thing the node is, in place of the word its role carries: a region that is a carousel, a group that is one of its slides. `None` says the role's own word.
    pub role_description: Option<String>,
    /// What a reader calls the node; empty when it has none.
    pub name: String,
    /// Window-absolute, which is the space every platform accessibility layer works in.
    pub rect: Rect,
    /// Whether the node holds the keyboard focus.
    pub focused: bool,
    /// `false` announces "unavailable"; a control that is genuinely not there is absent instead.
    pub enabled: bool,
    /// The on/off state a control that carries one is in — on, off or mixed — read through its role's [`Role::toggle_kind`]: checked, pressed, selected or expanded. `None` for the roles that have no such state — and never a default of [`Toggled::Off`] for the ones that do, which would announce every checkbox as unticked.
    pub toggled: Option<Toggled>,
    /// What the control shows as its value: where a slider stands and between which bounds, what a field holds, the choice a select has made.
    ///
    /// Without it a slider announces "Volume, slider" and stops — the reader can say what the control is and not what it says, which is the one thing a value control exists to report. `None` for a node that carries none.
    pub value: Option<Value>,
    /// What a reader says after the name, role and state, as help rather than identity: a field's hint, why it is invalid. `None` where nothing more is said.
    pub description: Option<String>,
    /// Whether what a field holds fails its checks.
    pub invalid: bool,
    /// Whether a field must be filled in before what it belongs to can be submitted.
    pub required: bool,
    /// Whether a field shows a value that can be read and copied but not changed.
    pub readonly: bool,
    /// Whether the control is at work on what it was last asked and does not take another press until it is done.
    pub busy: bool,
    /// The language the node is in, where the application said. `None` is the surface's own.
    pub lang: Option<LocaleTag>,
    /// The direction the node is laid out and read in, where a box around it said one. `None` is the surface's own.
    pub direction: Option<Direction>,
    /// The axis a control that has one runs along: the bar of a splitter, the track of a slider. `None` for every role without an axis.
    pub orientation: Option<Axis>,
    /// Whether a tree row with rows under it shows them. `None` for a leaf and for every role that does not expand this way.
    pub expanded: Option<bool>,
    /// Whether a row that is chosen or not also carries a check, ticked, unticked or partly ticked: a tree row selected and checked at once. Said only on a role that [`checks_apart`](Role::checks_apart); `None` for a row without a check and for every other role.
    pub checked: Option<Toggled>,
    /// The level, and the place among its siblings, of an item a reader cannot count for itself: a row of a virtualized tree.
    pub position: Option<SetPosition>,
    /// The [`id`](Self::id) of the node in this snapshot that the keyboard's cursor rests on while this one keeps focus: the row of a tree, the item of a toolbar. A reader announces it as though it held focus itself.
    pub active_descendant: Option<AccessId>,
    /// The [`id`](Self::id) of the node in this snapshot whose content this one decides: the list a combobox opens, the menu a button drops.
    pub controls: Option<AccessId>,
    /// What the node opens: the menu a menu button drops, the list a combobox opens. `None` for a node that opens nothing.
    pub has_popup: Option<HasPopup>,
    /// The chord that runs the same command as the node, in `aria-keyshortcuts` syntax (`Control+Shift+Z`). `None` for a node with no such key.
    pub keyboard_shortcut: Option<String>,
    /// Which way the rows of a grid are sorted by the column a header names. `None` on every other node.
    pub sort: Option<SortDirection>,
    /// Whether a list box, a grid or a tree lets more than one of its items be chosen at once.
    pub multiselectable: bool,
    /// What the node is the current one of, marked so among its set: the page being shown for a link to a page, the chosen one of buttons that each open the same menu. `None` for a node that is not marked current.
    pub current: Option<CurrentKind>,
    /// Whether a dialog is inside a modal layer that is up, so a reader keeps to it as the keyboard does.
    pub modal: bool,
    /// Where the caret is, and what is selected, in the text a field holds as its [`value`](Self::value): what a reader follows as a person types and moves through it. `None` for every node but the field that holds the keyboard.
    pub selection: Option<TextSelection>,
    /// The character of the text a field holds as its [`value`](Self::value) that each of its lines after the first begins at, as the text is laid out: after a line break, and where the width wraps the line before. A reader moves through a field line by line as it is drawn. Empty for text laid out on one line, and for every node that is no field.
    pub line_starts: Vec<usize>,
    /// The actions with a value or a selection in them that the control answers, so a platform offers a reader those and no others.
    pub supports: ActionSupport,
    /// Which saying of its [`name`](Self::name) a live region is at, where it counts its sayings: a platform announces the region again when this moves on, even with the name unchanged. `None` on a region announced only as its name changes, and on every other node.
    pub utterance: Option<Utterance>,
    /// Whether changes in the node are kept from being announced, though it sits in a live region: text still being written in a log. It is still read where it stands.
    pub silent: bool,
}

impl AccessNode {
    /// The node without whatever its role [cannot say](Role::takes), which no platform is told: an axis on a plain group, a sort on a cell.
    pub fn kept_to_its_role(self) -> Self {
        let takes = |fact| self.role.takes(fact);
        Self {
            active_descendant: self.active_descendant.filter(|_| takes(Fact::Cursor)),
            expanded: self.expanded.filter(|_| takes(Fact::Expanded)),
            multiselectable: self.multiselectable && takes(Fact::Multiselectable),
            orientation: self.orientation.filter(|_| takes(Fact::Orientation)),
            sort: self.sort.filter(|_| takes(Fact::Sort)),
            required: self.required && takes(Fact::Required),
            readonly: self.readonly && takes(Fact::ReadOnly),
            ..self
        }
    }

    /// Whether the node is expanded, however its role carries it: the `expanded` of a tree row or of what opens a popup, or the on/off state of a role whose state is expanded, a disclosure. `None` for a node that neither expands nor collapses.
    pub fn is_expanded(&self) -> Option<bool> {
        match self.role.toggle_kind() {
            Some(ToggleKind::Expanded) => self.toggled.map(|state| state == Toggled::On),
            _ => self.expanded,
        }
    }

    /// Whether the node is checked, however its role carries it: the on/off state of a role whose state is a check, a checkbox, or the [`checked`](Self::checked) a tree row or an option carries apart from being chosen. `None` for a node that carries no check.
    pub fn is_checked(&self) -> Option<Toggled> {
        match self.role.toggle_kind() {
            Some(ToggleKind::Checked) => self.toggled,
            _ => self.checked.filter(|_| self.role.checks_apart()),
        }
    }
}

/// Which [`AccessAction`]s a control answers beyond the ones every control does — [`Focus`](AccessAction::Focus), [`Activate`](AccessAction::Activate) and [`ScrollIntoView`](AccessAction::ScrollIntoView).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ActionSupport {
    /// [`Increment`](AccessAction::Increment) and [`Decrement`](AccessAction::Decrement).
    pub step: bool,
    /// [`SetValue`](AccessAction::SetValue).
    pub set_value: bool,
    /// [`SetSelection`](AccessAction::SetSelection).
    pub set_selection: bool,
}

/// What a screen reader asks the control a node's [`id`](AccessNode::id) names to do. A control with no way to do it does nothing.
#[derive(Debug, Clone, PartialEq)]
pub enum AccessAction {
    /// Take the keyboard, as Tab arriving on it would.
    Focus,
    /// Do what a tap on it does: press a button, choose a row, follow a link.
    Activate,
    /// Move a value control one step up: a slider's step, a spin button's.
    Increment,
    /// Move a value control one step down.
    Decrement,
    /// Replace what the control holds with this: the text of a field, the reading of a slider.
    SetValue(Value),
    /// Scroll every view the control sits in until it shows.
    ScrollIntoView,
    /// Put a field's caret, or its selection, here.
    SetSelection(TextSelection),
}

/// A selection in the text a field shows, each end counted in characters — Unicode scalar values — from the start of that text: a unit every platform's text interface translates into without knowing how the field stores it. Both ends at one place is a caret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextSelection {
    /// The end that stays put while the selection is extended.
    pub anchor: usize,
    /// The end the caret is at.
    pub focus: usize,
}

/// The nodes `parent` holds directly, by their places in `nodes`, in reading order: the window's own for `None`.
pub fn children_of(
    nodes: &[AccessNode],
    parent: Option<usize>,
) -> impl Iterator<Item = usize> + '_ {
    nodes
        .iter()
        .enumerate()
        .filter(move |(_, node)| node.parent == parent)
        .map(|(index, _)| index)
}

/// How many nodes each node of `nodes` sits inside: `0` for one the window holds directly.
pub fn depths(nodes: &[AccessNode]) -> Vec<usize> {
    let mut depths: Vec<usize> = Vec::with_capacity(nodes.len());
    for node in nodes {
        let depth = node
            .parent
            .and_then(|parent| depths.get(parent))
            .map_or(0, |above| above + 1);
        depths.push(depth);
    }
    depths
}

/// The snapshot as a reader would speak it, one line per node in reading order, each indented two spaces for every node it sits inside: what a terminal, a log or a test can carry where there is no accessibility API to hand the nodes to.
pub fn transcript(nodes: &[AccessNode]) -> String {
    let focus = spoken_focus(nodes);
    let depths = depths(nodes);
    let mut out = String::new();
    for (index, node) in nodes.iter().enumerate() {
        if index > 0 {
            out.push('\n');
        }
        for _ in 0..depths[index] {
            out.push_str("  ");
        }
        out.push_str(&node.name);
        if !matches!(node.role, Role::Label | Role::KeyboardInput) {
            let role = match (&node.role_description, &node.role) {
                (Some(described), _) => described.as_str(),
                (None, Role::Drawing) => "image",
                (None, Role::NamedGroup) => "group",
                (None, role) => role.as_str(),
            };
            if !node.name.is_empty() {
                out.push_str(", ");
            }
            out.push_str(role);
        }
        if let Role::Heading(level) = &node.role {
            out.push_str(&format!(", level {}", level.get()));
        }
        if let Some(words) = node
            .value
            .as_ref()
            .map(value_words)
            .filter(|words| !words.is_empty())
        {
            out.push_str(", ");
            out.push_str(&words);
        }
        if let Some(place) = node
            .position
            .and_then(|place| Some(place_words(node.role.positioning()?, place)))
        {
            out.push_str(", ");
            out.push_str(&place);
        }
        if let Some(state) = node
            .toggled
            .and_then(|state| toggle_words(&node.role, state))
        {
            out.push_str(", ");
            out.push_str(state);
        }
        if let Some(state) = node.checked.filter(|_| node.role.checks_apart()) {
            out.push_str(", ");
            out.push_str(check_words(state));
        }
        if node.required {
            out.push_str(", required");
        }
        if node.invalid {
            out.push_str(", invalid");
        }
        if node.readonly {
            out.push_str(", read only");
        }
        if node.busy {
            out.push_str(", busy");
        }
        if let Some(popup) = node.has_popup {
            out.push_str(", has ");
            out.push_str(popup.as_str());
        }
        if let Some(keys) = &node.keyboard_shortcut {
            out.push_str(", shortcut ");
            out.push_str(keys);
        }
        if let Some(open) = node.expanded {
            out.push_str(if open { ", expanded" } else { ", collapsed" });
        }
        if let Some(sort) = node.sort {
            out.push_str(", sorted ");
            out.push_str(sort.as_str());
        }
        if node.multiselectable {
            out.push_str(", multiselectable");
        }
        if node.current.is_some() {
            out.push_str(", current");
        }
        if !node.enabled {
            out.push_str(", unavailable");
        }
        if let Some(description) = &node.description {
            out.push_str(", ");
            out.push_str(description);
        }
        if focus == Some(index) {
            out.push_str(", focused");
        }
    }
    out
}

/// Where a reader says focus is: on the node holding it, or on the node its cursor rests on when it names one in the snapshot.
fn spoken_focus(nodes: &[AccessNode]) -> Option<usize> {
    let held = nodes.iter().position(|node| node.focused)?;
    let cursor = nodes[held]
        .active_descendant
        .and_then(|id| nodes.iter().position(|node| node.id == Some(id)));
    Some(cursor.unwrap_or(held))
}

/// Where an item sits, in the numbers its role takes: a reader says the place a virtualized list or grid knows and the screen does not show.
fn place_words(kind: Positioning, place: SetPosition) -> String {
    let among = match place.size {
        Some(size) => format!("{} of {size}", place.position),
        None => place.position.to_string(),
    };
    match kind {
        Positioning::Nested => format!("level {}, {among}", place.level),
        Positioning::InSet | Positioning::GridRow => among,
    }
}

/// What a reader says for a value: its own words where it has them, the number otherwise.
fn value_words(value: &Value) -> String {
    match value {
        Value::Number {
            reading,
            text: None,
        } => reading.now().to_string(),
        Value::Number {
            text: Some(text), ..
        }
        | Value::Text(text) => text.to_string(),
    }
}

/// The words a reader says for a role's on/off state, or `None` where it says nothing: an unselected tab is every tab but one, and announcing each of them is noise.
fn toggle_words(role: &Role, state: Toggled) -> Option<&'static str> {
    Some(match (role.toggle_kind()?, state) {
        (ToggleKind::Checked, state) => check_words(state),
        (ToggleKind::Pressed, Toggled::On) => "pressed",
        (ToggleKind::Pressed, Toggled::Off) => "not pressed",
        (ToggleKind::Pressed, Toggled::Mixed) => "partially pressed",
        (ToggleKind::Selected, Toggled::On) => "selected",
        (ToggleKind::Selected, Toggled::Off | Toggled::Mixed) => return None,
        (ToggleKind::Expanded, Toggled::On) => "expanded",
        (ToggleKind::Expanded, Toggled::Off | Toggled::Mixed) => "collapsed",
    })
}

/// The words a reader says for a check, whether a checkbox's own state or one a tree row carries beside being chosen.
fn check_words(state: Toggled) -> &'static str {
    match state {
        Toggled::On => "checked",
        Toggled::Off => "not checked",
        Toggled::Mixed => "partially checked",
    }
}

#[cfg(test)]
#[path = "accessibility.test.rs"]
mod tests;
