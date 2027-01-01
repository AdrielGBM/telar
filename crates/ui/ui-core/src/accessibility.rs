//! What a screen reader is told about the window right now.
//!
//! Telar had the whole of *operating* an interface without a mouse — a tab order scoped to what is genuinely reachable, arrow keys and type-ahead in every list, a focus ring that knows a tap from a Tab — and none of it reaches someone who cannot see the screen. That is a different question: not *where do the keys go* but *what is this and what state is it in*.
//!
//! Almost nothing here is authored per widget, and that is the design. The set of controls is the focus registry's own tab order, so the reader and the keyboard cannot come to different conclusions about what is on screen. The name is taken from **the text the widget actually draws inside itself**, which is how it reads to everyone else and needs no second copy that can fall out of step with the first. What an application does author — a name, a language, a box a reader skips — is resolved along the frame's own element nesting, the same nesting a document backend turns into elements.

use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use geometry_core::{Bands, Rect, Transform};
use i18n_core::{Direction, LocaleTag};
use layout_core::NodeId;
use platform_core::{
    AccessAction, AccessId, AccessNode, AccessOrigin, AccessPart, ActionSupport, CurrentKind,
    ElementId, Event, Link, Role, SetPosition, SurfaceKey, Value,
};
use renderer_core::DrawCommand;
use rustc_hash::{FxHashMap, FxHashSet};

use reactive_core::{SurfaceHandle, enter_surface_if_alive};

use crate::PressedBy;
use crate::focus;
use crate::input_region::{Rank, Targets, document_position, uncut_beside, visible_rect};
use crate::pointer_trace::{Place, Reveal};

/// Whether the snapshot reads `command`, for a runner that keeps the last frame's reading between frames rather than the whole frame.
///
/// The matrices are read too: a raster target draws a text in its own box's space and moves it into place with one, so without them every label sat at the window's corner and no control was named by what it draws.
pub fn is_read(command: &DrawCommand) -> bool {
    matches!(
        command,
        DrawCommand::Text { .. }
            | DrawCommand::PushMatrix { .. }
            | DrawCommand::PopMatrix
            | DrawCommand::Image { .. }
            | DrawCommand::Path { .. }
            | DrawCommand::PushElement { .. }
            | DrawCommand::PopElement
            | DrawCommand::PushSurface { .. }
            | DrawCommand::PopSurface
            | DrawCommand::PushClip { .. }
            | DrawCommand::PopClip
    )
}

/// Everything the platform's accessibility layer needs to describe the window: a tree, listed in reading order, as [`AccessNode`] says.
///
/// `commands` is the frame the renderer is about to draw — the same list, so what is announced and what is painted are the same picture by construction rather than by agreement.
///
/// A surface drawn inside this one's frame ([`DrawCommand::PushSurface`]) is read in its own world, where its boxes' ids mean its boxes, or, for a [foreign](crate::ForeignSurface) one, taken as it reports itself; either way its nodes are placed where the frame shows them, inside the node it is drawn in: see [`NestedSurface::place`] and [`graft`].
pub fn snapshot(commands: &[DrawCommand]) -> Vec<AccessNode> {
    let SurfaceTree { nodes, nested } = surface_tree(commands);
    let grafts = nested
        .into_iter()
        .filter_map(|(surface, parent)| {
            let inner = match surface.foreign() {
                Some(foreign) => foreign.access_snapshot(),
                None => surface.with_entered(|| snapshot(&commands[surface.commands.clone()]))?,
            };
            Some((
                parent,
                inner.into_iter().map(|node| surface.place(node)).collect(),
            ))
        })
        .collect();
    graft(nodes, grafts, crate::context::peek_direction())
}

/// Where a reader is told the control `id` stands now, in the surface's coordinates, as the snapshot places it: its box as the pointer finds it. `None` for a control that stands for no box laid out.
///
/// The one node's place without the whole snapshot, for a caller that follows a control as the canvas around it moves, as a check walking every stop of a long canvas does.
pub fn control_rect(id: focus::FocusId) -> Option<Rect> {
    let node = focus::node_of(id)?;
    Targets::default()
        .hit_rect(node)
        .or_else(|| visible_rect(node))
}

/// What a reader is told about the surface entered now, which drew `commands`, leaving out every surface nested in its frame: [`snapshot`] for one surface, as a check that reads each surface in its own world wants it.
pub fn surface_snapshot(commands: &[DrawCommand]) -> Vec<AccessNode> {
    surface_tree(commands).nodes
}

/// One surface as a reader meets it, with the places the surfaces nested in its frame take in it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SurfaceTree {
    /// The [`surface_snapshot`].
    pub nodes: Vec<AccessNode>,
    /// The surfaces drawn directly inside the frame, in draw order, each with the node of [`nodes`](Self::nodes) it is drawn inside: `None` for one the window holds directly.
    pub nested: Vec<(NestedSurface, Option<usize>)>,
}

/// [`surface_snapshot`], and where in it each surface nested in the frame sits, for a caller reading those in their own worlds and joining them to it with [`graft`].
///
/// A node sits in the nearest box around it, by the frame's own element nesting, that is a node itself: a control, a box the application named, one that says where it sits, or one whose role is a structure a reader steps into, such as a tab list or a dialog. Such a box given no name is a node only while it holds one.
pub fn surface_tree(commands: &[DrawCommand]) -> SurfaceTree {
    read_surface(commands).tree
}

/// A surface as it was read, with the boxes what was read is in.
struct ReadSurface {
    tree: SurfaceTree,
    /// For each node of the tree, the box it was read for, or the innermost one it is drawn in.
    boxes: Vec<Option<NodeId>>,
    /// The innermost box around each surface nested in the frame.
    surfaces_in: Vec<Option<NodeId>>,
}

/// A node of a [`snapshot`] and where it is, for a driver that points at what a reader finds.
#[derive(Clone, Debug, PartialEq)]
pub struct Located {
    /// The node, as the snapshot lists it.
    pub node: AccessNode,
    /// The boxes it is in, and the part of it that shows.
    pub place: Place,
}

impl Located {
    /// Scrolls the node into view in every scroll it sits in, out through the surfaces it is nested in, as far as `reveal` says.
    ///
    /// A surface of another program scrolls what is its own, and only as far as it has to.
    pub fn reveal(&self, reveal: Reveal) {
        let is_foreign = |surface: SurfaceKey| crate::foreign_surface::is_foreign(surface);
        if let Some(id) = self.node.id.filter(|id| id.surface.is_some_and(is_foreign)) {
            perform_action(id, AccessAction::ScrollIntoView, |_| {});
        }
        self.place.reveal(reveal);
    }
}

/// The nodes of [`snapshot`], each with its [`Place`].
pub fn located(commands: &[DrawCommand]) -> Vec<Located> {
    let read = read_surface(commands);
    let mut places: Vec<Place> = (read.tree.nodes.iter().zip(&read.boxes))
        .map(|(node, at)| Place::of(*at, node.rect))
        .collect();
    let mut grafts = Vec::new();
    for ((surface, parent), at) in read.tree.nested.into_iter().zip(read.surfaces_in) {
        let inner = match surface.foreign() {
            Some(foreign) => Some(reported(foreign.access_snapshot())),
            None => surface.with_entered(|| located(&commands[surface.commands.clone()])),
        };
        let Some(inner) = inner else {
            continue;
        };
        let size = layout_reactive::peek_surface_size();
        let frame = Place::of(at, Rect::new(0.0, 0.0, size.width, size.height));
        let mut nodes = Vec::with_capacity(inner.len());
        for Located { node, place } in inner {
            places.push(place.inside(&frame, |rect| surface.place_rect(rect)));
            nodes.push(surface.place(node));
        }
        grafts.push((parent, nodes));
    }
    let direction = layout_reactive::peek_direction();
    let (nodes, order) = graft_in_order(read.tree.nodes, grafts, direction);
    let mut placed = vec![Place::default(); nodes.len()];
    for (place, at) in places.into_iter().zip(order) {
        if let Some(at) = at {
            placed[at] = place;
        }
    }
    (nodes.into_iter().zip(placed))
        .map(|(node, place)| Located { node, place })
        .collect()
}

/// The nodes a surface of another program reports, whose boxes are its own: all of each is taken to show where the frame around it does.
fn reported(nodes: Vec<AccessNode>) -> Vec<Located> {
    let located = |node: AccessNode| Located {
        place: Place::reported(node.rect),
        node,
    };
    nodes.into_iter().map(located).collect()
}

