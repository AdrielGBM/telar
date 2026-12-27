//! The formatted version of a copy: its words in the titles, lists, tables, quotes and code they are in, told by the roles and the [statements](super::CopiedAs) of the boxes around them.
//!
//! What the whole selection lies inside of is left out, as a word taken out of an item is no list, except for what gives the words their sense by itself, a title or a block of code.

use i18n_core::Direction;
use layout_core::NodeId;
use services_core::{
    ClipboardContent, FormattedElement as Element, FormattedRun, FormattedText, FormattedWriter,
};

use super::{CopiedAs, Piece, Shape, cells_of, copied_as, list_at, shape_of, with_selections_ref};
use crate::inherit::use_direction_at;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Id {
    Box(NodeId),
    /// A row of the windowed list on a box, and a cell of it, neither of which need be built.
    Row(NodeId, u64),
    Cell(NodeId, u64, usize),
}

/// One of the elements some words are inside of.
#[derive(Clone, Debug)]
struct Level {
    id: Id,
    element: Element,
    direction: Direction,
}

impl Level {
    fn of(node: NodeId) -> Option<Self> {
        Some(Self {
            id: Id::Box(node),
            element: element_of(node)?,
            direction: use_direction_at(node),
        })
    }

    /// One inside `self` that reads as it does.
    fn holding(&self, id: Id, element: Element) -> Self {
        Self {
            id,
            element,
            direction: self.direction,
        }
    }

    fn is_cell(&self) -> bool {
        matches!(self.element, Element::Cell | Element::ColumnHeader)
    }

    fn is_list(&self) -> bool {
        matches!(self.element, Element::List | Element::NumberedList { .. })
    }
}

fn element_of(node: NodeId) -> Option<Element> {
    match copied_as(node) {
        Some(CopiedAs::Code) => return Some(Element::Code),
        Some(CopiedAs::Quote) => return Some(Element::Quote),
        Some(CopiedAs::NumberedList { first }) => return Some(Element::NumberedList { first }),
        Some(CopiedAs::Link(_)) | None => {}
    }
    Some(match shape_of(node)? {
        Shape::Heading(level) => Element::Heading(level),
        Shape::List => Element::List,
        Shape::Item => Element::ListItem,
        Shape::Table => Element::Table,
        Shape::Row => Element::Row,
        Shape::ColumnHeader => Element::ColumnHeader,
        Shape::Cell => Element::Cell,
    })
}

enum Said {
    Words(Vec<FormattedRun>),
    /// What a row of a windowed list says it is copied as.
    Formatted(FormattedText),
}

/// A paragraph, and all the elements it is in, outermost first.
struct Leaf {
    path: Vec<Level>,
    direction: Direction,
    said: Said,
}

impl Leaf {
    fn words(&self) -> &[FormattedRun] {
        match &self.said {
            Said::Words(runs) => runs,
            Said::Formatted(_) => &[],
        }
    }

    /// Whether it is words directly in the element at `depth` of its path, and in none inside it.
    fn is_words_in(&self, depth: usize) -> bool {
        self.path.len() == depth + 1 && matches!(self.said, Said::Words(_))
    }

    /// Whether it is what a row of a windowed table says it is copied as: its cells.
    fn is_cells(&self) -> bool {
        let last = self.path.last().map(|level| &level.element);
        last == Some(&Element::Row)
    }

    fn says_something(&self) -> bool {
        match &self.said {
            Said::Words(runs) => runs.iter().any(|run| !run.words.is_empty()),
            Said::Formatted(formatted) => !formatted.html().is_empty(),
        }
    }

    /// Whether it holds a place even with nothing in it: a blank line of code, or an empty cell.
    fn holds_a_place(&self) -> bool {
        let is_kept = |level: &Level| level.element == Element::Code || level.is_cell();
        self.path.last().is_some_and(is_kept)
    }
}

