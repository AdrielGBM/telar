[logic]
use crate::{
    Aggregate, CellRanges, CellValue, ColumnPins, NarrowPlace, TableProps, TableSort, strings,
};
use std::collections::HashSet;
use telar::preview::by_role;
use telar::{Align, ControlSize, Key, NamedKey, Role, SortDirection};

/// A file of the project, by its key.
#[derive(Clone, PartialEq)]
struct File {
    id: String,
    name: String,
    kind: &'static str,
    bytes: u32,
}

/// Five hundred files of the project, in no order of their own.
fn files() -> Vec<File> {
    const KINDS: [(&str, &str); 5] = [
        ("rs", "Rust"),
        ("toml", "Manifest"),
        ("md", "Markdown"),
        ("png", "Image"),
        ("rsx", "View"),
    ];
    (0..500)
        .map(|i| {
            let (extension, kind) = KINDS[i % KINDS.len()];
            File {
                id: format!("file-{i}"),
                name: format!("file_{:03}.{extension}", (i * 37) % 500),
                kind,
                bytes: ((i * 7919) % 90_000 + 120) as u32,
            }
        })
        .collect()
}

/// The files whose name holds `query`.
fn matching(query: &str) -> Vec<File> {
    files()
        .into_iter()
        .filter(|file| file.name.contains(query))
        .collect()
}

/// What the sizes of several files come to.
fn total_text(bytes: CellValue) -> String {
    match bytes {
        CellValue::Number(bytes) => size_text(bytes as u32),
        _ => String::new(),
    }
}

/// A folder of the project and the files in it, or a file beside them, which holds none.
#[derive(Clone, PartialEq)]
struct Folder {
    name: &'static str,
    bytes: u32,
    files: Vec<(&'static str, u32)>,
}

fn folders() -> Vec<Folder> {
    let folder = |name, files: &[(&'static str, u32)]| Folder {
        name,
        bytes: files.iter().map(|(_, bytes)| bytes).sum(),
        files: files.to_vec(),
    };
    vec![
        folder(
            "views",
            &[
                ("home.rsx", 9_420),
                ("account.rsx", 14_100),
                ("search.rsx", 6_050),
            ],
        ),
        Folder {
            bytes: 2_310,
            ..folder("readme.md", &[])
        },
        folder("images", &[("logo.png", 38_200), ("cover.png", 84_700)]),
    ]
}

/// `bytes` as a reader would say the size of a file.
fn size_text(bytes: u32) -> String {
    match bytes {
        0..1_000 => format!("{bytes} B"),
        _ => format!("{:.1} KB", bytes as f32 / 1_000.0),
    }
}

/// What a table of files shows of each.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum FileColumn {
    Name,
    Kind,
    Size,
}

/// Sorted by kind, and the files of one kind by size, the largest first.
fn by_kind_then_size() -> Vec<TableSort<FileColumn>> {
    vec![
        TableSort {
            column: FileColumn::Kind,
            direction: SortDirection::Ascending,
        },
        TableSort {
            column: FileColumn::Size,
            direction: SortDirection::Descending,
        },
    ]
}

/// A task on the team's board.
#[derive(Clone, PartialEq)]
struct Task {
    id: String,
    task: &'static str,
    owner: &'static str,
    due: &'static str,
}

/// What the board shows of each task.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum TaskColumn {
    Task,
    Owner,
    Due,
}

/// Sixty tasks, some of them long enough to run onto more lines than one.
fn tasks() -> Vec<Task> {
    const TASKS: [(&str, &str, &str); 6] = [
        ("Ship the release notes", "Ada", "Mon"),
        (
            "Rewrite the onboarding guide so each step says what it is for before what to type",
            "Grace",
            "Tue",
        ),
        ("Fix the flaky test", "Alan", "Wed"),
        (
            "Check keyboard paging in the tree, the table and the list against rows of different heights",
            "Barbara",
            "Thu",
        ),
        ("Order more coffee", "Ken", "Fri"),
        (
            "Move the nightly build to the new runners, keeping the old ones for a week",
            "Edsger",
            "Mon",
        ),
    ];
    (0..60)
        .map(|i| {
            let (task, owner, due) = TASKS[i % TASKS.len()];
            Task {
                id: format!("task-{i}"),
                task,
                owner,
                due,
            }
        })
        .collect()
}

/// A plan the service is sold on.
#[derive(Clone, PartialEq)]
struct Plan {
    name: &'static str,
    storage: &'static str,
    gigabytes: u32,
    price: u32,
}

/// What the table of plans compares.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum PlanColumn {
    Plan,
    Storage,
    Price,
}

/// The plans, cheapest first.
fn plans() -> Vec<Plan> {
    vec![
        Plan {
            name: "Starter",
            storage: "10 GB",
            gigabytes: 10,
            price: 0,
        },
        Plan {
            name: "Team",
            storage: "1 TB",
            gigabytes: 1_000,
            price: 12,
        },
        Plan {
            name: "Studio",
            storage: "200 GB",
            gigabytes: 200,
            price: 6,
        },
    ]
}

/// A document someone keeps, and the day of the year it last changed.
#[derive(Clone, Copy, PartialEq)]
struct Document {
    name: &'static str,
    kind: &'static str,
    changed: &'static str,
    day: u32,
    bytes: u32,
}

/// What a table of documents shows of each.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum DocumentColumn {
    Name,
    Kind,
    Changed,
    Size,
}