fn read_surface(commands: &[DrawCommand]) -> ReadSurface {
    let exposed = focus::exposed();
    let control_nodes: FxHashSet<NodeId> = exposed.iter().map(|e| e.node).collect();
    let targets = Targets::default();
    let reading = Reading::of(commands, &control_nodes);
    let controls: Vec<(focus::Exposed, Rect)> = exposed
        .into_iter()
        .filter(|e| !reading.scope(e.node).hidden)
        .filter_map(|e| visible_rect(e.node).map(|rect| (e, rect)))
        .collect();
    let control_at: FxHashMap<NodeId, usize> = controls
        .iter()
        .enumerate()
        .rev()
        .map(|(i, (e, _))| (e.node, i))
        .collect();
    let control_ids: FxHashSet<focus::FocusId> = controls.iter().map(|(e, _)| e.id).collect();
    let focused = focus::current().filter(|id| focus::is_told_focused(*id));
    let layers = focus::Layers::now();
    let modal = |role: &Role, node: NodeId| role.is_dialog() && layers.modal_holds(node);
    let shut_out = |node: NodeId| layers.behind(node) && !reading.announced.contains(&node);

    let mut named_controls = vec![false; controls.len()];
    let mut fallbacks = vec![String::new(); controls.len()];
    let mut found: Vec<Found> = controls
        .iter()
        .enumerate()
        .map(|(i, (e, rect))| {
            let label = reading.label_of(e.node);
            named_controls[i] = label.is_some();
            let node = AccessNode {
                id: Some(AccessId::own(e.id)),
                origin: whole(e.node),
                parent: None,
                role_description: None,
                role: reading
                    .links
                    .get(&e.node)
                    .map(|link| Role::Link(link.clone()))
                    .unwrap_or_else(|| e.role.clone()),
                name: label
                    .or_else(|| reading.words_of.get(&e.node).map(String::as_str))
                    .map(str::to_string)
                    .unwrap_or_default(),
                rect: targets.hit_rect(e.node).unwrap_or(*rect),
                focused: focused == Some(e.id),
                enabled: e.enabled,
                toggled: e.toggled,
                value: e.value.clone(),
                description: described(
                    e.description.clone(),
                    e.described_by.and_then(|node| reading.words_within(node)),
                ),
                invalid: e.invalid,
                required: e.required,
                readonly: e.readonly,
                busy: e.busy,
                orientation: e.orientation,
                expanded: e.expanded,
                checked: e.checked,
                has_popup: e.has_popup,
                keyboard_shortcut: e.keyboard_shortcut.as_deref().map(str::to_string),
                sort: e.sort,
                multiselectable: e.multiselectable,
                current: None,
                supports: e.supports,
                position: e.position,
                lang: reading.scope(e.node).lang.clone(),
                direction: reading.scope(e.node).direction,
                active_descendant: focus::active_descendant_state(e.id)
                    .filter(|item| control_ids.contains(item))
                    .map(AccessId::own),
                controls: focus::controls_state(e.id)
                    .filter(|item| control_ids.contains(item))
                    .map(AccessId::own),
                modal: modal(&e.role, e.node),
                selection: (focused == Some(e.id))
                    .then(|| focus::text_selection_state(e.id))
                    .flatten(),
                line_starts: focus::line_starts_state(e.id),
                utterance: None,
                silent: false,
            };
            Found::holding(node, e.node, &reading)
        })
        .collect();

    let is_control = |node: NodeId| control_at.contains_key(&node);
    let read_as_its_title = |named: &Named| named.titled.is_some() && named.role == Role::Group;
    let in_titles: FxHashSet<usize> = reading
        .titled
        .iter()
        .flat_map(|titled| &titled.said)
        .filter_map(|said| match said.what {
            Saying::Paragraph(i) => Some(i),
            _ => None,
        })
        .collect();
    let pieces = reading
        .named
        .iter()
        .filter(|named| !is_control(named.node))
        .filter(|named| !read_as_its_title(named) || named.is_picture())
        .filter_map(|named| {
            let rect = visible_rect(named.node)?;
            let role = match &named.role {
                _ if named.is_picture() => Role::Drawing,
                Role::Group => Role::Label,
                role => role.clone(),
            };
            Some(Piece {
                text: named.label.to_string(),
                rect,
                role,
                lang: named.lang.clone(),
                direction: named.direction,
                position: named.position,
                named_box: Some(NamedBox {
                    node: named.node,
                    value: named.value.clone(),
                    help: named.help.clone(),
                }),
                drawn_at: Some(named.opened_at),
                drawn_in: Some(named.node),
                origin: whole(named.node),
                control: None,
                slot: None,
                link: None,
            })
        })
        .chain(
            reading
                .text
                .iter()
                .enumerate()
                .filter(|(i, _)| !in_titles.contains(i))
                .map(|(_, piece)| piece.clone()),
        )
        .filter(|piece| !piece.drawn_in.is_some_and(shut_out));
    // A control named by what it holds says its words and its named boxes in the order they are drawn, as a document reads its element.
    let mut pieces: Vec<Piece> = pieces.collect();
    pieces.sort_by_key(|piece| piece.drawn_at);

    let bands = Bands::new(controls.iter().map(|(_, bounds)| *bounds));
    let mut drawn_values = vec![String::new(); controls.len()];
    for piece in pieces {
        // The control it is drawn inside, or failing that the smallest one whose box contains it, so a button inside a card is named by its own label.
        let owner = match piece
            .control
            .and_then(|node| control_at.get(&node).copied())
        {
            Some(i) if holds_what_it_draws(&controls[i].0.role, named_controls[i]) => None,
            Some(i) => Some(i),
            // A live region speaks for itself, so the control whose box it happens to sit in never takes its words.
            None if piece.role.live().is_some() => None,
            None => bands
                .at(piece.rect.y + piece.rect.height / 2.0)
                .into_iter()
                .map(|i| (i, &controls[i]))
                .filter(|(i, (control, _))| !holds_what_it_draws(&control.role, named_controls[*i]))
                .filter(|(_, (_, bounds))| contains(*bounds, piece.rect))
                .filter(|(_, (control, bounds))| piece.shows_on(control.node, *bounds))
                // A control called what the application says takes no name from what is drawn over it, so what it does not hold is read beside it rather than lost.
                .filter(|(i, (control, _))| !named_controls[*i] || control.role.draws_its_value())
                .filter(|(_, (control, _))| !piece.groups(control.node))
                .filter(|(_, (control, _))| !piece.lies_under(control.node, &reading))
                // A dialog centered over the button that opened it is drawn on the layer above it, and covers it rather than labels it.
                .filter(|(_, (control, _))| {
                    !(piece.drawn_in.is_some_and(|node| layers.holds(node))
                        && !layers.holds(control.node))
                })
                .min_by(|(_, (_, a)), (_, (_, b))| area(*a).total_cmp(&area(*b)))
                .map(|(i, _)| i),
        };
        let drawn = piece.named_box.is_none() && piece.role.link().is_none();
        match owner {
            // What a field or a select shows is its value; a select nobody named is also called by its choice, as a document calls it, and a field never by what was typed into it.
            Some(i) if drawn && controls[i].0.role.draws_its_value() => {
                append(&mut drawn_values[i], &piece.text);
                if !named_controls[i] && !controls[i].0.role.draws_what_was_typed() {
                    append(&mut fallbacks[i], &piece.text);
                }
            }
            // A control the application named is called that, whatever it draws.
            Some(i) if named_controls[i] && piece.role.link().is_none() => {}
            Some(i) if drawn && !controls[i].0.role.is_named_by_its_content() => {
                append(&mut fallbacks[i], &piece.text)
            }
            Some(i) if piece.role.link().is_none() => append(&mut found[i].node.name, &piece.text),
            // Text belonging to no control is still content: a heading, a caption, the paragraph a dialog asks about. A link run is its own node wherever it sits.
            _ => {
                let help = piece
                    .named_box
                    .as_ref()
                    .map(|named| named.help.clone())
                    .unwrap_or_default();
                let node = help.said_on(
                    AccessNode {
                        id: piece.link.map(AccessId::own),
                        focused: piece.link.is_some() && focused == piece.link,
                        lang: piece.lang.clone(),
                        direction: piece.direction,
                        position: piece.position,
                        value: piece
                            .named_box
                            .as_ref()
                            .and_then(|named| named.value.clone()),
                        modal: piece.drawn_in.is_some_and(|node| modal(&piece.role, node)),
                        ..unaddressed(piece.origin, piece.role, piece.text, piece.rect)
                    },
                    &reading,
                );
                found.push(match piece.named_box {
                    Some(named) if holds_what_is_inside(&node.role) => {
                        Found::holding(node, named.node, &reading)
                    }
                    _ => Found {
                        slot: piece.slot,
                        ..Found::inside(node, piece.drawn_in, &reading)
                    },
                });
            }
        }
    }
    for ((control, drawn), fallback) in found.iter_mut().zip(drawn_values).zip(fallbacks) {
        if control.node.value.is_none() && !drawn.is_empty() {
            control.node.value = Some(Value::Text(drawn.into()));
        }
        if control.node.name.is_empty() {
            control.node.name = fallback;
        }
    }
    name_what_is_controlled(&mut found);

    let mut titles = vec![String::new(); reading.titled.len()];
    // A heading inside another is part of its name, and is read later in the frame, so it is named first.
    for (title, titled) in reading.titled.iter().enumerate().rev() {
        let mut name = String::new();
        for said in &titled.said {
            match &said.what {
                Saying::Words(words) => append(&mut name, words),
                Saying::Paragraph(i) => append(&mut name, &reading.text[*i].text),
                Saying::Control(node) => {
                    if let Some(&i) = control_at.get(node) {
                        append(&mut name, &said_inside_a_name(&found[i].node));
                    }
                }
                Saying::Named(i) => {
                    let named = &reading.named[*i];
                    match &named.value {
                        Some(value) if named.role.is_range() => {
                            append(&mut name, &said_by_a_range(Some(value)))
                        }
                        _ => append(&mut name, &named.label),
                    }
                }
                Saying::Value(value) => append(&mut name, &said_by_a_range(Some(value))),
                Saying::Heading(inner) => append(&mut name, &titles[*inner]),
            }
        }
        titles[title] = name;
    }

    found.extend(
        reading
            .stated
            .iter()
            .filter(|stated| !shut_out(stated.node))
            .filter_map(|stated| {
                let rect = visible_rect(stated.node)?;
                let node = stated.help.clone().said_on(
                    AccessNode {
                        position: stated.position,
                        value: stated.value.clone(),
                        ..unaddressed(whole(stated.node), stated.role.clone(), String::new(), rect)
                    },
                    &reading,
                );
                Some(Found::holding(node, stated.node, &reading))
            }),
    );

    found.extend(
        reading
            .structures
            .iter()
            .filter(|structure| !shut_out(structure.node))
            .filter_map(|structure| {
                let rect = visible_rect(structure.node)?;
                let node = structure.help.clone().said_on(
                    AccessNode {
                        modal: modal(&structure.role, structure.node),
                        ..unaddressed(
                            whole(structure.node),
                            structure.role.clone(),
                            String::new(),
                            rect,
                        )
                    },
                    &reading,
                );
                Some(Found::holding(node, structure.node, &reading))
            }),
    );

    found.extend(
        reading
            .titled
            .iter()
            .zip(titles)
            .filter(|(titled, _)| !shut_out(titled.node))
            .filter_map(|(titled, name)| {
                let rect = visible_rect(titled.node)?;
                let node = titled.help.clone().said_on(
                    AccessNode {
                        lang: titled.lang.clone(),
                        direction: titled.direction,
                        ..unaddressed(whole(titled.node), titled.role.clone(), name, rect)
                    },
                    &reading,
                );
                Some(Found::holding(node, titled.node, &reading))
            }),
    );

    let mut read_whole: FxHashMap<AccessOrigin, u32> = FxHashMap::default();
    for f in &mut found {
        if f.node.origin.part == AccessPart::Whole {
            let times = read_whole.entry(f.node.origin).or_insert(0);
            f.node.origin.nth = *times;
            *times += 1;
        }
        f.node.silent = f
            .holds
            .or(f.within)
            .is_some_and(|node| reading.scope(node).silent);
        if let Some(described) = f
            .holds
            .and_then(|node| reading.role_descriptions.get(&node))
        {
            f.node.role_description = Some(described.clone());
        }
    }
    let surfaces = nested_surfaces(commands);
    let boxes: Vec<Option<NodeId>> = found.iter().map(|f| f.holds.or(f.within)).collect();
    let (nodes, order, anchors) = arrange(found, &reading, &reading.surfaces_in);
    let mut listed = vec![None; nodes.len()];
    for (at, place) in boxes.into_iter().zip(order) {
        if let Some(place) = place {
            listed[place] = at;
        }
    }
    ReadSurface {
        tree: SurfaceTree {
            nodes: nodes
                .into_iter()
                .map(AccessNode::kept_to_its_role)
                .collect(),
            nested: surfaces.into_iter().zip(anchors).collect(),
        },
        boxes: listed,
        surfaces_in: reading.surfaces_in,
    }
}

