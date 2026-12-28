use std::cell::Cell;
use std::rc::Rc;

use geometry_core::Rect;
use i18n_core::Direction;
use layout_core::{AlignItems, AvailableSpace, JustifyContent, LayoutStyle, NodeId, SizeDimension};
use test_generated::{Just, Strategy, any, collection, law, prop_oneof};

use crate::context::{
    compute_layout, layout_signal, mark_dirty, new_container, new_measured_leaf, relayout_if_dirty,
    remove_node, reset_layout_runtime, set_children, set_layout_style, set_own_direction,
};

const CASES: u32 = 4_000;
const CHANGES: usize = 24;
const GLYPH: f32 = 7.0;
const LINE: f32 = 11.0;

/// How a box stands in the one holding it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    InFlow,
    Hidden,
    /// Laid out as though what it holds stood in its place. A leaf, which holds nothing, stands in flow instead.
    Contents,
    Absolute,
}

#[derive(Clone, Copy, Debug)]
struct Look {
    part: Part,
    column: bool,
    wrap: bool,
    grow: bool,
    width: Option<SizeDimension>,
    height: Option<SizeDimension>,
    pad: u8,
    gap: u8,
    margin: u8,
    align: Option<AlignItems>,
    justify: Option<JustifyContent>,
}

impl Look {
    fn style(self, leaf: bool) -> LayoutStyle {
        if self.part == Part::Contents && !leaf {
            return LayoutStyle::new().contents();
        }
        let mut style = match self.part {
            Part::Absolute => LayoutStyle::new().absolute().inset_start(3.0),
            _ => LayoutStyle::new().shown(self.part != Part::Hidden),
        };
        style = style.margin_start(f32::from(self.margin));
        if self.grow {
            style = style.grow(1.0);
        }
        if let Some(width) = self.width {
            style = style.width(width);
        }
        if let Some(height) = self.height {
            style = style.height(height);
        }
        if leaf {
            return style;
        }
        style = match self.column {
            true => style.flex_column(),
            false => style.flex_row(),
        };
        if self.wrap {
            style = style.wrap();
        }
        style = style
            .pad_start(f32::from(self.pad))
            .gap(f32::from(self.gap));
        if let Some(align) = self.align {
            style = style.align(align);
        }
        if let Some(justify) = self.justify {
            style = style.justify(justify);
        }
        style
    }
}

/// Which box a change is about, counted among those there are, so it names one whatever came before it.
type Which = usize;

#[derive(Clone, Debug)]
enum Change {
    Restyle(Which, Look),
    Insert {
        into: Which,
        at: usize,
        look: Look,
        letters: Option<u8>,
    },
    Move {
        moved: Which,
        into: Which,
        at: usize,
    },
    Remove(Which),
    Turn(Which, Option<Direction>),
    Write(Which, u8),
    Resize(u8, u8),
    /// A frame, laid out with the changes so far.
    Frame,
}

/// One box of the tree as it should be: a plain description, kept beside the live one.
#[derive(Clone, Debug)]
struct Described {
    look: Look,
    /// The letters of a leaf that measures itself by them, `None` for a box that holds others.
    letters: Option<u8>,
    direction: Option<Direction>,
    holds: Vec<usize>,
}

/// A tree of boxes, each at the index it was inserted under, the first the root.
#[derive(Clone, Debug)]
struct Tree {
    boxes: Vec<Described>,
    size: (u8, u8),
}

impl Tree {
    fn new() -> Self {
        let look = Look {
            part: Part::InFlow,
            column: true,
            wrap: false,
            grow: false,
            width: None,
            height: None,
            pad: 0,
            gap: 0,
            margin: 0,
            align: None,
            justify: None,
        };
        Self {
            boxes: vec![Described {
                look,
                letters: None,
                direction: None,
                holds: Vec::new(),
            }],
            size: (120, 80),
        }
    }

    /// The boxes at and under `from`, each before what it holds.
    fn under(&self, from: usize) -> Vec<usize> {
        let mut found = vec![from];
        for &held in &self.boxes[from].holds {
            found.extend(self.under(held));
        }
        found
    }

    /// [`under`](Self::under) without the boxes that take no room.
    fn standing_somewhere(&self, from: usize) -> Vec<usize> {
        let described = &self.boxes[from];
        if described.look.part == Part::Hidden {
            return Vec::new();
        }
        let held = (described.holds.iter()).flat_map(|&held| self.standing_somewhere(held));
        let held: Vec<usize> = held.collect();
        let covers = described.look.part == Part::Contents && described.letters.is_none();
        match covers && held.is_empty() {
            true => held,
            false => [vec![from], held].concat(),
        }
    }

    fn standing(&self, which: Which) -> usize {
        let all = self.under(0);
        all[which % all.len()]
    }

    fn holder(&self, of: usize) -> Option<usize> {
        self.under(0)
            .into_iter()
            .find(|&at| self.boxes[at].holds.contains(&of))
    }

    fn space(&self) -> (AvailableSpace, AvailableSpace) {
        let (width, height) = self.size;
        (
            AvailableSpace::Definite(f32::from(width)),
            AvailableSpace::Definite(f32::from(height)),
        )
    }
}