fn documents() -> Vec<Document> {
    let document = |name, kind, (changed, day), bytes| Document {
        name,
        kind,
        changed,
        day,
        bytes,
    };
    vec![
        document("report.pdf", "PDF", ("Mar 21", 80), 120_000),
        document("minutes.docx", "Document", ("Mar 20", 79), 36_000),
        document("plan.pdf", "PDF", ("Mar 18", 77), 2_400),
        document(
            "a photograph of the harbor taken at dawn.png",
            "Image",
            ("Mar 12", 71),
            840_000,
        ),
    ]
}

/// The same documents as someone who reads Arabic keeps them.
fn arabic_documents() -> Vec<Document> {
    let of = |at: usize, name, kind, changed| Document {
        name,
        kind,
        changed,
        ..documents()[at]
    };
    vec![
        of(0, "التقرير السنوي", "مستند", "٢١ مارس"),
        of(1, "محضر الاجتماع", "مستند", "٢٠ مارس"),
        of(2, "خطة العمل", "جدول", "١٨ مارس"),
        of(3, "صورة المرفأ", "صورة", "١٢ مارس"),
    ]
}

/// Sorted by when each changed, the last first.
fn newest_first() -> Vec<TableSort<DocumentColumn>> {
    vec![TableSort {
        column: DocumentColumn::Changed,
        direction: SortDirection::Descending,
    }]
}

[previews "Collections/Table" layout:centered props:(TableProps<String, FileColumn>)]
Rows of data under a header of columns, declared in the markup: `table_column`s, then `table_row`s written by hand or in a `for … key` loop, each holding `cell`s that say which column they stand in by the key it was declared with; a row under an `if` or a `match` inside the loop states its own `key:`. A sortable column's header sorts the rows by it, and again the other way; a resizable one is resized from its edge. Handed a `selection`, an `on_change` or an `on_activate`, the table is a grid: one Tab stop whose cursor walks cell by cell, building only the rows on screen. Without any of them it is a table a reader walks with its own commands, every row built.

[preview "Default" tags:[stateful] matrix:[(mode size) (mode (dir locale):[(ltr en) (rtl ar)])]]
table on_sort_change:(|_| {}) on_change:(|_| {}) on_activate:(|_| {}) on_widths_change:(|_| {}) label:"Table" size:regular width:420 height:320
    table_column key:FileColumn::Name label:"Name" flex:2.0 sortable resizable narrowest:120.0
    table_column key:FileColumn::Kind label:"Kind" sortable resizable
    table_column key:FileColumn::Size label:"Size" fixed:88.0 align:(Align::End) sortable resizable
    for file in files() key file.id.clone()
        table_row
            cell column:FileColumn::Name text:($file.name.clone())
            cell column:FileColumn::Kind text:($file.kind)
            cell column:FileColumn::Size text:(size_text($file.bytes)) value:($file.bytes)

[play]
let (wider, _) = canvas.line_arrows();
let outward = if canvas.direction().is_rtl() {
    -1.0
} else {
    1.0
};
let resize = |column: &str| {
    let name =
        canvas.within(|| strings::text_with(strings::RESIZE_COLUMN, &[("label", column)]));
    by_role(Role::Splitter).named(name)
};
let [size, kind, name] = ["Size", "Kind", "Name"].map(resize);
canvas.expect(by_role(Role::Grid).named("Table"))?;
canvas.click(by_role(Role::ColumnHeader).named("Name"))?;
canvas.expect_action("on_sort_change", 1)?;
canvas.expect(by_role(Role::GridCell).named("file_000.rs"))?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_action("on_activate", 1)?;
canvas.expect_action("on_change", 1)?;
canvas.double_click(by_role(Role::GridCell).named("file_000.rs"))?;
canvas.expect_action("on_activate", 2)?;
canvas.expect_action("on_change", 1)?;
canvas.expect_value(size.clone(), 88.0)?;
canvas.expect_action("on_widths_change", 0)?;
canvas.drag(size.clone(), 24.0 * outward, 0.0)?;
canvas.expect_value(size.clone(), 112.0)?;
canvas.tab_back()?;
canvas.expect_focused(kind.clone())?;
canvas.tab_back()?;
canvas.expect_focused(name.clone())?;
canvas.press(Key::Named(NamedKey::Home))?;
canvas.expect_value(name.clone(), 120.0)?;
canvas.press(Key::Named(wider))?;
canvas.expect_value(name.clone(), 136.0)?;
canvas.expect_action("on_sort_change", 1)?;
canvas.expect_accessible()?;

[preview "Several rows at once" args(chosen:signal(vec!["file-1".to_string()])) tags:[stateful] matrix:themes]
table selection:chosen label:"Files" width:420 height:320
    table_column key:FileColumn::Name label:"Name" flex:2.0 sortable
    table_column key:FileColumn::Kind label:"Kind" sortable
    table_column key:FileColumn::Size label:"Size" fixed:88.0 align:(Align::End) sortable
    for file in files() key file.id.clone()
        table_row
            cell column:FileColumn::Name text:($file.name.clone())
            cell column:FileColumn::Kind text:($file.kind)
            cell column:FileColumn::Size text:(size_text($file.bytes)) value:($file.bytes)

[play]
let row = |n: usize| by_role(Role::Row).nth(n);
canvas.expect(by_role(Role::Grid).named("Files"))?;
canvas.click(by_role(Role::GridCell).named("file_074.md"))?;
canvas.expect_toggled(row(3), true)?;
canvas.expect_toggled(row(2), false)?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_toggled(row(5), true)?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_toggled(row(5), false)?;
canvas.expect_toggled(row(4), true)?;
canvas.expect_accessible()?;

