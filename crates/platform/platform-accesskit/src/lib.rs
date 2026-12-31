//! The bridge from Telar's accessibility tree to AccessKit's, which the desktop and Android backends both publish through their platform's adapter.
//!
//! Telar describes its window as a tree of [`AccessNode`]s listed in reading order — what each control is, what it says, where it sits, and what it sits in — and this turns that into the tree AccessKit hands to a screen reader, and turns the requests coming back into ordinary input. One mapping for every platform, so a control reads and answers the same whichever one it runs on.
//!
//! Built only once something has asked for the tree: with no assistive technology attached, nothing here runs at all.

#![warn(missing_docs)]
#![warn(rustdoc::broken_intra_doc_links)]

mod names;
mod quiet;

use std::num::NonZeroU32;

/// The AccessKit the tree is built from, so a platform adapter names the very version this crate publishes to.
pub use accesskit;

use accesskit::{
    Action, ActionData, ActionRequest, Affine, AriaCurrent, HasPopup as AkHasPopup, Invalid,
    Live as AkLive, Node, NodeId, Orientation as AkOrientation, Rect as AkRect, Role as AkRole,
    SortDirection as AkSortDirection, TextDirection, TextPosition,
    TextSelection as AkTextSelection, Toggled as AkToggled, TreeId, TreeInfo, TreeUpdate,
};
use geometry_core::Size;
use platform_core::{
    AccessAction, AccessId, AccessNode, ActionSupport, Axis, CurrentKind, Direction, HasPopup,
    Live, LocaleTag, NumericValue, Positioning, Role, SortDirection, TextSelection, ToggleKind,
    Toggled, Value, Window,
};

use crate::names::{Named, Names};
use crate::quiet::Quiet;

/// The window itself, which every other node hangs from. A fixed id because there is exactly one and the platform needs to name it before any of its children exist.
const ROOT: NodeId = NodeId(OWN);

/// The bit set on every id the platform gives a node of its own, the window and the labels, and clear on every id a control goes by.
const OWN: u64 = 1 << 63;

/// The window a tree describes, as its platform knows it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowFrame<'a> {
    /// What the window is called, which a reader says on entering it.
    pub title: &'a str,
    /// How large the window is, in logical pixels.
    pub size: Size,
    /// The window's physical pixels per logical one.
    pub scale_factor: f64,
}

impl<'a> WindowFrame<'a> {
    /// The frame of `window`, called `title`.
    pub fn of(window: &impl Window, title: &'a str) -> Self {
        let scale_factor = window.scale_factor();
        Self {
            title,
            size: Size::new(
                (f64::from(window.width()) / scale_factor) as f32,
                (f64::from(window.height()) / scale_factor) as f32,
            ),
            scale_factor,
        }
    }
}

