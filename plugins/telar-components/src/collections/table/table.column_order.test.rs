use super::*;
use telar::testing::moved;

type Order = Vec<&'static str>;

/// The files of a project under three columns that can be moved and one that cannot, in a window, read in `direction`, and the orders it told of.
struct Movable {
    stage: Stage,
    order: RwSignal<Order>,
    sort: RwSignal<Vec<TableSort<&'static str>>>,
    heard: Rc<RefCell<Vec<Order>>>,
}

fn movable_columns() -> Vec<Col> {
    vec![
        Col::new("name", "Name").sortable(true).movable(),
        Col::new("size", "Size")
            .fixed(120.0)
            .movable()
            .resizable(true),
        Col::new("kind", "Kind").movable(),
    ]
}

impl Movable {
    fn of(walked: bool, direction: Direction, columns: Vec<Col>, order: Order) -> Self {
        Self::holding(files, walked, direction, columns, order)
    }

    fn holding(
        rows: fn() -> Vec<Row>,
        walked: bool,
        direction: Direction,
        columns: Vec<Col>,
        order: Order,
    ) -> Self {
        let (order, sort) = (signal(order), signal(Vec::new()));
        let heard = Rc::<RefCell<Vec<Order>>>::default();
        let hears = Rc::clone(&heard);
        let stage = Stage::new(move || {
            telar::set_direction(direction);
            let props = TableProps::props()
                .children(content(columns, rows))
                .order(order)
                .sort(sort)
                .on_order_change(move |order| hears.borrow_mut().push(order))
                .label("Files");
            match walked {
                true => table(props.on_activate(|_| {}).build()),
                false => table(props.build()),
            }
            .expect("the table builds")
        });
        Self {
            stage,
            order,
            sort,
            heard,
        }
    }

    fn header(&self, name: &str) -> Rect {
        self.stage.node(Role::ColumnHeader, name).rect
    }

    /// Carries the header `name` by the pointer to the middle of `over`, then `onward` past it in the way the table is read, and lets it go there.
    fn carry(&mut self, name: &str, over: &str, onward: f64) {
        self.carry_to(name, over, onward);
        let (x, y) = telar::pointer_position().expect("the pointer carries it");
        self.stage.send(release(x, y));
    }

    fn carry_to(&mut self, name: &str, over: &str, onward: f64) {
        let (x, y) = center(self.header(name));
        self.stage.send(press(x, y));
        let way = match telar::use_direction() {
            Direction::Ltr => 1.0,
            Direction::Rtl => -1.0,
        };
        let to = center(self.header(over)).0 + onward * way;
        self.stage.send(moved(to, y + 60.0));
    }

    fn headers(&self) -> Vec<String> {
        self.stage.names(Role::ColumnHeader)
    }

    fn first_row(&self, role: Role) -> Vec<String> {
        self.stage.names(role).into_iter().take(3).collect()
    }

    fn status(&self) -> String {
        let said = self.stage.names(Role::Status).into_iter();
        said.filter(|said| !said.is_empty()).collect()
    }
}

/// A header carried past the middle of another lands on its far side, and short of it on its near one, its cells with it, the way the table is read, however far the pointer strays from the headers; the application hears the whole order and a reader where the column stands.
#[test]
fn a_header_carried_along_the_others_moves_its_column() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        for (walked, cell) in [(true, Role::GridCell), (false, Role::Cell)] {
            let mut table = Movable::of(walked, direction, movable_columns(), Vec::new());
            table.carry("Size", "Kind", 10.0);
            assert_eq!(table.headers(), ["Name", "Kind", "Size"], "{direction:?}");
            assert_eq!(table.first_row(cell.clone()), ["beta.txt", "Text", "12"]);
            assert_eq!(table.status(), "Size, column 3 of 3");
            table.carry("Size", "Name", -10.0);
            assert_eq!(table.headers(), ["Size", "Name", "Kind"]);
            assert_eq!(table.first_row(cell), ["12", "beta.txt", "Text"]);
            assert_eq!(
                *table.heard.borrow(),
                [vec!["name", "kind", "size"], vec!["size", "name", "kind"]]
            );
            let placed = ["Size", "Name", "Kind"].map(|name| table.header(name).x);
            assert!(match direction {
                Direction::Ltr => placed.is_sorted(),
                Direction::Rtl => placed.iter().rev().is_sorted(),
            });
        }
    }
}

