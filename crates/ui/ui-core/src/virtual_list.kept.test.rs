use std::num::NonZeroU32;

use layout_core::AvailableSpace;
use platform_core::{AccessAction, AccessNode, Delivery, Key, ModifiersState, Value};
use renderer_core::{Color, TextStyle};
use ui_tree::ComponentList;

use super::*;
use crate::OwnedBuild;
use crate::accessibility::snapshot;
use crate::context::{compute_layout, relayout_if_dirty, reset_layout_runtime, set_surface_size};
use crate::focus::{self, SetPosition};
use crate::input::Input;
use crate::layout_item::box_item;
use crate::scroll_area::LayoutScrollArea;
use crate::styled_container::StyledContainer;
use crate::text_editor::Lines;

const ROW: f32 = 20.0;
const VIEW: f32 = 200.0;

type Make = fn(ScrollViewport, f32) -> VirtualRows<u32>;

const KINDS: [(&str, Make); 2] = [
    ("fixed", VirtualRows::fixed),
    ("measured", VirtualRows::measured),
];

/// Notes numbered by `ids`, ten to a view, each a list item saying its place that holds a field with a draft of its own, the even ones in a group while `grouped`.
struct Notes {
    tree: ComponentList,
    viewport: ScrollViewport,
    rows: VirtualRows<u32>,
    ids: RwSignal<Vec<u32>>,
    grouped: RwSignal<Vec<u32>>,
    builds: Rc<Cell<usize>>,
    _built: OwnedBuild,
}

fn set_position(place: usize, size: usize) -> SetPosition {
    let counted = |n: usize| NonZeroU32::MIN.saturating_add(n as u32);
    SetPosition {
        level: NonZeroU32::MIN,
        position: counted(place),
        size: counted(size.saturating_sub(1)),
    }
}

impl Notes {
    fn new(make: Make, ids: Vec<u32>) -> Self {
        reset_layout_runtime();
        focus::clear();
        set_surface_size(geometry_core::Size::new(VIEW, VIEW));
        let (ids, grouped) = (signal(ids), signal(Vec::new()));
        let builds: Rc<Cell<usize>> = Rc::default();
        let counted = Rc::clone(&builds);
        let ((tree, viewport, rows), built) = OwnedBuild::run(|| {
            let mut handed = None;
            let style = LayoutStyle::new().width(VIEW).height(VIEW);
            let scroll = LayoutScrollArea::new_with(style, |viewport| {
                let rows = make(viewport.clone(), ROW);
                handed = Some((viewport, rows.clone()));
                let list = VirtualList::grouped(
                    LayoutStyle::column(),
                    rows,
                    0.0,
                    move || {
                        let grouped = grouped.get();
                        ids.get()
                            .into_iter()
                            .map(|id| (id, grouped.contains(&id)))
                            .collect()
                    },
                    |(id, _): &(u32, bool)| *id,
                    |(_, grouped)| grouped.then(|| RowGroup::new("pinned", "Pinned")),
                    RunMotion::Instant,
                    move |place, note| {
                        counted.set(counted.get() + 1);
                        let (id, _) = note.peek();
                        let style = LayoutStyle::new().width(100.0).height(ROW);
                        let field = Input::new(signal(String::new()), Lines::One, style, || {
                            TextStyle::new(12.0, Color::BLACK)
                        })?
                        .a11y_label(move || format!("Note {id}"));
                        let row = StyledContainer::new(
                            LayoutStyle::new().height(ROW).shrink(0.0),
                            |_| renderer_core::RectStyle::default(),
                            vec![box_item(field)],
                        )?
                        .role(Role::ListItem)
                        .positioned_by(move || set_position(place.get(), ids.with(Vec::len)));
                        Ok(box_item(row))
                    },
                )?;
                Ok(box_item(list))
            })
            .unwrap();
            compute_layout(
                scroll.layout_node(),
                AvailableSpace::Definite(VIEW),
                AvailableSpace::Definite(VIEW),
            )
            .unwrap();
            let (viewport, rows) = handed.expect("the scroll built its content");
            (ComponentList::new(scroll), viewport, rows)
        });
        let notes = Self {
            tree,
            viewport,
            rows,
            ids,
            grouped,
            builds,
            _built: built,
        };
        notes.settle();
        notes.builds.set(0);
        notes
    }

    fn settle(&self) {
        for _ in 0..16 {
            relayout_if_dirty();
            let _ = self.tree.commands();
        }
    }