[preview "Wrapped cells" tags:[stateful] matrix:themes]
table on_activate:(|_| {}) label:"Tasks" width:420 height:320
    table_column key:TaskColumn::Task label:"Task" flex:3.0 wrap sortable
    table_column key:TaskColumn::Owner label:"Owner" sortable
    table_column key:TaskColumn::Due label:"Due" fixed:64.0 align:(Align::End)
    for task in tasks() key task.id.clone()
        table_row
            cell column:TaskColumn::Task text:($task.task)
            cell column:TaskColumn::Owner text:($task.owner)
            cell column:TaskColumn::Due text:($task.due)

[play]
canvas.expect(
    by_role(Role::GridCell)
        .named("Ship the release notes")
        .nth(0),
)?;
canvas.click(by_role(Role::GridCell).named("Fix the flaky test").nth(0))?;
canvas.expect_action("on_activate", 0)?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_action("on_activate", 1)?;
canvas.expect_accessible()?;

[preview "Sorted by several columns" matrix:[(mode (dir locale):[(ltr en) (rtl ar)])]]
table label:"Table" sort:(signal(by_kind_then_size())) on_activate:(|_| {}) width:420 height:320
    table_column key:FileColumn::Name label:"Name" flex:2.0 heads_rows sortable
    table_column key:FileColumn::Kind label:"Kind" sortable
    table_column key:FileColumn::Size label:"Size" fixed:88.0 align:(Align::End) sortable
    for file in files() key file.id.clone()
        table_row
            cell column:FileColumn::Name text:($file.name.clone())
            cell column:FileColumn::Kind text:($file.kind)
            cell column:FileColumn::Size text:(size_text($file.bytes)) value:($file.bytes)

[preview "The menu of a header" args(by:signal(by_kind_then_size())) tags:[stateful] matrix:[(mode (dir locale):[(ltr en) (rtl ar)])]]
table label:"Table" sort:by on_activate:(|_| {}) width:420 height:320
    table_column key:FileColumn::Name label:"Name" flex:2.0 heads_rows sortable
    table_column key:FileColumn::Kind label:"Kind" sortable
    table_column key:FileColumn::Size label:"Size" fixed:88.0 align:(Align::End) sortable
    for file in files() key file.id.clone()
        table_row
            cell column:FileColumn::Name text:($file.name.clone())
            cell column:FileColumn::Kind text:($file.kind)
            cell column:FileColumn::Size text:(size_text($file.bytes)) value:($file.bytes)

[play]
let header = |name: &str| by_role(Role::ColumnHeader).named(name);
let [ascending, stop, add] = [
    strings::SORT_ASCENDING,
    strings::STOP_SORTING,
    strings::ADD_TO_SORT,
]
.map(|key| canvas.within(|| strings::text(key)));
canvas.long_press(header("Kind"))?;
canvas.click(by_role(Role::MenuItem).named(stop.clone()))?;
canvas.expect_focused(by_role(Role::Grid).named("Table"))?;
canvas.expect_cursor(header("Kind"))?;
canvas.press(Key::Named(NamedKey::ContextMenu))?;
canvas.expect(by_role(Role::MenuItem).named(add))?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.secondary_click(header("Size"))?;
canvas.expect_toggled(by_role(Role::MenuItemRadio).named(ascending), false)?;
canvas.expect(by_role(Role::MenuItem).named(stop))?;
canvas.expect_accessible()?;

[preview "Columns moved" args(order:signal(vec![FileColumn::Size, FileColumn::Name])) tags:[stateful] matrix:[(mode (dir locale):[(ltr en) (rtl ar)])]]
table label:"Table" order:order on_activate:(|_| {}) on_order_change:(|_| {}) width:420 height:320
    table_column key:FileColumn::Name label:"Name" flex:2.0 heads_rows sortable movable
    table_column key:FileColumn::Kind label:"Kind" sortable movable
    table_column key:FileColumn::Size label:"Size" fixed:88.0 align:(Align::End) sortable movable
    for file in files() key file.id.clone()
        table_row
            cell column:FileColumn::Name text:($file.name.clone())
            cell column:FileColumn::Kind text:($file.kind)
            cell column:FileColumn::Size text:(size_text($file.bytes)) value:($file.bytes)

[play]
let header = |name: &str| by_role(Role::ColumnHeader).named(name);
let outward = if canvas.direction().is_rtl() {
    -1.0
} else {
    1.0
};
let after = canvas.within(|| strings::text(strings::MOVE_AFTER));
canvas.drag(header("Name"), 220.0 * outward, 0.0)?;
canvas.expect_action("on_order_change", 1)?;
canvas.secondary_click(header("Size"))?;
canvas.click(by_role(Role::MenuItem).named(after))?;
canvas.expect_action("on_order_change", 2)?;
canvas.expect_cursor(header("Size"))?;
let headers: Vec<String> = canvas
    .find_all(&by_role(Role::ColumnHeader))
    .into_iter()
    .map(|header| header.name)
    .collect();
if headers != ["Kind", "Size", "Name"] {
    return Err(telar::preview::PlayError::new(format!(
        "the columns stand as {headers:?}"
    )));
}
canvas.secondary_click(header("Name"))?;
canvas.expect_accessible()?;