struct Laid {
    node: NodeId,
    letters: Rc<Cell<u8>>,
}

fn made(described: &Described) -> Laid {
    let letters = Rc::new(Cell::new(described.letters.unwrap_or_default()));
    let style = described.look.style(described.letters.is_some());
    let node = match described.letters {
        None => new_container(style, &[]).unwrap(),
        Some(_) => {
            let letters = Rc::clone(&letters);
            let wrapped = move |input: layout_core::MeasureInput<'_>| {
                let whole = f32::from(letters.get()) * GLYPH;
                let width = match input.width {
                    AvailableSpace::Definite(room) => whole.min(room.max(GLYPH)),
                    AvailableSpace::MinContent => whole.min(GLYPH),
                    AvailableSpace::MaxContent => whole,
                };
                let lines = (whole / width.max(GLYPH)).ceil();
                (width, lines * LINE).into()
            };
            new_measured_leaf(style, Box::new(wrapped)).unwrap().0
        }
    };
    set_own_direction(node, described.direction);
    Laid { node, letters }
}

/// The tree on screen, changed in place, beside the description its changes come to.
struct Live {
    tree: Tree,
    laid: Vec<Laid>,
}

impl Live {
    fn new() -> Self {
        reset_layout_runtime();
        let tree = Tree::new();
        let laid = vec![made(&tree.boxes[0])];
        let live = Self { tree, laid };
        live.lay_out();
        live
    }

    fn lay_out(&self) {
        let (width, height) = self.tree.space();
        compute_layout(self.laid[0].node, width, height).unwrap();
    }

    fn hang(&self, holder: usize) {
        let held: Vec<NodeId> = (self.tree.boxes[holder].holds.iter())
            .map(|&at| self.laid[at].node)
            .collect();
        set_children(self.laid[holder].node, &held).unwrap();
    }

    fn change(&mut self, change: &Change) {
        match *change {
            Change::Restyle(which, look) => {
                let at = self.tree.standing(which);
                let look = match at {
                    0 => Look {
                        part: Part::InFlow,
                        ..look
                    },
                    _ => look,
                };
                let described = &mut self.tree.boxes[at];
                described.look = look;
                let style = look.style(described.letters.is_some());
                set_layout_style(self.laid[at].node, style);
            }
            Change::Insert {
                into,
                at,
                look,
                letters,
            } => {
                let into = self.tree.standing(into);
                if self.tree.boxes[into].letters.is_some() {
                    return;
                }
                let described = Described {
                    look,
                    letters,
                    direction: None,
                    holds: Vec::new(),
                };
                self.laid.push(made(&described));
                self.tree.boxes.push(described);
                let holds = &mut self.tree.boxes[into].holds;
                holds.insert(at % (holds.len() + 1), self.laid.len() - 1);
                self.hang(into);
            }
            Change::Move { moved, into, at } => {
                let (moved, into) = (self.tree.standing(moved), self.tree.standing(into));
                let Some(from) = self.tree.holder(moved) else {
                    return;
                };
                if self.tree.boxes[into].letters.is_some() || self.tree.under(moved).contains(&into)
                {
                    return;
                }
                self.tree.boxes[from].holds.retain(|&held| held != moved);
                let holds = &mut self.tree.boxes[into].holds;
                holds.insert(at % (holds.len() + 1), moved);
                self.hang(into);
            }
            Change::Remove(which) => {
                let at = self.tree.standing(which);
                let Some(holder) = self.tree.holder(at) else {
                    return;
                };
                self.tree.boxes[holder].holds.retain(|&held| held != at);
                remove_node(self.laid[at].node);
            }
            Change::Turn(which, direction) => {
                let at = self.tree.standing(which);
                self.tree.boxes[at].direction = direction;
                set_own_direction(self.laid[at].node, direction);
            }
            Change::Write(which, letters) => {
                let at = self.tree.standing(which);
                if self.tree.boxes[at].letters.is_none() {
                    return;
                }
                self.tree.boxes[at].letters = Some(letters);
                self.laid[at].letters.set(letters);
                mark_dirty(self.laid[at].node).unwrap();
            }
            Change::Resize(width, height) => {
                self.tree.size = (width, height);
                self.lay_out();
            }
            Change::Frame => relayout_if_dirty(),
        }
    }

    fn rects(&self) -> Vec<(usize, Rect)> {
        rects(&self.tree, &self.laid)
    }
}

/// Where each box was laid out, leaving out those that stand nowhere: a hidden one and what it holds, and a `contents` one with nothing in it. Nobody asks for them before they are laid out again.
fn rects(tree: &Tree, laid: &[Laid]) -> Vec<(usize, Rect)> {
    (tree.standing_somewhere(0).into_iter())
        .map(|at| (at, layout_signal(laid[at].node).unwrap().get()))
        .collect()
}

