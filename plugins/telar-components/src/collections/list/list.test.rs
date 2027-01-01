use std::cell::RefCell;
use std::rc::Rc;

use telar::__markup::{MarkupCall, MarkupEach};
use telar::testing::{Scoped, key_with, lay_out, named, route};
use telar::{
    AccessNode, ComponentList, Container, Delivery, Event, LayoutItem, LayoutStyle, RwSignal,
    ScrollDelta, WindowRoot, box_item, relayout_if_dirty, signal,
};

use super::*;
use crate::shared::Mark;
use crate::shared::declared_rows::Rows;
use crate::shared::selection::Selection;
use crate::{ListProps, SeparatorProps, item, list, separator};

/// One row as the tests declare it: its key, what it says, and whether it is disabled.
type Declared = (String, String, bool);

fn row(key: &str, label: &str) -> Declared {
    (key.to_string(), label.to_string(), false)
}

fn fruit() -> Vec<Declared> {
    vec![
        row("apple", "Apple"),
        ("banana".to_string(), "Banana".to_string(), true),
        row("blueberry", "Blueberry"),
        row("cherry", "Cherry"),
    ]
}

fn numbered(count: usize) -> Vec<Declared> {
    (0..count)
        .map(|i| row(&format!("row-{i}"), &format!("Row {i}")))
        .collect()
}

/// The rows `source` reads, declared in a loop keyed by each row's key.
fn looped(source: RwSignal<Vec<Declared>>) -> Rows<String> {
    telar::__markup::markup(move |rows| {
        MarkupEach::each(
            rows,
            move || source.get(),
            |(key, _, _)| key.clone(),
            |rows, declared| {
                let row = ItemProps::props()
                    .label(Reactive::of(move || declared.get().1))
                    .disabled(Reactive::of(move || declared.get().2))
                    .build();
                MarkupCall::call(rows, row, item)
            },
            0.0,
        )
    })
}

struct Mounted {
    tree: Scoped<ComponentList>,
    rows: RwSignal<Vec<Declared>>,
    selection: Selection<String>,
    /// What `on_change` was run with, call by call.
    heard: Rc<RefCell<Vec<Vec<String>>>>,
}

impl Mounted {
    fn one(rows: Vec<Declared>, height: f32) -> Self {
        Self::mount(rows, height, Selection::from(signal(None)))
    }

    fn many(rows: Vec<Declared>) -> Self {
        let selection = Selection::from(signal(Vec::new()));
        Self::mount(rows, 300.0, selection)
    }

    fn mount(rows: Vec<Declared>, height: f32, selection: Selection<String>) -> Self {
        Self::declared(rows, height, selection, looped)
    }

    /// A list choosing as `selection` says of the rows `declare` makes of what `rows` reads, the whole of a box 240 by `height`.
    fn declared(
        rows: Vec<Declared>,
        height: f32,
        selection: Selection<String>,
        declare: fn(RwSignal<Vec<Declared>>) -> Rows<String>,
    ) -> Self {
        crate::test_support::fresh_layout_runtime();
        telar::focus::clear();
        let rows = signal(rows);
        let heard: Rc<RefCell<Vec<Vec<String>>>> = Rc::default();
        let sink = Rc::clone(&heard);
        let tree = telar::testing::scoped(|| {
            let built = list(
                ListProps::props()
                    .children(declare(rows))
                    .selection(selection)
                    .on_change(move |rows| sink.borrow_mut().push(rows))
                    .label("Fruit")
                    .build(),
            )
            .expect("the rows are declared");
            lay_out(built.layout_node(), 240.0, height);
            ComponentList::new(built)
        });
        let mounted = Self {
            tree,
            rows,
            selection,
            heard,
        };
        mounted.settle();
        mounted
    }

    fn focus(self) -> Self {
        telar::focus::request(self.list().id);
        self.settle();
        self
    }

    fn list(&self) -> telar::focus::Exposed {
        telar::focus::exposed()
            .into_iter()
            .find(|exposed| matches!(exposed.role, Role::ListBox | Role::Grid))
            .expect("a list box or a grid")
    }

    fn settle(&self) {
        for _ in 0..8 {
            relayout_if_dirty();
            let _ = self.tree.commands();
        }
    }

    fn send(&mut self, event: Event) {
        route(&mut self.tree, &event);
        self.settle();
    }

    fn key(&mut self, key: NamedKey) {
        self.send(named(key));
    }

    fn read(&self) -> Vec<AccessNode> {
        telar::inspect::snapshot(&self.tree.commands())
    }

    fn options(&self) -> Vec<String> {
        self.read()
            .into_iter()
            .filter(|node| node.role == Role::Option)
            .map(|node| node.name)
            .collect()
    }

    fn option(&self, name: &str) -> AccessNode {
        self.read()
            .into_iter()
            .find(|node| node.role == Role::Option && node.name == name)
            .unwrap_or_else(|| panic!("no option {name} among {:?}", self.options()))
    }

    fn pointed(&self) -> Option<String> {
        let nodes = self.read();
        let row = nodes
            .iter()
            .find(|node| matches!(node.role, Role::ListBox | Role::Grid))?
            .active_descendant?;
        nodes
            .iter()
            .find(|node| node.id == Some(row))
            .map(|node| node.name.clone())
    }

    fn chosen(&self) -> Vec<String> {
        let mut chosen = match &self.selection {
            Selection::One(one) => one.get().into_iter().collect(),
            Selection::Many { rows, .. } => rows.get().into_iter().collect::<Vec<_>>(),
        };
        chosen.sort();
        chosen
    }

    fn statuses(&self) -> Vec<String> {
        statuses(&self.tree)
    }
}

/// Where the option `name` says it sits, as a reader hears it: its position among all the rows and their count.
fn place(mounted: &Mounted, name: &str) -> Option<(u32, u32)> {
    mounted
        .option(name)
        .position
        .map(|place| (place.position.get(), place.size.unwrap().get()))
}

/// A reader steps into the list box to find its options, in the order they are declared, and nothing else.
#[test]
fn the_list_box_holds_its_options_and_nothing_else() {
    let mounted = Mounted::one(fruit(), 300.0);
    let nodes = mounted.read();
    let list = nodes
        .iter()
        .position(|node| node.role == Role::ListBox)
        .expect("a list box");
    assert_eq!(nodes[list].name, "Fruit");
    let held: Vec<(Role, &str)> = nodes
        .iter()
        .filter(|node| node.parent == Some(list))
        .map(|node| (node.role.clone(), node.name.as_str()))
        .collect();
    let options = ["Apple", "Banana", "Blueberry", "Cherry"].map(|name| (Role::Option, name));
    assert_eq!(held, options);
}

#[test]
fn only_a_list_of_several_says_it_takes_several() {
    let listbox = |mounted: &Mounted| {
        mounted
            .read()
            .into_iter()
            .find(|node| node.role == Role::ListBox)
            .expect("a list box")
    };
    assert!(!listbox(&Mounted::one(fruit(), 300.0)).multiselectable);
    assert!(listbox(&Mounted::many(fruit())).multiselectable);
}

/// Each row the person chooses is reported with the rows chosen after it, in a list of one and in a list of several; the app writing the selection reports nothing.
#[test]
fn on_change_hears_the_rows_the_person_chooses_and_not_the_app() {
    let mut one = Mounted::one(fruit(), 300.0).focus();
    one.key(NamedKey::End);
    one.key(NamedKey::Enter);
    one.key(NamedKey::Home);
    one.key(NamedKey::Space);
    assert_eq!(*one.heard.borrow(), [vec!["cherry"], vec!["apple"]]);
    let Selection::One(chosen) = &one.selection else {
        unreachable!("a list of one")
    };
    chosen.set(Some("blueberry".to_string()));
    one.settle();
    assert_eq!(one.chosen(), ["blueberry"]);
    assert_eq!(
        one.heard.borrow().len(),
        2,
        "the app's write is no change of the person's"
    );
    drop(one);

    let mut many = Mounted::many(fruit()).focus();
    many.key(NamedKey::Home);
    many.key(NamedKey::Enter);
    many.key(NamedKey::End);
    many.key(NamedKey::Space);
    assert_eq!(
        *many.heard.borrow(),
        [vec!["apple"], vec!["apple", "cherry"]],
        "in the order chosen"
    );
    let Selection::Many { rows, .. } = &many.selection else {
        unreachable!("a list of several")
    };
    rows.set(Vec::new());
    many.settle();
    assert_eq!(
        many.heard.borrow().len(),
        2,
        "the app's write is no change of the person's"
    );
}

#[test]
fn only_a_screenful_of_ten_thousand_rows_is_built() {
    let mounted = Mounted::one(numbered(10_000), 200.0);
    let built = mounted.options().len();
    assert!(built < 40, "{built} options built of ten thousand");
    assert_eq!(place(&mounted, "Row 0"), Some((1, 10_000)));
}

/// A rule between rows is drawn but never heard, and the options either side count their places as if it were not there.
#[test]
fn a_rule_is_no_option_and_takes_no_place() {
    crate::test_support::fresh_layout_runtime();
    let rows: Rows<&str> = telar::__markup::markup(|rows| {
        let keyed = |key, label| ItemProps::props().key(key).label(label).build();
        MarkupCall::call(rows, keyed("cut", "Cut"), item)?;
        MarkupCall::call(rows, SeparatorProps::props().build(), separator)?;
        MarkupCall::call(rows, keyed("paste", "Paste"), item)
    });
    let built = list(ListProps::props().label("Fruit").children(rows).build())
        .expect("the rows are declared");
    lay_out(built.layout_node(), 240.0, 300.0);
    let tree = ComponentList::new(built);
    let read: Vec<(Role, String, Option<(u32, u32)>)> = telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .filter(|node| node.parent.is_some())
        .map(|node| {
            let place = node
                .position
                .map(|place| (place.position.get(), place.size.unwrap().get()));
            (node.role, node.name, place)
        })
        .collect();
    assert_eq!(
        read,
        [
            (Role::Option, "Cut".to_string(), Some((1, 2))),
            (Role::Option, "Paste".to_string(), Some((2, 2))),
        ]
    );
}

/// A reader moving to a row puts the list's cursor on it and the keyboard on the list, and activating it chooses it as a press does; the arrows carry on from there.
#[test]
fn a_reader_reaches_a_row_through_the_list_and_activating_it_chooses_it() {
    let mut mounted = Mounted::one(fruit(), 300.0);
    let list = mounted.list().id;
    let control = |name: &str| {
        let place = place(&mounted, name).expect("an option says its place").0;
        telar::focus::exposed()
            .into_iter()
            .find(|exposed| {
                exposed.role == Role::Option
                    && exposed.position.map(|p| p.position.get()) == Some(place)
            })
            .expect("the option is exposed")
            .id
    };
    let (blueberry, cherry) = (control("Blueberry"), control("Cherry"));

    telar::focus::request(blueberry);
    mounted.settle();
    assert_eq!(telar::focus::current(), Some(list));
    assert_eq!(mounted.pointed().as_deref(), Some("Blueberry"));

    assert!(telar::focus::perform(
        cherry,
        telar::focus::AccessAction::Activate
    ));
    mounted.settle();
    assert_eq!(mounted.chosen(), ["cherry"]);
    assert_eq!(telar::focus::current(), Some(list), "the list keeps focus");

    mounted.key(NamedKey::ArrowUp);
    assert_eq!(mounted.pointed().as_deref(), Some("Blueberry"));
}