/// `pieces` with what their words are, or `None` where there is nothing to say of them.
pub(super) fn formatted(pieces: &[Piece]) -> Option<FormattedText> {
    let mut leaves: Vec<Leaf> = pieces.iter().flat_map(leaves_of).collect();
    leaves.retain(|leaf| leaf.says_something() || leaf.holds_a_place());
    let formatted = match (pieces, &*leaves) {
        (
            [
                Piece::Stretch {
                    is_whole: false, ..
                },
            ],
            [leaf],
        ) => part_of_a_paragraph(leaf),
        _ => {
            let from = kept_from(&leaves);
            FormattedText::written(|out| write(out, &leaves, from))
        }
    };
    (!formatted.html().is_empty()).then_some(formatted)
}

fn leaves_of(piece: &Piece) -> Vec<Leaf> {
    match piece {
        Piece::Stretch {
            paragraph, runs, ..
        } => vec![Leaf {
            path: well_formed(path_to(paragraph.node), false),
            direction: match paragraph.is_whole() {
                true => use_direction_at(paragraph.node),
                false => paragraph.style().direction,
            },
            said: Said::Words(runs.clone()),
        }],
        Piece::Row { list, key, content } => row_leaves(*list, *key, content),
    }
}

/// What a row of the windowed list on `list` is, as what the list is says: a line of code, the cells of a row, an item, or a paragraph.
fn row_leaves(list: NodeId, key: u64, content: &ClipboardContent) -> Vec<Leaf> {
    let ClipboardContent { text, formatted } = content;
    let path = path_to(list);
    let direction = use_direction_at(list);
    let leaf = |path: Vec<Level>, said: Said| Leaf {
        path: well_formed(path, matches!(said, Said::Formatted(_))),
        direction,
        said,
    };
    let within = |level: &Level, element: Element| {
        let row = level.holding(Id::Row(list, key), element);
        path.iter().cloned().chain([row]).collect::<Vec<Level>>()
    };
    let words = |words: &str| Said::Words(vec![FormattedRun::plain(words)]);
    let said = match formatted {
        Some(formatted) => Said::Formatted(formatted.clone()),
        None => words(text),
    };
    match path.last() {
        Some(level) if level.element == Element::Code => vec![leaf(path.clone(), words(text))],
        Some(level) if level.is_list() => vec![leaf(within(level, Element::ListItem), said)],
        Some(level) if level.element == Element::Table => {
            let row = within(level, Element::Row);
            if formatted.is_some() {
                return vec![leaf(row, said)];
            }
            let cells = text.split('\t').enumerate();
            cells
                .map(|(at, cell)| {
                    let mut path = row.clone();
                    path.push(level.holding(Id::Cell(list, key, at), Element::Cell));
                    leaf(path, words(cell))
                })
                .collect()
        }
        _ => vec![leaf(path.clone(), said)],
    }
}

/// The elements `node` is in, itself among them, outermost first: as far as a block of code, whose lines are all there is in it.
fn path_to(node: NodeId) -> Vec<Level> {
    let mut path: Vec<Level> = crate::input_region::lineage(node)
        .filter_map(Level::of)
        .collect();
    path.reverse();
    if let Some(code) = path.iter().position(|level| level.element == Element::Code) {
        path.truncate(code + 1);
    }
    path
}

/// `path` without a list or a table that is missing what stands between it and the words, nor a part of one with none around it. The last row of one that `holds_cells` is missing nothing.
fn well_formed(path: Vec<Level>, holds_cells: bool) -> Vec<Level> {
    let mut formed = Vec::with_capacity(path.len());
    let mut rest = &path[..];
    while let [level, inside @ ..] = rest {
        let taken = match (&level.element, inside) {
            (Element::List | Element::NumberedList { .. }, [item, ..])
                if item.element == Element::ListItem =>
            {
                2
            }
            (Element::Table, [row, cell, ..]) if row.element == Element::Row && cell.is_cell() => 3,
            (Element::Table, [row]) if row.element == Element::Row && holds_cells => 2,
            (Element::Paragraph | Element::Heading(_) | Element::Quote | Element::Code, _) => 1,
            _ => {
                rest = inside;
                continue;
            }
        };
        formed.extend_from_slice(&rest[..taken]);
        rest = &rest[taken..];
    }
    formed
}