/// Gives each control with no name of its own the name of the control that [names what it controls](Role::names_what_it_controls) and controls it.
fn name_what_is_controlled(found: &mut [Found]) {
    let namers: Vec<(AccessId, String)> = found
        .iter()
        .filter(|f| f.node.role.names_what_it_controls(f.node.has_popup) && !f.node.name.is_empty())
        .filter_map(|f| Some((f.node.controls?, f.node.name.clone())))
        .collect();
    for f in found.iter_mut().filter(|f| f.node.name.is_empty()) {
        if let Some((_, name)) = namers
            .iter()
            .find(|(controlled, _)| Some(*controlled) == f.node.id)
        {
            f.node.name = name.clone();
        }
    }
}

/// The origin of a node read for the box at `node` itself.
fn whole(node: NodeId) -> AccessOrigin {
    AccessOrigin {
        surface: None,
        element: Some(ElementId(node.into())),
        part: AccessPart::Whole,
        nth: 0,
    }
}

/// A node nothing addresses and that carries no state, as text, a named box and a stated box begin before saying what sets each apart.
fn unaddressed(origin: AccessOrigin, role: Role, name: String, rect: Rect) -> AccessNode {
    AccessNode {
        id: None,
        origin,
        parent: None,
        role,
        name,
        rect,
        role_description: None,
        focused: false,
        enabled: true,
        toggled: None,
        value: None,
        description: None,
        invalid: false,
        required: false,
        readonly: false,
        busy: false,
        orientation: None,
        expanded: None,
        checked: None,
        position: None,
        lang: None,
        direction: None,
        active_descendant: None,
        controls: None,
        current: None,
        has_popup: None,
        keyboard_shortcut: None,
        sort: None,
        multiselectable: false,
        modal: false,
        selection: None,
        line_starts: Vec::new(),
        supports: ActionSupport::default(),
        utterance: None,
        silent: false,
    }
}

/// How the innermost control around something drawn reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Drawn {
    /// It is inside no control.
    #[default]
    Free,
    /// The control is named by it and it is read as nothing else, as a button is by its label.
    Names,
    /// The control holds it as content read inside it, a heading still a heading and each run of text a node of its own, and is named by its words too unless the application named it: an item of a list a person moves through, whose words are what a reader hears as it takes focus.
    NamesAndHolds,
    /// The control holds it as content read inside it and is not named by it: a structure a person operates (a list box, a tree, a grid, a menu, a toolbar), or a table a reader walks, would otherwise be called by everything it shows, a tab panel is named by its tab, and a scroll area that is a stop, a group a reader moves into (a navigation menu's panel) or a group of controls that takes the keyboard (a step of a form), given a name says what it holds without saying it all.
    Holds,
}

impl Drawn {
    fn inside(role: &Role, named: bool) -> Self {
        match role {
            Role::ListItem => Self::NamesAndHolds,
            Role::List
            | Role::ListBox
            | Role::Tree
            | Role::Grid
            | Role::TreeGrid
            | Role::Table
            | Role::Menu
            | Role::Toolbar
            | Role::MenuBar
            | Role::TabList
            | Role::RadioGroup
            | Role::Dialog
            | Role::AlertDialog
            | Role::TabPanel => Self::Holds,
            Role::ScrollArea | Role::Group | Role::NamedGroup if named => Self::Holds,
            _ => Self::Names,
        }
    }

    fn holds(self) -> bool {
        matches!(self, Self::NamesAndHolds | Self::Holds)
    }
}

/// Whether a control holds the text it draws as content read inside it, rather than only being named by it: see [`Drawn`].
fn holds_what_it_draws(role: &Role, named: bool) -> bool {
    Drawn::inside(role, named).holds()
}

/// Whether a node read for a box holds the nodes read inside that box. Text, and a picture, are read as what they say; a box named as a group reads as its name, a caption beside what it groups.
fn holds_what_is_inside(role: &Role) -> bool {
    !matches!(role, Role::Label | Role::KeyboardInput | Role::Drawing)
}

/// Whether a box given no name is still a node for the nodes inside it, as the element a document makes of it is: a tab list around its tabs, an item of a list around what it holds, a dialog around what it asks, a landmark around its region. A plain group is scaffolding, a heading is named by what it holds (see [`is_named_by_content`]), and a section or a form with no name is no landmark.
fn holds_structure(role: &Role) -> bool {
    matches!(
        role,
        Role::TabList
            | Role::TabPanel
            | Role::RadioGroup
            | Role::NamedGroup
            | Role::Menu
            | Role::ListBox
            | Role::Tree
            | Role::Grid
            | Role::TreeGrid
            | Role::Table
            | Role::Row
            | Role::TreeRow
            | Role::RowGroup
            | Role::Toolbar
            | Role::MenuBar
            | Role::List
            | Role::ListItem
            | Role::Dialog
            | Role::AlertDialog
            | Role::Status
            | Role::Log
            | Role::Alert
            | Role::Banner
            | Role::Navigation
            | Role::Main
            | Role::Complementary
            | Role::ContentInfo
            | Role::Article
            | Role::Search
    )
}

/// Whether a box given no name is a node for the nodes inside it because the application said what it is, as a component call's `role:` does: a role said on purpose is never scaffolding, so a section or a form said that way is read as one wherever a document makes it one, unlike a plain wrapper the widget gave that role. A plain group says nothing, said or not.
fn said_as_structure(role: &Role, said: Option<&Role>) -> bool {
    said == Some(role) && *role != Role::Group && role.is_annotatable()
}

/// What a reader hears after a control's name, role and state: what it says of itself, then the words of the box that describes it, separated by a space as the texts a description is made of are.
fn described(own: Option<String>, by: Option<String>) -> Option<String> {
    match (own, by) {
        (Some(own), Some(by)) => Some(format!("{own} {by}")),
        (own, by) => own.or(by),
    }
}

/// Whether a box given no name is named by what it holds, as a document's `<h2>` or `<td>` is by its content: a heading, read as one node of its role and level rather than as the plain text it holds, and a cell of a table, walked as a grid or not, or a header of a column or a row that is no control, read as the words it shows. Its name is what a browser reads in the element a document makes of it, each thing in draw order: the words drawn outside every control; a control's own name, or the value of a control a reader is told as one ([`said_inside_a_name`]); a heading inside it by that heading's name; and a named box by its name, or a progress bar by its value, in place of what it holds. A box with no role of its own read as its name in place of the words it draws ([`Role::name_replaces_content`]) still lets through the controls and the named boxes inside it, as a document says its name as text there and keeps its controls; and a box given no name that a browser does not look into ([`closes_a_name`]) adds nothing of what it holds. A control stays a node of its own inside it, with its own role and name.
fn is_named_by_content(role: &Role) -> bool {
    matches!(
        role,
        Role::Heading(_) | Role::Cell | Role::GridCell | Role::ColumnHeader | Role::RowHeader
    )
}

/// Whether a box of this role given no name keeps what it holds out of the name of a box [named by its content](is_named_by_content), as a browser does not look inside the element a document makes of it there: a landmark, a form, an article, a group of controls under one name, a structure a person steps into, a row, a live region, a progress bar or a rule. A browser does look inside the closing landmark, which a document writes as `<footer>`, a section with no name, a list and its items.
fn closes_a_name(role: &Role) -> bool {
    matches!(
        role,
        Role::Banner
            | Role::Navigation
            | Role::Main
            | Role::Complementary
            | Role::Search
            | Role::Article
            | Role::Form
            | Role::NamedGroup
            | Role::Dialog
            | Role::AlertDialog
            | Role::TabList
            | Role::TabPanel
            | Role::RadioGroup
            | Role::Menu
            | Role::ListBox
            | Role::Tree
            | Role::Grid
            | Role::TreeGrid
            | Role::Table
            | Role::Row
            | Role::TreeRow
            | Role::RowGroup
            | Role::Toolbar
            | Role::MenuBar
            | Role::Status
            | Role::Log
            | Role::Alert
            | Role::ProgressBar
            | Role::Meter
            | Role::Separator
    )
}

/// What a control says inside the name of a box [named by its content](is_named_by_content), as a document reads a control embedded in such a name: a field or a select by the text it shows, a range as [`said_by_a_range`], and any other control by its own name.
fn said_inside_a_name(node: &AccessNode) -> String {
    let value = node.value.as_ref();
    if node.role.is_range() {
        return said_by_a_range(value);
    }
    if node.role.draws_its_value() {
        return value.and_then(Value::text).unwrap_or_default().to_string();
    }
    node.name.clone()
}

/// What a range says inside the name of a box [named by its content](is_named_by_content): the words for where it stands, or else the number.
fn said_by_a_range(value: Option<&Value>) -> String {
    match value {
        Some(Value::Number {
            text: None,
            reading,
        }) => reading.now().to_string(),
        value => value.and_then(Value::text).unwrap_or_default().to_string(),
    }
}

/// Whether a box given no name and no reading still tells a reader something by its role alone, as the element a document makes of it does: a progress bar with no reading says work is under way, a rule that one part ends there, and a blank cell that its row has one there, so the cells after it are read under their own columns. A live region is there before it says anything, since a reader hears only what changes in a region it already knows.
fn speaks_by_role(role: &Role) -> bool {
    matches!(
        role,
        Role::ProgressBar
            | Role::Separator
            | Role::Cell
            | Role::GridCell
            | Role::ColumnHeader
            | Role::RowHeader
    ) || role.live().is_some()
}

/// Whether `command` draws part of a picture: a bitmap or a path wherever it is drawn, and anything painted inside a [drawing](Role::Drawing), its words included, which are read as its name or, while it has none, not at all.
fn draws_art(command: &DrawCommand, pictured: bool) -> bool {
    match command {
        DrawCommand::Image { .. } | DrawCommand::Path { .. } => true,
        DrawCommand::Rect { .. } | DrawCommand::Line { .. } | DrawCommand::Text { .. } => pictured,
        _ => false,
    }
}

/// A node on its way into the tree: the box it was read for, if it holds what is inside that box, where in the frame's nesting it sits, and where it falls in reading order.
struct Found {
    node: AccessNode,
    holds: Option<NodeId>,
    /// The innermost box around it: for a node read for a box, the box's parent; for text, the box it is drawn in.
    within: Option<NodeId>,
    /// Its rect where the flow puts it, which a box stuck to the edge of a scrolled view is read by among its siblings: the header row of a grid is read before the rows scrolled under it.
    key: Rect,
    /// Where it is read in a paragraph holding boxes among its words, for a stretch of those words or what is in one of those boxes: the paragraph's element, and its place there, the stretches even and the boxes odd. Read where the paragraph is among what is around it, and in that place among the rest of the paragraph, whatever lines the boxes stand on.
    slot: Option<(NodeId, u32)>,
}