#[test]
fn a_finger_and_a_reader_put_a_row_of_several_in_or_take_it_out_and_enter_chooses_one() {
    let mut many = Mounted::many(fruit());
    let tap = |many: &mut Mounted, name: &str| {
        let (x, y) = telar::testing::center(many.option(name).rect);
        for event in telar::testing::finger_tap(x, y) {
            many.send(event);
        }
    };
    tap(&mut many, "Cherry");
    tap(&mut many, "Apple");
    assert_eq!(many.chosen(), ["apple", "cherry"]);
    tap(&mut many, "Cherry");
    assert_eq!(many.chosen(), ["apple"]);

    let cherry = many.option("Cherry");
    many.send(crate::test_support::activated_by_a_reader(&cherry));
    assert_eq!(many.chosen(), ["apple", "cherry"]);
    many.key(NamedKey::Enter);
    assert_eq!(many.chosen(), ["cherry"], "Enter chooses its row alone");
    drop(many);

    let mut one = Mounted::one(fruit(), 300.0);
    tap(&mut one, "Cherry");
    tap(&mut one, "Cherry");
    assert_eq!(one.chosen(), ["cherry"], "a list of one keeps the row");
}

/// A list of `rows` choosing one, the whole of a window 240 by `height`, which hears what it is sent as a window does.
fn windowed(rows: Vec<Declared>, height: u32) -> Mounted {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let rows = signal(rows);
    let selection = Selection::from(signal(None));
    let mut tree = telar::testing::scoped(|| {
        let built = list(
            ListProps::props()
                .children(looped(rows))
                .selection(selection)
                .label("Fruit")
                .build(),
        )
        .expect("the rows are declared");
        ComponentList::new(WindowRoot::new(built))
    });
    tree.on_event(&Event::WindowResized { width: 240, height });
    let mounted = Mounted {
        tree,
        rows,
        selection,
        heard: Rc::default(),
    };
    mounted.settle();
    mounted
}

/// The keyboard arriving at a list whose chosen row is out of view scrolls that row into it, so the cursor it rests on shows where the keyboard is.
#[test]
fn tab_arriving_brings_the_chosen_row_into_view() {
    let mut mounted = windowed(numbered(200), 300);
    if let Selection::One(chosen) = &mounted.selection {
        chosen.set(Some("row-150".to_string()));
    }
    mounted.settle();
    let shows = |mounted: &Mounted| {
        let nodes = mounted.read();
        let list = nodes
            .iter()
            .find(|node| node.role == Role::ListBox)
            .expect("a list box")
            .rect;
        nodes
            .iter()
            .find(|node| node.role == Role::Option && node.name == "Row 150")
            .is_some_and(|row| {
                row.rect.y >= list.y && row.rect.y + row.rect.height <= list.y + list.height
            })
    };
    assert!(!shows(&mounted), "the chosen row starts out of view");

    mounted.key(NamedKey::Tab);
    assert_eq!(mounted.pointed().as_deref(), Some("Row 150"));
    assert!(
        shows(&mounted),
        "and the keyboard arriving brings it into view"
    );
}

impl Mounted {
    fn list_rect(&self) -> telar::Rect {
        self.read()
            .into_iter()
            .find(|node| node.role == Role::ListBox)
            .expect("a list box")
            .rect
    }

    fn choose(&self, key: &str) {
        if let Selection::One(chosen) = &self.selection {
            chosen.set(Some(key.to_string()));
        }
        self.settle();
    }

    /// Where the option `name` is drawn on each of `count` frames, as the runner draws them.
    fn frames_of(&self, name: &str, count: usize) -> Vec<telar::Rect> {
        (0..count)
            .map(|_| {
                relayout_if_dirty();
                self.option(name).rect
            })
            .collect()
    }
}

/// The option the list's bottom edge cuts through, its top inside the list and its bottom past it.
fn cut_by_the_bottom(mounted: &Mounted) -> String {
    let list = mounted.list_rect();
    mounted
        .read()
        .into_iter()
        .find(|node| {
            node.role == Role::Option
                && node.rect.y < list.y + list.height
                && node.rect.y + node.rect.height > list.y + list.height
        })
        .map(|node| node.name)
        .expect("a row the bottom edge cuts through")
}

/// A list whose chosen row shows whole mounts with its first row at its top, and Tab arriving leaves every row where it is drawn, on every frame from the one after the key.
#[test]
fn tab_arriving_at_a_list_whose_chosen_row_shows_leaves_the_view_where_it_stands() {
    let mut mounted = windowed(numbered(200), 300);
    mounted.choose("row-3");
    let first = mounted.option("Row 0").rect;
    assert_eq!(first.y, mounted.list_rect().y, "mounted unscrolled");

    route(&mut mounted.tree, &named(NamedKey::Tab));
    for (frame, at) in mounted.frames_of("Row 0", 4).into_iter().enumerate() {
        assert_eq!(at, first, "frame {frame} draws the first row where it was");
    }
    assert_eq!(mounted.pointed().as_deref(), Some("Row 3"));
}

/// Tab arriving at a list whose chosen row the bottom edge cuts through scrolls by just what is hidden of it, so the row is drawn flush with that edge from the frame after the key on.
#[test]
fn tab_arriving_scrolls_a_chosen_row_below_the_fold_just_enough_to_show_it() {
    let mut mounted = windowed(numbered(200), 300);
    let name = cut_by_the_bottom(&mounted);
    mounted.choose(&name.replace("Row ", "row-"));
    let list = mounted.list_rect();
    let row = mounted.option(&name).rect;
    let hidden = row.y + row.height - (list.y + list.height);
    let first = mounted.option("Row 0").rect;

    route(&mut mounted.tree, &named(NamedKey::Tab));
    for (frame, at) in mounted.frames_of(&name, 4).into_iter().enumerate() {
        assert!(
            (at.y + at.height - (list.y + list.height)).abs() < 0.5,
            "frame {frame} draws the chosen row flush with the bottom edge: {at:?} in {list:?}"
        );
    }
    let moved = first.y - mounted.option("Row 0").rect.y;
    assert!(
        (moved - hidden).abs() < 0.5,
        "the view moved by what was hidden of the row, {hidden}, not {moved}"
    );
}

/// A press on a row the bottom edge cuts through chooses it and leaves every row where it is drawn, on every frame from the one after the press: the row is already under the pointer.
#[test]
fn a_press_on_a_row_the_bottom_edge_cuts_leaves_the_view_where_it_stands() {
    let mut mounted = windowed(numbered(200), 300);
    let name = cut_by_the_bottom(&mounted);
    let list = mounted.list_rect();
    let row = mounted.option(&name).rect;
    let (x, y) = (
        f64::from(row.x + row.width / 2.0),
        f64::from((row.y + list.y + list.height) / 2.0),
    );

    route(&mut mounted.tree, &telar::testing::press(x, y));
    route(&mut mounted.tree, &telar::testing::release(x, y));
    for (frame, at) in mounted.frames_of(&name, 4).into_iter().enumerate() {
        assert_eq!(at, row, "frame {frame} draws the pressed row where it was");
    }
    assert_eq!(mounted.chosen(), [name.replace("Row ", "row-")]);
}

#[test]
fn enter_of_the_keypad_chooses_a_row_and_its_arrows_walk_them() {
    let mut mounted = windowed(fruit(), 300);
    mounted.key(NamedKey::Tab);
    let down = telar::KeyPress::typed(telar::Key::Named(NamedKey::ArrowDown));
    mounted.send(Event::KeyPressed(
        down.with_position(telar::KeyPosition::Numpad2),
    ));
    mounted.send(crate::test_support::on_the_keypad(telar::Key::Named(
        NamedKey::Enter,
    )));
    assert_eq!(mounted.chosen(), ["blueberry"]);
}

/// Enter presses the row under the cursor as a reader activating it does, choosing it, and the ring stays drawn; a tap on a row chooses it and hides the ring, which the next arrow brings back.
#[test]
fn the_ring_follows_the_input_that_pressed_a_row() {
    let mut mounted = windowed(fruit(), 300);
    mounted.key(NamedKey::Tab);
    let list = mounted.list().id;
    assert_eq!(telar::focus::current(), Some(list));
    mounted.key(NamedKey::ArrowDown);
    assert_eq!(mounted.pointed().as_deref(), Some("Blueberry"));

    mounted.key(NamedKey::Enter);
    assert_eq!(mounted.chosen(), ["blueberry"]);
    assert!(telar::focus::is_focus_visible(list), "Enter keeps the ring");

    let (x, y) = telar::testing::center(mounted.option("Cherry").rect);
    mounted.send(telar::testing::press(x, y));
    mounted.send(telar::testing::release(x, y));
    assert_eq!(mounted.chosen(), ["cherry"]);
    assert_eq!(telar::focus::current(), Some(list), "the list keeps focus");
    assert!(
        !telar::focus::is_focus_visible(list),
        "a tap hides the ring"
    );

    mounted.key(NamedKey::ArrowUp);
    assert!(
        telar::focus::is_focus_visible(list),
        "an arrow brings it back"
    );
}

/// The keyboard arriving puts the cursor on the row chosen, and Enter reaches that row however far the wheel then scrolls the view from it: the row Enter acts on is kept built.
#[test]
fn enter_reaches_the_cursor_s_row_after_the_wheel_scrolls_it_out_of_view() {
    let heard = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let sink = heard.clone();
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let rows = signal(numbered(200));
    let chosen = signal(Some("row-150".to_string()));
    let selection = Selection::from(chosen);
    let mut mounted = Mounted {
        tree: telar::testing::scoped(|| {
            let built = list(
                ListProps::props()
                    .children(looped(rows))
                    .selection(selection)
                    .on_activate(move |key: String| sink.borrow_mut().push(key))
                    .label("Rows")
                    .build(),
            )
            .expect("the rows are declared");
            lay_out(built.layout_node(), 240.0, 200.0);
            ComponentList::new(built)
        }),
        rows,
        selection,
        heard: Rc::default(),
    };
    telar::focus::request(mounted.list().id);
    mounted.settle();
    let (x, y) = telar::testing::center(mounted.option("Row 150").rect);
    mounted.send(Event::Scrolled {
        delta: ScrollDelta::Pixels {
            x: 0.0,
            y: 1_000_000.0,
        },
        x,
        y,
        delivery: Delivery::Direct,
    });
    telar::testing::settle_motion();
    mounted.settle();
    let built = mounted.options();
    assert!(built.iter().any(|name| name == "Row 0"), "{built:?}");
    assert!(!built.iter().any(|name| name == "Row 149"), "{built:?}");

    mounted.key(NamedKey::Enter);
    assert_eq!(*heard.borrow(), ["row-150"]);
}

