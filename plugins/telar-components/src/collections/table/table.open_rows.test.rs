use std::collections::HashSet;

use super::*;

/// A folder or a file, and what is in it.
#[derive(Clone, PartialEq)]
struct Entry {
    name: &'static str,
    size: &'static str,
    /// Whether it says it opens whatever it holds.
    opens: bool,
    inside: Vec<Entry>,
}

fn file(name: &'static str, size: &'static str) -> Entry {
    folder(name, size, Vec::new())
}

fn folder(name: &'static str, size: &'static str, inside: Vec<Entry>) -> Entry {
    Entry {
        name,
        size,
        opens: false,
        inside,
    }
}

fn drive() -> Vec<Entry> {
    let deep = folder("deep", "7", vec![file("seabed", "1")]);
    vec![
        folder(
            "music",
            "30",
            vec![file("waltz", "9"), file("ballad", "12"), deep],
        ),
        file("readme", "5"),
        folder("art", "20", vec![file("sketch", "2")]),
    ]
}

/// What the row of `entry` holds: its cells, then a row for each of what is in it.
fn held_by(entry: ReadSignal<Entry>) -> RowContent<Arc<str>, &'static str> {
    markup(move |row| {
        for (column, text) in [
            (
                "name",
                Reactive::of(move || entry.with(|entry| entry.name.to_string())),
            ),
            (
                "size",
                Reactive::of(move || entry.with(|entry| entry.size.to_string())),
            ),
        ] {
            let props = CellProps::props().column(column).text(text);
            MarkupCall::call(row, props.build(), cell)?;
        }
        MarkupEach::each(
            row,
            move || entry.with(|entry| entry.inside.clone()),
            |entry: &Entry| Arc::<str>::from(entry.name),
            |rows, entry| MarkupCall::call(rows, row_of(entry), row_decl),
            0.0,
        )
    })
}

fn row_of(entry: ReadSignal<Entry>) -> TableRowProps<&'static str, Arc<str>> {
    TableRowProps::props()
        .expandable(Reactive::of(move || entry.with(|entry| entry.opens)))
        .children(held_by(entry))
        .build()
}

fn held(entries: RwSignal<Vec<Entry>>) -> TableContent<Arc<str>, &'static str> {
    markup(move |table| {
        Col::new("name", "Name").sortable(true).declare(table)?;
        let size = Col::new("size", "Size").fixed(80.0).sortable(true);
        size.declare(table)?;
        MarkupEach::each(
            table,
            move || entries.get(),
            |entry: &Entry| Arc::<str>::from(entry.name),
            |rows, entry| MarkupCall::call(rows, row_of(entry), row_decl),
            0.0,
        )
    })
}

/// A table of `entries` in a window, read or a grid of several choices.
struct Drive {
    stage: Stage,
    entries: RwSignal<Vec<Entry>>,
    open: RwSignal<HashSet<Arc<str>>>,
    chosen: RwSignal<Vec<Arc<str>>>,
    heard: Rc<RefCell<Vec<HashSet<Arc<str>>>>>,
}

fn keys(names: &[&str]) -> HashSet<Arc<str>> {
    names.iter().map(|name| Arc::from(*name)).collect()
}

impl Drive {
    fn grid(entries: Vec<Entry>) -> Self {
        Self::new(entries, true, Direction::Ltr)
    }

    fn new(entries: Vec<Entry>, walked: bool, direction: Direction) -> Self {
        let (entries, open, chosen) = (signal(entries), signal(HashSet::new()), signal(Vec::new()));
        let heard: Rc<RefCell<Vec<_>>> = Rc::default();
        let hears = Rc::clone(&heard);
        let stage = Stage::new(move || {
            let props = TableProps::props()
                .children(held(entries))
                .expanded(open)
                .on_expanded_change(move |open| hears.borrow_mut().push(open))
                .label("Drive");
            let table = match walked {
                true => table(props.selection(chosen).build()),
                false => table(props.build()),
            };
            telar::set_direction(direction);
            let style = LayoutStyle::column().grow(1.0);
            box_item(Container::new(style, vec![table.expect("the table builds")]).unwrap())
        });
        Self {
            stage,
            entries,
            open,
            chosen,
            heard,
        }
    }

    fn rows(&self) -> Vec<String> {
        let rows = self.stage.read().into_iter();
        let first_cells = rows.filter(|node| matches!(node.role, Role::GridCell | Role::Cell));
        first_cells
            .map(|node| node.name)
            .filter(|name| name.parse::<u32>().is_err())
            .collect()
    }

    /// Each row under the header as a reader of the grid is told it: how deep it is, its place among those beside it, how many they are, and whether it is open.
    fn heard_rows(&self) -> Vec<(u32, u32, u32, Option<bool>)> {
        let rows = self.stage.read().into_iter();
        rows.filter(|node| node.role == Role::TreeRow)
            .skip(1)
            .map(|node| {
                let place = node.position.expect("a row says where it stands");
                let size = place.size.expect("and among how many");
                (
                    place.level.get(),
                    place.position.get(),
                    size.get(),
                    node.expanded,
                )
            })
            .collect()
    }