/// How much of the paths of `leaves` they are all inside of and is left out: what every one shares, but for a title, a block of code, and the list or the table whose items, rows or cells they are.
fn kept_from(leaves: &[Leaf]) -> usize {
    let Some(first) = leaves.first() else {
        return 0;
    };
    let is_shared = |&at: &usize| {
        let id = first.path[at].id;
        let mut others = leaves.iter().map(|leaf| leaf.path.get(at));
        others.all(|level| level.is_some_and(|level| level.id == id))
    };
    let shared = (0..first.path.len()).take_while(is_shared).count();
    let around = |leaf: &Leaf| match leaf.path.get(shared).map(|level| &level.element) {
        Some(Element::ListItem | Element::Row) => 1,
        Some(Element::Cell | Element::ColumnHeader) => 2,
        None if leaf.is_cells() => 2,
        _ => 0,
    };
    let needed = leaves.iter().map(around).max().unwrap_or(0);
    let mut inside = first.path[..shared].iter();
    let speaks = inside
        .position(|level| matches!(level.element, Element::Heading(_) | Element::Code))
        .unwrap_or(shared);
    speaks.min(shared - needed)
}

/// Some of the words of one paragraph, which go among those they are pasted into.
fn part_of_a_paragraph(leaf: &Leaf) -> FormattedText {
    let is_in = |is: fn(&Element) -> bool| leaf.path.iter().any(|level| is(&level.element));
    FormattedText::written(|out| match is_in(|element| *element == Element::Code) {
        true => out.within(Element::InlineCode, |out| say_line(out, leaf)),
        false => say(out, leaf.words(), is_in(names_what_follows)),
    })
}

fn write(out: &mut FormattedWriter, leaves: &[Leaf], depth: usize) {
    let is_same = |a: &Leaf, b: &Leaf| match (a.path.get(depth), b.path.get(depth)) {
        (Some(a), Some(b)) => a.id == b.id,
        _ => false,
    };
    for held in leaves.chunk_by(is_same) {
        match (held[0].path.get(depth), &held[0].said) {
            (Some(level), _) => write_level(out, level, held, depth),
            (None, Said::Formatted(formatted)) => out.add(formatted),
            (None, Said::Words(runs)) => {
                out.within_reading(held[0].direction, Element::Paragraph, |out| {
                    say(out, runs, false);
                });
            }
        }
    }
}

fn write_level(out: &mut FormattedWriter, level: &Level, held: &[Leaf], depth: usize) {
    let direction = match held {
        [leaf] if leaf.is_words_in(depth) => leaf.direction,
        _ => level.direction,
    };
    let element = match (&level.element, level.id) {
        (Element::NumberedList { first }, Id::Box(list)) => {
            let taken = held[0].path.get(depth + 1);
            let place = taken.and_then(|item| place_in(list, item.id)).unwrap_or(0);
            Element::NumberedList {
                first: first + place as u64,
            }
        }
        (element, _) => element.clone(),
    };
    let are_words = held.iter().all(|leaf| leaf.is_words_in(depth));
    out.within_reading(direction, element, |out| match &level.element {
        Element::Code => {
            for (at, line) in held.iter().enumerate() {
                if at > 0 {
                    out.say("\n");
                }
                say_line(out, line);
            }
        }
        Element::Table => {
            let rows = || held.chunk_by(|a, b| a.path[depth + 1].id == b.path[depth + 1].id);
            let is_only = rows().count() == 1;
            for row in rows() {
                write_row(out, row, depth + 1, is_only);
            }
        }
        Element::Heading(_) | Element::Cell | Element::ColumnHeader if are_words => {
            let said = held.iter().filter(|leaf| leaf.says_something());
            for (at, leaf) in said.enumerate() {
                if at > 0 {
                    out.say(" ");
                }
                say(out, leaf.words(), names_what_follows(&level.element));
            }
        }
        Element::ListItem if are_words && held.len() == 1 => {
            say(out, held[0].words(), false);
        }
        _ => write(out, held, depth + 1),
    });
}