/// Turns Telar's description of the window into the tree AccessKit publishes.
///
/// The nesting is the snapshot's own — the nesting of *meaning*, a grid around its rows and a row around its cells, a list box around its options, a dialog around what it asks — not the nesting of every box a layout happened to need, and each node's children are in the reading order the snapshot lists them in. What a reader counts off a container is said on it: a grid's rows and columns, a set's size where every item in it says the same one.
///
/// The snapshot is laid out in logical pixels and every adapter reads bounds in physical ones, so the window scales its whole tree by the frame's scale factor and a reader's highlight and a touch to explore land on the control drawn there. The window's own node spans the window, where a reader starts looking for what lies under a finger.
fn tree_update(
    nodes: &[AccessNode],
    window: WindowFrame,
    lang: Option<&LocaleTag>,
    names: &mut Names,
    quiet: &mut Quiet,
) -> (TreeUpdate, Vec<TextRun>) {
    let mut root = Node::new(AkRole::Window);
    root.set_transform(Affine::scale(window.scale_factor));
    root.set_bounds(AkRect {
        x0: 0.0,
        y0: 0.0,
        x1: f64::from(window.size.width),
        y1: f64::from(window.size.height),
    });
    root.set_label(window.title.to_string());
    if let Some(lang) = lang {
        root.set_language(lang.to_string());
    }

    // A control goes by its own id and everything else by one the bridge keeps for it, so each stays the same node across frames and a reader is not told it appeared anew.
    let controls: Vec<Option<NodeId>> = nodes
        .iter()
        .map(|node| node.id.filter(|&id| is_control_id(id)).map(control_id))
        .collect();
    let lines = text_lines(nodes);
    let contents = nodes
        .iter()
        .zip(&controls)
        .filter(|(_, control)| control.is_none())
        .map(|(node, _)| Named::Content(node.origin, node.utterance));
    let named_lines = lines
        .iter()
        .map(|line| Named::Line(nodes[line.field].origin, line.place));
    let mut given = names.hold(contents.chain(named_lines)).into_iter();
    let ids: Vec<NodeId> = controls
        .iter()
        .filter_map(|control| control.or_else(|| given.next()))
        .collect();
    let runs: Vec<TextRun> = given
        .zip(lines)
        .map(|(id, line)| TextRun { id, line })
        .collect();
    let live = quiet.settings(nodes, &ids);
    let control_named = |id: AccessId| {
        nodes
            .iter()
            .position(|other| other.id == Some(id))
            .and_then(|at| controls[at])
    };
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    let mut top = Vec::new();
    for (index, node) in nodes.iter().enumerate() {
        match node.parent.filter(|&parent| parent < index) {
            Some(parent) => children[parent].push(index),
            None => top.push(index),
        }
    }

    let mut updates: Vec<(NodeId, Node)> = Vec::with_capacity(nodes.len() + runs.len() + 1);
    let mut focus = ROOT;

    for (index, node) in nodes.iter().enumerate() {
        let id = ids[index];
        let role = role_of(&node.role);
        let mut ak = Node::new(role);
        // A reader takes a label's words from its value, and every other node's name from its label.
        if role == AkRole::Label {
            ak.set_value(node.name.clone());
        } else {
            ak.set_label(node.name.clone());
        }
        ak.set_bounds(AkRect {
            x0: node.rect.x as f64,
            y0: node.rect.y as f64,
            x1: (node.rect.x + node.rect.width) as f64,
            y1: (node.rect.y + node.rect.height) as f64,
        });
        if controls[index].is_some() {
            claim_actions(&mut ak, node.supports);
        }
        if !node.enabled {
            ak.set_disabled();
        }
        if let Some(lang) = &node.lang {
            ak.set_language(lang.to_string());
        }
        if let Some(direction) = node.direction {
            ak.set_text_direction(match direction {
                Direction::Ltr => TextDirection::LeftToRight,
                Direction::Rtl => TextDirection::RightToLeft,
            });
        }
        if let Some(destination) = node.role.link().and_then(|link| link.destination.as_ref()) {
            ak.set_url(platform_core::address_of(destination));
        }
        if let Some(current) = node.current {
            ak.set_aria_current(aria_current(current));
        }
        if node.focused {
            focus = id;
        }
        // A role carrying a state has to say which, or a reader announces "checkbox" and stops. Defaulting the answer would be worse than silence, since every box would read as unticked.
        if let Some(state) = node.toggled {
            set_toggle_state(&mut ak, &node.role, state);
        }
        if let Some(state) = node.checked.filter(|_| node.role.checks_apart()) {
            ak.set_toggled(toggled(state));
        }
        // A slider that says only "slider" has not reported the one thing it is for.
        if let Some(value) = &node.value {
            set_value(&mut ak, value);
        }
        if let Some(description) = &node.description {
            ak.set_description(description.as_str());
        }
        if node.invalid {
            ak.set_invalid(Invalid::True);
        }
        if node.required {
            ak.set_required();
        }
        if node.readonly {
            ak.set_read_only();
        }
        if node.busy {
            ak.set_busy();
        }
        if let Some(orientation) = node.orientation {
            ak.set_orientation(match orientation {
                Axis::Horizontal => AkOrientation::Horizontal,
                Axis::Vertical => AkOrientation::Vertical,
            });
        }
        if let Some(open) = node.expanded {
            ak.set_expanded(open);
        }
        if let Some(popup) = node.has_popup {
            ak.set_has_popup(match popup {
                HasPopup::Menu => AkHasPopup::Menu,
                HasPopup::ListBox => AkHasPopup::Listbox,
                HasPopup::Dialog => AkHasPopup::Dialog,
            });
        }
        if let Some(keys) = &node.keyboard_shortcut {
            ak.set_keyboard_shortcut(keys.as_str());
        }
        if let Some(described) = &node.role_description {
            ak.set_role_description(described.as_str());
        }
        if let Some(sort) = node.sort {
            ak.set_sort_direction(match sort {
                SortDirection::Ascending => AkSortDirection::Ascending,
                SortDirection::Descending => AkSortDirection::Descending,
            });
        }
        // AccessKit rejects a reference to a node the update does not carry.
        if let Some(item) = node.active_descendant.and_then(control_named) {
            ak.set_active_descendant(item);
        }
        if let Some(target) = node.controls.and_then(control_named) {
            ak.set_controls(vec![target]);
        }
        if let Some(live) = live[index] {
            ak.set_live(live);
        }
        if let Role::Heading(level) = &node.role {
            ak.set_level(usize::from(level.get() - 1));
        }
        if let Some((kind, place)) = node
            .position
            .and_then(|place| Some((node.role.positioning()?, place)))
        {
            match kind {
                Positioning::Nested => {
                    ak.set_level(from_zero(place.level));
                    ak.set_position_in_set(from_zero(place.position));
                }
                Positioning::InSet => ak.set_position_in_set(from_zero(place.position)),
                Positioning::GridRow => ak.set_row_index(from_zero(place.position)),
            }
        }
        if node.multiselectable {
            ak.set_multiselectable();
        }
        if node.modal {
            ak.set_modal();
        }
        let held = &children[index];
        say_what_it_holds(&mut ak, nodes, &children, index);
        let lines: Vec<NodeId> = runs
            .iter()
            .filter(|run| run.line.field == index)
            .map(|run| run.id)
            .collect();
        if let Some((anchor, focus)) = node.selection.and_then(|selection| {
            Some((
                position_in(&runs, index, selection.anchor)?,
                position_in(&runs, index, selection.focus)?,
            ))
        }) {
            ak.set_text_selection(AkTextSelection { anchor, focus });
        }
        if !held.is_empty() || !lines.is_empty() {
            let mut kids: Vec<NodeId> = held.iter().map(|&child| ids[child]).collect();
            kids.extend(lines);
            ak.set_children(kids);
        }
        updates.push((id, ak));
    }
    for run in &runs {
        updates.push((run.id, run_node(run, nodes[run.line.field].rect)));
    }

    root.set_children(top.iter().map(|&index| ids[index]).collect::<Vec<_>>());
    updates.push((ROOT, root));
    let update = TreeUpdate {
        nodes: updates,
        tree: Some(TreeInfo::new(ROOT)),
        tree_id: TreeId::ROOT,
        focus,
    };
    (update, runs)
}