[preview "Columns pinned" args(pinned:signal(ColumnPins { start: vec![FileColumn::Name], end: Vec::new() })) tags:[stateful] matrix:[(mode (dir locale):[(ltr en) (rtl ar)])]]
table label:"Table" pinned:pinned selection:(signal(Some(String::from("file-3")))) on_pinned_change:(|_| {}) width:420 height:320
    table_column key:FileColumn::Name label:"Name" fixed:120.0 heads_rows sortable pinnable
    table_column key:FileColumn::Kind label:"Kind" fixed:420.0 sortable pinnable
    table_column key:FileColumn::Size label:"Size" fixed:80.0 align:(Align::End) sortable pinnable
    for file in files() key file.id.clone()
        table_row
            cell column:FileColumn::Name text:($file.name.clone())
            cell column:FileColumn::Kind text:(format!("{} of the project, kept with the others", $file.kind))
            cell column:FileColumn::Size text:(size_text($file.bytes)) value:($file.bytes)

[play]
let header = |name: &str| by_role(Role::ColumnHeader).named(name);
let outward = if canvas.direction().is_rtl() {
    -1.0
} else {
    1.0
};
let to_end = canvas.within(|| strings::text(strings::PIN_TO_END));
canvas.scroll(by_role(Role::Grid), 200.0 * outward, 0.0)?;
canvas.secondary_click(header("Size"))?;
canvas.click(by_role(Role::MenuItem).named(to_end))?;
canvas.expect_action("on_pinned_change", 1)?;
canvas.scroll(by_role(Role::Grid), -110.0 * outward, 0.0)?;
let across = |canvas: &mut telar::preview::Play, name: &str| {
    canvas
        .find_all(&header(name))
        .first()
        .map(|header| header.rect)
};
let (Some(name), Some(size)) = (across(canvas, "Name"), across(canvas, "Size")) else {
    return Err(telar::preview::PlayError::new("a pinned header is gone"));
};
if (size.x - name.x).abs() > 420.0 {
    return Err(telar::preview::PlayError::new(format!(
        "pinned, the headers stand at {name:?} and {size:?}"
    )));
}
canvas.hover(by_role(Role::RowHeader).named("file_037.toml"))?;
canvas.expect_accessible()?;

[preview "A page at a time" signals(page:1, pages:1) layout:padded tags:[stateful] matrix:[(mode (dir locale):[(ltr en) (rtl ar)])]]
col gap:12 align:center width:420
    table label:"Table" on_activate:(|_| {}) page:page page_size:50 track_pages:pages width:420 height:320
        table_column key:FileColumn::Name label:"Name" flex:2.0 heads_rows sortable
        table_column key:FileColumn::Kind label:"Kind" sortable
        table_column key:FileColumn::Size label:"Size" fixed:88.0 align:(Align::End) sortable
        for file in files() key file.id.clone()
            table_row
                cell column:FileColumn::Name text:($file.name.clone())
                cell column:FileColumn::Kind text:($file.kind)
                cell column:FileColumn::Size text:(size_text($file.bytes)) value:($file.bytes)
    pagination value:page pages:$pages

[play]
let first = |canvas: &mut telar::preview::Play| {
    canvas
        .find_all(&by_role(Role::RowHeader))
        .first()
        .map(|cell| cell.name.clone())
};
canvas.click(by_role(Role::ColumnHeader).named("Name"))?;
if first(canvas).as_deref() != Some("file_000.rs") {
    return Err(telar::preview::PlayError::new(format!(
        "the first page starts at {:?}",
        first(canvas)
    )));
}
let next = canvas.within(|| strings::text(strings::GO_TO_NEXT_PAGE));
canvas.click(by_role(Role::Button).named(next))?;
if first(canvas).as_deref() != Some("file_050.rs") {
    return Err(telar::preview::PlayError::new(format!(
        "the second page starts at {:?}",
        first(canvas)
    )));
}
canvas.expect_accessible()?;

[preview "Cells that hold controls" tags:[stateful] matrix:[(mode (dir locale):[(ltr en) (rtl ar)])]]
table label:"Plans" on_activate:(|_| {}) width:520 height:180
    table_column key:PlanColumn::Plan label:"Plan" heads_rows
    table_column key:PlanColumn::Storage label:"Offered" fixed:100.0
    table_column key:PlanColumn::Price label:"Price" fixed:200.0
    for plan in plans() key plan.name.to_string()
        table_row
            cell column:PlanColumn::Plan text:($plan.name)
            cell column:PlanColumn::Storage text:"Offered"
                switch label:(format!("Offer {}", $plan.name)) label_hidden:true selected:(signal(plan.peek().price > 0)) size:small
            cell column:PlanColumn::Price text:(format!("${} a month", $plan.price)) value:($plan.price)
                button label:"Lower" size:small variant:ghost
                button label:"Raise" size:small variant:ghost

[play]
let (on, _) = canvas.line_arrows();
canvas.click(by_role(Role::RowHeader).named("Team"))?;
canvas.press(Key::Named(on))?;
canvas.expect_cursor(by_role(Role::Switch).named("Offer Team"))?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_toggled(by_role(Role::Switch).named("Offer Team"), false)?;
canvas.expect_accessible()?;