impl Found {
    /// Keyed by the box as it is drawn, not by the area the pointer finds it in: a control that reaches past its edges is still read where it stands among its siblings. Whether it is the current one of its set is read from the box itself, a row or a list item as much as a control.
    fn holding(node: AccessNode, at: NodeId, reading: &Reading) -> Self {
        let drawn = visible_rect(at).unwrap_or(node.rect);
        Self {
            key: reading.in_flow(drawn, Some(at)),
            within: reading.parent_of(at),
            holds: Some(at),
            node: AccessNode {
                current: reading.currents.get(&at).copied(),
                ..node
            },
            slot: None,
        }
    }

    fn inside(node: AccessNode, at: Option<NodeId>, reading: &Reading) -> Self {
        Self {
            key: reading.in_flow(node.rect, at),
            within: at,
            holds: None,
            node,
            slot: None,
        }
    }

    /// Whether a reader is told about it for what it says itself, rather than only for the nodes it holds.
    fn speaks(&self) -> bool {
        self.node.id.is_some()
            || !self.node.name.is_empty()
            || self.node.position.is_some()
            || self.node.value.is_some()
            || speaks_by_role(&self.node.role)
    }
}

/// Joins `found` into a tree and lists it in reading order: each node in the nearest node around it, siblings by where they fall, the cells of a row by the columns they are in wherever each is drawn, and a node that says nothing itself kept only while it holds one that does. Answers with the place in the list each of `found` took, `None` for one left out, and that of the nearest node around each of `anchors`, a box of the frame.
fn arrange(
    found: Vec<Found>,
    reading: &Reading,
    anchors: &[Option<NodeId>],
) -> (Vec<AccessNode>, Vec<Option<usize>>, Vec<Option<usize>>) {
    let mut holders: FxHashMap<NodeId, usize> = FxHashMap::default();
    for (i, f) in found.iter().enumerate() {
        if let Some(node) = f.holds {
            holders.entry(node).or_insert(i);
        }
    }
    let enclosing = |mut at: Option<NodeId>| {
        while let Some(node) = at {
            if let Some(&holder) = holders.get(&node) {
                return Some(holder);
            }
            at = reading.parent_of(node);
        }
        None
    };
    let parents: Vec<Option<usize>> = found.iter().map(|f| enclosing(f.within)).collect();
    let slots: Vec<Option<(NodeId, u32)>> = found
        .iter()
        .map(|f| f.slot.or_else(|| held_slot(f, reading, &holders)))
        .collect();
    let keys: Vec<Rect> = found
        .iter()
        .zip(&slots)
        .map(|(f, slot)| match slot {
            Some((paragraph, _)) => visible_rect(*paragraph)
                .map(|rect| reading.in_flow(rect, Some(*paragraph)))
                .unwrap_or(f.key),
            None => f.key,
        })
        .collect();

    let mut kept: Vec<bool> = found.iter().map(Found::speaks).collect();
    for i in 0..found.len() {
        if !kept[i] {
            continue;
        }
        let mut at = parents[i];
        while let Some(above) = at {
            if kept[above] {
                break;
            }
            kept[above] = true;
            at = parents[above];
        }
    }
    let kept_around = |mut at: Option<usize>| {
        while let Some(i) = at {
            if kept[i] {
                return Some(i);
            }
            at = parents[i];
        }
        None
    };

    let mut roots = Vec::new();
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); found.len()];
    for i in (0..found.len()).filter(|&i| kept[i]) {
        match kept_around(parents[i]) {
            Some(parent) => children[parent].push(i),
            None => roots.push(i),
        }
    }
    let turns = Turns::of(reading);
    let turns_within: Vec<Vec<NodeId>> = (0..found.len())
        .map(|i| {
            let container = kept_around(parents[i]).and_then(|parent| found[parent].holds);
            let start = slots[i].map(|(paragraph, _)| paragraph).or(found[i].within);
            turns.between(start, container, reading)
        })
        .collect();
    let leaves: Vec<Leaf> = (0..found.len())
        .map(|i| Leaf {
            key: keys[i],
            place: slots[i].map(|(_, place)| place),
            node: found[i].holds.or(found[i].within),
            turns: &turns_within[i],
        })
        .collect();
    turns.sort(&mut roots, None, &leaves, reading);
    for (parent, siblings) in children.iter_mut().enumerate() {
        turns.sort(siblings, found[parent].holds, &leaves, reading);
        let is_row = matches!(found[parent].node.role, Role::Row | Role::TreeRow);
        let level = |pair: &[usize]| leaves[pair[0]].key.y == leaves[pair[1]].key.y;
        if is_row && !siblings.windows(2).all(level) {
            let mut document = DocumentOrder::default();
            siblings.sort_by(|&a, &b| document.compare(leaves[a].node, leaves[b].node));
        }
    }

    let anchors = anchors
        .iter()
        .map(|anchor| kept_around(enclosing(*anchor)))
        .collect::<Vec<_>>();
    let (nodes, placed) = flatten(
        found.into_iter().map(|f| f.node).collect(),
        &roots,
        &children,
    );
    let anchors = anchors
        .into_iter()
        .map(|anchor| anchor.and_then(|i| placed[i]))
        .collect();
    (nodes, placed, anchors)
}

/// Where `found` is read in a paragraph holding boxes among its words, when it is in one of those boxes with nothing read between them that holds it: see [`Found::slot`]. `holders` is where each box that something found holds is found.
fn held_slot(
    found: &Found,
    reading: &Reading,
    holders: &FxHashMap<NodeId, usize>,
) -> Option<(NodeId, u32)> {
    let mut at = found.holds.or(found.within);
    let mut first = true;
    while let Some(node) = at {
        if !first && holders.contains_key(&node) {
            return None;
        }
        if let Some(&(paragraph, place)) = reading.held.get(&node) {
            return Some((paragraph, 2 * place as u32 + 1));
        }
        first = false;
        at = reading.parent_of(node);
    }
    None
}

/// Where a node found falls among its siblings: its key and its place in a paragraph, as [`Found`] says them, the box it was read for or is drawn in, and the [turns](Turns) between the node holding it and it.
struct Leaf<'a> {
    key: Rect,
    place: Option<u32>,
    node: Option<NodeId>,
    turns: &'a [NodeId],
}

/// Where boxes that stand at one place on screen fall in the document, each looked up once: a row opening from no height starts where the next one does, and is read before it.
#[derive(Default)]
struct DocumentOrder {
    roots: Vec<NodeId>,
    places: FxHashMap<NodeId, (usize, Vec<Rank>)>,
}

impl DocumentOrder {
    fn compare(&mut self, a: Option<NodeId>, b: Option<NodeId>) -> std::cmp::Ordering {
        match (a, b) {
            (Some(a), Some(b)) => {
                self.look_up(a);
                self.look_up(b);
                self.places[&a].cmp(&self.places[&b])
            }
            _ => b.is_some().cmp(&a.is_some()),
        }
    }

    fn look_up(&mut self, node: NodeId) {
        if self.places.contains_key(&node) {
            return;
        }
        let place = document_position(node);
        let root = self.roots.iter().position(|&root| root == place.root);
        let root = root.unwrap_or_else(|| {
            self.roots.push(place.root);
            self.roots.len() - 1
        });
        self.places.insert(node, (root, place.path));
    }
}

/// The boxes of a frame that read in another direction than the box around them, or than the surface for one drawn at the top: where the reading direction turns.
///
/// Siblings are read along the direction of the innermost box holding both, so the siblings inside a box that turns are read as one piece where it stands among the rest, by the rect around them, and along its own direction among themselves: a box that turns nothing changes nothing, and two siblings never compare differently in a pair than in the whole list.
struct Turns {
    surface: Direction,
    any: bool,
}

impl Turns {
    fn of(reading: &Reading) -> Self {
        let surface = crate::context::peek_direction();
        let any = reading.scopes.values().any(|scope| {
            scope
                .direction
                .is_some_and(|direction| direction != surface)
        });
        Self { surface, any }
    }

    fn direction(&self, node: Option<NodeId>, reading: &Reading) -> Direction {
        node.and_then(|node| reading.scopes.get(&node)?.direction)
            .unwrap_or(self.surface)
    }

    /// The boxes that turn from `start` up to `container`, which is left out, the outermost first.
    fn between(
        &self,
        start: Option<NodeId>,
        container: Option<NodeId>,
        reading: &Reading,
    ) -> Vec<NodeId> {
        let mut turns = Vec::new();
        let mut at = start.filter(|_| self.any);
        while let Some(node) = at.filter(|&node| Some(node) != container) {
            let parent = reading.parent_of(node);
            if self.direction(Some(node), reading) != self.direction(parent, reading) {
                turns.push(node);
            }
            at = parent;
        }
        turns.reverse();
        turns
    }