/// Let go beside where it stands a header moves nothing, one pressed without being carried sorts, Escape puts a carried one back and a splitter goes on resizing.
#[test]
fn a_header_not_carried_past_another_goes_on_as_it_was() {
    let mut table = Movable::of(true, Direction::Ltr, movable_columns(), Vec::new());
    table.carry("Size", "Name", 10.0);
    table.carry_to("Size", "Kind", 10.0);
    table.stage.key(NamedKey::Escape);
    let (x, y) = telar::pointer_position().expect("the pointer carried it");
    table.stage.send(release(x, y));
    assert_eq!(table.headers(), ["Name", "Size", "Kind"]);
    table.stage.click(Role::ColumnHeader, "Name");
    assert_eq!(table.sort.peek().len(), 1);
    let (x, y) = center(table.stage.node(Role::Splitter, "Resize Size column").rect);
    for event in [press(x, y), moved(x + 30.0, y), release(x + 30.0, y)] {
        table.stage.send(event);
    }
    assert_eq!(table.header("Size").width, 150.0);
    assert!(table.heard.borrow().is_empty());
}

/// A header carried out of the table past either end of the headers lands at that end, a bar beside the rows or not.
#[test]
fn a_header_carried_past_the_ends_of_the_headers_lands_at_the_nearest() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        for rows in [files as fn() -> Vec<Row>, || many(100)] {
            let columns = movable_columns();
            let mut table = Movable::holding(rows, true, direction, columns, Vec::new());
            table.carry("Name", "Kind", 400.0);
            assert_eq!(table.headers(), ["Size", "Kind", "Name"], "{direction:?}");
            table.carry("Name", "Size", -400.0);
            assert_eq!(table.headers(), ["Name", "Size", "Kind"]);
        }
    }
}

/// The lines drawn over the headers in the color of what is pointed at, each by where it starts and ends across.
fn landing_lines(table: &Movable) -> Vec<(f32, f32)> {
    let accent = Some(crate::shared::accent().into());
    let mut lines = Vec::new();
    telar::backend::for_each_with_matrix(&table.stage.tree.commands(), |command, matrix| {
        if let telar::DrawCommand::Rect { rect, style } = command
            && style.fill == accent
        {
            let line = telar::backend::transform_clip_rect(matrix, *rect);
            lines.push((line.x, line.x + line.width));
        }
    });
    lines
}

/// What is carried is named beside the pointer, and a line on the edge it would land on says where.
#[test]
fn a_header_carried_is_named_and_shows_where_it_lands() {
    let mut table = Movable::of(true, Direction::Ltr, movable_columns(), Vec::new());
    assert!(landing_lines(&table).is_empty());
    table.carry_to("Name", "Kind", -10.0);
    let (kind, width) = (table.header("Kind"), crate::shared::focus_ring_width());
    assert_eq!(landing_lines(&table), [(kind.x, kind.x + width)]);
    assert!(telar::testing::texts(&table.stage.tree).len() > 12);
    table.carry_to("Name", "Kind", 10.0);
    let end = kind.x + kind.width;
    assert_eq!(landing_lines(&table), [(end - width, end)]);
}

/// In a terminal the line that says where a header lands fills a whole cell beside it.
#[test]
fn where_a_header_lands_shows_in_a_whole_cell_of_a_terminal() {
    on_whole_cells(|| {
        let mut table = Movable::of(true, Direction::Ltr, movable_columns(), Vec::new());
        table.carry_to("Name", "Kind", -10.0);
        let kind = table.header("Kind");
        assert_eq!(landing_lines(&table), [(kind.x, kind.x + 8.0)]);
    });
}