[preview "Read as a table" tags:[stateful] matrix:themes]
table label:"Plans" width:360 height:160
    table_column key:PlanColumn::Plan label:"Plan" heads_rows sortable
    table_column key:PlanColumn::Storage label:"Storage" sortable
    table_column key:PlanColumn::Price label:"Price" fixed:96.0 align:(Align::End) sortable
    for plan in plans() key plan.name.to_string()
        table_row
            cell column:PlanColumn::Plan text:($plan.name)
            cell column:PlanColumn::Storage text:($plan.storage) value:($plan.gigabytes)
            cell column:PlanColumn::Price text:(format!("${} a month", $plan.price)) value:($plan.price)

[play]
canvas.expect(by_role(Role::Table).named("Plans"))?;
canvas.expect_absent(by_role(Role::Grid))?;
canvas.click(by_role(Role::Button).named("Storage"))?;
let first = |canvas: &mut telar::preview::Play| {
    canvas
        .find_all(&by_role(Role::RowHeader))
        .into_iter()
        .map(|cell| cell.name)
        .collect::<Vec<_>>()
};
if first(canvas) != ["Starter", "Studio", "Team"] {
    return Err(telar::preview::PlayError::new(format!(
        "sorted by storage, the plans read {:?}",
        first(canvas)
    )));
}
canvas.click(by_role(Role::Button).named("Price"))?;
canvas.click(by_role(Role::Button).named("Price"))?;
if first(canvas) != ["Team", "Studio", "Starter"] {
    return Err(telar::preview::PlayError::new(format!(
        "sorted by price the other way, the plans read {:?}",
        first(canvas)
    )));
}
canvas.expect_accessible()?;

[preview "Rows that open" signals(open:HashSet::from([String::from("views")])) tags:[stateful] matrix:[(mode (dir locale):[(ltr en) (rtl ar)])]]
table label:"Project" on_activate:(|_| {}) expanded:open width:420 height:260
    table_column key:FileColumn::Name label:"Name" flex:1.0 heads_rows sortable
    table_column key:FileColumn::Size label:"Size" fixed:96.0 align:(Align::End) sortable
    for folder in folders() key folder.name.to_string()
        table_row
            cell column:FileColumn::Name text:($folder.name)
            cell column:FileColumn::Size text:(size_text($folder.bytes)) value:($folder.bytes)
            for file in $folder.files.clone() key file.0.to_string()
                table_row
                    cell column:FileColumn::Name text:($file.0)
                    cell column:FileColumn::Size text:(size_text($file.1)) value:($file.1)

[play]
let row = |name: &'static str| by_role(Role::RowHeader).named(name);
let (onward, back) = canvas.line_arrows();
canvas.expect(by_role(Role::TreeGrid).named("Project"))?;
canvas.click(row("images"))?;
canvas.press(Key::Named(onward))?;
canvas.expect(row("cover.png"))?;
canvas.click(row("home.rsx"))?;
canvas.press(Key::Named(back.clone()))?;
canvas.expect_cursor(row("views"))?;
canvas.press(Key::Named(back))?;
canvas.expect_absent(row("home.rsx"))?;
canvas.expect_accessible()?;

[preview "Rows with details" signals(open:HashSet::from([String::from("file-1")])) tags:[stateful] matrix:[(mode (dir locale):[(ltr en) (rtl ar)])]]
table label:"Files" on_activate:(|_| {}) expanded:open width:420 height:320
    table_column key:FileColumn::Name label:"Name" flex:1.0 heads_rows sortable
    table_column key:FileColumn::Kind label:"Kind" fixed:96.0 sortable
    table_column key:FileColumn::Size label:"Size" fixed:88.0 align:(Align::End) sortable
    for file in files() key file.id.clone()
        table_row
            cell column:FileColumn::Name text:($file.name.clone())
            cell column:FileColumn::Kind text:($file.kind)
            cell column:FileColumn::Size text:(size_text($file.bytes)) value:($file.bytes)
            table_row_panel
                col gap:8
                    text "{$file.name} is part of the project. Whoever opens it finds its history here, and a button that puts it away."
                    row
                        button label:"Archive" size:(ControlSize::Small)

[play]
let row = |name: &'static str| by_role(Role::RowHeader).named(name);
let (onward, back) = canvas.line_arrows();
canvas.expect(by_role(Role::TreeGrid).named("Files"))?;
canvas.click(row("file_037.toml"))?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_cursor(by_role(Role::Button).named("Archive"))?;
canvas.press(Key::Named(back.clone()))?;
canvas.expect_cursor(row("file_037.toml"))?;
canvas.press(Key::Named(back))?;
canvas.expect_absent(by_role(Role::Button).named("Archive"))?;
canvas.click(row("file_074.md"))?;
canvas.press(Key::Named(onward))?;
canvas.expect(by_role(Role::Button).named("Archive"))?;
canvas.expect_accessible()?;

[preview "Rows in groups" tags:[stateful] matrix:[(mode (dir locale):[(ltr en) (rtl ar)])]]
table label:"Files" on_activate:(|_| {}) groups:(signal(vec![FileColumn::Kind])) width:420 height:320
    table_column key:FileColumn::Name label:"Name" flex:1.0 sortable
    table_column key:FileColumn::Size label:"Size" fixed:88.0 align:(Align::End) sortable aggregate:(Aggregate::Sum) aggregate_text:total_text
    for file in files().into_iter().take(12).collect::<Vec<_>>() key file.id.clone()
        table_row
            cell column:FileColumn::Name text:($file.name.clone())
            cell column:FileColumn::Kind text:($file.kind)
            cell column:FileColumn::Size text:(size_text($file.bytes)) value:($file.bytes)