    /// Sorts `siblings`, the nodes found that `container` holds, by `leaves` into reading order.
    fn sort(
        &self,
        siblings: &mut [usize],
        container: Option<NodeId>,
        leaves: &[Leaf<'_>],
        reading: &Reading,
    ) {
        let mut pieces: FxHashMap<NodeId, (Rect, usize)> = FxHashMap::default();
        for &i in siblings.iter() {
            for &turn in leaves[i].turns {
                pieces
                    .entry(turn)
                    .and_modify(|(rect, first)| {
                        *rect = rect.union(leaves[i].key);
                        *first = (*first).min(i);
                    })
                    .or_insert((leaves[i].key, i));
            }
        }
        let around = self.direction(container, reading);
        let mut document = DocumentOrder::default();
        siblings.sort_by(|&a, &b| {
            let (along_a, along_b) = (leaves[a].turns, leaves[b].turns);
            let shared = along_a
                .iter()
                .zip(along_b)
                .take_while(|(x, y)| x == y)
                .count();
            let direction = shared.checked_sub(1).map_or(around, |inner| {
                self.direction(Some(along_a[inner]), reading)
            });
            let side = |i: usize| match leaves[i].turns.get(shared) {
                Some(piece) => {
                    let (rect, first) = pieces[piece];
                    (rect, None, Some(*piece), first)
                }
                None => (leaves[i].key, leaves[i].place, leaves[i].node, i),
            };
            let (rect_a, place_a, node_a, first_a) = side(a);
            let (rect_b, place_b, node_b, first_b) = side(b);
            reading_order(rect_a, rect_b, direction)
                .then(place_a.cmp(&place_b))
                .then_with(|| document.compare(node_a, node_b))
                .then(first_a.cmp(&first_b))
        });
    }
}

/// Lists the tree `roots` and `children` make of `nodes` depth first, each node's [`parent`](AccessNode::parent) set to its parent's place in the list, and returns it with the place each of `nodes` took: `None` for one the tree does not reach.
fn flatten(
    nodes: Vec<AccessNode>,
    roots: &[usize],
    children: &[Vec<usize>],
) -> (Vec<AccessNode>, Vec<Option<usize>>) {
    let mut placed: Vec<Option<usize>> = vec![None; nodes.len()];
    let mut nodes: Vec<Option<AccessNode>> = nodes.into_iter().map(Some).collect();
    let mut listed = Vec::with_capacity(nodes.len());
    let mut pending: Vec<(usize, Option<usize>)> =
        roots.iter().rev().map(|&root| (root, None)).collect();
    while let Some((at, parent)) = pending.pop() {
        let Some(mut node) = nodes[at].take() else {
            continue;
        };
        node.parent = parent;
        placed[at] = Some(listed.len());
        pending.extend(
            children[at]
                .iter()
                .rev()
                .map(|&child| (child, Some(listed.len()))),
        );
        listed.push(node);
    }
    (listed, placed)
}

/// Joins to `nodes`, a snapshot, the snapshots in `grafts`, each under the node of `nodes` it names or at the top for `None`: how [`snapshot`] joins the surfaces nested in a frame to the frame's own tree.
///
/// The nodes already in `nodes` keep their order; a grafted snapshot's top nodes are read among the siblings they join by where they fall, along the direction of the node they join, or `surface`, the direction of the surface `nodes` were read on, at the top.
pub fn graft(
    nodes: Vec<AccessNode>,
    grafts: Vec<(Option<usize>, Vec<AccessNode>)>,
    surface: Direction,
) -> Vec<AccessNode> {
    graft_in_order(nodes, grafts, surface).0
}

/// [`graft`], and the place in what it lists that each node took, `nodes` first and then the snapshots in turn.
fn graft_in_order(
    nodes: Vec<AccessNode>,
    grafts: Vec<(Option<usize>, Vec<AccessNode>)>,
    surface: Direction,
) -> (Vec<AccessNode>, Vec<Option<usize>>) {
    if grafts.iter().all(|(_, inner)| inner.is_empty()) {
        let order = (0..nodes.len()).map(Some).collect();
        return (nodes, order);
    }
    let mut all = nodes;
    let mut roots = Vec::new();
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); all.len()];
    for (i, node) in all.iter().enumerate() {
        match node.parent.filter(|&parent| parent < i) {
            Some(parent) => children[parent].push(i),
            None => roots.push(i),
        }
    }
    let outer = all.len();
    for (parent, inner) in grafts {
        let offset = all.len();
        let mut tops = Vec::new();
        for (k, node) in inner.into_iter().enumerate() {
            children.push(Vec::new());
            match node.parent.filter(|&above| above < k) {
                Some(above) => children[offset + above].push(offset + k),
                None => tops.push(offset + k),
            }
            all.push(node);
        }
        let parent = parent.filter(|&parent| parent < outer);
        let direction = parent
            .and_then(|parent| all[parent].direction)
            .unwrap_or(surface);
        let siblings = match parent {
            Some(parent) => &mut children[parent],
            None => &mut roots,
        };
        *siblings = merge(std::mem::take(siblings), tops, |a, b| {
            reading_order(all[a].rect, all[b].rect, direction)
        });
    }
    flatten(all, &roots, &children)
}

/// `a` and `b`, each already in order, as one list in order: of two that compare equal, `a`'s first.
fn merge(
    a: Vec<usize>,
    b: Vec<usize>,
    order: impl Fn(usize, usize) -> std::cmp::Ordering,
) -> Vec<usize> {
    let mut merged = Vec::with_capacity(a.len() + b.len());
    let (mut a, mut b) = (a.into_iter().peekable(), b.into_iter().peekable());
    loop {
        let next = match (a.peek(), b.peek()) {
            (Some(&x), Some(&y)) if order(y, x).is_lt() => b.next(),
            (Some(_), _) => a.next(),
            (None, _) => b.next(),
        };
        match next {
            Some(i) => merged.push(i),
            None => return merged,
        }
    }
}

/// Something a reader lands on that is not a control of its own: a run of text, or a box the application named.
#[derive(Clone)]
struct Piece {
    text: String,
    rect: Rect,
    role: Role,
    lang: Option<LocaleTag>,
    direction: Option<Direction>,
    /// Where a named box sits among the items of its set, as its role says it.
    position: Option<SetPosition>,
    /// The box the application named, for a piece that is one rather than a run of text.
    named_box: Option<NamedBox>,
    /// Where in the frame a run of text was drawn, or a named box began.
    drawn_at: Option<usize>,
    /// The innermost box a run of text was drawn in, or the named box itself.
    drawn_in: Option<NodeId>,
    origin: AccessOrigin,
    /// The innermost control a run of text was drawn inside, which names it whatever scrolling or clipping has done to where it shows.
    control: Option<NodeId>,
    /// For a run of the words of a paragraph holding boxes among them, the paragraph's element and the run's place among its stretches and boxes: see [`Found::slot`].
    slot: Option<(NodeId, u32)>,
    /// The place in the tab order of a link among a paragraph's words.
    link: Option<focus::FocusId>,
}

#[derive(Clone)]
struct NamedBox {
    node: NodeId,
    value: Option<Value>,
    help: Help,
}

impl Piece {
    /// Whether this is a named box around the control at `node` that names a group the control is in, such as a tab list, and never the control itself.
    fn groups(&self, node: NodeId) -> bool {
        self.named_box
            .as_ref()
            .is_some_and(|named| crate::input_region::is_inside(node, named.node))
    }

    /// Whether this and the part of the control at `node`, of `bounds`, it stands on are ever on screen together: a row scrolled out of its list is where what stands under the list is, and covers none of it.
    fn shows_on(&self, node: NodeId, bounds: Rect) -> bool {
        uncut_beside(self.drawn_in, Some(node), self.rect).is_some()
            && uncut_beside(Some(node), self.drawn_in, bounds)
                .is_some_and(|shown| contains(shown, self.rect))
    }

    /// Whether this is a run of text, or a named box, painted before the control at `node` began, outside it: the control is drawn over it, as a menu is over the page it opens on, so it is covered rather than a label.
    fn lies_under(&self, node: NodeId, reading: &Reading) -> bool {
        self.drawn_at
            .zip(reading.controls_opened.get(&node))
            .is_some_and(|(drawn, opened)| drawn < *opened)
    }
}

/// What an element's ancestors said that reaches it.
#[derive(Clone, Default)]
struct Scope {
    hidden: bool,
    /// Whether the nearest box around that says anything of announcing its changes says they are not.
    silent: bool,
    lang: Option<LocaleTag>,
    direction: Option<Direction>,
}

impl Scope {
    /// What the boxes `node` inherits from say of its language and direction, for an element drawn at the top of the frame: the page's root says nothing, while an overlay's or a fixed layer's content is drawn apart from the place it is declared and still reads as that place does.
    fn declared_around(node: NodeId) -> Self {
        let around = || {
            crate::inherit::lineage(node)
                .skip(1)
                .filter_map(crate::annotation::peek)
        };
        Self {
            hidden: false,
            silent: false,
            lang: around().find_map(|annotation| annotation.lang),
            direction: around().find_map(|annotation| annotation.direction),
        }
    }
}

/// A box the application gave a name to, and what it drew that a reader would otherwise have found.
struct Named {
    node: NodeId,
    label: Arc<str>,
    lang: Option<LocaleTag>,
    direction: Option<Direction>,
    /// What the box said it is; [`Role::Group`] for a box with no role of its own.
    role: Role,
    /// Where it sits among the items of its set, as its role says it.
    position: Option<SetPosition>,
    /// What it shows, such as how far a bar has filled.
    value: Option<Value>,
    help: Help,
    /// The named box this one sits in, by its place in [`Reading::named`].
    enclosing: Option<usize>,
    /// The box named by its content whose name this one's is part of, by its place in [`Reading::titled`]: see [`Open::titled`] and [`Reading::resolve_titles`].
    titled: Option<usize>,
    /// Where in the frame the box began.
    opened_at: usize,
    drew_text: bool,
    /// Whether it drew words of its own, outside every control and every named box inside it, in a text holding no link: words a document reads its name in place of.
    drew_words: bool,
    drew_art: bool,
}

/// A box given no name that says what a reader cannot see for itself: where it sits among items a reader cannot count, such as the header row of a grid whose rows are not all built, or the value it shows, such as how far a bar has filled. That is what it has to say, so it is a node of its own; the controls and the text inside it are read inside it as they would be without it, and none of them becomes its name.
struct Stated {
    node: NodeId,
    role: Role,
    position: Option<SetPosition>,
    value: Option<Value>,
    help: Help,
}

/// A box given no name that a reader names by what it holds, in draw order: see [`is_named_by_content`].
struct Titled {
    node: NodeId,
    role: Role,
    lang: Option<LocaleTag>,
    direction: Option<Direction>,
    help: Help,
    /// What each thing in it says in its name, in draw order.
    said: Vec<Said>,
}

/// One thing a box [named by its content](is_named_by_content) says in its name.
struct Said {
    /// The innermost named box around it, by its place in [`Reading::named`]: it reaches the name only through named boxes read in place of the words they draw.
    within: Option<usize>,
    what: Saying,
}

enum Saying {
    Words(String),
    /// A run of text holding a link, inside a named box in the box named by its content, by its place in [`Reading::text`]: words of the name once that box is read in place of its words, a node of its own otherwise.
    Paragraph(usize),
    Control(NodeId),
    /// A named box that is no control, by its place in [`Reading::named`].
    Named(usize),
    /// What a range that is no control shows.
    Value(Value),
    /// A box named by its content inside this one, by its place in [`Reading::titled`].
    Heading(usize),
}

/// A box given no name whose role is a structure a reader steps into: see [`holds_structure`].
struct Structure {
    node: NodeId,
    role: Role,
    help: Help,
}

/// What a box that is no control says beside its name: the text that describes it and whether what it holds fails its checks, as a group of controls under one name says them, the axis it runs along, as a rule says it, which way the rows are sorted by the column it heads, as the header of a table read rather than walked says it, and which saying of its name a live region is at. A control's is kept in the focus order with the rest of its state.
#[derive(Clone, Debug, Default)]
struct Help {
    description: Option<String>,
    described_by: Option<NodeId>,
    invalid: bool,
    orientation: Option<platform_core::Axis>,
    sort: Option<platform_core::SortDirection>,
    utterance: Option<platform_core::Utterance>,
}

impl Help {
    /// What `semantics` says beside the name, and `utterance`, the saying the application says the box is at, read from what it said as the name is, since a frame drawn for no document carries neither.
    fn of(
        semantics: &renderer_core::Semantics,
        utterance: Option<platform_core::Utterance>,
    ) -> Self {
        Self {
            description: semantics.description.as_deref().map(str::to_string),
            described_by: semantics.described_by.map(|box_id| NodeId::from(box_id.0)),
            invalid: semantics.invalid,
            orientation: semantics.orientation,
            sort: semantics.sort,
            utterance,
        }
    }

    fn said_on(self, node: AccessNode, reading: &Reading) -> AccessNode {
        AccessNode {
            description: described(
                self.description,
                self.described_by
                    .and_then(|box_id| reading.words_within(box_id)),
            ),
            invalid: self.invalid,
            orientation: self.orientation,
            sort: self.sort,
            utterance: self.utterance,
            ..node
        }
    }
}