#[test]
fn page_down_walks_past_the_rows_in_view_and_page_up_comes_back() {
    let mut mounted = Mounted::one(numbered(200), 200.0).focus();
    assert_eq!(mounted.pointed().as_deref(), Some("Row 0"));
    let shown = mounted.options();
    mounted.key(NamedKey::PageDown);
    let paged = mounted.pointed().expect("the cursor's row is built");
    let at: usize = paged["Row ".len()..].parse().expect("a numbered row");
    assert!(at > 1, "a page is more than a step: {paged}");
    assert!(
        shown.contains(&paged),
        "{paged} was in view before the page"
    );
    mounted.key(NamedKey::PageUp);
    assert_eq!(mounted.pointed().as_deref(), Some("Row 0"));
}

/// The cursor sent to the last of ten thousand rows, then the wheel turned back to the top without moving it: the row it rests on stays built, the one row so far from the view, so a reader is still pointed at it and hears its place.
#[test]
fn a_reader_still_hears_the_cursor_s_row_once_the_view_scrolls_far_from_it() {
    let mut mounted = Mounted::one(numbered(10_000), 200.0).focus();
    mounted.key(NamedKey::End);
    assert_eq!(mounted.pointed().as_deref(), Some("Row 9999"));

    let listbox = mounted
        .read()
        .into_iter()
        .find(|node| node.role == Role::ListBox)
        .expect("a list box");
    let (x, y) = telar::testing::center(listbox.rect);
    mounted.send(Event::Scrolled {
        delta: ScrollDelta::Pixels {
            x: 0.0,
            y: 1_000_000.0,
        },
        x,
        y,
        delivery: Delivery::Direct,
    });
    telar::testing::settle_motion();
    mounted.settle();

    let options = mounted.options();
    assert_eq!(options.first().map(String::as_str), Some("Row 0"));
    assert!(!options.iter().any(|name| name == "Row 9998"));
    assert_eq!(mounted.pointed().as_deref(), Some("Row 9999"));
    assert_eq!(place(&mounted, "Row 9999"), Some((10_000, 10_000)));
}

/// Two groups of thirty rows, "Fruit" and "Tools", each row named after its group and its place in it, in a list two hundred px tall.
fn two_groups() -> Mounted {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let rows: Rows<String> = telar::__markup::markup(|rows| {
        for (name, row) in [("Fruit", "Fruit"), ("Tools", "Tool")] {
            let held: Rows<String> = telar::__markup::markup(move |rows| {
                MarkupEach::each(
                    rows,
                    || (0..30).collect::<Vec<usize>>(),
                    move |at| format!("{row}-{at}"),
                    move |rows, at| {
                        let label = format!("{row} {}", at.peek());
                        MarkupCall::call(rows, ItemProps::props().label(label).build(), item)
                    },
                    0.0,
                )
            });
            let group = crate::GroupProps::props()
                .label(name)
                .children(held)
                .build();
            MarkupCall::call(rows, group, crate::group)?;
        }
        Ok(())
    });
    let selection = Selection::from(signal(None));
    let mounted = Mounted {
        tree: telar::testing::scoped(|| {
            let built = list(
                ListProps::props()
                    .children(rows)
                    .selection(selection)
                    .label("Kit")
                    .build(),
            )
            .expect("the rows are declared");
            lay_out(built.layout_node(), 240.0, 200.0);
            ComponentList::new(built)
        }),
        rows: signal(Vec::new()),
        selection,
        heard: Rc::default(),
    };
    mounted.settle();
    mounted.focus()
}

/// Each option a reader hears, with the name of the group it is heard inside and its place there.
fn grouped_options(mounted: &Mounted) -> Vec<(String, Option<String>, Option<(u32, u32)>)> {
    let nodes = mounted.read();
    nodes
        .iter()
        .filter(|node| node.role == Role::Option)
        .map(|node| {
            let group = node
                .parent
                .map(|parent| &nodes[parent])
                .filter(|parent| parent.role == Role::NamedGroup)
                .map(|group| group.name.clone());
            let place = node
                .position
                .map(|place| (place.position.get(), place.size.unwrap().get()));
            (node.name.clone(), group, place)
        })
        .collect()
}

/// A reader of a windowed list hears each group as a group named by its heading, its rows inside it counted among the group's alone, the group scrolled partly out of view, its heading with it, included; the arrows cross from one group to the next as they walk any rows.
#[test]
fn a_reader_hears_each_group_of_a_windowed_list_around_its_rows() {
    let mut mounted = two_groups();
    let heard = grouped_options(&mounted);
    let fruit = |at: u32| {
        (
            format!("Fruit {}", at - 1),
            Some("Fruit".to_string()),
            Some((at, 30)),
        )
    };
    assert_eq!(heard.first(), Some(&fruit(1)));
    assert!(
        heard
            .iter()
            .all(|(_, group, _)| group.as_deref() == Some("Fruit")),
        "the rows of Tools are not built yet: {heard:?}"
    );

    mounted.key(NamedKey::End);
    assert_eq!(mounted.pointed().as_deref(), Some("Tool 29"));
    for _ in 0..29 {
        mounted.key(NamedKey::ArrowUp);
    }
    assert_eq!(mounted.pointed().as_deref(), Some("Tool 0"));
    mounted.key(NamedKey::ArrowUp);
    assert_eq!(
        mounted.pointed().as_deref(),
        Some("Fruit 29"),
        "the arrow crosses into the group above"
    );

    let heard = grouped_options(&mounted);
    assert!(
        !heard.iter().any(|(name, _, _)| name == "Fruit 0"),
        "the top of Fruit, its heading with it, is scrolled out of view: {heard:?}"
    );
    assert!(heard.contains(&fruit(30)), "{heard:?}");
    assert!(
        heard.contains(&(
            "Tool 0".to_string(),
            Some("Tools".to_string()),
            Some((1, 30))
        )),
        "{heard:?}"
    );
    let groups: Vec<String> = mounted
        .read()
        .into_iter()
        .filter(|node| node.role == Role::NamedGroup)
        .map(|node| node.name)
        .collect();
    assert_eq!(groups, ["Fruit", "Tools"]);

    mounted.key(NamedKey::ArrowDown);
    assert_eq!(mounted.pointed().as_deref(), Some("Tool 0"));
}

/// A group inside another is refused where it is written: a group holds rows, not groups.
#[test]
fn a_group_inside_a_group_is_refused_where_it_is_written() {
    let nested = refusal(telar::__markup::markup(|rows| {
        let inner: Rows<&'static str> = telar::__markup::markup(|rows| {
            let apple = ItemProps::props().key("apple").label("Apple").build();
            MarkupCall::call(rows, apple, item)
        });
        let inner = crate::GroupProps::props()
            .label("Red")
            .children(inner)
            .build();
        let outer: Rows<&'static str> = telar::__markup::markup(move |rows| {
            MarkupCall::call(rows, inner.clone(), crate::group)
        });
        let outer = crate::GroupProps::props()
            .label("Fruit")
            .children(outer)
            .build();
        MarkupCall::call(rows, outer, crate::group)
    }));
    assert!(
        nested.contains("the `group` \"Red\" stands inside another group"),
        "{nested}"
    );
}

/// What the markup declares is listed again when what it read changes: a row renamed under its key is heard by its new name, and the places count the rows now there.
#[test]
fn the_rows_follow_what_their_markup_reads() {
    let mounted = Mounted::one(fruit(), 300.0);
    mounted.rows.update(|rows| {
        rows[0].1 = "Green apple".to_string();
        rows.push(row("date", "Date"));
    });
    mounted.settle();
    assert_eq!(
        mounted.options(),
        ["Green apple", "Banana", "Blueberry", "Cherry", "Date"]
    );
    assert_eq!(place(&mounted, "Date"), Some((5, 5)));
}

#[test]
fn a_list_gives_back_every_signal_of_the_rows_that_go() {
    let mounted = Mounted::one(fruit(), 300.0);
    let held: [_; 3] = crate::test_support::held_each_round(|| {
        mounted.rows.set(numbered(40));
        mounted.settle();
        mounted.rows.set(fruit());
        mounted.settle();
    });
    assert_eq!(held[0], held[2], "{held:?}");
}

/// A list with no rows says so as a status, in the catalog's own words, and stops saying it once rows arrive.
#[test]
fn an_empty_list_says_so_until_its_rows_arrive() {
    let mut mounted = Mounted::one(Vec::new(), 200.0).focus();
    assert_eq!(mounted.statuses(), ["Nothing to show"]);
    mounted.key(NamedKey::ArrowDown);
    mounted.rows.set(fruit());
    mounted.settle();
    assert!(mounted.statuses().is_empty(), "{:?}", mounted.statuses());
    mounted.rows.set(Vec::new());
    mounted.settle();
    assert_eq!(mounted.statuses(), ["Nothing to show"]);
}

/// An empty state handed to an empty list stands in place of its rows: its title said by the list's status, what it describes read where it stands.
#[test]
fn an_empty_list_shows_what_its_empty_state_builds() {
    crate::test_support::fresh_layout_runtime();
    let built = list(
        ListProps::<&str>::props()
            .label("Fonts")
            .empty(crate::EmptyContent::new(|| {
                crate::EmptyStateProps::props()
                    .title("No fonts yet")
                    .description("Add a font to use it in any frame.")
                    .build()
            }))
            .build(),
    )
    .expect("a list with no rows builds");
    lay_out(built.layout_node(), 240.0, 200.0);
    let tree = ComponentList::new(built);
    assert_eq!(statuses(&tree), ["No fonts yet"]);
    let read: Vec<String> = telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .map(|node| node.name)
        .collect();
    assert!(
        read.iter()
            .any(|name| name == "Add a font to use it in any frame."),
        "{read:?}"
    );
}

#[test]
fn typing_walks_to_the_row_its_label_starts_with() {
    let mut mounted = Mounted::one(fruit(), 300.0).focus();
    mounted.send(key_with(Key::Char('c'), Default::default()));
    assert_eq!(mounted.pointed().as_deref(), Some("Cherry"));
}

fn refusal(rows: Rows<&'static str>) -> String {
    crate::test_support::fresh_layout_runtime();
    match list(ListProps::props().label("Fruit").children(rows).build()) {
        Ok(_) => panic!("the rows were listed, though they break a rule of a list"),
        Err(error) => error.to_string(),
    }
}

#[test]
fn an_item_with_no_key_and_two_rows_sharing_one_are_refused_where_they_are_written() {
    let unkeyed = refusal(telar::__markup::markup(|rows| {
        MarkupCall::call(rows, ItemProps::props().label("Apple").build(), item)
    }));
    assert!(
        unkeyed.contains("\"Apple\" of a list or a select has no key"),
        "{unkeyed}"
    );
    let shared = refusal(telar::__markup::markup(|rows| {
        let keyed = |label| ItemProps::props().key("fruit").label(label).build();
        MarkupCall::call(rows, keyed("Apple"), item)?;
        MarkupCall::call(rows, keyed("Pear"), item)
    }));
    assert!(
        shared.contains("\"Apple\" and \"Pear\" share one key"),
        "{shared}"
    );
}