    /// Where the mark of the row called `name`, `level` rows deep, stands.
    fn mark(&self, name: &str, level: u32) -> (f64, f64) {
        let cell = self.stage.node(Role::GridCell, name).rect;
        let tokens = TableTokens::current();
        let size = ControlSize::default();
        let across = tokens.pad_x(size)
            + (level - 1) as f32 * tokens.indent(size)
            + shared::icon_size(size) / 2.0;
        center(Rect::new(cell.x + across, cell.y, 0.0, cell.height))
    }

    fn press_mark(&mut self, name: &str, level: u32) {
        let (x, y) = self.mark(name, level);
        self.stage.send(press(x, y));
        self.stage.send(release(x, y));
    }

    fn cursor(&self) -> String {
        self.stage.at().expect("the grid holds the keyboard").1
    }
}

/// A press on a row's mark shows the rows inside it under it and a second one hides them, a reader of the grid hearing how deep each row is, where it stands among those beside it and whether it is open; the row pressed is not chosen, and a row shut takes the ones open in it with it.
#[test]
fn a_row_s_mark_opens_and_shuts_it_and_a_reader_hears_where_each_row_stands() {
    let mut drive = Drive::grid(drive());
    assert_eq!(drive.stage.names(Role::TreeGrid), ["Drive"]);
    assert_eq!(drive.rows(), ["music", "readme", "art"]);
    let shut = [
        (1, 1, 3, Some(false)),
        (1, 2, 3, None),
        (1, 3, 3, Some(false)),
    ];
    assert_eq!(drive.heard_rows(), shut);

    drive.press_mark("music", 1);
    drive.press_mark("deep", 2);
    assert_eq!(
        drive.rows(),
        [
            "music", "waltz", "ballad", "deep", "seabed", "readme", "art"
        ]
    );
    assert_eq!(
        drive.heard_rows(),
        [
            (1, 1, 3, Some(true)),
            (2, 1, 3, None),
            (2, 2, 3, None),
            (2, 3, 3, Some(true)),
            (3, 1, 1, None),
            (1, 2, 3, None),
            (1, 3, 3, Some(false)),
        ]
    );
    assert_eq!(drive.cursor(), "deep");
    assert_eq!(drive.chosen.peek(), Vec::<Arc<str>>::new());

    drive.press_mark("music", 1);
    assert_eq!(drive.rows(), ["music", "readme", "art"]);
    assert_eq!(
        *drive.heard.borrow(),
        [keys(&["music"]), keys(&["music", "deep"]), keys(&[])]
    );
    drive.press_mark("music", 1);
    assert_eq!(
        drive.rows(),
        ["music", "waltz", "ballad", "deep", "readme", "art"]
    );
}

/// A finger opens a row by its mark as a mouse does.
#[test]
fn a_finger_opens_a_row_by_its_mark() {
    let mut drive = Drive::grid(drive());
    let (x, y) = drive.mark("art", 1);
    drive.stage.send(telar::testing::finger_press(x, y));
    drive.stage.send(telar::testing::finger_release(x, y));
    assert_eq!(drive.open.peek(), keys(&["art"]));
    assert_eq!(drive.rows(), ["music", "readme", "art", "sketch"]);
}

/// From the first cell of a row the arrow toward the end of the line opens it, then goes on along its cells, stopping at the last; the other goes back along them, shuts the row, and from one shut goes up to the row it is inside. Read right to left the two change sides.
#[test]
fn the_arrows_along_a_row_open_it_shut_it_and_climb_out_of_it() {
    for (direction, onward, back) in [
        (Direction::Ltr, NamedKey::ArrowRight, NamedKey::ArrowLeft),
        (Direction::Rtl, NamedKey::ArrowLeft, NamedKey::ArrowRight),
    ] {
        let mut drive = Drive::new(drive(), true, direction);
        drive.stage.focus(Role::TreeGrid);
        assert_eq!(drive.cursor(), "music");
        drive.stage.key(onward.clone());
        assert_eq!(drive.open.peek(), keys(&["music"]));
        assert_eq!(drive.cursor(), "music");
        drive.stage.key(onward.clone());
        assert_eq!(drive.cursor(), "30");
        drive.stage.key(onward.clone());
        assert_eq!(drive.cursor(), "30", "the line ends there");
        drive.stage.key(back.clone());
        assert_eq!(drive.cursor(), "music");

        drive.stage.key(NamedKey::ArrowDown);
        assert_eq!(drive.cursor(), "waltz");
        drive.stage.key(back.clone());
        assert_eq!(drive.cursor(), "music");
        drive.stage.key(back.clone());
        assert_eq!(drive.open.peek(), keys(&[]));
        assert_eq!(drive.cursor(), "music");
        drive.stage.key(back.clone());
        assert_eq!(drive.cursor(), "music", "it is inside no row");
    }
}

/// The cursor on a row hidden as one over it shuts goes up to that one.
#[test]
fn shutting_a_row_over_the_cursor_takes_the_cursor_to_it() {
    let mut drive = Drive::grid(drive());
    drive.open.set(keys(&["music", "deep"]));
    drive.stage.settle();
    drive.stage.click(Role::GridCell, "seabed");
    assert_eq!(drive.cursor(), "seabed");
    drive.open.set(keys(&[]));
    drive.stage.settle();
    assert_eq!(drive.cursor(), "music");
}