[play]
let groups =
    |canvas: &mut telar::preview::Play| canvas.find_all(&by_role(Role::RowHeader)).len();
let name = |name: &'static str| by_role(Role::GridCell).named(name);
canvas.expect(by_role(Role::TreeGrid).named("Files"))?;
canvas.expect(name("file_000.rs"))?;
canvas.click(by_role(Role::RowHeader).nth(0))?;
canvas.expect_absent(name("file_000.rs"))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect(name("file_000.rs"))?;
canvas.press(Key::Named(NamedKey::Enter))?;
if groups(canvas) < 2 {
    return Err(telar::preview::PlayError::new("the other groups are gone"));
}
canvas.hover(by_role(Role::RowHeader).nth(1))?;
canvas.expect_accessible()?;

[preview "A row of totals" tags:[stateful] matrix:[(mode (dir locale):[(ltr en) (rtl ar)])]]
table label:"Files" on_activate:(|_| {}) totals width:420 height:320
    table_column key:FileColumn::Name label:"Name" flex:1.0 heads_rows sortable
    table_column key:FileColumn::Kind label:"Kind" fixed:96.0 sortable aggregate:Aggregate::Count
    table_column key:FileColumn::Size label:"Size" fixed:88.0 align:(Align::End) sortable aggregate:Aggregate::Sum aggregate_text:total_text
    for file in files() key file.id.clone()
        table_row
            cell column:FileColumn::Name text:($file.name.clone())
            cell column:FileColumn::Kind text:($file.kind)
            cell column:FileColumn::Size text:(size_text($file.bytes)) value:($file.bytes)

[play]
let total = canvas.within(|| strings::text(strings::TOTAL));
let last = by_role(Role::RowHeader).named(total.as_str());
canvas.click(by_role(Role::ColumnHeader).named("Size"))?;
canvas.expect(last.clone())?;
canvas.click(last.clone())?;
canvas.press(Key::Named(NamedKey::ArrowUp))?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_cursor(last)?;
canvas.expect_accessible()?;

[preview "Rows that open, read as a table" tags:[stateful]]
table label:"Project" width:420 height:260
    table_column key:FileColumn::Name label:"Name" flex:1.0 heads_rows
    table_column key:FileColumn::Size label:"Size" fixed:96.0 align:(Align::End)
    for folder in folders() key folder.name.to_string()
        table_row
            cell column:FileColumn::Name text:($folder.name)
            cell column:FileColumn::Size text:(size_text($folder.bytes))
            for file in $folder.files.clone() key file.0.to_string()
                table_row
                    cell column:FileColumn::Name text:($file.0)
                    cell column:FileColumn::Size text:(size_text($file.1))

[play]
let cover = by_role(Role::RowHeader).named("cover.png");
canvas.expect_absent(cover.clone())?;
canvas.click(by_role(Role::Button).named("images"))?;
canvas.expect(cover)?;
canvas.expect_expanded(by_role(Role::Button).named("images"), true)?;
canvas.expect_accessible()?;

[preview "Cells chosen" args(chosen:signal(CellRanges::default())) tags:[stateful] matrix:[(mode (dir locale):[(ltr en) (rtl ar)])]]
table cell_selection:chosen label:"Files" width:420 height:320
    table_column key:FileColumn::Name label:"Name" flex:2.0 heads_rows sortable
    table_column key:FileColumn::Kind label:"Kind" sortable
    table_column key:FileColumn::Size label:"Size" fixed:88.0 align:(Align::End) sortable
    for file in files() key file.id.clone()
        table_row
            cell column:FileColumn::Name text:($file.name.clone())
            cell column:FileColumn::Kind text:($file.kind)
            cell column:FileColumn::Size text:(size_text($file.bytes)) value:($file.bytes)

[play]
let name = |name: &'static str| by_role(Role::RowHeader).named(name);
let kind = |kind: &'static str| by_role(Role::GridCell).named(kind).nth(0);
let (onward, _) = canvas.line_arrows();
canvas.expect(by_role(Role::Grid).named("Files"))?;
let down =
    canvas.find(&name("file_111.png"))?.rect.y - canvas.find(&name("file_037.toml"))?.rect.y;
canvas.drag(name("file_037.toml"), 0.0, down)?;
canvas.expect_toggled(name("file_074.md"), true)?;
canvas.expect_toggled(name("file_111.png"), true)?;
canvas.expect_toggled(name("file_148.rsx"), false)?;
canvas.press_with(Key::Named(onward), "Shift")?;
canvas.expect_toggled(kind("Image"), true)?;
canvas.click_with(kind("Markdown"), "Mod")?;
canvas.expect_toggled(kind("Markdown"), false)?;
canvas.click_with(name("file_185.rs"), "Mod")?;
canvas.expect_toggled(name("file_185.rs"), true)?;
canvas.expect_toggled(name("file_037.toml"), true)?;
canvas.press_with(Key::Char('c'), "Mod")?;
let copied = canvas.within(|| strings::text(strings::COPIED));
canvas.expect(by_role(Role::Status).named(copied))?;
canvas.expect_accessible()?;