    fn change(&self, change: impl FnOnce(&mut Vec<u32>)) {
        self.ids.update(change);
        self.settle();
    }

    fn heard(&self) -> Vec<AccessNode> {
        snapshot(&self.tree.commands())
    }

    fn field(&self, id: u32) -> AccessNode {
        let name = format!("Note {id}");
        self.heard()
            .into_iter()
            .find(|node| node.name == name)
            .unwrap_or_else(|| panic!("{name} is built"))
    }

    /// Focuses the field of note `id` and types `text` in it.
    fn type_in(&mut self, id: u32, text: &str) {
        let field = self.field(id);
        let id = field.id.expect("a field is a control");
        let gone = |_: &Event| panic!("a field of this surface is reached directly");
        crate::accessibility::perform_action(id, AccessAction::Focus, gone);
        self.type_keys(text);
    }

    /// Types `text` at whatever holds the keyboard.
    fn type_keys(&mut self, text: &str) {
        for typed in text.chars() {
            self.tree.on_event(&Event::KeyPressed {
                key: Key::Char(typed),
                modifiers: ModifiersState::default(),
                unmodified: None,
                delivery: Delivery::Direct,
            });
        }
        self.settle();
    }

    /// The place among the rows each note built says it has, in the order they are read.
    fn places(&self) -> Vec<(u32, u32)> {
        let nodes = self.heard();
        nodes
            .iter()
            .filter(|node| node.role == Role::TextInput)
            .map(|field| {
                let row = &nodes[field.parent.expect("a field is in its row")];
                let place = row.position.expect("a row says its place");
                let id = field.name.trim_start_matches("Note ").parse().unwrap();
                (id, place.position.get())
            })
            .collect()
    }

    fn assert_kept(&self, id: u32, text: &str, when: &str) {
        let field = self.field(id);
        let held = field.value.as_ref().and_then(Value::text);
        assert_eq!(held, Some(text), "{when}: what was typed in it");
        assert!(field.focused, "{when}: the keyboard stays in it");
    }
}

#[test]
fn a_row_keeps_its_text_and_its_focus_as_rows_come_go_and_move_around_it() {
    for (kind, make) in KINDS {
        let mut notes = Notes::new(make, (0..40).collect());
        notes.type_in(3, "hi");

        notes.change(|ids| ids.insert(0, 100));
        notes.assert_kept(3, "hi", &format!("{kind}, a row put first"));
        assert_eq!(notes.builds.replace(0), 1, "{kind}: only the one that came");

        notes.change(|ids| drop(ids.drain(0..2)));
        notes.assert_kept(3, "hi", &format!("{kind}, two taken out above"));
        assert_eq!(
            notes.builds.replace(0),
            2,
            "{kind}: the two that scrolled in"
        );

        notes.change(|ids| ids.swap(2, 6));
        notes.assert_kept(3, "hi", &format!("{kind}, moved among the rows on screen"));
        assert_eq!(notes.builds.replace(0), 0, "{kind}: every row was there");
    }
}

#[test]
fn a_row_that_moves_says_its_new_place_and_is_read_there_without_being_built() {
    for (kind, make) in KINDS {
        let notes = Notes::new(make, (0..6).collect());
        assert_eq!(
            notes.places(),
            [(0, 1), (1, 2), (2, 3), (3, 4), (4, 5), (5, 6)],
            "{kind}"
        );

        notes.change(|ids| ids.rotate_right(1));
        assert_eq!(
            notes.places(),
            [(5, 1), (0, 2), (1, 3), (2, 4), (3, 5), (4, 6)],
            "{kind}"
        );
        assert_eq!(notes.builds.get(), 0, "{kind}");
    }
}

#[test]
fn rows_that_repeat_a_key_are_each_built_and_each_stands_in_its_place() {
    for (kind, make) in KINDS {
        let notes = Notes::new(make, vec![7, 8, 7, 7]);
        assert_eq!(notes.places(), [(7, 1), (8, 2), (7, 3), (7, 4)], "{kind}");
        assert_eq!(notes.rows.total_height(), 4.0 * ROW, "{kind}");

        notes.change(|ids| {
            ids.remove(0);
        });
        assert_eq!(notes.places(), [(8, 1), (7, 2), (7, 3)], "{kind}");
        assert_eq!(notes.rows.total_height(), 3.0 * ROW, "{kind}");
    }
}