impl Named {
    /// A named box that draws artwork and no words is a picture; anything else reads as the text it stands for.
    fn is_picture(&self) -> bool {
        self.drew_art && !self.drew_text
    }
}

/// What a reader makes of one box a frame draws, as [`FrameReading`] reports it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoxReading {
    /// A reader skips it and everything in it: it, or a box around it, is hidden from readers.
    pub skipped: bool,
    /// The name the application gave it. `None` for a box given none, and for one a reader skips, which is never announced by any name.
    pub name: Option<Arc<str>>,
    /// The language it is in: the nearest said on it or around it.
    pub lang: Option<LocaleTag>,
    /// The direction it is laid out and read in: the nearest said on it or around it, `None` where none was and it is the surface's.
    pub direction: Option<Direction>,
}

/// One bitmap or piece of vector art a frame draws, or anything else it paints inside a drawing, as a reader meets it.
#[derive(Clone, Debug, PartialEq)]
pub struct Artwork {
    /// Its command's place in the frame.
    pub index: usize,
    /// The innermost box it is drawn in; `None` for art drawn outside every box.
    pub node: Option<NodeId>,
    /// Whether it is drawn inside a control, which a reader announces by the control's name instead.
    pub in_control: bool,
    /// A reader skips it: a box it is drawn in is hidden from readers.
    pub skipped: bool,
    /// The name a reader hears for it: that of the innermost named box around it, when that box draws artwork and no words and so reads as the picture. `None` for art a reader skips.
    pub name: Option<Arc<str>>,
}

/// A frame as a reader meets it, box by box and picture by picture: the annotations [`snapshot`] resolves, kept where it folds them away, for a checker asking what a reader skips and what it hears for each box.
///
/// Read with the frame's surface entered, as [`snapshot`] is: the annotations and the controls are the surface's own.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FrameReading {
    boxes: FxHashMap<NodeId, BoxReading>,
    artwork: Vec<Artwork>,
    controls: FxHashMap<focus::FocusId, NodeId>,
}

impl FrameReading {
    /// Reads `commands`, the frame's draw commands, against the focusable controls the current surface exposes, resolving each box's annotations into what a reader skips and hears.
    pub fn of(commands: &[DrawCommand]) -> Self {
        let exposed = focus::exposed();
        let controls: FxHashSet<NodeId> = exposed
            .iter()
            .map(|e| e.node)
            .chain(focus::control_nodes())
            .collect();
        let reading = Reading::of(commands, &controls);
        let boxes = reading
            .scopes
            .iter()
            .map(|(node, scope)| {
                let box_reading = BoxReading {
                    skipped: scope.hidden,
                    name: reading.label_of(*node).map(Arc::from),
                    lang: scope.lang.clone(),
                    direction: scope.direction,
                };
                (*node, box_reading)
            })
            .collect();
        let artwork = reading
            .artwork
            .iter()
            .map(|seen| Artwork {
                index: seen.index,
                node: seen.node,
                in_control: seen.in_control,
                skipped: seen.skipped,
                name: seen
                    .named
                    .filter(|_| !seen.skipped)
                    .map(|i| &reading.named[i])
                    .filter(|named| named.is_picture())
                    .map(|named| Arc::clone(&named.label)),
            })
            .collect();
        Self {
            boxes,
            artwork,
            controls: exposed.iter().map(|e| (e.id, e.node)).collect(),
        }
    }

    /// The box the frame draws the control `id` as. `None` for an id no control of the surface holds.
    pub fn box_of(&self, id: focus::FocusId) -> Option<NodeId> {
        self.controls.get(&id).copied()
    }

    /// What a reader makes of `node`, or `None` for a box the frame does not draw.
    pub fn get(&self, node: NodeId) -> Option<&BoxReading> {
        self.boxes.get(&node)
    }

    /// Whether a reader skips `node`. A box the frame does not draw is not skipped: nothing hid it.
    pub fn skips(&self, node: NodeId) -> bool {
        self.get(node).is_some_and(|reading| reading.skipped)
    }

    /// Every box the frame draws, in no particular order.
    pub fn boxes(&self) -> impl Iterator<Item = (NodeId, &BoxReading)> {
        self.boxes.iter().map(|(node, reading)| (*node, reading))
    }

    /// Every bitmap and piece of vector art the frame draws, and everything else it paints inside a drawing, in draw order.
    pub fn artwork(&self) -> &[Artwork] {
        &self.artwork
    }
}

/// Art as the walk meets it, before the boxes around it have finished saying what they drew.
struct SeenArt {
    index: usize,
    node: Option<NodeId>,
    in_control: bool,
    skipped: bool,
    /// The innermost named box it is drawn in, by its place in [`Reading::named`].
    named: Option<usize>,
}

/// One open element, as the walk carries it.
#[derive(Clone, Default)]
struct Open {
    scope: Scope,
    /// The innermost named box, by its place in [`Reading::named`].
    named: Option<usize>,
    /// The box named by its content that the element sits in with nothing between that keeps what it holds out of that name, by its place in [`Reading::titled`]: a control, a named box whose name does not [replace what it draws](Role::name_replaces_content), or a box [a browser does not look into](closes_a_name).
    titled: Option<usize>,
    control: Option<NodeId>,
    /// How the innermost control around the element reads what it draws.
    drawn: Drawn,
    node: Option<NodeId>,
    /// Whether a named box around the element is read in place of what it draws, with no control between them: see [`Role::name_replaces_content`].
    replaced: bool,
    /// Whether the element is inside a [drawing](Role::Drawing), with no control between them: the words it draws there are part of the picture, as a document draws them inside an image, and never read on their own.
    pictured: bool,
    /// How far the element and the boxes around it are moved from their places in the flow by sticking, on screen.
    shift: (f32, f32),
    /// Whether the element is inside a live region and outside every control in it: see [`Reading::announced`].
    announced: bool,
}

/// One frame, as a reader meets it: the annotations resolved along its element nesting, with everything under a hidden box already gone.
#[derive(Default)]
struct Reading {
    scopes: FxHashMap<NodeId, Scope>,
    named: Vec<Named>,
    /// Where in [`named`](Self::named) each named box is, the first time the frame draws it.
    named_at: FxHashMap<NodeId, usize>,
    stated: Vec<Stated>,
    structures: Vec<Structure>,
    titled: Vec<Titled>,
    text: Vec<Piece>,
    artwork: Vec<SeenArt>,
    /// Where in the frame each control's box began.
    controls_opened: FxHashMap<NodeId, usize>,
    /// The words drawn inside each control named by what it holds, outside every control inside it, in draw order: see [`Drawn::NamesAndHolds`].
    words_of: FxHashMap<NodeId, String>,
    /// The link each link box is.
    links: FxHashMap<NodeId, Link>,
    /// What each box marked current is the current one of.
    currents: FxHashMap<NodeId, CurrentKind>,
    /// What a reader calls the kind of box each box is, where the application said it in place of the word its role carries.
    role_descriptions: FxHashMap<NodeId, String>,
    /// The element each element is drawn inside, where it is drawn inside one, or for what a control discloses over the page, the element that control is drawn inside, where it is read beside the control.
    parents: FxHashMap<NodeId, NodeId>,
    /// How far sticking moves each element that it moves, on screen, with the boxes around it: see [`Reading::in_flow`].
    shifts: FxHashMap<NodeId, (f32, f32)>,
    /// The innermost element around each surface drawn directly inside the frame, in draw order.
    surfaces_in: Vec<Option<NodeId>>,
    /// Every element inside a box whose role is a live region ([`Role::live`]) and outside every control in it, the region's own box included: what a modal layer leaves in the tree, so a notice arriving behind it is still announced while its buttons stay out of reach with the rest.
    announced: FxHashSet<NodeId>,
    /// Each box set among a paragraph's words, with the paragraph's element and the box's place among those boxes, counted from zero: what it says is read where it stands among the words.
    held: FxHashMap<NodeId, (NodeId, usize)>,
    /// How many stretches of words and how many links each box has drawn so far in the walk, `None` for what is drawn in no box: see [`AccessOrigin::nth`].
    drawn: FxHashMap<(Option<NodeId>, AccessPart), u32>,
    /// How many of its boxes each paragraph holding boxes among its words has opened so far in the walk, by the paragraph's element.
    holding: FxHashMap<NodeId, usize>,
}