[preview "Rows under an if in a loop" signals(yearly:false) layout:padded tags:[stateful]]
col gap:12 align:start
    switch selected:yearly label:"Yearly prices"
    table label:"Plans" width:360 height:200
        table_column key:PlanColumn::Plan label:"Plan"
        table_column key:PlanColumn::Price label:"Price" fixed:120.0 align:(Align::End)
        for plan in plans() key plan.name.to_string()
            table_row
                cell column:PlanColumn::Plan text:($plan.name)
                cell column:PlanColumn::Price text:(format!("${} a month", $plan.price))
            if $yearly
                table_row key:(format!("{}/yearly", plan.peek().name))
                    cell column:PlanColumn::Plan text:(format!("{}, yearly", $plan.name))
                    cell column:PlanColumn::Price text:(format!("${} a year", $plan.price * 10))

[play]
let yearly = by_role(Role::Switch).named("Yearly prices");
let team_yearly = by_role(Role::Cell).named("Team, yearly");
canvas.expect(by_role(Role::Cell).named("Team"))?;
canvas.expect_absent(team_yearly.clone())?;
canvas.click(yearly.clone())?;
canvas.expect(team_yearly.clone())?;
canvas.expect(by_role(Role::Cell).named("$120 a year"))?;
canvas.expect_accessible()?;
canvas.click(yearly)?;
canvas.expect_absent(team_yearly)?;
canvas.expect(by_role(Role::Cell).named("Team"))?;

[preview "A list on a phone" args(chosen:signal(vec!["minutes.docx".to_string()]), by:signal(newest_first())) viewport:300x380 layout:fullscreen tags:[stateful] matrix:[(mode (dir locale):[(ltr en) (rtl ar)]) (viewport:[300x380 760x380])]]
table label:"Files" selection:chosen sort:by
    table_column key:DocumentColumn::Name label:"Name" flex:2.0 heads_rows sortable narrow:(NarrowPlace::Main)
    table_column key:DocumentColumn::Kind label:"Kind" sortable groupable narrow:(NarrowPlace::Details)
    table_column key:DocumentColumn::Changed label:"Changed" flex:1.0 sortable narrow:(NarrowPlace::Details)
    table_column key:DocumentColumn::Size label:"Size" fixed:88.0 align:(Align::End) sortable narrow:(NarrowPlace::End)
    for document in documents() key document.name.to_string()
        table_row
            cell column:DocumentColumn::Name text:($document.name)
            cell column:DocumentColumn::Kind text:($document.kind)
            cell column:DocumentColumn::Changed text:($document.changed) value:($document.day)
            cell column:DocumentColumn::Size text:(size_text($document.bytes)) value:($document.bytes)

[play]
let plan = by_role(Role::Row).named("plan.pdf");
canvas.expect(by_role(Role::Grid).named("Files"))?;
canvas.click(plan.clone())?;
canvas.expect_toggled(plan.clone(), true)?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.press(Key::Named(NamedKey::ArrowUp))?;
canvas.expect_toggled(plan, true)?;
canvas.expect_accessible()?;

[preview "A list under a title" args(by:signal(newest_first())) viewport:300x380 layout:fullscreen]
col width:100% height:100%
    box pad_x:8 pad_top:12
        text "Shared files" role:h2 font_size:1.25em font_weight:$theme.font_weight_strong
    table label:"Shared files" label_hidden on_activate:(|_| {}) sort:by
        table_column key:DocumentColumn::Name label:"Name" heads_rows sortable narrow:(NarrowPlace::Main)
        table_column key:DocumentColumn::Kind label:"Kind" sortable narrow:(NarrowPlace::Details)
        table_column key:DocumentColumn::Changed label:"Changed" sortable narrow:(NarrowPlace::Details)
        table_column key:DocumentColumn::Size label:"Size" align:(Align::End) sortable narrow:(NarrowPlace::End)
        for document in documents() key document.name.to_string()
            table_row
                cell column:DocumentColumn::Name text:($document.name)
                cell column:DocumentColumn::Kind text:($document.kind)
                cell column:DocumentColumn::Changed text:($document.changed) value:($document.day)
                cell column:DocumentColumn::Size text:(size_text($document.bytes)) value:($document.bytes)

[play]
canvas.expect(by_role(Role::Grid).named("Shared files"))?;
canvas.expect_accessible()?;

[preview "A list in Arabic" args(by:signal(newest_first())) viewport:300x380 layout:fullscreen dir:rtl locale:ar]
table label:"الملفات" on_activate:(|_| {}) sort:by
    table_column key:DocumentColumn::Name label:"الاسم" heads_rows sortable narrow:(NarrowPlace::Main)
    table_column key:DocumentColumn::Kind label:"النوع" sortable narrow:(NarrowPlace::Details)
    table_column key:DocumentColumn::Changed label:"التاريخ" sortable narrow:(NarrowPlace::Details)
    table_column key:DocumentColumn::Size label:"الحجم" align:(Align::End) sortable narrow:(NarrowPlace::End)
    for document in arabic_documents() key document.name.to_string()
        table_row
            cell column:DocumentColumn::Name text:($document.name)
            cell column:DocumentColumn::Kind text:($document.kind)
            cell column:DocumentColumn::Changed text:($document.changed) value:($document.day)
            cell column:DocumentColumn::Size text:(size_text($document.bytes)) value:($document.bytes)