/// The boxes of `tree` built as it stands and laid out once.
fn from_scratch(tree: &Tree) -> Vec<(usize, Rect)> {
    reset_layout_runtime();
    let laid: Vec<Laid> = tree.boxes.iter().map(made).collect();
    let live = Live {
        tree: tree.clone(),
        laid,
    };
    for &holder in &live.tree.under(0) {
        if live.tree.boxes[holder].letters.is_none() {
            live.hang(holder);
        }
    }
    live.lay_out();
    live.rects()
}

fn looks() -> impl Strategy<Value = Look> {
    let side = || {
        prop_oneof![
            4 => Just(None),
            2 => (0..60u8).prop_map(|px| Some(SizeDimension::Px(f32::from(px)))),
            1 => (1..5u8).prop_map(|part| Some(SizeDimension::Percent(0.25 * f32::from(part)))),
        ]
    };
    let part = prop_oneof![
        6 => Just(Part::InFlow),
        1 => Just(Part::Hidden),
        2 => Just(Part::Contents),
        1 => Just(Part::Absolute),
    ];
    let align = prop_oneof![
        Just(None),
        Just(Some(AlignItems::CENTER)),
        Just(Some(AlignItems::END)),
        Just(Some(AlignItems::STRETCH)),
    ];
    let justify = prop_oneof![
        Just(None),
        Just(Some(JustifyContent::CENTER)),
        Just(Some(JustifyContent::SPACE_BETWEEN)),
    ];
    (
        (part, any::<[bool; 3]>(), side(), side()),
        (0..9u8, 0..9u8, 0..9u8, align, justify),
    )
        .prop_map(
            |((part, [column, wrap, grow], width, height), (pad, gap, margin, align, justify))| {
                Look {
                    part,
                    column,
                    wrap,
                    grow,
                    width,
                    height,
                    pad,
                    gap,
                    margin,
                    align,
                    justify,
                }
            },
        )
}

fn changes() -> impl Strategy<Value = Vec<Change>> {
    let which = || 0..64usize;
    let letters = || 0..30u8;
    let change = prop_oneof![
        6 => (which(), which(), looks(), prop_oneof![Just(None), letters().prop_map(Some)])
            .prop_map(|(into, at, look, letters)| Change::Insert { into, at, look, letters }),
        3 => (which(), looks()).prop_map(|(which, look)| Change::Restyle(which, look)),
        2 => (which(), which(), which())
            .prop_map(|(moved, into, at)| Change::Move { moved, into, at }),
        1 => which().prop_map(Change::Remove),
        1 => (which(), prop_oneof![
            Just(None),
            Just(Some(Direction::Rtl)),
            Just(Some(Direction::Ltr)),
        ])
            .prop_map(|(which, direction)| Change::Turn(which, direction)),
        2 => (which(), letters()).prop_map(|(which, letters)| Change::Write(which, letters)),
        1 => (20..200u8, 20..200u8).prop_map(|(width, height)| Change::Resize(width, height)),
        4 => Just(Change::Frame),
    ];
    collection::vec(change, 0..CHANGES)
}

fn changed(changes: &[Change]) -> Live {
    let mut live = Live::new();
    for change in changes {
        live.change(change);
    }
    relayout_if_dirty();
    live
}

#[test]
fn a_tree_changed_in_place_is_laid_out_as_one_built_as_it_ends() {
    law(CASES, changes(), |changes| {
        let live = changed(&changes);
        let shown = live.rects();
        for (at, rect) in &shown {
            assert!(rect.width >= 0.0 && rect.height >= 0.0, "{at}: {rect:?}");
        }
        assert_eq!(shown, from_scratch(&live.tree));
    });
}

#[test]
#[should_panic(expected = "does not hold for this input")]
fn a_model_that_forgets_where_a_box_was_moved_to_is_refuted() {
    law(CASES, changes(), |changes| {
        let live = changed(&changes);
        let shown = live.rects();
        let still: Vec<Change> = (changes.iter())
            .filter(|change| !matches!(change, Change::Move { .. }))
            .cloned()
            .collect();
        assert_eq!(shown, from_scratch(&changed(&still).tree));
    });
}

#[test]
fn the_changes_generated_reach_every_kind_of_box_and_trees_a_few_deep() {
    let (deep, seen) = (Cell::new(0), Cell::new([false; 5]));
    law(CASES, changes(), |changes| {
        let tree = changed(&changes).tree;
        let depth = |mut at| {
            let mut depth = 0;
            while let Some(holder) = tree.holder(at) {
                (at, depth) = (holder, depth + 1);
            }
            depth
        };
        let standing = tree.under(0);
        deep.set(
            deep.get()
                .max(standing.iter().map(|&at| depth(at)).max().unwrap()),
        );
        let mut now = seen.get();
        for described in standing.iter().map(|&at| &tree.boxes[at]) {
            now[0] |= described.look.part == Part::Hidden;
            now[1] |= described.look.part == Part::Contents && !described.holds.is_empty();
            now[2] |= described.look.part == Part::Absolute;
            now[3] |= described.letters.is_some_and(|letters| letters > 0);
            now[4] |= described.direction == Some(Direction::Rtl);
        }
        seen.set(now);
    });
    assert_eq!(seen.get(), [true; 5]);
    assert!(deep.get() >= 4, "{} deep", deep.get());
}