/// The menu of a header moves its column past the one beside it, up to either end, where that way is grayed, in both forms of the table, and the keyboard stays on the header.
#[test]
fn the_menu_of_a_header_moves_its_column() {
    for (walked, at) in [(true, Role::ColumnHeader), (false, Role::Button)] {
        let mut table = Movable::of(walked, Direction::Ltr, movable_columns(), Vec::new());
        table.stage.secondary_click(Role::ColumnHeader, "Name");
        let enabled = |table: &Movable, name| table.stage.node(Role::MenuItem, name).enabled;
        assert!(!enabled(&table, "Move before"));
        table.stage.click(Role::MenuItem, "Move after");
        assert_eq!(table.headers(), ["Size", "Name", "Kind"]);
        assert_eq!(table.status(), "Name, column 2 of 3");
        assert_eq!(table.stage.at(), Some((at.clone(), "Name".to_string())));
        table.stage.key(NamedKey::ContextMenu);
        table.stage.click(Role::MenuItem, "Move after");
        table.stage.key(NamedKey::ContextMenu);
        assert!(!enabled(&table, "Move after"));
        table.stage.click(Role::MenuItem, "Move before");
        assert_eq!(table.headers(), ["Size", "Name", "Kind"]);
        assert_eq!(table.stage.at(), Some((at, "Name".to_string())));
    }
}

/// A column moved from its menu to where the view does not reach is scrolled to.
#[test]
fn a_column_moved_out_of_view_is_followed() {
    let columns = ["name", "size", "kind"].map(|id| Col::new(id, id).fixed(400.0).movable());
    let mut table = Movable::of(true, Direction::Ltr, columns.to_vec(), Vec::new());
    table.stage.secondary_click(Role::ColumnHeader, "name");
    table.stage.click(Role::MenuItem, "Move after");
    let header = table.header("name");
    assert!(
        header.x >= 0.0 && header.x + header.width <= 640.0,
        "{header:?}"
    );
}

/// The cursor stays on its column as that moves, and the arrows walk the columns as they stand then.
#[test]
fn the_cursor_stays_on_a_column_that_moves() {
    let mut table = Movable::of(true, Direction::Ltr, movable_columns(), Vec::new());
    table.stage.focus(Role::Grid);
    table.stage.key(NamedKey::ArrowRight);
    assert_eq!(table.stage.at(), Some((Role::GridCell, "12".to_string())));
    table.order.set(vec!["kind", "size", "name"]);
    table.stage.settle();
    assert_eq!(table.stage.at(), Some((Role::GridCell, "12".to_string())));
    table.stage.key(NamedKey::ArrowRight);
    assert_eq!(
        table.stage.at(),
        Some((Role::GridCell, "beta.txt".to_string()))
    );
    assert!(table.heard.borrow().is_empty());
}

/// An order kept from before is followed as far as it names the columns there are: one it does not name stands after the rest, one named twice or not there is passed over, and a move keeps what is not there where it was.
#[test]
fn an_order_naming_other_columns_is_followed_as_far_as_it_goes() {
    let kept = vec!["kind", "owner", "kind", "name"];
    let mut table = Movable::of(true, Direction::Ltr, movable_columns(), kept);
    assert_eq!(table.headers(), ["Kind", "Name", "Size"]);
    table.carry("Size", "Kind", -10.0);
    assert_eq!(table.headers(), ["Size", "Kind", "Name"]);
    assert_eq!(table.order.peek(), ["size", "kind", "owner", "name"]);
}

/// A column that cannot be moved is not carried and has no such rows in its menu, though another is moved past it.
#[test]
fn a_column_that_cannot_be_moved_stays_while_others_pass_it() {
    let columns = vec![
        Col::new("name", "Name").sortable(true),
        Col::new("size", "Size").movable(),
        Col::new("kind", "Kind"),
    ];
    let mut table = Movable::of(true, Direction::Ltr, columns, Vec::new());
    table.carry("Name", "Kind", 10.0);
    assert!(table.heard.borrow().is_empty());
    table.stage.secondary_click(Role::ColumnHeader, "Name");
    assert!(
        !table
            .stage
            .names(Role::MenuItem)
            .contains(&"Move after".to_string())
    );
    table.stage.key(NamedKey::Escape);
    table.carry("Size", "Name", -10.0);
    assert_eq!(table.headers(), ["Size", "Name", "Kind"]);
}