/// What the statuses say now: nothing from one that is silent.
fn statuses(tree: &ComponentList) -> Vec<String> {
    telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .filter(|node| node.role == Role::Status && !node.name.is_empty())
        .map(|node| node.name)
        .collect()
}

/// An `option` stands in a list as an item does, named by its value and heard by its label and detail.
#[test]
fn an_option_is_a_row_of_a_list_too() {
    crate::test_support::fresh_layout_runtime();
    let rows: Rows<&str> = telar::__markup::markup(|rows| {
        let format = |value, label| crate::OptionProps::props().value(value).label(label);
        MarkupCall::call(
            rows,
            format("png", "PNG").detail("Raster").build(),
            crate::option,
        )?;
        MarkupCall::call(rows, format("svg", "SVG").build(), crate::option)
    });
    let built = list(ListProps::props().label("Fruit").children(rows).build())
        .expect("the rows are declared");
    lay_out(built.layout_node(), 240.0, 300.0);
    let tree = ComponentList::new(built);
    let options: Vec<(String, Option<String>)> = telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .filter(|node| node.role == Role::Option)
        .map(|node| (node.name, node.description))
        .collect();
    assert_eq!(
        options,
        [
            ("PNG".to_string(), Some("Raster".to_string())),
            ("SVG".to_string(), None),
        ]
    );
}

/// A row's detail is quieter than the label beside it — which means quieter than whatever that label is written in, not a fixed fraction of the theme's own ink: a list in a region that declares its color gets a detail faded from that color.
#[test]
fn a_hint_fades_the_ink_of_the_region_its_list_stands_in() {
    crate::test_support::fresh_layout_runtime();
    let rows: Rows<&str> = telar::__markup::markup(|rows| {
        let moved = ItemProps::props().key("move").label("Move").detail("⌘G");
        MarkupCall::call(rows, moved.build(), item)
    });
    let built = list(ListProps::props().label("Fruit").children(rows).build())
        .expect("the rows are declared");
    let region = telar::Container::new(telar::LayoutStyle::column().grow(1.0), vec![built])
        .expect("a region builds");
    let declared = telar::Color::rgba(0.9, 0.2, 0.1, 1.0);
    telar::declare(
        region.layout_node(),
        telar::Declared::default().with_color(declared),
    );
    lay_out(region.layout_node(), 240.0, 100.0);
    let tree = ComponentList::new(box_item(region));
    relayout_if_dirty();
    let ink = tree
        .commands()
        .iter()
        .find_map(|command| match command {
            telar::DrawCommand::Text { text, style, .. } if text.as_ref() == "⌘G" => {
                Some(style.color.solid_color())
            }
            _ => None,
        })
        .expect("the row drew its detail");
    assert_eq!(ink, declared.with_alpha(shared::QUIET_ALPHA));
}

/// A list choosing several chooses every row on A with the primary modifier alone held and keeps no other chord of A, so Mod+Shift+A and Mod+Alt+A reach the app's commands while the list holds focus, under either convention.
#[test]
fn a_with_more_than_the_primary_modifier_reaches_the_app_s_shortcuts_from_a_list() {
    use telar::{
        CommandScope, Commands, Key, KeyboardConvention, LayoutStyle, ModifiersState, RectStyle,
        StyledContainer, commands,
    };
    #[derive(Clone, Copy, Debug, PartialEq, Commands)]
    #[commands(name = "app")]
    enum App {
        #[command(label = "The list's own", keys("Mod+A"))]
        Alone,
        #[command(label = "With Shift", keys("Mod+Shift+A"))]
        WithShift,
        #[command(label = "With Alt", keys("Mod+Alt+A"))]
        WithAlt,
    }
    for convention in [KeyboardConvention::Mac, KeyboardConvention::Pc] {
        crate::test_support::fresh_layout_runtime();
        telar::focus::clear();
        telar::backend::set_surface_conventions(telar::SurfaceConventions {
            keyboard: convention,
            ..telar::SurfaceConventions::default()
        });
        let chosen = signal(Vec::<String>::new());
        let heard: Rc<RefCell<Vec<App>>> = Rc::default();
        let log = Rc::clone(&heard);
        let mut tree = telar::testing::scoped(|| {
            let built = list(
                ListProps::props()
                    .children(looped(signal(fruit())))
                    .selection(chosen)
                    .label("Fruit")
                    .build(),
            )
            .expect("the rows are declared");
            let app = StyledContainer::new(
                LayoutStyle::new().flex_column().width(240.0).height(300.0),
                |_| RectStyle::default(),
                vec![telar::box_item(built)],
            )
            .expect("the app's box builds")
            .commands(commands(CommandScope::Surface, move |command: App| {
                log.borrow_mut().push(command)
            }));
            lay_out(app.layout_node(), 240.0, 300.0);
            ComponentList::new(WindowRoot::new(telar::box_item(app)))
        });
        let settle = |tree: &ComponentList| {
            for _ in 0..8 {
                relayout_if_dirty();
                let _ = tree.commands();
            }
        };
        settle(&tree);
        let list_box = telar::focus::exposed()
            .into_iter()
            .find(|exposed| exposed.role == Role::ListBox)
            .expect("a list box");
        telar::focus::request(list_box.id);
        settle(&tree);
        let primary = convention.primary();

        for (more, command) in [
            (
                ModifiersState {
                    is_shift: true,
                    ..primary
                },
                App::WithShift,
            ),
            (
                ModifiersState {
                    is_alt: true,
                    ..primary
                },
                App::WithAlt,
            ),
        ] {
            heard.borrow_mut().clear();
            route(&mut tree, &key_with(Key::Char('a'), more));
            assert_eq!(
                *heard.borrow(),
                [command],
                "{convention:?}: A with {more:?} is the app's shortcut"
            );
            assert!(
                chosen.get().is_empty(),
                "{convention:?}: nothing was chosen"
            );
        }

        heard.borrow_mut().clear();
        route(&mut tree, &key_with(Key::Char('a'), primary));
        assert!(
            heard.borrow().is_empty(),
            "{convention:?}: the list took the primary modifier alone with A"
        );
        let mut every: Vec<String> = chosen.get().into_iter().collect();
        every.sort();
        assert_eq!(
            every,
            ["apple", "blueberry", "cherry"],
            "{convention:?}: every row that can be chosen is"
        );
    }
    telar::backend::set_surface_conventions(telar::SurfaceConventions::default());
}

/// Two projects, Brand refresh and Onboarding, each holding a button that archives it where `acted`.
fn projects(acted: bool) -> Rows<String> {
    telar::__markup::markup(move |rows| {
        for (key, label) in [("brand", "Brand refresh"), ("onboarding", "Onboarding")] {
            let archive = telar::Children::one(move || {
                crate::button(
                    crate::ButtonProps::props()
                        .label(format!("Archive {label}"))
                        .build(),
                )
            });
            let row = ItemProps::props()
                .key(key.to_string())
                .label(label)
                .action(match acted {
                    true => archive,
                    false => telar::Children::default(),
                })
                .build();
            MarkupCall::call(rows, row, item)?;
        }
        Ok(())
    })
}

/// A list of `rows`, called "Project" and choosing into `chosen`, laid out in the trigger that `wrap` builds around it.
struct Switcher {
    tree: Scoped<ComponentList>,
    chosen: RwSignal<Option<String>>,
}

impl Switcher {
    fn mount(
        rows: Rows<String>,
        wrap: impl FnOnce(telar::Children) -> Box<dyn LayoutItem>,
    ) -> Self {
        crate::test_support::fresh_layout_runtime();
        telar::focus::clear();
        let chosen = signal(None);
        let tree = telar::testing::scoped(|| {
            let switcher = telar::Children::one(move || {
                list(
                    ListProps::props()
                        .children(rows.clone())
                        .selection(chosen)
                        .label("Project")
                        .build(),
                )
            });
            let built = wrap(switcher);
            lay_out(built.layout_node(), 300.0, 200.0);
            ComponentList::new(built)
        });
        let switcher = Self { tree, chosen };
        switcher.settle();
        switcher
    }

    /// The list in a menu's trigger, opening a menu of one row.
    fn in_menu(rows: Rows<String>) -> Self {
        Self::mount(rows, |switcher| {
            crate::menu(
                crate::MenuProps::props()
                    .trigger(switcher)
                    .children(crate::test_support::menu_items(&["Pricing page"]))
                    .build(),
            )
            .unwrap()
        })
    }

    fn settle(&self) {
        for _ in 0..8 {
            relayout_if_dirty();
            let _ = self.tree.commands();
        }
    }

    fn read(&self) -> Vec<AccessNode> {
        telar::inspect::snapshot(&self.tree.commands())
    }

    fn node(&self, role: Role, name: &str) -> AccessNode {
        self.read()
            .into_iter()
            .find(|node| node.role == role && node.name == name)
            .unwrap_or_else(|| panic!("no {role:?} {name}"))
    }

    fn focus(&mut self) {
        let stop = telar::focus::tab_order()
            .into_iter()
            .find(|stop| matches!(stop.role, Role::Group | Role::Grid))
            .expect("the list's stop");
        telar::focus::request(stop.id);
        self.settle();
    }

    fn key(&mut self, key: NamedKey) {
        route(&mut self.tree, &named(key));
        self.settle();
    }

    /// The name of the node the list's cursor points a reader at.
    fn pointed(&self) -> Option<String> {
        let nodes = self.read();
        let at = nodes
            .iter()
            .find(|node| node.name == "Project")?
            .active_descendant?;
        nodes
            .iter()
            .find(|node| node.id == Some(at))
            .map(|node| node.name.clone())
    }
}

/// In a trigger a list is a group named by its label, of a button per row, each saying what it opens and that it is shut; no list box or option is left.
#[test]
fn a_list_in_a_menu_s_trigger_is_a_group_of_buttons_that_open_the_menu() {
    let switcher = Switcher::in_menu(projects(false));
    let nodes = switcher.read();
    assert!(
        nodes
            .iter()
            .all(|node| !matches!(node.role, Role::ListBox | Role::Option))
    );
    let group = nodes
        .iter()
        .position(|node| node.role == Role::Group && node.name == "Project")
        .expect("the group");
    let buttons: Vec<_> = nodes
        .iter()
        .filter(|node| node.parent == Some(group))
        .map(|node| (node.role.clone(), node.name.clone()))
        .collect();
    assert_eq!(
        buttons,
        [
            (Role::Button, "Brand refresh".to_string()),
            (Role::Button, "Onboarding".to_string())
        ]
    );
    for name in ["Brand refresh", "Onboarding"] {
        let button = switcher.node(Role::Button, name);
        assert_eq!(button.has_popup, Some(telar::HasPopup::Menu), "{name}");
        assert_eq!(button.expanded, Some(false), "{name}");
        assert_eq!(button.toggled, None, "{name}: a row is no toggle button");
        assert_eq!(button.current, None, "{name}: nothing is chosen yet");
    }
}