impl Reading {
    fn of(commands: &[DrawCommand], controls: &FxHashSet<NodeId>) -> Self {
        let mut reading = Self::default();
        let mut open: Vec<Open> = Vec::new();
        let links_among_words = focus::links_among_words();
        let mut index = 0usize;
        let mut nested = 0usize;
        let mut clipped_away: Vec<bool> = Vec::new();
        renderer_core::for_each_with_matrix(commands, |command, matrix| {
            let at = index;
            index += 1;
            // A nested surface's boxes are numbered in its own world, where they are read; here their ids would name this surface's boxes.
            match command {
                DrawCommand::PushSurface { .. } => {
                    if nested == 0 {
                        reading
                            .surfaces_in
                            .push(open.last().and_then(|open| open.node));
                    }
                    nested += 1;
                    return;
                }
                DrawCommand::PopSurface => {
                    nested = nested.saturating_sub(1);
                    return;
                }
                _ if nested > 0 => return,
                _ => {}
            }
            let Open {
                scope,
                named,
                titled,
                control,
                drawn,
                node: innermost,
                replaced,
                pictured,
                shift: outer_shift,
                announced,
            } = open.last().cloned().unwrap_or_default();
            let in_control = control.is_some();
            match command {
                DrawCommand::PushClip { rect, .. } => {
                    let placed = renderer_core::transform_clip_rect(matrix, *rect);
                    let empty = placed.width <= 0.0 || placed.height <= 0.0;
                    let outer = clipped_away.last().copied().unwrap_or(false);
                    clipped_away.push(outer || empty);
                }
                DrawCommand::PopClip => {
                    clipped_away.pop();
                }
                DrawCommand::PushElement { element } => {
                    let node = NodeId::from(element.id.0);
                    if let Some(paragraph) = innermost
                        && let Some(opened) = reading.holding.get_mut(&paragraph)
                    {
                        reading.held.insert(node, (paragraph, *opened));
                        *opened += 1;
                    }
                    if controls.contains(&node) {
                        reading.controls_opened.entry(node).or_insert(at);
                    }
                    if let Some(link) = element.semantics.role.link() {
                        reading.links.insert(node, link.clone());
                    }
                    if let Some(current) = element.semantics.current_kind() {
                        reading.currents.insert(node, current);
                    }
                    let annotation = crate::annotation::peek(node).unwrap_or_default();
                    if let Some(described) = &annotation.role_description {
                        reading
                            .role_descriptions
                            .insert(node, described.to_string());
                    }
                    let label = annotation.label.clone();
                    let role = match controls.contains(&node) {
                        true => element.semantics.role.clone(),
                        false => element
                            .semantics
                            .role
                            .clone()
                            .annotated(annotation.role.clone()),
                    };
                    let utterance = annotation.utterance_of(&role);
                    let scope = match open.is_empty() {
                        true => Scope::declared_around(node),
                        false => scope,
                    };
                    let inner = Scope {
                        hidden: scope.hidden
                            || annotation.hides()
                            || layout_reactive::peek_display_none(node),
                        lang: annotation.lang.or(scope.lang),
                        direction: annotation.direction.or(scope.direction),
                        silent: annotation.silent || (scope.silent && role.live().is_none()),
                    };
                    let inner_replaced = !controls.contains(&node)
                        && (replaced
                            || (label.is_some() && !inner.hidden && role.name_replaces_content()));
                    let is_control = controls.contains(&node);
                    let inner_pictured = !is_control && (pictured || role == Role::Drawing);
                    let inner_drawn = match is_control {
                        true => Drawn::inside(&role, label.is_some()),
                        false => drawn,
                    };
                    let mut inner_titled = titled;
                    if is_control {
                        if let Some(title) = titled.filter(|_| !inner.hidden) {
                            reading.titled[title].said.push(Said {
                                within: named,
                                what: Saying::Control(node),
                            });
                        }
                        inner_titled = None;
                    }
                    let position = element
                        .semantics
                        .position
                        .filter(|_| role.positioning().is_some());
                    // A control's value is read from the focus order, so one that order leaves out, being out of reach, is not read here either.
                    let value = element
                        .semantics
                        .value
                        .clone()
                        .filter(|_| element.semantics.focusable.is_none());
                    let help = Help::of(&element.semantics, utterance);
                    if label.is_none() && !inner.hidden && !controls.contains(&node) {
                        if closes_a_name(&role) {
                            let shown = value.clone().filter(|_| role.is_range());
                            if let (Some(title), Some(value)) = (titled, shown) {
                                reading.titled[title].said.push(Said {
                                    within: named,
                                    what: Saying::Value(value),
                                });
                            }
                            inner_titled = None;
                        }
                        match (position, value.clone()) {
                            (None, None) if holds_structure(&role) => {
                                reading.structures.push(Structure {
                                    node,
                                    role: role.clone(),
                                    help: help.clone(),
                                })
                            }
                            (None, None) if is_named_by_content(&role) => {
                                reading.titled.push(Titled {
                                    node,
                                    role: role.clone(),
                                    lang: inner.lang.clone(),
                                    direction: inner.direction,
                                    help: help.clone(),
                                    said: Vec::new(),
                                });
                                let heading = reading.titled.len() - 1;
                                if let Some(title) = titled {
                                    reading.titled[title].said.push(Said {
                                        within: named,
                                        what: Saying::Heading(heading),
                                    });
                                }
                                inner_titled = Some(heading);
                            }
                            (None, None) if said_as_structure(&role, annotation.role.as_ref()) => {
                                reading.structures.push(Structure {
                                    node,
                                    role: role.clone(),
                                    help: help.clone(),
                                })
                            }
                            (None, None) if !speaks_by_role(&role) => {}
                            (position, value) => reading.stated.push(Stated {
                                node,
                                role: role.clone(),
                                position,
                                value,
                                help: help.clone(),
                            }),
                        }
                    }
                    let read_after = match element.fixed_at {
                        Some(renderer_core::FixedAt::After(owner)) => {
                            reading.parents.get(&NodeId::from(owner.0)).copied()
                        }
                        _ => None,
                    };
                    if let Some(parent) = innermost.or(read_after) {
                        reading.parents.entry(node).or_insert(parent);
                    }
                    let (dx, dy) = layout_reactive::sticky_displacement(node);
                    let Transform { a, b, c, d, .. } = matrix;
                    let shift = (
                        outer_shift.0 + a * dx + c * dy,
                        outer_shift.1 + b * dx + d * dy,
                    );
                    if shift != (0.0, 0.0) {
                        reading.shifts.insert(node, shift);
                    }
                    let named = match label {
                        Some(label) if !inner.hidden => {
                            reading.named.push(Named {
                                node,
                                label,
                                lang: inner.lang.clone(),
                                direction: inner.direction,
                                role: role.clone(),
                                position,
                                value,
                                help,
                                enclosing: named,
                                titled,
                                opened_at: at,
                                drew_text: false,
                                drew_words: false,
                                drew_art: false,
                            });
                            let at_named = reading.named.len() - 1;
                            reading.named_at.entry(node).or_insert(at_named);
                            if let Some(title) = titled.filter(|_| !is_control) {
                                reading.titled[title].said.push(Said {
                                    within: named,
                                    what: Saying::Named(at_named),
                                });
                            }
                            if !role.name_replaces_content() {
                                inner_titled = None;
                            }
                            Some(at_named)
                        }
                        _ => named,
                    };
                    let is_stop = element.semantics.role.is_control()
                        || element.semantics.focusable.is_some();
                    let announced =
                        !is_stop && (announced || (role.live().is_some() && !inner.silent));
                    if announced {
                        reading.announced.insert(node);
                    }
                    reading.scopes.insert(node, inner.clone());
                    open.push(Open {
                        scope: inner,
                        named,
                        titled: inner_titled,
                        control: if is_control { Some(node) } else { control },
                        drawn: inner_drawn,
                        node: Some(node),
                        replaced: inner_replaced,
                        pictured: inner_pictured,
                        shift,
                        announced,
                    });
                }
                DrawCommand::PopElement => {
                    open.pop();
                }
                _ if draws_art(command, pictured) => {
                    reading.artwork.push(SeenArt {
                        index: at,
                        node: innermost,
                        in_control,
                        skipped: scope.hidden,
                        named,
                    });
                    if scope.hidden {
                        return;
                    }
                    if let Some(i) = named {
                        reading.named[i].drew_art = true;
                    }
                }
                _ if scope.hidden => {}
                DrawCommand::Text {
                    text, rect, spans, ..
                } if !text.trim().is_empty() => {
                    let placed = renderer_core::transform_clip_rect(matrix, *rect);
                    // A link inside the text is a stop a reader reaches like a control, so its paragraph is kept to be read around it.
                    let links = spans
                        .iter()
                        .flat_map(|spans| spans.iter())
                        .any(|span| span.link.is_some());
                    if let Some(i) = named {
                        reading.named[i].drew_text = true;
                        reading.named[i].drew_words |= !in_control && !links;
                    }
                    if replaced && !links {
                        return;
                    }
                    if drawn != Drawn::Names && clipped_away.last().copied().unwrap_or(false) {
                        return;
                    }
                    // A reading set above its base is read after it, so a reader hears both, as a target with no room above a base writes them.
                    let inline = renderer_core::CasedText::as_written(text, spans.as_deref())
                        .with_readings_inline();
                    // A box set among the words is read where it stands, so the words around it are read as the stretches between the boxes, each in its slot among them.
                    let stretches: Vec<String> = match inline.spans.as_deref() {
                        Some(read_spans) if read_spans.iter().any(|span| span.inline.is_some()) => {
                            if let Some(paragraph) = innermost {
                                reading.holding.insert(paragraph, 0);
                            }
                            renderer_core::between_boxes(&inline.text, read_spans)
                                .into_iter()
                                .map(|stretch| stretch.trim().to_string())
                                .collect()
                        }
                        _ => vec![inline.text.into_owned()],
                    };
                    let boxed = stretches.len() > 1;
                    let read_from =
                        reading.origin_of_next(innermost, AccessPart::Words, stretches.len());
                    let slot_of = |stretch: usize| {
                        innermost
                            .filter(|_| boxed)
                            .map(|paragraph| (paragraph, 2 * stretch as u32))
                    };
                    if let (Drawn::NamesAndHolds, Some(control)) = (drawn, control) {
                        for stretch in &stretches {
                            append(reading.words_of.entry(control).or_default(), stretch);
                        }
                    }
                    for (stretch, words) in stretches.into_iter().enumerate() {
                        if boxed && words.trim().is_empty() {
                            continue;
                        }
                        let piece = Piece {
                            text: words,
                            rect: placed,
                            role: Role::Label,
                            lang: scope.lang.clone(),
                            direction: scope.direction,
                            position: None,
                            named_box: None,
                            drawn_at: Some(at),
                            drawn_in: innermost,
                            origin: AccessOrigin {
                                nth: read_from.nth + stretch as u32,
                                ..read_from
                            },
                            control,
                            slot: slot_of(stretch),
                            link: None,
                        };
                        match titled.filter(|_| drawn != Drawn::Names) {
                            Some(title)
                                if named
                                    .is_some_and(|i| reading.named[i].titled == Some(title)) =>
                            {
                                reading.titled[title].said.push(Said {
                                    within: named,
                                    what: Saying::Paragraph(reading.text.len()),
                                });
                                reading.text.push(piece);
                            }
                            Some(title) => reading.titled[title].said.push(Said {
                                within: named,
                                what: Saying::Words(piece.text),
                            }),
                            None => reading.text.push(piece),
                        }
                    }
                    let read_spans = spans.as_deref().unwrap_or_default();
                    for (place, link) in crate::text_links::links_of(read_spans) {
                        let words: Option<String> = link
                            .spans
                            .iter()
                            .map(|span| read_aloud(text, span))
                            .collect();
                        let Some(words) = words else {
                            continue;
                        };
                        let origin = reading.origin_of_next(innermost, AccessPart::Link, 1);
                        reading.text.push(Piece {
                            text: words,
                            rect: placed,
                            role: Role::Link(Link::to(link.destination.clone())),
                            lang: scope.lang.clone(),
                            direction: scope.direction,
                            position: None,
                            named_box: None,
                            drawn_at: Some(at),
                            drawn_in: innermost,
                            origin,
                            control,
                            slot: slot_of(place.boxes_before),
                            link: innermost
                                .and_then(|node| {
                                    links_among_words.get(&(node, origin.nth as usize))
                                })
                                .copied(),
                        });
                    }
                }
                _ => {}
            }
        });
        reading.resolve_titles();
        reading
    }

    /// The origin of the next `part` drawn in `node`, `many` of them counted from here.
    fn origin_of_next(
        &mut self,
        node: Option<NodeId>,
        part: AccessPart,
        many: usize,
    ) -> AccessOrigin {
        let drawn = self.drawn.entry((node, part)).or_insert(0);
        let nth = *drawn;
        *drawn += many as u32;
        AccessOrigin {
            surface: None,
            element: node.map(|node| ElementId(node.into())),
            part,
            nth,
        }
    }