/// What a reader counts off the node at `index` from the nodes the tree's `children` say each holds: a grid's rows and columns, a row's place and its cells' columns, a set's size.
///
/// The counts come from what the items say of themselves where they say it, since a virtualized grid or list builds only the items on screen; the rows and cells built are counted only where nothing says more.
fn say_what_it_holds(ak: &mut Node, nodes: &[AccessNode], children: &[Vec<usize>], index: usize) {
    let node = &nodes[index];
    let held = &children[index];
    match &node.role {
        Role::Grid | Role::Table => {
            let rows = || rows_of(nodes, children, index).into_iter();
            let said = rows()
                .filter_map(|row| nodes[row].position)
                .map(|place| place.size)
                .max();
            let count = match said {
                Some(said) => said.map(|said| said.get() as usize),
                None => Some(rows().count()),
            };
            if let Some(count) = count {
                ak.set_row_count(count);
            }
            let columns = rows()
                .map(|row| cells_of(nodes, children, row).count())
                .max()
                .unwrap_or(0);
            ak.set_column_count(columns);
        }
        Role::TreeGrid => {
            let columns = held
                .iter()
                .copied()
                .filter(|&child| nodes[child].role == Role::TreeRow)
                .map(|row| cells_of(nodes, children, row).count())
                .max()
                .unwrap_or(0);
            ak.set_column_count(columns);
        }
        Role::Row if node.position.is_none() => {
            if let Some(row) = row_index(nodes, children, index) {
                ak.set_row_index(row);
            }
        }
        Role::GridCell | Role::Cell | Role::ColumnHeader | Role::RowHeader => {
            if let Some(row) = node.parent {
                if let Some(column) = cells_of(nodes, children, row).position(|cell| cell == index)
                {
                    ak.set_column_index(column);
                }
                if let Some(row) = row_index(nodes, children, row) {
                    ak.set_row_index(row);
                }
            }
        }
        _ => {}
    }
    let mut sizes = held.iter().filter_map(|&child| {
        let item = &nodes[child];
        match item.role.positioning()? {
            Positioning::InSet | Positioning::Nested => {
                item.position.map(|place| (place.level, place.size))
            }
            Positioning::GridRow => None,
        }
    });
    if let Some(first) = sizes.next()
        && sizes.all(|other| other == first)
        && let Some(size) = first.1
    {
        ak.set_size_of_set(size.get() as usize);
    }
}