/// The group is the one Tab stop: the arrows walk its buttons, and Enter chooses the row the cursor is on, which a reader then hears as the current one, and opens the menu, which every row says is open.
#[test]
fn choosing_a_row_of_a_list_in_a_trigger_opens_the_menu_and_makes_it_current() {
    let mut switcher = Switcher::in_menu(projects(false));
    switcher.focus();
    let stops: Vec<Role> = telar::focus::tab_order()
        .into_iter()
        .map(|stop| stop.role)
        .collect();
    assert_eq!(stops, [Role::Group], "a row is no Tab stop of its own");
    assert_eq!(switcher.pointed().as_deref(), Some("Brand refresh"));
    switcher.key(NamedKey::ArrowDown);
    assert_eq!(switcher.pointed().as_deref(), Some("Onboarding"));
    switcher.key(NamedKey::Enter);
    assert_eq!(switcher.chosen.get().as_deref(), Some("onboarding"));
    let onboarding = switcher.node(Role::Button, "Onboarding");
    assert_eq!(onboarding.current, Some(telar::CurrentKind::Item));
    assert_eq!(onboarding.expanded, Some(true));
    let brand = switcher.node(Role::Button, "Brand refresh");
    assert_eq!(brand.current, None);
    assert_eq!(brand.expanded, Some(true), "every row opens the same menu");
}

/// In the trigger of a disabled collapsible a list's buttons are disabled with it, and say only whether what it holds is shown.
#[test]
fn a_row_of_a_list_in_a_disabled_collapsible_s_trigger_is_disabled() {
    let switcher = Switcher::mount(projects(false), |switcher| {
        crate::collapsible(
            crate::CollapsibleProps::props()
                .trigger(switcher)
                .disabled(true)
                .children(crate::test_support::text_body("Pages"))
                .build(),
        )
        .unwrap()
    });
    let said = switcher.node(Role::Button, "Brand refresh");
    assert!(!said.enabled);
    assert_eq!(said.has_popup, None);
    assert_eq!(said.expanded, Some(false));
}

/// In a collapsible's trigger each row draws the disclosure chevron at its end, as a menu's trigger has each draw the caret, all pointing down while what it shows is shut.
#[test]
fn each_row_of_a_list_in_a_collapsible_s_trigger_draws_the_disclosure_chevron() {
    let down = {
        crate::test_support::fresh_layout_runtime();
        let tree = telar::testing::scoped(|| {
            let mark =
                crate::mark(crate::MarkProps::props().name(Mark::ChevronDown).build()).unwrap();
            lay_out(mark.layout_node(), 100.0, 100.0);
            ComponentList::new(mark)
        });
        paths(&tree)
    };
    let switcher = Switcher::mount(projects(false), |switcher| {
        crate::collapsible(
            crate::CollapsibleProps::props()
                .trigger(switcher)
                .children(crate::test_support::text_body("Pages"))
                .build(),
        )
        .unwrap()
    });
    assert_eq!(paths(&switcher.tree), [down.clone(), down].concat());
}

/// The paths `tree` draws: the marks among what it shows.
fn paths(tree: &ComponentList) -> Vec<std::sync::Arc<telar::PathData>> {
    tree.commands()
        .iter()
        .filter_map(|command| match command {
            telar::DrawCommand::Path { data, .. } => Some(data.clone()),
            _ => None,
        })
        .collect()
}

/// A row holding an action makes a list in a trigger a grid as anywhere: the cell its item names says what it opens and whether that is open, Enter there choosing the row and opening it, and the row says it is chosen.
#[test]
fn a_list_in_a_trigger_whose_rows_hold_an_action_is_a_grid_whose_cells_open_the_menu() {
    let mut switcher = Switcher::in_menu(projects(true));
    let nodes = switcher.read();
    assert!(
        nodes
            .iter()
            .all(|node| node.role != Role::Button || node.name.starts_with("Archive"))
    );
    let named = switcher.node(Role::GridCell, "Brand refresh");
    assert_eq!(named.has_popup, Some(telar::HasPopup::Menu));
    assert_eq!(named.expanded, Some(false));
    switcher.focus();
    assert_eq!(switcher.pointed().as_deref(), Some("Brand refresh"));
    switcher.key(NamedKey::Enter);
    assert_eq!(switcher.chosen.get().as_deref(), Some("brand"));
    assert_eq!(
        switcher.node(Role::GridCell, "Brand refresh").expanded,
        Some(true)
    );
    assert_eq!(
        switcher.node(Role::Row, "Brand refresh").toggled,
        Some(telar::Toggled::On)
    );
}

/// What building a list of `rows` bound to `selection` in a menu's trigger is refused with.
fn refused_in_a_trigger(rows: Rows<String>, selection: Selection<String>) -> String {
    crate::test_support::fresh_layout_runtime();
    let refused = Rc::new(RefCell::new(None));
    let kept = Rc::clone(&refused);
    let _tree = telar::testing::scoped(|| {
        let switcher = telar::Children::one(move || {
            let built = list(
                ListProps::props()
                    .children(rows.clone())
                    .selection(selection)
                    .label("Project")
                    .build(),
            );
            if let Err(LayoutError::Engine(why)) = &built {
                *kept.borrow_mut() = Some(why.clone());
            }
            built
        });
        crate::menu(
            crate::MenuProps::props()
                .trigger(switcher)
                .children(crate::test_support::menu_items(&["Pricing page"]))
                .build(),
        )
        .is_err()
    });
    refused.take().expect("the list was refused")
}

/// In a trigger a list chooses one row at a time, the one a reader hears as current, so one bound to several is refused as it builds.
#[test]
fn a_list_choosing_several_is_refused_in_a_trigger() {
    let why = refused_in_a_trigger(projects(false), Selection::from(signal(Vec::new())));
    assert!(why.contains("chooses one row at a time"), "{why}");
}

/// A row of a list in a trigger opens what the trigger opens, so one that goes somewhere is refused where it is written.
#[test]
fn a_row_going_somewhere_is_refused_in_a_trigger() {
    let linked: Rows<String> = telar::__markup::markup(|rows| {
        let row = ItemProps::props()
            .key("docs".to_string())
            .label("Docs")
            .to(crate::test_support::docs())
            .build();
        MarkupCall::call(rows, row, item)
    });
    let why = refused_in_a_trigger(linked, Selection::from(signal(None)));
    assert!(why.contains("the row \"Docs\" takes `to:`"), "{why}");
}

/// The rows `source` reads, each holding a button that removes it from `source`, but Cherry, which holds none.
fn removable(source: RwSignal<Vec<Declared>>) -> Rows<String> {
    telar::__markup::markup(move |rows| {
        MarkupEach::each(
            rows,
            move || source.get(),
            |(key, _, _)| key.clone(),
            move |rows, declared| {
                let (key, label, disabled) = declared.peek();
                let remove = (key != "cherry").then(|| {
                    let name = format!("Remove {label}");
                    telar::Children::one(move || {
                        let key = key.clone();
                        crate::button(
                            crate::ButtonProps::props()
                                .label(name.clone())
                                .on_press(move |_| {
                                    source.update(|rows| rows.retain(|(kept, _, _)| *kept != key))
                                })
                                .build(),
                        )
                    })
                });
                let row = ItemProps::props()
                    .label(label)
                    .disabled(disabled)
                    .action(remove.unwrap_or_default())
                    .build();
                MarkupCall::call(rows, row, item)
            },
            0.0,
        )
    })
}

fn acting() -> Mounted {
    Mounted::declared(fruit(), 300.0, Selection::from(signal(None)), removable).focus()
}

/// A cell of a grid as a reader finds it: its role, its name, and the role and name of each node it holds.
type ReadCell = (Role, String, Vec<(Role, String)>);

/// What each row of the grid holds, as a reader steps into it: its name and its cells.
fn cells(nodes: &[AccessNode]) -> Vec<(String, Vec<ReadCell>)> {
    let held = |at: usize| {
        nodes
            .iter()
            .enumerate()
            .filter(move |(_, node)| node.parent == Some(at))
    };
    let grid = nodes
        .iter()
        .position(|node| node.role == Role::Grid)
        .expect("a grid");
    held(grid)
        .map(|(row, node)| {
            assert_eq!(node.role, Role::Row, "a grid holds rows");
            let cells = held(row)
                .map(|(cell, node)| {
                    let inside = held(cell)
                        .map(|(_, node)| (node.role.clone(), node.name.clone()))
                        .collect();
                    (node.role.clone(), node.name.clone(), inside)
                })
                .collect();
            (node.name.clone(), cells)
        })
        .collect()
}

/// A list a row of which holds an action is a grid: each row a row of the cell its item names and the cell holding its action, no option left inside.
#[test]
fn a_list_holding_an_action_is_a_grid_of_a_cell_and_an_action_per_row() {
    let mounted = acting();
    let nodes = mounted.read();
    assert!(nodes.iter().all(|node| node.role != Role::Option));
    assert!(
        nodes
            .iter()
            .any(|node| node.role == Role::Grid && node.name == "Fruit")
    );
    let named = |name: &str| (Role::GridCell, name.to_string(), Vec::new());
    let action = |name: &str| {
        (
            Role::GridCell,
            name.to_string(),
            vec![(Role::Button, name.to_string())],
        )
    };
    assert_eq!(
        cells(&nodes),
        [
            ("Apple".into(), vec![named("Apple"), action("Remove Apple")]),
            (
                "Banana".into(),
                vec![named("Banana"), action("Remove Banana")]
            ),
            (
                "Blueberry".into(),
                vec![named("Blueberry"), action("Remove Blueberry")]
            ),
            ("Cherry".into(), vec![named("Cherry")]),
        ]
    );
    let row = nodes
        .iter()
        .find(|node| node.role == Role::Row && node.name == "Blueberry")
        .expect("a row");
    let place = row
        .position
        .map(|p| (p.position.get(), p.size.unwrap().get()));
    assert_eq!(place, Some((3, 4)));
}