    /// Keeps in the name of each box named by its content only what a browser reaches of it in the document. What is inside a named box reaches it only while that box, and every named box between it and the box named by its content, is read in place of words it draws, as a document says such a box's name as text and keeps the controls inside it ([`Role::name_replaces_content`]); otherwise the box's name stands for all of it. Each named box keeps [`Named::titled`] only while its name reaches that name.
    fn resolve_titles(&mut self) {
        let mut drew_words: Vec<bool> = self.named.iter().map(|named| named.drew_words).collect();
        // A document mutes the words of a box read in place before asking the box around it whether it draws any, so only the words of a box that holds what it draws count for the one around it.
        for (i, named) in self.named.iter().enumerate().rev() {
            if let Some(outer) = named
                .enclosing
                .filter(|_| drew_words[i] && !named.role.name_replaces_content())
            {
                drew_words[outer] = true;
            }
        }
        let read_in_place: Vec<bool> = self
            .named
            .iter()
            .zip(drew_words)
            .map(|(named, drew)| drew && named.role.name_replaces_content())
            .collect();
        let named = &self.named;
        let reaches = |title: usize, mut within: Option<usize>| {
            while let Some(i) = within.filter(|&i| named[i].titled == Some(title)) {
                if !read_in_place[i] {
                    return false;
                }
                within = named[i].enclosing;
            }
            true
        };
        for (title, titled) in self.titled.iter_mut().enumerate() {
            titled.said.retain(|said| reaches(title, said.within));
        }
        let reached: Vec<Option<usize>> = named
            .iter()
            .map(|named| {
                named
                    .titled
                    .filter(|&title| reaches(title, named.enclosing))
            })
            .collect();
        for (named, titled) in self.named.iter_mut().zip(reached) {
            named.titled = titled;
        }
    }

    /// What reaches `node`. A box the frame never drew says nothing, and nothing above it could either.
    fn scope(&self, node: NodeId) -> Scope {
        self.scopes.get(&node).cloned().unwrap_or_default()
    }

    fn label_of(&self, node: NodeId) -> Option<&str> {
        self.named_at.get(&node).map(|&i| &*self.named[i].label)
    }

    fn parent_of(&self, node: NodeId) -> Option<NodeId> {
        self.parents.get(&node).copied()
    }

    /// The words drawn inside `node` and every box in it, in the order they are drawn, as one text: what a box that describes a control says of it. `None` while it draws none.
    fn words_within(&self, node: NodeId) -> Option<String> {
        let inside = |mut at: NodeId| loop {
            if at == node {
                return true;
            }
            match self.parent_of(at) {
                Some(parent) => at = parent,
                None => return false,
            }
        };
        let words: Vec<&str> = self
            .text
            .iter()
            .filter(|piece| piece.named_box.is_none() && piece.drawn_in.is_some_and(inside))
            .map(|piece| piece.text.as_str())
            .collect();
        (!words.is_empty()).then(|| words.join(" "))
    }

    /// `rect`, of something drawn in the element `at`, where it would show if no box around it stuck: where it falls among the boxes beside it in the flow.
    fn in_flow(&self, rect: Rect, at: Option<NodeId>) -> Rect {
        let (dx, dy) = at
            .and_then(|node| self.shifts.get(&node).copied())
            .unwrap_or_default();
        Rect::new(rect.x - dx, rect.y - dy, rect.width, rect.height)
    }
}

/// Whether `inner`'s center lies in `outer`. The center and not the whole rect: a label clipped by its own control — a long menu item, a cell in a narrow column — still belongs to it.
fn contains(outer: Rect, inner: Rect) -> bool {
    let (x, y) = (inner.x + inner.width / 2.0, inner.y + inner.height / 2.0);
    x >= outer.x && x <= outer.x + outer.width && y >= outer.y && y <= outer.y + outer.height
}

fn area(rect: Rect) -> f32 {
    rect.width * rect.height
}

/// The words of `span` as a reader hears them, the reading set above them after them.
fn read_aloud(text: &str, span: &renderer_core::Span) -> Option<String> {
    let words = text.get(span.range.start as usize..span.range.end as usize)?;
    Some(match &span.ruby {
        Some(ruby) => renderer_core::ruby_inline(words, ruby),
        None => words.to_string(),
    })
}

fn append(name: &mut String, piece: &str) {
    let piece = piece.trim();
    if piece.is_empty() {
        return;
    }
    if !name.is_empty() {
        name.push(' ');
    }
    name.push_str(piece);
}

/// Reading order rather than tab order, among the nodes one node holds: a label sits between the controls it explains. Tab order stays the focus registry's answer.
///
/// Of two nodes whose tops are level, the one whose start edge comes first along `direction` is read first: the left edge left to right, the right edge right to left. Of two that begin at the same corner the larger is read first, as the one the other is drawn over.
pub(crate) fn reading_order(a: Rect, b: Rect, direction: Direction) -> std::cmp::Ordering {
    let along = match direction {
        Direction::Ltr => a.x.total_cmp(&b.x),
        Direction::Rtl => (b.x + b.width).total_cmp(&(a.x + a.width)),
    };
    a.y.total_cmp(&b.y)
        .then(along)
        .then(area(b).total_cmp(&area(a)))
}

/// A surface drawn inside another's frame, as the [`DrawCommand::PushSurface`] marker around it names it: the commands it drew and where the frame around it shows them.
#[derive(Clone, Debug, PartialEq)]
pub struct NestedSurface {
    /// Its key, as the marker carries it.
    pub surface: SurfaceKey,
    /// Its own commands, between the markers, as a range of the frame they were found in. They are in its own coordinates.
    pub commands: Range<usize>,
    /// Maps a point in its coordinates to one in the frame's.
    pub placement: Transform,
}

impl NestedSurface {
    /// Runs `f` with the surface's world active, as reading what it drew needs; `None` without running it once the surface is gone, when its boxes mean nothing on this thread.
    pub fn with_entered<R>(&self, f: impl FnOnce() -> R) -> Option<R> {
        enter_surface_if_alive(Some(SurfaceHandle::from_raw(self.surface.0)), f)
    }

    /// Where the frame shows `rect`, given in the surface's coordinates.
    pub fn place_rect(&self, rect: Rect) -> Rect {
        renderer_core::transform_clip_rect(self.placement, rect)
    }

    /// The [`ForeignSurface`](crate::ForeignSurface) the marker names, which reports what is read of it instead of being entered; `None` for a surface of this process.
    pub fn foreign(&self) -> Option<Rc<dyn crate::ForeignSurface>> {
        crate::foreign_surface::source(self.surface)
    }

    /// A node read inside the surface, as the frame around it shows it: at its place in the frame, as [part of that screen](Role::inside_another_screen), with its id and the ones it names as its active descendant and as what it controls made distinct from every id of the frame's own. An id of a foreign surface that names a surface nested in it no frame here draws any longer names nothing.
    pub fn place(&self, node: AccessNode) -> AccessNode {
        AccessNode {
            rect: self.place_rect(node.rect),
            origin: AccessOrigin {
                surface: Some(
                    surface_seen(self.surface, node.origin.surface).unwrap_or(self.surface),
                ),
                ..node.origin
            },
            id: node.id.and_then(|id| self.qualify(id)),
            active_descendant: node.active_descendant.and_then(|id| self.qualify(id)),
            controls: node.controls.and_then(|id| self.qualify(id)),
            role: node.role.inside_another_screen(),
            ..node
        }
    }

    fn qualify(&self, id: AccessId) -> Option<AccessId> {
        qualify(self.surface, id)
    }
}

pub(crate) fn qualify(surface: SurfaceKey, id: AccessId) -> Option<AccessId> {
    Some(AccessId {
        surface: Some(surface_seen(surface, id.surface)?),
        id: id.id,
    })
}

/// The key here of the surface a node read inside `surface` says it belongs to: `surface` itself for `None`, and for one nested deeper the key it already has, since keys are unique here; but a foreign surface names the surfaces nested in it in its own numbering, which here names other surfaces.
fn surface_seen(surface: SurfaceKey, named: Option<SurfaceKey>) -> Option<SurfaceKey> {
    match named {
        None => Some(surface),
        Some(guest) if crate::foreign_surface::is_foreign(surface) => {
            crate::foreign_surface::nested_key_of(surface, guest)
        }
        Some(deeper) => Some(deeper),
    }
}

/// Carries out a screen reader's `action` on the control `id` names in [`snapshot`] of the surface entered now.
///
/// A control of its own carries it out as it would for the app through [`focus::perform`], a press being [the reader's](PressedBy::Reader); one activated takes focus first, as one tapped does — a [presented](crate::StyledContainer::presented) one moves its owner's cursor onto itself instead. One of a nested surface is reached the way a box event for it is, as an [`Event::AccessAction`] inside [`Event::InSurface`], which the frames along the way pass on to the surface that drew it; one of a [foreign](crate::ForeignSurface) surface, which no frame here can enter, is handed to that surface directly, and its focus stop takes focus once focus is inside. What has to travel through the surface's tree is handed to `dispatch`.
pub fn perform_action(id: AccessId, action: AccessAction, dispatch: impl FnOnce(&Event)) {
    let Some(surface) = id.surface else {
        match action {
            AccessAction::Activate => focus::press_by(id.id, PressedBy::Reader),
            action => focus::perform_by(id.id, action, PressedBy::Reader),
        };
        return;
    };
    match crate::foreign_surface::target(surface, id.id) {
        Some((foreign, own)) => {
            foreign.perform_access_action(own, action);
            crate::foreign_surface::follow_focus_inside(surface);
        }
        None => dispatch(&Event::InSurface {
            surface,
            event: Box::new(Event::AccessAction {
                id: AccessId::own(id.id),
                action,
            }),
        }),
    }
}

/// The surfaces drawn directly inside `commands`, in draw order. One nested deeper is inside one of these, and is found in its commands.
pub fn nested_surfaces(commands: &[DrawCommand]) -> Vec<NestedSurface> {
    let mut found = Vec::new();
    let mut open: Option<(SurfaceKey, usize, Transform)> = None;
    let mut depth = 0usize;
    let mut index = 0usize;
    renderer_core::for_each_with_matrix(commands, |command, matrix| {
        let at = index;
        index += 1;
        match command {
            DrawCommand::PushSurface { surface, .. } => {
                if depth == 0 {
                    open = Some((*surface, at + 1, matrix));
                }
                depth += 1;
            }
            DrawCommand::PopSurface if depth > 0 => {
                depth -= 1;
                if depth == 0
                    && let Some((surface, start, placement)) = open.take()
                {
                    found.push(NestedSurface {
                        surface,
                        commands: start..at,
                        placement,
                    });
                }
            }
            _ => {}
        }
    });
    found
}

#[cfg(test)]
#[path = "accessibility.test.rs"]
mod tests;

#[cfg(test)]
#[path = "accessibility.action.test.rs"]
mod action_tests;

#[cfg(test)]
#[path = "accessibility.value.test.rs"]
mod value_tests;

#[cfg(test)]
#[path = "accessibility.help.test.rs"]
mod help_tests;

#[cfg(test)]
#[path = "accessibility.direction.test.rs"]
mod direction_tests;

#[cfg(test)]
#[path = "accessibility.clip.test.rs"]
mod clip_tests;