#[test]
fn a_scroll_builds_only_the_rows_it_brings_and_no_box_for_the_rows_it_skips() {
    for (kind, make) in KINDS {
        let notes = Notes::new(make, (0..400).collect());
        notes.viewport.scroll_to(0.0, 100.0 * ROW);
        notes.settle();
        let before = crate::context::live_node_count();
        let node = |id| notes.field(id).id;
        let stays = node(105);
        notes.builds.set(0);

        notes.viewport.scroll_to(0.0, 101.0 * ROW);
        notes.settle();
        assert_eq!(notes.builds.get(), 1, "{kind}");
        assert_eq!(node(105), stays, "{kind}");
        assert_eq!(crate::context::live_node_count(), before, "{kind}");
    }
}

#[test]
fn a_row_that_moves_to_another_group_is_built_again_there_and_the_rest_stay() {
    for (kind, make) in KINDS {
        let mut notes = Notes::new(make, (0..6).collect());
        notes.type_in(4, "hi");
        notes.builds.set(0);

        notes.grouped.set(vec![0, 1]);
        notes.settle();
        assert_eq!(notes.builds.get(), 2, "{kind}");
        notes.assert_kept(4, "hi", kind);
        let places = notes.places();
        assert_eq!(
            places,
            [(0, 1), (1, 2), (2, 3), (3, 4), (4, 5), (5, 6)],
            "{kind}"
        );
    }
}

/// The ids of the rows built, top to bottom.
fn built(notes: &Notes) -> Vec<u32> {
    notes.places().into_iter().map(|(id, _)| id).collect()
}

#[test]
fn the_row_the_keyboard_is_in_stays_with_its_neighbors_however_far_the_view_goes() {
    for (kind, make) in KINDS {
        let mut notes = Notes::new(make, (0..400).collect());
        notes.type_in(3, "hi");

        notes.viewport.scroll_to(0.0, 200.0 * ROW);
        notes.settle();
        notes.assert_kept(3, "hi", kind);
        let window: Vec<u32> = (200..211).collect();
        assert_eq!(built(&notes), [&[2, 3, 4], &window[..]].concat(), "{kind}");

        notes.type_keys("!");
        notes.assert_kept(3, "hi!", kind);

        notes.viewport.scroll_to(0.0, 200.0 * ROW);
        notes.settle();
        focus::focus_next();
        notes.settle();
        assert!(notes.field(4).focused, "{kind}: Tab goes to the next row");

        notes.viewport.scroll_to(0.0, 200.0 * ROW);
        notes.settle();
        focus::focus_previous();
        notes.settle();
        notes.assert_kept(3, "hi!", kind);

        notes.viewport.scroll_to(0.0, 200.0 * ROW);
        focus::clear();
        notes.settle();
        assert_eq!(built(&notes), window, "{kind}: nothing holds a row now");
    }
}

#[test]
fn a_row_is_kept_built_while_anyone_keeps_it() {
    for (kind, make) in KINDS {
        let notes = Notes::new(make, (0..400).collect());
        let window: Vec<u32> = (0..11).collect();
        let keep = |ids: &'static [u32]| {
            let rows = notes.rows.clone();
            OwnedBuild::run(move || rows.keep_built(move || ids.to_vec())).1
        };

        let first = keep(&[50, 300]);
        let second = keep(&[300, 1_000]);
        notes.settle();
        assert_eq!(built(&notes), [&window[..], &[50, 300]].concat(), "{kind}");

        drop(first);
        notes.settle();
        assert_eq!(built(&notes), [&window[..], &[300]].concat(), "{kind}");

        drop(second);
        notes.settle();
        assert_eq!(built(&notes), window, "{kind}");
    }
}

#[test]
fn a_row_kept_built_goes_where_its_key_goes_and_leaves_with_it() {
    for (kind, make) in KINDS {
        let notes = Notes::new(make, (0..400).collect());
        let rows = notes.rows.clone();
        let (_, _held) = OwnedBuild::run(|| rows.keep_built(|| vec![300]));
        notes.settle();
        notes.builds.set(0);

        notes.change(|ids| {
            let moved = ids.remove(300);
            ids.insert(50, moved);
        });
        assert_eq!(notes.places().last(), Some(&(300, 51)), "{kind}");
        assert_eq!(notes.builds.get(), 0, "{kind}: the row it was");

        notes.change(|ids| ids.retain(|id| *id != 300));
        assert_eq!(built(&notes), (0..11).collect::<Vec<_>>(), "{kind}");
    }
}