/// The grid is the one Tab stop: the arrows walk a row's cells and its rows, the cursor resting on an action's control, which Enter presses without choosing its row; a row with no action keeps the cursor on its own cell.
#[test]
fn the_arrows_reach_a_row_s_action_and_enter_presses_it_without_choosing_the_row() {
    let mut mounted = acting();
    let grid = mounted.list().id;
    let stops: Vec<Role> = telar::focus::tab_order()
        .into_iter()
        .map(|stop| stop.role)
        .collect();
    assert_eq!(stops, [Role::Grid], "an action is no Tab stop of its own");
    assert_eq!(mounted.pointed().as_deref(), Some("Apple"));
    mounted.key(NamedKey::ArrowRight);
    assert_eq!(mounted.pointed().as_deref(), Some("Remove Apple"));
    mounted.key(NamedKey::ArrowDown);
    assert_eq!(
        mounted.pointed().as_deref(),
        Some("Remove Banana"),
        "a disabled row's action is reached"
    );
    mounted.key(NamedKey::ArrowDown);
    assert_eq!(mounted.pointed().as_deref(), Some("Remove Blueberry"));
    mounted.key(NamedKey::Enter);
    assert_eq!(mounted.rows.get().len(), 3, "Enter pressed the action");
    assert!(mounted.chosen().is_empty());
    assert!(mounted.heard.borrow().is_empty());
    assert_eq!(telar::focus::current(), Some(grid));
    assert_eq!(
        mounted.pointed().as_deref(),
        Some("Cherry"),
        "the cursor goes on to the next row, which holds no action"
    );
    mounted.key(NamedKey::ArrowRight);
    assert_eq!(
        mounted.pointed().as_deref(),
        Some("Apple"),
        "a row ends at its own cell"
    );
    mounted.key(NamedKey::ArrowLeft);
    assert_eq!(mounted.pointed().as_deref(), Some("Cherry"));
    mounted.key(NamedKey::Space);
    assert_eq!(mounted.chosen(), ["cherry"]);
    assert_eq!(*mounted.heard.borrow(), [vec!["cherry".to_string()]]);
}

/// A press on an action, from a pointer or a reader, does what its control does and chooses nothing.
#[test]
fn pressing_an_action_chooses_nothing() {
    let mut mounted = acting();
    let remove = mounted
        .read()
        .into_iter()
        .find(|node| node.role == Role::Button && node.name == "Remove Apple")
        .expect("Apple's action");
    let (x, y) = telar::testing::center(remove.rect);
    mounted.send(telar::testing::press(x, y));
    mounted.send(telar::testing::release(x, y));
    assert!(
        mounted.rows.get().iter().all(|(key, _, _)| key != "apple"),
        "the press removed Apple"
    );
    assert!(mounted.chosen().is_empty());
    assert!(mounted.heard.borrow().is_empty());
}