/// The cells of the row at `row`, in reading order, by their places in `nodes`.
fn cells_of<'a>(
    nodes: &'a [AccessNode],
    children: &'a [Vec<usize>],
    row: usize,
) -> impl Iterator<Item = usize> + 'a {
    children[row].iter().copied().filter(|&cell| {
        matches!(
            nodes[cell].role,
            Role::GridCell | Role::Cell | Role::ColumnHeader | Role::RowHeader
        )
    })
}

/// Where the row at `row` sits among its grid's rows, counted from zero: the place it says, or failing that its place among the rows built.
fn row_index(nodes: &[AccessNode], children: &[Vec<usize>], row: usize) -> Option<usize> {
    let node = &nodes[row];
    if node.role != Role::Row {
        return None;
    }
    if let Some(place) = node.position {
        return Some(from_zero(place.position));
    }
    let grid = std::iter::successors(node.parent, |&at| nodes[at].parent)
        .find(|&at| !matches!(nodes[at].role, Role::RowGroup))
        .filter(|&grid| nodes[grid].role == Role::Grid)?;
    rows_of(nodes, children, grid)
        .into_iter()
        .position(|sibling| sibling == row)
}

/// The rows of the grid or table at `grid`, in reading order, those inside its groups of rows among them, by their places in `nodes`.
fn rows_of(nodes: &[AccessNode], children: &[Vec<usize>], grid: usize) -> Vec<usize> {
    children[grid]
        .iter()
        .flat_map(|&child| match nodes[child].role {
            Role::Row => vec![child],
            Role::RowGroup => rows_of(nodes, children, child),
            _ => Vec::new(),
        })
        .collect()
}

/// A count from one as AccessKit counts it, from zero.
fn from_zero(counted: NonZeroU32) -> usize {
    (counted.get() - 1) as usize
}

/// The node a control goes by: its id in the snapshot, as the one integer [`AccessId::to_bits`] makes of it.
fn control_id(id: AccessId) -> NodeId {
    NodeId(id.to_bits())
}

/// Whether a control's id is clear of the ids the platform gives its own nodes; one that is not, from a surface key past `1 << 31`, is read as a label, which nothing addresses.
fn is_control_id(id: AccessId) -> bool {
    id.to_bits() & OWN == 0
}

/// The live setting `node` says of itself: off while it is silent, and as urgent as its role otherwise.
fn live_of(node: &AccessNode) -> Option<AkLive> {
    if node.silent {
        return Some(AkLive::Off);
    }
    match node.role.live()? {
        Live::Polite => Some(AkLive::Polite),
        Live::Assertive => Some(AkLive::Assertive),
    }
}