/// Sorting puts the rows inside one in order among themselves and leaves them under it.
#[test]
fn rows_are_sorted_among_those_beside_them() {
    let mut drive = Drive::grid(drive());
    drive.open.set(keys(&["music", "art"]));
    drive.stage.settle();
    drive.stage.click(Role::ColumnHeader, "Name");
    assert_eq!(
        drive.rows(),
        [
            "art", "sketch", "music", "ballad", "deep", "waltz", "readme"
        ]
    );
    drive.stage.click(Role::ColumnHeader, "Size");
    assert_eq!(
        drive.rows(),
        [
            "readme", "art", "sketch", "music", "deep", "waltz", "ballad"
        ]
    );
}

/// Choosing a row chooses none of those inside it, and choosing every one takes those shown.
#[test]
fn choosing_a_row_leaves_those_inside_it() {
    let mut drive = Drive::grid(drive());
    drive.open.set(keys(&["art"]));
    drive.stage.settle();
    drive.stage.click(Role::GridCell, "art");
    assert_eq!(drive.chosen.peek(), [Arc::from("art")]);
    drive.stage.chord(Key::Char('a'), ctrl());
    assert_eq!(drive.chosen.peek().len(), 4);
}

/// In a table read, the mark is a button named by its row that says whether the row is open, pressed by the keyboard from its own Tab stop, and every row is counted among those shown.
#[test]
fn a_read_table_s_row_opens_by_a_button_that_says_whether_it_is_open() {
    let mut drive = Drive::new(drive(), false, Direction::Ltr);
    assert_eq!(drive.stage.names(Role::Table), ["Drive"]);
    let art = |drive: &Drive| {
        let nodes = drive.stage.read();
        nodes
            .into_iter()
            .find(|node| node.role == Role::Button && node.expanded.is_some() && node.name == "art")
            .expect("the button of the row")
    };
    assert_eq!(art(&drive).expanded, Some(false));
    let (x, y) = center(art(&drive).rect);
    drive.stage.send(press(x, y));
    drive.stage.send(release(x, y));
    assert_eq!(art(&drive).expanded, Some(true));
    assert_eq!(drive.rows(), ["music", "readme", "art", "sketch"]);
    drive.stage.key(NamedKey::Enter);
    assert_eq!(art(&drive).expanded, Some(false));
    assert_eq!(drive.rows(), ["music", "readme", "art"]);
    let lines = drive.stage.read().into_iter();
    let lines = lines.filter(|node| node.role == Role::Row);
    let places = lines.map(|node| node.position.expect("its place").position.get());
    assert_eq!(Vec::from_iter(places), [1, 2, 3, 4]);
}

/// A row that says it opens does so before it holds any, as one whose rows are fetched once it is open, and shows them as they come.
#[test]
fn a_row_that_says_it_opens_does_so_before_its_rows_come() {
    let mut cloud = file("cloud", "0");
    cloud.opens = true;
    let mut drive = Drive::grid(vec![cloud.clone(), file("readme", "5")]);
    assert_eq!(drive.heard_rows()[0].3, Some(false));
    drive.press_mark("cloud", 1);
    assert_eq!(*drive.heard.borrow(), [keys(&["cloud"])]);
    assert_eq!(drive.rows(), ["cloud", "readme"]);
    cloud.inside = vec![file("fetched", "1")];
    drive.entries.set(vec![cloud, file("readme", "5")]);
    drive.stage.settle();
    assert_eq!(drive.rows(), ["cloud", "fetched", "readme"]);
}

/// A grid none of whose rows open is a plain one, and the first that comes to makes it a tree of rows where it stood: the keyboard stays on it, its cursor where it was, and the view does not move.
#[test]
fn a_grid_whose_rows_come_to_open_stays_where_it_stood() {
    const NAMES: [&str; 60] = {
        let mut names = [""; 60];
        let letters = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ()[]{}<>";
        let mut at = 0;
        while at < 60 {
            names[at] = letters.split_at(at).1.split_at(1).0;
            at += 1;
        }
        names
    };
    let flat: Vec<Entry> = NAMES.iter().map(|name| file(name, "1")).collect();
    let mut drive = Drive::grid(flat.clone());
    assert_eq!(drive.stage.names(Role::TreeGrid), Vec::<String>::new());
    drive.stage.focus(Role::Grid);
    for _ in 0..3 {
        drive.stage.key(NamedKey::PageDown);
    }
    let cursor = drive.cursor();
    let stood = drive.stage.node(Role::GridCell, &cursor).rect;

    let mut nested = flat;
    nested[0].inside = vec![file("inside", "1")];
    drive.entries.set(nested);
    drive.stage.settle();
    assert_eq!(drive.stage.names(Role::TreeGrid), ["Drive"]);
    assert_eq!(drive.cursor(), cursor);
    assert_eq!(drive.stage.node(Role::GridCell, &cursor).rect.y, stood.y);
}