[preview "What orders a list" args(by:signal(newest_first())) viewport:360x420 layout:fullscreen tags:[stateful] matrix:[(mode (dir locale):[(ltr en) (rtl ar)])]]
table label:"Files" on_activate:(|_| {}) sort:by
    table_column key:DocumentColumn::Name label:"Name" flex:2.0 heads_rows sortable narrow:(NarrowPlace::Main)
    table_column key:DocumentColumn::Kind label:"Kind" sortable groupable narrow:(NarrowPlace::Details)
    table_column key:DocumentColumn::Changed label:"Changed" flex:1.0 sortable narrow:(NarrowPlace::Details)
    table_column key:DocumentColumn::Size label:"Size" fixed:88.0 align:(Align::End) sortable narrow:(NarrowPlace::End)
    for document in documents() key document.name.to_string()
        table_row
            cell column:DocumentColumn::Name text:($document.name)
            cell column:DocumentColumn::Kind text:($document.kind)
            cell column:DocumentColumn::Changed text:($document.changed) value:($document.day)
            cell column:DocumentColumn::Size text:(size_text($document.bytes)) value:($document.bytes)

[play]
let words = |canvas: &mut telar::preview::Play, label: &str| {
    canvas.within(|| strings::text_with(strings::SORT_BY, &[("label", label)]))
};
let (onward, _) = canvas.line_arrows();
let changed = words(canvas, "Changed");
canvas.click(by_role(Role::Button).named(changed))?;
canvas.expect(by_role(Role::MenuItem).named("Kind"))?;
canvas.press(Key::Named(NamedKey::End))?;
canvas.press(Key::Named(onward))?;
let ascending = canvas.within(|| strings::text(strings::SORT_ASCENDING));
canvas.click(by_role(Role::MenuItemRadio).named(ascending))?;
let size = words(canvas, "Size");
canvas.click(by_role(Role::Button).named(size))?;
canvas.expect(by_role(Role::MenuItem).named("Kind"))?;
canvas.expect_accessible()?;

[preview "A list in groups" viewport:300x460 layout:fullscreen tags:[stateful] matrix:[(mode (dir locale):[(ltr en) (rtl ar)])]]
table label:"Files" on_activate:(|_| {}) groups:(signal(vec![DocumentColumn::Kind])) totals
    table_column key:DocumentColumn::Name label:"Name" flex:2.0 heads_rows sortable narrow:(NarrowPlace::Main)
    table_column key:DocumentColumn::Kind label:"Kind" sortable groupable narrow:(NarrowPlace::Details)
    table_column key:DocumentColumn::Changed label:"Changed" flex:1.0 sortable narrow:(NarrowPlace::Details)
    table_column key:DocumentColumn::Size label:"Size" fixed:88.0 align:(Align::End) sortable narrow:(NarrowPlace::End) aggregate:Aggregate::Sum aggregate_text:total_text
    for document in documents() key document.name.to_string()
        table_row
            cell column:DocumentColumn::Name text:($document.name)
            cell column:DocumentColumn::Kind text:($document.kind)
            cell column:DocumentColumn::Changed text:($document.changed) value:($document.day)
            cell column:DocumentColumn::Size text:(size_text($document.bytes)) value:($document.bytes)

[play]
canvas.expect(by_role(Role::TreeGrid).named("Files"))?;
canvas.expect(by_role(Role::TreeRow).named("plan.pdf"))?;
canvas.expect_accessible()?;

[preview "A list of cards" viewport:300x460 layout:fullscreen tags:[stateful] matrix:[(mode (dir locale):[(ltr en) (rtl ar)])]]
table label:"Files" on_activate:(|_| {}) sort:(signal(newest_first()))
    table_column key:DocumentColumn::Name label:"Name" flex:2.0 heads_rows sortable
    table_column key:DocumentColumn::Kind label:"Kind" sortable
    table_column key:DocumentColumn::Changed label:"Changed" sortable
    table_column key:DocumentColumn::Size label:"Size" fixed:88.0 align:(Align::End) sortable
    for document in documents() key document.name.to_string()
        table_row
            cell column:DocumentColumn::Name text:($document.name)
            cell column:DocumentColumn::Kind text:($document.kind)
            cell column:DocumentColumn::Changed text:($document.changed) value:($document.day)
            cell column:DocumentColumn::Size text:(size_text($document.bytes)) value:($document.bytes)
            col slot:"narrow" grow:1 min_width:0 pad_x:12 pad_y:6
                col gap:8 pad:12 radius:10 stroke:$theme.border
                    row gap:8 align:center
                        text "{$document.name}" grow:1 shrink:1 min_width:0 max_lines:1 ellipsis font_weight:$theme.font_weight_strong
                        tag label:($document.kind)
                    row gap:8 align:center
                        text "{$document.changed} · {size_text($document.bytes)}" grow:1 color:$theme.muted
                        button label:"Share" variant:outline size:(ControlSize::Small)

[play]
canvas.expect(by_role(Role::Grid).named("Files"))?;
canvas.expect(by_role(Role::Button).named("Share").nth(0))?;
canvas.expect_accessible()?;

[preview "Empty" matrix:themes]
table label:"Files" width:420 height:320
    table_column key:FileColumn::Name label:"Name"
    table_column key:FileColumn::Kind label:"Kind"
    table_column key:FileColumn::Size label:"Size" fixed:88.0 align:(Align::End)
    for file in matching("readme") key file.id.clone()
        table_row
            cell column:FileColumn::Name text:($file.name.clone())
            cell column:FileColumn::Kind text:($file.kind)
            cell column:FileColumn::Size text:(size_text($file.bytes)) value:($file.bytes)
    empty_state slot:"empty" title:"No files match"

[play]
canvas.expect(by_role(Role::ColumnHeader).named("Name"))?;
canvas.expect_text("No files match")?;
canvas.expect_absent(by_role(Role::Cell))?;
canvas.expect_accessible()?;