/// The value as numbers where it is one, and as the words a reader says for it where it has any: a field's text, a select's choice, a slider's "Medium".
fn set_value(ak: &mut Node, value: &Value) {
    if let Some(reading) = value.reading() {
        ak.set_numeric_value(reading.now());
        ak.set_min_numeric_value(reading.min());
        ak.set_max_numeric_value(reading.max());
    }
    if let Some(text) = value.text() {
        ak.set_value(text);
    }
}

/// The on/off state, in the property AccessKit reads it from for this role: `toggled` is checked on a checkbox or switch and pressed on a button, while a tab is selected and a disclosure expanded.
fn set_toggle_state(ak: &mut Node, role: &Role, state: Toggled) {
    let on = state == Toggled::On;
    match role.toggle_kind() {
        Some(ToggleKind::Checked | ToggleKind::Pressed) => ak.set_toggled(toggled(state)),
        Some(ToggleKind::Selected) => ak.set_selected(on),
        Some(ToggleKind::Expanded) => ak.set_expanded(on),
        None => {}
    }
}

/// A state in AccessKit's `toggled`, which carries a check or a press and is the only one of its properties that can be mixed.
fn toggled(state: Toggled) -> AkToggled {
    match state {
        Toggled::Off => AkToggled::False,
        Toggled::On => AkToggled::True,
        Toggled::Mixed => AkToggled::Mixed,
    }
}

fn aria_current(current: CurrentKind) -> AriaCurrent {
    match current {
        CurrentKind::Page => AriaCurrent::Page,
        CurrentKind::Location => AriaCurrent::Location,
        CurrentKind::Item => AriaCurrent::True,
    }
}

/// Telar's roles, mapped outwards. One-way and lossy by design: Telar names what its catalog actually has, and each platform names rather more.
///
/// The regions are here because a reader offers "jump to the navigation" and cannot until something says which box that is. They arrived with the document backend, and this is the half of that work that a screen reader on the desktop and on Android gets out of it.
fn role_of(role: &Role) -> AkRole {
    match role {
        Role::Button | Role::Disclosure => AkRole::Button,
        Role::Link(_) => AkRole::Link,
        Role::CheckBox => AkRole::CheckBox,
        Role::Radio => AkRole::RadioButton,
        Role::RadioGroup => AkRole::RadioGroup,
        Role::Switch => AkRole::Switch,
        Role::Tab => AkRole::Tab,
        Role::TabList => AkRole::TabList,
        Role::TabPanel => AkRole::TabPanel,
        Role::Menu => AkRole::Menu,
        Role::MenuItem => AkRole::MenuItem,
        Role::MenuItemCheckBox => AkRole::MenuItemCheckBox,
        Role::MenuItemRadio => AkRole::MenuItemRadio,
        Role::ListBox => AkRole::ListBox,
        Role::Option => AkRole::ListBoxOption,
        Role::Slider => AkRole::Slider,
        Role::SpinButton => AkRole::SpinButton,
        Role::TextInput => AkRole::TextInput,
        Role::MultilineTextInput => AkRole::MultilineTextInput,
        Role::ComboBox => AkRole::ComboBox,
        Role::EditableComboBox => AkRole::EditableComboBox,
        Role::ProgressBar => AkRole::ProgressIndicator,
        Role::Meter => AkRole::Meter,
        Role::Tree => AkRole::Tree,
        Role::TreeItem => AkRole::TreeItem,
        Role::TreeGrid => AkRole::TreeGrid,
        Role::TreeRow => AkRole::Row,
        Role::Grid => AkRole::Grid,
        Role::Table => AkRole::Table,
        Role::Row => AkRole::Row,
        Role::RowGroup => AkRole::RowGroup,
        Role::GridCell => AkRole::GridCell,
        Role::Cell => AkRole::Cell,
        Role::ColumnHeader => AkRole::ColumnHeader,
        Role::RowHeader => AkRole::RowHeader,
        Role::Toolbar => AkRole::Toolbar,
        Role::MenuBar => AkRole::MenuBar,
        Role::Splitter => AkRole::Splitter,
        Role::Status => AkRole::Status,
        Role::Log => AkRole::Log,
        Role::Alert => AkRole::Alert,
        Role::Label => AkRole::Label,
        // Static text, so a reader reads its name where a generic container's may be passed over.
        Role::KeyboardInput => AkRole::Label,
        Role::Banner => AkRole::Banner,
        Role::Navigation => AkRole::Navigation,
        Role::Main => AkRole::Main,
        Role::Complementary => AkRole::Complementary,
        Role::ContentInfo => AkRole::ContentInfo,
        Role::Article => AkRole::Article,
        Role::Section => AkRole::Section,
        Role::Form => AkRole::Form,
        Role::Search => AkRole::Search,
        Role::NamedGroup => AkRole::Group,
        Role::Separator => AkRole::Splitter,
        Role::Heading(_) => AkRole::Heading,
        Role::List => AkRole::List,
        Role::ListItem => AkRole::ListItem,
        Role::Dialog => AkRole::Dialog,
        Role::AlertDialog => AkRole::AlertDialog,
        Role::ScrollArea => AkRole::ScrollView,
        // A picture with no name is decoration, and a reader is better off stepping over it than announcing "graphic" at every icon.
        Role::Drawing => AkRole::Image,
        Role::Group => AkRole::GenericContainer,
    }
}