/// One control of a row's action, as the tests set it there.
#[derive(Clone, Copy)]
enum Control {
    Button(&'static str),
    Unavailable(&'static str),
    Icon(&'static str),
    Switch(&'static str),
    Checkbox(&'static str),
    Link(&'static str),
    Filter(&'static str),
    Field(&'static str),
    Slider(&'static str),
}

impl Control {
    fn build(self) -> Result<Box<dyn LayoutItem>, LayoutError> {
        match self {
            Self::Button(name) => crate::button(crate::ButtonProps::props().label(name).build()),
            Self::Unavailable(name) => crate::button(
                crate::ButtonProps::props()
                    .label(name)
                    .disabled(true)
                    .build(),
            ),
            Self::Icon(name) => crate::button(
                crate::ButtonProps::props()
                    .label(name)
                    .icon(Mark::Close)
                    .build(),
            ),
            Self::Switch(name) => crate::switch(
                crate::SwitchProps::props()
                    .label(name)
                    .label_hidden(true)
                    .build(),
            ),
            Self::Checkbox(name) => crate::checkbox(
                crate::CheckboxProps::props()
                    .label(name)
                    .label_hidden(true)
                    .build(),
            ),
            Self::Filter(name) => crate::tag(
                crate::TagProps::props()
                    .label(name)
                    .selected(signal(false))
                    .build(),
            ),
            Self::Link(name) => crate::link(
                crate::LinkProps::props()
                    .label(name)
                    .to(crate::test_support::docs())
                    .build(),
            ),
            Self::Field(name) => crate::text_input(
                crate::TextInputProps::props()
                    .label(name)
                    .label_hidden(true)
                    .value(signal("Draft".to_string()))
                    .build(),
            ),
            Self::Slider(name) => crate::slider(
                crate::SliderProps::props()
                    .label(name)
                    .label_hidden(true)
                    .value(signal(0.5))
                    .build(),
            ),
        }
    }
}

/// A row of a shelf: its key, what it says, whether it is disabled, and the controls of its action, side by side.
type Shelved = (&'static str, &'static str, bool, &'static [Control]);

const SHELF: &[Shelved] = &[
    (
        "brushes",
        "Brushes",
        false,
        &[
            Control::Switch("Sync Brushes"),
            Control::Button("Remove Brushes"),
        ],
    ),
    (
        "fonts",
        "Fonts",
        true,
        &[
            Control::Checkbox("Pin Fonts"),
            Control::Unavailable("Remove Fonts"),
        ],
    ),
    (
        "icons",
        "Icons",
        false,
        &[Control::Link("Open Icons"), Control::Icon("Remove Icons")],
    ),
];

/// The rows of `shelf`, each item holding its action's controls straight in its `action` slot.
fn shelf(shelf: &'static [Shelved]) -> Rows<String> {
    telar::__markup::markup(move |rows| {
        for &(key, label, disabled, controls) in shelf {
            let action = telar::Children::new(move || {
                controls.iter().map(|control| control.build()).collect()
            });
            let row = ItemProps::props()
                .key(key.to_string())
                .label(label)
                .disabled(disabled)
                .action(action)
                .build();
            MarkupCall::call(rows, row, item)?;
        }
        Ok(())
    })
}

fn shelved(_: RwSignal<Vec<Declared>>) -> Rows<String> {
    shelf(SHELF)
}

fn on_the_shelf() -> Mounted {
    Mounted::declared(Vec::new(), 300.0, Selection::from(signal(None)), shelved).focus()
}

/// What each row of the grid holds, as [`cells`] reads it, a link's role said without where it goes.
fn cells_heard(nodes: &[AccessNode]) -> Vec<(String, Vec<ReadCell>)> {
    let plain = |role: Role| match role {
        Role::Link(_) => Role::Link(telar::Link::default()),
        role => role,
    };
    cells(nodes)
        .into_iter()
        .map(|(row, held)| {
            let held = held
                .into_iter()
                .map(|(role, name, inside)| {
                    let inside = inside
                        .into_iter()
                        .map(|(role, name)| (plain(role), name))
                        .collect();
                    (role, name, inside)
                })
                .collect();
            (row, held)
        })
        .collect()
}

/// Each control of an action is a cell of its own, named by the control, the switch, the checkbox and the link as much as a button, and none is a Tab stop beside the grid.
#[test]
fn each_control_of_an_action_is_a_cell_of_its_own_and_no_tab_stop() {
    let mounted = on_the_shelf();
    let stops: Vec<Role> = telar::focus::tab_order()
        .into_iter()
        .map(|stop| stop.role)
        .collect();
    assert_eq!(stops, [Role::Grid], "no control of an action is a Tab stop");
    let named = |name: &str| (Role::GridCell, name.to_string(), Vec::new());
    let cell = |role: Role, name: &str| {
        (
            Role::GridCell,
            name.to_string(),
            vec![(role, name.to_string())],
        )
    };
    assert_eq!(
        cells_heard(&mounted.read()),
        [
            (
                "Brushes".to_string(),
                vec![
                    named("Brushes"),
                    cell(Role::Switch, "Sync Brushes"),
                    cell(Role::Button, "Remove Brushes"),
                ]
            ),
            (
                "Fonts".to_string(),
                vec![
                    named("Fonts"),
                    cell(Role::CheckBox, "Pin Fonts"),
                    cell(Role::Button, "Remove Fonts"),
                ]
            ),
            (
                "Icons".to_string(),
                vec![
                    named("Icons"),
                    cell(Role::Link(telar::Link::default()), "Open Icons"),
                    cell(Role::Button, "Remove Icons"),
                ]
            ),
        ]
    );
}

/// The arrows reach each control of an action, past a disabled one: across a row and on into the next, up and down in the same column, to the nearest control a row has there; Home and End reach a row's first and last cell, and with Ctrl the first and the last row's.
#[test]
fn the_arrows_reach_each_control_of_an_action() {
    let mut mounted = on_the_shelf();
    assert_eq!(mounted.pointed().as_deref(), Some("Brushes"));
    mounted.key(NamedKey::ArrowRight);
    assert_eq!(mounted.pointed().as_deref(), Some("Sync Brushes"));
    mounted.key(NamedKey::ArrowRight);
    assert_eq!(mounted.pointed().as_deref(), Some("Remove Brushes"));
    mounted.key(NamedKey::ArrowDown);
    assert_eq!(
        mounted.pointed().as_deref(),
        Some("Pin Fonts"),
        "a disabled control is passed over for the nearest one before it"
    );
    mounted.key(NamedKey::ArrowDown);
    assert_eq!(mounted.pointed().as_deref(), Some("Open Icons"));
    mounted.key(NamedKey::End);
    assert_eq!(mounted.pointed().as_deref(), Some("Remove Icons"));
    mounted.key(NamedKey::ArrowRight);
    assert_eq!(
        mounted.pointed().as_deref(),
        Some("Brushes"),
        "the last cell goes on round to the first row"
    );
    mounted.key(NamedKey::ArrowLeft);
    assert_eq!(mounted.pointed().as_deref(), Some("Remove Icons"));
    mounted.key(NamedKey::Home);
    assert_eq!(mounted.pointed().as_deref(), Some("Icons"));
    mounted.send(key_with(
        Key::Named(NamedKey::Home),
        telar::ModifiersState {
            is_ctrl: true,
            ..Default::default()
        },
    ));
    assert_eq!(mounted.pointed().as_deref(), Some("Brushes"));
    mounted.send(key_with(
        Key::Named(NamedKey::End),
        telar::ModifiersState {
            is_ctrl: true,
            ..Default::default()
        },
    ));
    assert_eq!(mounted.pointed().as_deref(), Some("Remove Icons"));
}

/// A disabled row's content is passed over, its cell heard disabled and the row not, while the cursor stops on the controls of its action that are not disabled, which Enter and Space work.
#[test]
fn a_disabled_row_s_action_is_reached_and_its_content_is_not() {
    let mut mounted = on_the_shelf();
    let nodes = mounted.read();
    let fonts = |role: Role| {
        nodes
            .iter()
            .find(|node| node.role == role && node.name == "Fonts")
            .unwrap_or_else(|| panic!("Fonts' {role:?}"))
            .clone()
    };
    assert!(!fonts(Role::GridCell).enabled);
    assert!(
        fonts(Role::Row).enabled,
        "the row leaves its action as it is"
    );
    mounted.key(NamedKey::ArrowDown);
    assert_eq!(
        mounted.pointed().as_deref(),
        Some("Icons"),
        "the content of a disabled row is passed over"
    );
    mounted.key(NamedKey::ArrowLeft);
    assert_eq!(
        mounted.pointed().as_deref(),
        Some("Pin Fonts"),
        "back from a row's first cell lands on the last the row before has"
    );
    mounted.key(NamedKey::Home);
    assert_eq!(mounted.pointed().as_deref(), Some("Pin Fonts"));
    mounted.key(NamedKey::Space);
    let pin = mounted
        .read()
        .into_iter()
        .find(|node| node.role == Role::CheckBox && node.name == "Pin Fonts")
        .expect("Fonts' checkbox");
    assert_eq!(pin.toggled, Some(telar::Toggled::On), "Space ticked it");
    assert!(mounted.chosen().is_empty());
}

/// A reader moving to a control of an action, as a desktop reader's own navigation does, puts the grid's cursor on its cell and the keyboard on the grid; the arrows carry on from there.
#[test]
fn a_reader_reaching_an_action_s_control_moves_the_grid_s_cursor_there() {
    let mut mounted = on_the_shelf();
    let grid = mounted.list().id;
    let remove = mounted
        .read()
        .into_iter()
        .find(|node| node.role == Role::Button && node.name == "Remove Icons")
        .and_then(|node| node.id)
        .expect("Icons' remove button");
    telar::focus::perform(remove.id, telar::focus::AccessAction::Focus);
    mounted.settle();
    assert_eq!(telar::focus::current(), Some(grid));
    assert_eq!(mounted.pointed().as_deref(), Some("Remove Icons"));
    mounted.key(NamedKey::ArrowLeft);
    assert_eq!(mounted.pointed().as_deref(), Some("Open Icons"));
}

/// A hint around a control of an action shows while the grid's cursor rests on it, as it shows for a focused control, and goes once the cursor moves on.
#[test]
fn an_action_s_hint_shows_while_the_grid_s_cursor_rests_on_it() {
    let mut mounted = on_the_shelf();
    let shows = |mounted: &Mounted| {
        mounted.settle();
        crate::test_support::find_text(&mounted.tree.commands(), "Remove Icons")
    };
    assert!(!shows(&mounted));
    mounted.send(key_with(
        Key::Named(NamedKey::End),
        telar::ModifiersState {
            is_ctrl: true,
            ..Default::default()
        },
    ));
    assert_eq!(mounted.pointed().as_deref(), Some("Remove Icons"));
    assert!(shows(&mounted), "the cursor resting on it shows the hint");
    mounted.key(NamedKey::ArrowLeft);
    assert!(!shows(&mounted), "the cursor moving on hides it");
}

/// Why a list whose row's action holds what `action` builds is refused as the row builds.
fn refused_in_an_action(action: telar::Children) -> String {
    let rows: Rows<String> = telar::__markup::markup(move |rows| {
        let row = ItemProps::props()
            .key("brushes".to_string())
            .label("Brushes")
            .action(action)
            .build();
        MarkupCall::call(rows, row, item)
    });
    let refused = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        crate::test_support::fresh_layout_runtime();
        let _tree = telar::testing::scoped(|| {
            let built = list(ListProps::props().children(rows).label("Kit").build());
            built.map(|built| {
                lay_out(built.layout_node(), 240.0, 200.0);
                relayout_if_dirty();
            })
        });
    }));
    match refused {
        Err(panic) => panic.downcast_ref::<String>().cloned().unwrap_or_default(),
        Ok(()) => String::new(),
    }
}

/// Why a list whose row's action holds `held` in one box is refused as the row builds.
fn refused_in_one_box(held: [Control; 2]) -> String {
    refused_in_an_action(telar::Children::one(move || {
        let held = held
            .iter()
            .map(|control| control.build())
            .collect::<Result<Vec<_>, _>>()?;
        Ok(box_item(Container::new(LayoutStyle::row(), held)?))
    }))
}

/// Two controls written in one box of an action are refused as the row builds, as is a control the grid presses beside one that keeps the keyboard, the error naming the fix: each control is a cell of its own.
#[test]
fn two_controls_in_one_box_of_an_action_are_refused() {
    let fix = "write each control straight in the `action` slot";
    let two = refused_in_one_box([
        Control::Button("Edit Brushes"),
        Control::Button("Remove Brushes"),
    ]);
    assert!(two.contains(fix), "{two}");
    let mixed = refused_in_one_box([
        Control::Field("Rename Brushes"),
        Control::Button("Remove Brushes"),
    ]);
    assert!(
        mixed.contains("one that keeps the keyboard") && mixed.contains(fix),
        "{mixed}"
    );
}

/// A calendar written in a row's action is refused as the row builds, with an error of its own saying it does not fit in a row and naming what does.
#[test]
fn a_calendar_in_an_action_is_refused_as_not_fitting_in_a_row() {
    let refused = refused_in_an_action(telar::Children::one(|| {
        crate::date_picker(crate::DatePickerProps::props().label("Due Brushes").build())
    }));
    assert!(
        refused.contains("does not fit in a row") && refused.contains("`date_input`"),
        "{refused}"
    );
}

const DESK: &[Shelved] = &[
    (
        "brushes",
        "Brushes",
        false,
        &[
            Control::Field("Rename Brushes"),
            Control::Button("Remove Brushes"),
        ],
    ),
    ("fonts", "Fonts", false, &[Control::Slider("Size Fonts")]),
];

fn desked(_: RwSignal<Vec<Declared>>) -> Rows<String> {
    shelf(DESK)
}

fn at_the_desk() -> Mounted {
    Mounted::declared(Vec::new(), 300.0, Selection::from(signal(None)), desked).focus()
}

impl Mounted {
    /// The control named `name` a reader finds, of `role`.
    fn control(&self, role: Role, name: &str) -> AccessNode {
        self.read()
            .into_iter()
            .find(|node| node.role == role && node.name == name)
            .unwrap_or_else(|| panic!("a {role:?} named `{name}`"))
    }

    /// The name of the control holding the keyboard, as a reader hears it.
    fn focused(&self) -> Option<String> {
        self.read()
            .into_iter()
            .find(|node| node.focused)
            .map(|node| node.name)
    }
}

/// A control that keeps the keyboard of its own, a field or a slider, is a cell of its own too and no Tab stop: the cursor resting on its cell points a reader at it, Enter or F2 hand it the keyboard, the grid's keys going to it then, and Escape hands the keyboard back to the grid with the cursor on that cell.
#[test]
fn a_control_that_keeps_the_keyboard_is_a_cell_the_grid_enters() {
    let mut mounted = at_the_desk();
    let stops: Vec<Role> = telar::focus::tab_order()
        .into_iter()
        .map(|stop| stop.role)
        .collect();
    assert_eq!(stops, [Role::Grid], "neither is a Tab stop beside the grid");
    mounted.key(NamedKey::ArrowRight);
    assert_eq!(mounted.pointed().as_deref(), Some("Rename Brushes"));
    assert_eq!(mounted.focused().as_deref(), Some("Fruit"));
    mounted.key(NamedKey::Enter);
    assert_eq!(
        mounted.focused().as_deref(),
        Some("Rename Brushes"),
        "Enter hands the field the keyboard"
    );
    assert!(mounted.chosen().is_empty(), "and chooses no row");
    mounted.key(NamedKey::Escape);
    assert_eq!(mounted.focused().as_deref(), Some("Fruit"));
    assert_eq!(mounted.pointed().as_deref(), Some("Rename Brushes"));
    mounted.key(NamedKey::ArrowDown);
    assert_eq!(mounted.pointed().as_deref(), Some("Size Fonts"));
    mounted.key(NamedKey::F2);
    assert_eq!(mounted.focused().as_deref(), Some("Size Fonts"));
    let before = mounted.control(Role::Slider, "Size Fonts").value;
    mounted.key(NamedKey::ArrowRight);
    assert_ne!(
        mounted.control(Role::Slider, "Size Fonts").value,
        before,
        "inside, the arrows step the slider"
    );
    mounted.key(NamedKey::Escape);
    assert_eq!(mounted.focused().as_deref(), Some("Fruit"));
    assert_eq!(mounted.pointed().as_deref(), Some("Size Fonts"));
}

impl Mounted {
    /// Where the keyboard's ring is drawn now, and the corners of each.
    fn rings(&self) -> Vec<(telar::Rect, telar::BorderRadius)> {
        self.settle();
        let band = crate::shared::focus_ring().band;
        let mut rings = Vec::new();
        telar::backend::for_each_with_matrix(&self.tree.commands(), |command, matrix| {
            if let telar::DrawCommand::Rect { rect, style, .. } = command
                && style
                    .border
                    .is_some_and(|border| border.paint.solid_color() == band)
            {
                rings.push((
                    telar::backend::transform_clip_rect(matrix, *rect),
                    style.radius,
                ));
            }
        });
        rings
    }
}

/// The cursor resting on a cell of an action is drawn by the control the cell presses or enters, as that control's own focus ring: the ring a field wears while it holds the keyboard, and round a button rather than round the cell holding it.
#[test]
fn the_cursor_on_an_action_cell_is_the_control_s_own_focus_ring() {
    let mut mounted = at_the_desk();
    mounted.key(NamedKey::ArrowRight);
    assert_eq!(mounted.pointed().as_deref(), Some("Rename Brushes"));
    let on_the_cell = mounted.rings();
    mounted.key(NamedKey::Enter);
    assert_eq!(mounted.focused().as_deref(), Some("Rename Brushes"));
    let in_the_field = mounted.rings();
    assert!(!in_the_field.is_empty(), "the field wears its focus ring");
    assert_eq!(on_the_cell, in_the_field);

    mounted.key(NamedKey::Escape);
    mounted.key(NamedKey::ArrowRight);
    assert_eq!(mounted.pointed().as_deref(), Some("Remove Brushes"));
    mounted.settle();
    let button = mounted.control(Role::Button, "Remove Brushes").rect;
    let row = mounted.control(Role::Row, "Brushes").rect;
    assert!(
        row.height > button.height,
        "the row stands taller than the button"
    );
    let cell = telar::Rect::new(button.x, row.y, button.width, row.height);
    assert!(crate::test_support::ringed_around(&mounted.tree, button));
    assert!(!crate::test_support::ringed_around(&mounted.tree, cell));
}

/// Inside an entered cell its controls are Tab stops in place: Tab goes on past them, out of the grid, and Shift+Tab back to the grid, whose cursor stays on the cell.
#[test]
fn tab_walks_out_of_an_entered_cell_and_shift_tab_comes_back_to_the_grid() {
    let mut mounted = at_the_desk();
    mounted.key(NamedKey::ArrowRight);
    mounted.key(NamedKey::Enter);
    let stops: Vec<Role> = telar::focus::tab_order()
        .into_iter()
        .map(|stop| stop.role)
        .collect();
    assert_eq!(stops, [Role::Grid, Role::TextInput]);
    telar::focus::focus_previous();
    mounted.settle();
    assert_eq!(mounted.focused().as_deref(), Some("Fruit"));
    assert_eq!(mounted.pointed().as_deref(), Some("Rename Brushes"));
}

/// The keyboard arriving inside a cell by a press on its control or by a reader moving to it enters the cell, putting the grid's cursor on it, so Escape comes back there.
#[test]
fn a_press_or_a_reader_inside_a_cell_enters_it() {
    let mut mounted = at_the_desk();
    let field = mounted.control(Role::TextInput, "Rename Brushes");
    let (x, y) = telar::testing::center(field.rect);
    mounted.send(telar::testing::press(x, y));
    mounted.send(telar::testing::release(x, y));
    assert_eq!(mounted.focused().as_deref(), Some("Rename Brushes"));
    mounted.key(NamedKey::Escape);
    assert_eq!(mounted.pointed().as_deref(), Some("Rename Brushes"));
    let slider = mounted
        .control(Role::Slider, "Size Fonts")
        .id
        .expect("the slider's id");
    telar::focus::perform(slider.id, telar::focus::AccessAction::Focus);
    mounted.settle();
    assert_eq!(mounted.focused().as_deref(), Some("Size Fonts"));
    mounted.key(NamedKey::Escape);
    assert_eq!(mounted.focused().as_deref(), Some("Fruit"));
    assert_eq!(mounted.pointed().as_deref(), Some("Size Fonts"));
}

/// The rows `source` reads, each holding a field naming it.
fn renamed(source: RwSignal<Vec<Declared>>) -> Rows<String> {
    telar::__markup::markup(move |rows| {
        MarkupEach::each(
            rows,
            move || source.get(),
            |(key, _, _)| key.clone(),
            move |rows, declared| {
                let label = declared.peek().1;
                let name = format!("Rename {label}");
                let field = telar::Children::one(move || {
                    crate::text_input(
                        crate::TextInputProps::props()
                            .label(name.clone())
                            .label_hidden(true)
                            .build(),
                    )
                });
                let row = ItemProps::props().label(label).action(field).build();
                MarkupCall::call(rows, row, item)
            },
            0.0,
        )
    })
}

/// A row taken away while its cell holds the keyboard leaves the keyboard with the grid, its cursor on the row that took the removed one's place.
#[test]
fn a_row_taken_away_while_its_cell_is_entered_leaves_the_keyboard_with_the_grid() {
    let mut mounted =
        Mounted::declared(fruit(), 300.0, Selection::from(signal(None)), renamed).focus();
    mounted.key(NamedKey::ArrowRight);
    mounted.key(NamedKey::Enter);
    assert_eq!(mounted.focused().as_deref(), Some("Rename Apple"));
    mounted
        .rows
        .update(|rows| rows.retain(|(key, _, _)| key != "apple"));
    mounted.settle();
    assert_eq!(mounted.focused().as_deref(), Some("Fruit"));
    assert!(mounted.pointed().is_some_and(|name| name != "Rename Apple"));
}

/// How a control builds, alone.
type Builds = fn() -> Result<Box<dyn LayoutItem>, LayoutError>;

/// Each control of the catalog that keeps the keyboard, by the name it is known by here and how it builds.
fn keeping_the_keyboard() -> Vec<(&'static str, Builds)> {
    vec![
        ("text input", || Control::Field("Rename").build()),
        ("slider", || Control::Slider("Size").build()),
        ("number input", || {
            crate::number_input(crate::NumberInputProps::props().label("Count").build())
        }),
        ("select", || {
            crate::select(
                crate::SelectProps::<i32>::props()
                    .label("Choice")
                    .label_hidden(true)
                    .children(crate::test_support::options([(0, "Zero")]))
                    .build(),
            )
        }),
        ("combobox", || {
            crate::combobox(
                crate::ComboboxProps::<i32>::props()
                    .label("Zero")
                    .children(crate::test_support::options([(0, "Zero")]))
                    .build(),
            )
        }),
        ("radio group", || {
            crate::radio_group(
                crate::RadioGroupProps::props()
                    .label("Size")
                    .value(signal(Some(1)))
                    .children(telar::Children::new(|| {
                        Ok(vec![
                            crate::radio(
                                crate::RadioProps::props().value(0).label("Small").build(),
                            )?,
                            crate::radio(
                                crate::RadioProps::props().value(1).label("Large").build(),
                            )?,
                        ])
                    }))
                    .build(),
            )
        }),
        ("toggle group", || {
            crate::toggle_group(
                crate::ToggleGroupProps::props()
                    .label("Align")
                    .value(signal(None::<i32>))
                    .children(telar::Children::new(|| {
                        Ok(vec![
                            crate::toggle_item(
                                crate::ToggleItemProps::props()
                                    .value(0)
                                    .label("Left")
                                    .build(),
                            )?,
                            crate::toggle_item(
                                crate::ToggleItemProps::props()
                                    .value(1)
                                    .label("Right")
                                    .build(),
                            )?,
                        ])
                    }))
                    .build(),
            )
        }),
        ("date input", || {
            crate::date_input(crate::DateInputProps::props().label("Due").build())
        }),
        ("time input", || {
            crate::time_input(crate::TimeInputProps::props().label("At").build())
        }),
        ("code input", || {
            crate::code_input(crate::CodeInputProps::props().label("Code").build())
        }),
        ("color picker", || {
            crate::color_picker(crate::ColorPickerProps::props().label("Paint").build())
        }),
        ("color input", || {
            crate::color_input(crate::ColorInputProps::props().label("Tint").build())
        }),
    ]
}

/// Every control of the catalog that keeps the keyboard is, in a row's action, a cell of its own and no Tab stop, which Enter enters and Escape leaves, the keyboard back with the grid.
#[test]
fn every_control_that_keeps_the_keyboard_is_entered_and_left_from_the_grid() {
    let mut wrong = Vec::new();
    for (name, build) in keeping_the_keyboard() {
        let rows: Rows<String> = telar::__markup::markup(move |rows| {
            let row = ItemProps::props()
                .key("brushes".to_string())
                .label("Brushes")
                .action(telar::Children::one(build))
                .build();
            MarkupCall::call(rows, row, item)
        });
        crate::test_support::fresh_layout_runtime();
        telar::focus::clear();
        let tree = telar::testing::scoped(|| {
            let built = list(ListProps::props().children(rows).label("Kit").build())
                .expect("the rows are declared");
            lay_out(built.layout_node(), 400.0, 200.0);
            ComponentList::new(built)
        });
        let mut mounted = Mounted {
            tree,
            rows: signal(Vec::new()),
            selection: Selection::from(signal(None)),
            heard: Rc::default(),
        }
        .focus();
        let stops: Vec<Role> = telar::focus::tab_order()
            .into_iter()
            .map(|stop| stop.role)
            .collect();
        mounted.key(NamedKey::ArrowRight);
        let pointed = mounted.pointed();
        mounted.key(NamedKey::Enter);
        let entered = mounted.focused();
        mounted.key(NamedKey::Escape);
        let left = mounted.focused();
        let back = mounted.pointed();
        if stops != [Role::Grid]
            || pointed
                .as_deref()
                .is_none_or(|pointed| pointed == "Brushes")
            || entered.as_deref().is_none_or(|entered| entered == "Kit")
            || left.as_deref() != Some("Kit")
            || back != pointed
        {
            wrong.push(format!(
                "{name}: stops {stops:?}, pointed {pointed:?}, entered {entered:?}, left to {left:?} pointing {back:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A grid of rows under headings hears each group as a group of its rows named by its heading, the rows inside it keeping their places among all the grid's.
#[test]
fn a_grid_s_groups_are_groups_of_rows_named_by_their_headings() {
    let grouped: Rows<String> = telar::__markup::markup(|rows| {
        for (heading, shelved) in [("Brushes", &SHELF[..1]), ("Type", &SHELF[1..])] {
            let group = crate::GroupProps::props()
                .label(heading)
                .children(shelf(shelved))
                .build();
            MarkupCall::call(rows, group, crate::group)?;
        }
        Ok(())
    });
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let tree = telar::testing::scoped(|| {
        let built = list(ListProps::props().children(grouped).label("Kit").build())
            .expect("the rows are declared");
        lay_out(built.layout_node(), 240.0, 300.0);
        ComponentList::new(built)
    });
    let mounted = Mounted {
        tree,
        rows: signal(Vec::new()),
        selection: Selection::from(signal(None)),
        heard: Rc::default(),
    };
    mounted.settle();
    let nodes = mounted.read();
    let heard: Vec<(String, Option<String>, Option<(u32, u32)>)> = nodes
        .iter()
        .filter(|node| node.role == Role::Row)
        .map(|row| {
            let group = row
                .parent
                .map(|parent| &nodes[parent])
                .filter(|parent| parent.role == Role::RowGroup)
                .map(|group| group.name.clone());
            let place = row
                .position
                .map(|p| (p.position.get(), p.size.unwrap().get()));
            (row.name.clone(), group, place)
        })
        .collect();
    assert_eq!(
        heard,
        [
            (
                "Brushes".to_string(),
                Some("Brushes".to_string()),
                Some((1, 3))
            ),
            ("Fonts".to_string(), Some("Type".to_string()), Some((2, 3))),
            ("Icons".to_string(), Some("Type".to_string()), Some((3, 3))),
        ]
    );
    assert!(nodes.iter().all(|node| node.role != Role::NamedGroup));
}

const FILTERED: &[Shelved] = &[(
    "brushes",
    "Brushes",
    false,
    &[Control::Filter("Pinned"), Control::Button("Remove Brushes")],
)];

fn filtered(_: RwSignal<Vec<Declared>>) -> Rows<String> {
    shelf(FILTERED)
}

/// A filter tag in an action is a cell of the grid as a button is, no Tab stop of its own, and Space on it flips it without choosing its row.
#[test]
fn a_filter_tag_in_an_action_is_a_cell_of_the_grid() {
    let mut mounted =
        Mounted::declared(Vec::new(), 300.0, Selection::from(signal(None)), filtered).focus();
    let stops: Vec<Role> = telar::focus::tab_order()
        .into_iter()
        .map(|stop| stop.role)
        .collect();
    assert_eq!(stops, [Role::Grid]);
    mounted.key(NamedKey::ArrowRight);
    assert_eq!(mounted.pointed().as_deref(), Some("Pinned"));
    mounted.key(NamedKey::Space);
    let pinned = mounted
        .read()
        .into_iter()
        .find(|node| node.role == Role::Button && node.name == "Pinned")
        .expect("the filter");
    assert_eq!(pinned.toggled, Some(telar::Toggled::On));
    assert!(mounted.chosen().is_empty());
}

const LONG: &str =
    "A label that says far more than a list this narrow has the room to draw on one line";

#[test]
fn a_label_and_a_heading_with_no_room_end_in_an_ellipsis() {
    let declared = |_: RwSignal<Vec<Declared>>| -> Rows<String> {
        let held: Rows<String> = telar::__markup::markup(|rows| {
            let long = ItemProps::props().key("long".to_string()).label(LONG);
            MarkupCall::call(rows, long.build(), item)
        });
        let heading = format!("Over: {LONG}");
        let group = crate::GroupProps::props()
            .label(heading)
            .children(held)
            .build();
        telar::__markup::markup(move |rows| MarkupCall::call(rows, group.clone(), crate::group))
    };
    let mounted = Mounted::declared(Vec::new(), 200.0, Selection::from(signal(None)), declared);
    let drawn = mounted.tree.commands();
    for line in [LONG.to_string(), format!("Over: {LONG}")] {
        assert!(
            crate::test_support::cut_with_an_ellipsis(&drawn, &line, 240.0),
            "{line}"
        );
    }
}