/// A row and all its cells, those the selection leaves out with nothing in them, so what it takes stays in its column; of the `is_only` row it takes, none before the first cell taken or past the last.
fn write_row(out: &mut FormattedWriter, held: &[Leaf], depth: usize, is_only: bool) {
    let row = &held[0].path[depth];
    out.within_reading(row.direction, Element::Row, |out| {
        let drawn: Vec<NodeId> = match row.id {
            Id::Box(row) => cells_of(row).to_vec(),
            Id::Row(..) | Id::Cell(..) => Vec::new(),
        };
        let place_of = |leaf: &Leaf| match leaf.path.get(depth + 1)?.id {
            Id::Box(cell) => drawn.iter().position(|&at| at == cell),
            Id::Row(..) | Id::Cell(..) => None,
        };
        let empty = |out: &mut FormattedWriter, cells: &[NodeId]| {
            for element in cells.iter().filter_map(|&cell| element_of(cell)) {
                out.within(element, |_| {});
            }
        };
        let mut next = match is_only {
            true => place_of(&held[0]).unwrap_or(0),
            false => 0,
        };
        for cell in held.chunk_by(|a, b| {
            let id = |leaf: &Leaf| leaf.path.get(depth + 1).map(|cell| cell.id);
            id(a) == id(b)
        }) {
            if let Some(place) = place_of(&cell[0]) {
                empty(out, &drawn[next.min(place)..place]);
                next = place + 1;
            }
            write(out, cell, depth + 1);
        }
        if !is_only {
            empty(out, &drawn[next..]);
        }
    });
}

/// The place of `item` among the items of the list on `list`, counting those of a windowed list that are not built.
fn place_in(list: NodeId, item: Id) -> Option<usize> {
    let item = match item {
        Id::Box(item) => item,
        Id::Row(rows, key) | Id::Cell(rows, key, _) => {
            return list_at(rows)?.rows.keys().place(key);
        }
    };
    let windowed: Vec<NodeId> = with_selections_ref(|s| s.lists.keys().copied().collect());
    let is_inside = crate::input_region::is_inside;
    let of_this = |&rows: &NodeId| is_inside(item, rows) && is_inside(rows, list);
    if let Some(rows) = windowed.into_iter().find(of_this).and_then(list_at) {
        let mut built = rows.rows.built_in_order().into_iter();
        return built.find_map(|(at, row)| is_inside(item, row).then_some(at));
    }
    let mut items = Vec::new();
    crate::input_region::visit_inside(list, |node| {
        let is_item = shape_of(node) == Some(Shape::Item);
        if is_item {
            items.push(node);
        }
        !is_item
    });
    items.iter().position(|&at| at == item)
}

/// Whether `element` is one whose words all name something, which are drawn strong for that and say nothing by it.
fn names_what_follows(element: &Element) -> bool {
    matches!(element, Element::Heading(_) | Element::ColumnHeader)
}

fn say(out: &mut FormattedWriter, runs: &[FormattedRun], a_name: bool) {
    let mut runs = runs.to_vec();
    if a_name {
        for run in &mut runs {
            run.within.retain(|element| *element != Element::Strong);
        }
    }
    out.say_runs(&runs);
}

fn say_line(out: &mut FormattedWriter, line: &Leaf) {
    for run in line.words() {
        out.say(&run.words);
    }
}