/// Claims on a control's node every action a reader can ask of it and have answered: the ones every control answers, and those of `supports`.
fn claim_actions(ak: &mut Node, supports: ActionSupport) {
    ak.add_action(Action::Focus);
    ak.add_action(Action::Click);
    ak.add_action(Action::ScrollIntoView);
    if supports.step {
        ak.add_action(Action::Increment);
        ak.add_action(Action::Decrement);
    }
    if supports.set_value {
        ak.add_action(Action::SetValue);
    }
    if supports.set_selection {
        ak.add_action(Action::SetTextSelection);
    }
}

/// One line of the text a field holds as it is laid out.
#[derive(Debug)]
struct TextLine {
    /// The field, by its place in the snapshot.
    field: usize,
    /// Its place among the lines of the field.
    place: usize,
    /// Where the line begins in the field's text, in characters.
    start: usize,
    /// The line, with the line break that ends it where one does.
    text: String,
}

/// A line as the run a reader moves its caret through.
#[derive(Debug)]
struct TextRun {
    id: NodeId,
    line: TextLine,
}

/// The lines of every field holding text, each to be a run: a reader reads a field's text, and places its caret in it, only through runs.
fn text_lines(nodes: &[AccessNode]) -> Vec<TextLine> {
    let mut lines = Vec::new();
    for (field, node) in nodes.iter().enumerate() {
        if !node.role.draws_what_was_typed() {
            continue;
        }
        let Some(Value::Text(text)) = &node.value else {
            continue;
        };
        let characters: Vec<char> = text.chars().collect();
        let ends = node.line_starts.iter().copied().chain([characters.len()]);
        let mut start = 0;
        for (place, end) in ends.enumerate() {
            let end = end.clamp(start, characters.len());
            lines.push(TextLine {
                field,
                place,
                start,
                text: characters[start..end].iter().collect(),
            });
            start = end;
        }
    }
    lines
}

fn run_node(run: &TextRun, rect: geometry_core::Rect) -> Node {
    let mut ak = Node::new(AkRole::TextRun);
    ak.set_value(run.line.text.as_str());
    ak.set_character_lengths(
        run.line
            .text
            .chars()
            .map(|character| character.len_utf8() as u8)
            .collect::<Vec<u8>>(),
    );
    ak.set_bounds(AkRect {
        x0: rect.x as f64,
        y0: rect.y as f64,
        x1: (rect.x + rect.width) as f64,
        y1: (rect.y + rect.height) as f64,
    });
    ak
}

/// Where the character `at` of the text of the field at `field` falls among its runs: on the line break at the end of a line rather than after it, as a caret at the end of that line stands.
fn position_in(runs: &[TextRun], field: usize, at: usize) -> Option<TextPosition> {
    let run = runs
        .iter()
        .rfind(|run| run.line.field == field && run.line.start <= at)?;
    Some(TextPosition {
        node: run.id,
        character_index: (at - run.line.start).min(run.line.text.chars().count()),
    })
}

/// The field, by its place in the snapshot, and the character of its text a position in one of its runs names.
fn character_at(runs: &[TextRun], position: TextPosition) -> Option<(usize, usize)> {
    let run = runs.iter().find(|run| run.id == position.node)?;
    Some((run.line.field, run.line.start + position.character_index))
}

/// The nodes last handed to a reader, kept so a request naming one can be mapped back to the control it means and so words written in silence stay unannounced once it ends.
#[derive(Debug, Default)]
pub struct PublishedTree {
    nodes: Vec<AccessNode>,
    runs: Vec<TextRun>,
    names: Names,
    quiet: Quiet,
}

impl PublishedTree {
    /// Hands the window's tree to `deliver`, which gives it to the platform's adapter only if a reader is attached. `snapshot` runs inside that hand-over, so a window nobody reads never assembles its nodes.
    pub fn publish<'a>(
        &'a mut self,
        snapshot: impl FnOnce() -> (Vec<AccessNode>, Option<LocaleTag>) + 'a,
        window: WindowFrame<'a>,
        deliver: impl FnOnce(Box<dyn FnOnce() -> TreeUpdate + 'a>),
    ) {
        deliver(Box::new(move || {
            let (nodes, lang) = snapshot();
            let (update, runs) = tree_update(
                &nodes,
                window,
                lang.as_ref(),
                &mut self.names,
                &mut self.quiet,
            );
            self.nodes = nodes;
            self.runs = runs;
            update
        }));
    }

    /// Forgets what it published, once no reader is attached to name them.
    pub fn clear(&mut self) {
        self.nodes.clear();
        self.runs.clear();
        self.names.clear();
        self.quiet.clear();
    }

    /// What a reader asked for of the nodes it was last shown, as the focus id of the control it names and the action it asked of it. `None` for a request naming the window or what is no control, one for a node that has since gone, and one for an action no control answers.
    pub fn requested_action(&self, request: &ActionRequest) -> Option<(AccessId, AccessAction)> {
        if request.target_node.0 & OWN != 0 {
            return None;
        }
        let id = AccessId::from_bits(request.target_node.0);
        let target = self.nodes.iter().position(|n| n.id == Some(id))?;
        let action = match (request.action, &request.data) {
            (Action::Focus, _) => AccessAction::Focus,
            (Action::Click, _) => AccessAction::Activate,
            (Action::Increment, _) => AccessAction::Increment,
            (Action::Decrement, _) => AccessAction::Decrement,
            (Action::ScrollIntoView, _) => AccessAction::ScrollIntoView,
            (Action::SetValue, Some(ActionData::Value(text))) => {
                AccessAction::SetValue(Value::Text(text.as_ref().into()))
            }
            (Action::SetValue, Some(ActionData::NumericValue(now))) => {
                let reading = match self.nodes[target].value.as_ref().and_then(Value::reading) {
                    Some(bounds) => NumericValue::new(
                        bounds.min()..=bounds.max(),
                        now.clamp(bounds.min(), bounds.max()),
                    ),
                    None => NumericValue::new(*now..=*now, *now),
                };
                AccessAction::SetValue(Value::from(reading.ok()?))
            }
            (Action::SetTextSelection, Some(ActionData::SetTextSelection(selection))) => {
                let (field, anchor) = character_at(&self.runs, selection.anchor)?;
                let (other, focus) = character_at(&self.runs, selection.focus)?;
                if field != target || other != target {
                    return None;
                }
                AccessAction::SetSelection(TextSelection { anchor, focus })
            }
            _ => return None,
        };
        Some((id, action))
    }
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
