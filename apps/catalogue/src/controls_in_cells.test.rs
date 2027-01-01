//! The catalog's controls as a terminal shows them: each on one row, its frame at its sides, its states told apart by what is drawn in those cells.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use renderer_tui::{Attrs, Cell, CellBuffer, CellMetrics, ColorDepth, Painter, Rgb};
use telar::backend::{init_surface_text_metrics, set_surface_conventions};
use telar::testing::{moved, press, release};
use telar::{
    AlignItems, Axis, CellSize, Children, ComponentList, Container, ControlSize, Event,
    LayoutError, LayoutGrid, LayoutItem, LayoutStyle, Reactive, SurfaceConventions, Variant,
    WindowRoot, box_item, focus, signal,
};
use telar_components::{
    ButtonProps, CardProps, CellProps, CheckboxProps, ComboboxProps, FieldProps, ItemProps,
    ListProps, NarrowPlace, NumberInputProps, SelectProps, SliderProps, SwitchProps, TabProps,
    TableColumnProps, TableProps, TableRowProps, TabsAppearance, TabsProps, TagProps,
    TextInputProps, ToggleGroupProps, ToggleItemProps, button, card, checkbox, combobox, field,
    item, list, number_input, select, slider, switch, tab, table, table_column, table_row, tabs,
    tag, text_input, toggle_group, toggle_item,
};

type Built = Result<Box<dyn LayoutItem>, LayoutError>;

const COLS: u16 = 40;
const ROWS: u16 = 12;

/// A terminal with `build` at the top of it.
struct Terminal {
    tree: ComponentList,
}

impl Terminal {
    fn new(build: impl FnOnce() -> Built) -> Self {
        let cell = CellSize::default();
        init_surface_text_metrics(Arc::new(CellMetrics::new(cell)));
        set_surface_conventions(SurfaceConventions {
            grid: LayoutGrid::from(cell),
            ..SurfaceConventions::default()
        });
        let held = build().expect("the control builds");
        let page = Container::new(
            LayoutStyle::new().flex_column().align(AlignItems::START),
            vec![held],
        )
        .expect("the page builds");
        let mut tree = ComponentList::new(WindowRoot::new(box_item(page)));
        tree.on_event(&Event::WindowResized {
            width: u32::from(COLS) * cell.width() as u32,
            height: u32::from(ROWS) * cell.height() as u32,
        });
        Self { tree }
    }

    fn cells(&self) -> CellBuffer {
        let mut cells = CellBuffer::new(COLS, ROWS, Rgb::BLACK);
        Painter::new(&mut cells, CellSize::default(), ColorDepth::TrueColor)
            .paint(&self.tree.commands());
        cells
    }

    fn rows(&self) -> Vec<String> {
        let cells = self.cells();
        (0..ROWS)
            .map(|row| {
                let glyphs = (0..COLS).filter_map(|col| cells.get(col, row));
                glyphs.map(|cell| cell.glyph.as_str()).collect::<String>()
            })
            .collect()
    }

    /// The rows something is written on, without the blank ones around them.
    fn written(&self) -> Vec<String> {
        let rows = self.rows();
        let written = rows.iter().map(|row| row.trim_end().to_string());
        written.filter(|row| !row.is_empty()).collect()
    }

    /// The cell `text` starts at, and its row.
    fn at(&self, text: &str) -> (u16, u16) {
        let rows = self.rows();
        let found = rows.iter().enumerate().find_map(|(row, line)| {
            let col = line[..line.find(text)?].chars().count();
            Some((col as u16, row as u16))
        });
        found.unwrap_or_else(|| panic!("{text:?} is not on\n{}", rows.join("\n")))
    }

    fn cell(&self, (col, row): (u16, u16)) -> Cell {
        *self.cells().get(col, row).expect("a cell of the terminal")
    }

    fn click(&mut self, text: &str) {
        let (col, row) = self.at(text);
        let cell = CellSize::default();
        let (x, y) = (
            (f32::from(col) + 0.5) * cell.width(),
            (f32::from(row) + 0.5) * cell.height(),
        );
        for event in [moved(x, y), press(x, y), release(x, y)] {
            self.tree.on_event(&event);
        }
    }
}

fn words(text: &str) -> Reactive<String> {
    let text = text.to_string();
    Reactive::of(move || text.clone())
}

fn a_button(label: &str, variant: Variant) -> Built {
    button(
        ButtonProps::props()
            .label(words(label))
            .variant(variant)
            .build(),
    )
}

fn a_field(value: &str, disabled: bool) -> Built {
    text_input(
        TextInputProps::props()
            .label("Name")
            .label_hidden(true)
            .value(signal(value.to_string()))
            .disabled(disabled)
            .build(),
    )
}

fn some_tabs(appearance: TabsAppearance) -> Built {
    tabs(
        TabsProps::props()
            .value(signal("Files"))
            .label("Sections")
            .appearance(appearance)
            .children(Children::new(|| {
                ["Files", "Search"]
                    .into_iter()
                    .map(|name| tab(TabProps::props().value(name).label(name).build()))
                    .collect()
            }))
            .build(),
    )
}

#[test]
fn a_control_is_one_row_with_its_frame_at_its_sides() {
    let framed: [(&str, fn() -> Built); 6] = [
        ("│ Save │", || a_button("Save", Variant::Outline)),
        ("│ Ana ", || a_field("Ana", false)),
        ("│ Files │", || some_tabs(TabsAppearance::Segmented)),
        ("│ Beta │", || {
            tag(TagProps::props()
                .label("Beta")
                .variant(Variant::Outline)
                .build())
        }),
        ("│ Select ", || {
            select(
                SelectProps::<&'static str>::props()
                    .label("Format")
                    .label_hidden(true)
                    .build(),
            )
        }),
        (" 12 ", || {
            number_input(
                NumberInputProps::props()
                    .label("Amount")
                    .label_hidden(true)
                    .value(signal(12.0))
                    .build(),
            )
        }),
    ];
    for (starts, build) in framed {
        let terminal = Terminal::new(build);
        let written = terminal.written();
        assert_eq!(written.len(), 1, "{starts:?}\n{}", written.join("\n"));
        assert!(written[0].trim_start().starts_with('│'), "{written:?}");
        assert!(written[0].contains(starts), "{written:?}");
    }
}

#[test]
fn a_control_of_every_size_is_one_row() {
    for size in [ControlSize::Small, ControlSize::Regular, ControlSize::Large] {
        let controls: [fn(ControlSize) -> Built; 6] = [
            |size| button(ButtonProps::props().label("Save").size(size).build()),
            |size| checkbox(CheckboxProps::props().label("Agree").size(size).build()),
            |size| switch(SwitchProps::props().label("Wi-Fi").size(size).build()),
            |size| {
                slider(
                    SliderProps::<f32>::props()
                        .label("Opacity")
                        .label_hidden(true)
                        .size(size)
                        .build(),
                )
            },
            |size| {
                combobox(
                    ComboboxProps::<&'static str>::props()
                        .label("Choice")
                        .label_hidden(true)
                        .size(size)
                        .build(),
                )
            },
            |size| {
                text_input(
                    TextInputProps::props()
                        .label("Name")
                        .label_hidden(true)
                        .placeholder("Name")
                        .size(size)
                        .build(),
                )
            },
        ];
        for control in controls {
            let written = Terminal::new(|| control(size)).written();
            assert_eq!(written.len(), 1, "{size:?}\n{}", written.join("\n"));
        }
    }
}

#[test]
fn a_button_s_variant_shows_in_the_cells_of_its_row() {
    let drawn = |variant| {
        let terminal = Terminal::new(|| a_button("Save", variant));
        let filled = terminal.cell(terminal.at("Save")).bg != Rgb::BLACK;
        (terminal.written().remove(0).contains('│'), filled)
    };
    assert_eq!(drawn(Variant::Outline), (true, false), "a frame alone");
    assert_eq!(drawn(Variant::Solid), (false, true), "a fill alone");
    assert_eq!(drawn(Variant::Ghost), (false, false), "its words alone");
}

/// The ring is drawn in a heavier line than the frame it stands in for, so it shows where the keyboard is even without color.
#[test]
fn a_control_shows_where_the_keyboard_is_on_its_one_row() {
    for build in [
        || a_button("Save", Variant::Outline),
        || a_button("Save", Variant::Ghost),
        || a_field("Save", false),
    ] {
        let terminal = Terminal::new(build);
        assert!(!terminal.rows().concat().contains('┃'));
        focus::focus_next();
        let written = terminal.written();
        assert_eq!(written.len(), 1, "{}", written.join("\n"));
        assert!(written[0].starts_with("┃ Save"), "{written:?}");
        assert!(written[0].ends_with('┃'), "{written:?}");
    }
}

#[test]
fn a_field_that_fails_its_checks_and_one_out_of_use_are_drawn_apart() {
    let side = |build: fn() -> Built| {
        let terminal = Terminal::new(build);
        terminal.cell(terminal.at("│")).fg
    };
    let rest = side(|| a_field("Ana", false));
    let disabled = side(|| a_field("Ana", true));
    let invalid = side(|| {
        field(
            FieldProps::props()
                .error("Taken")
                .children(Children::one(|| a_field("Ana", false)))
                .build(),
        )
    });
    assert_ne!(rest, invalid);
    assert_ne!(rest, disabled);
    assert_ne!(invalid, disabled);
}

#[test]
fn a_field_of_several_lines_is_as_many_rows_as_its_lines() {
    let terminal = Terminal::new(|| {
        text_input(
            TextInputProps::props()
                .label("Note")
                .label_hidden(true)
                .value(signal("One\nTwo\nThree".to_string()))
                .multiline(true)
                .rows(3)
                .build(),
        )
    });
    let written = terminal.written();
    assert_eq!(written.len(), 3, "{}", written.join("\n"));
    for (row, line) in written.iter().zip(["One", "Two", "Three"]) {
        assert!(row.starts_with(&format!("│ {line} ")), "{written:?}");
        assert!(row.ends_with('│'), "{written:?}");
    }
}

#[test]
fn a_card_keeps_its_whole_frame() {
    let terminal = Terminal::new(|| card(CardProps::props().title("Plan").build()));
    let written = terminal.written();
    let (first, last) = (&written[0], &written[written.len() - 1]);
    assert!(
        first.starts_with('╭') && first.ends_with('╮'),
        "{written:?}"
    );
    assert!(last.starts_with('╰') && last.ends_with('╯'), "{written:?}");
}

/// The line under the chosen tab has no row of its own beside the words, so the words are underlined.
#[test]
fn the_chosen_tab_of_a_line_bar_is_underlined() {
    let terminal = Terminal::new(|| some_tabs(TabsAppearance::Line));
    let underlined = |name| {
        let cell = terminal.cell(terminal.at(name));
        cell.attrs.contains(Attrs::UNDERLINE)
    };
    assert!(underlined("Files"));
    assert!(!underlined("Search"));
}

/// A bar with more tabs than it has room for scrolls them in its one row, where a scroll bar would stand over the tabs and take their presses.
#[test]
fn tabs_that_scroll_in_one_row_still_take_their_presses() {
    let chosen = signal("Search");
    let mut terminal = Terminal::new(move || {
        tabs(
            TabsProps::props()
                .value(chosen)
                .label("Sections")
                .children(Children::new(|| {
                    ["Files", "Search", "History", "Branches", "Problems"]
                        .into_iter()
                        .map(|name| tab(TabProps::props().value(name).label(name).build()))
                        .collect()
                }))
                .build(),
        )
    });
    assert_eq!(terminal.written().len(), 1, "{:?}", terminal.written());
    terminal.click("Files");
    assert_eq!(chosen.get(), "Files");
}

/// Joined controls share the line between them, and stay a row each one under another.
#[test]
fn joined_controls_share_the_line_between_them() {
    let group = |orientation| {
        let terminal = Terminal::new(move || {
            toggle_group(
                ToggleGroupProps::<&'static str>::props()
                    .label("Align")
                    .label_hidden(true)
                    .orientation(orientation)
                    .children(Children::new(|| {
                        ["Left", "Right"]
                            .into_iter()
                            .map(|name| {
                                let item = ToggleItemProps::props().value(name).label(name);
                                toggle_item(item.build())
                            })
                            .collect()
                    }))
                    .build(),
            )
        });
        terminal.written()
    };
    assert_eq!(group(Axis::Horizontal), ["│ Left │ Right │"]);
    assert_eq!(group(Axis::Vertical), ["│ Left  │", "│ Right │"]);
}

#[test]
fn rows_of_a_list_stand_against_each_other_and_keep_their_own_actions() {
    let pressed: Rc<RefCell<Vec<&'static str>>> = Rc::default();
    let log = pressed.clone();
    let mut terminal = Terminal::new(move || {
        list(
            ListProps::props()
                .label("Files")
                .children(telar::__markup::markup(move |rows| {
                    for (name, act) in [("main.rs", "Cut"), ("lib.rs", "Copy")] {
                        let log = log.clone();
                        let action = Children::one(move || {
                            let log = log.clone();
                            button(
                                ButtonProps::props()
                                    .label(act)
                                    .variant(Variant::Outline)
                                    .on_press(move |_| log.borrow_mut().push(act))
                                    .build(),
                            )
                        });
                        let row = ItemProps::props().key(name).label(name).action(action);
                        telar::__markup::MarkupCall::call(rows, row.build(), item)?;
                    }
                    Ok(())
                }))
                .build(),
        )
    });
    let (_, first) = terminal.at("main.rs");
    let (_, second) = terminal.at("lib.rs");
    assert_eq!(second, first + 1, "{}", terminal.rows().join("\n"));
    terminal.click("Cut");
    terminal.click("Copy");
    assert_eq!(*pressed.borrow(), ["Cut", "Copy"]);
}

/// A terminal this narrow draws a table whose columns say where they stand as a list: two lines to a row, its value at its end, under a button that orders them.
#[test]
fn a_table_is_a_list_of_rows_of_two_lines_under_what_orders_them() {
    use telar::__markup::{MarkupCall, markup};
    let chosen = signal(None::<&'static str>);
    let mut terminal = Terminal::new(move || {
        let files = markup(|files| {
            for (key, narrow) in [
                ("Name", NarrowPlace::Main),
                ("Kind", NarrowPlace::Details),
                ("Day", NarrowPlace::Details),
                ("Size", NarrowPlace::End),
            ] {
                let column = TableColumnProps::props().key(key).label(key);
                let column = column.sortable(true).narrow(narrow).build();
                MarkupCall::call(files, column, table_column)?;
            }
            for (name, kind, day, size) in [
                ("main.rs", "Rust", "Monday", "12 KB"),
                ("icon.png", "Image", "Friday", "3 KB"),
            ] {
                let cells = markup(move |cells| {
                    for (column, text) in
                        [("Name", name), ("Kind", kind), ("Day", day), ("Size", size)]
                    {
                        let said = CellProps::props().column(column).text(text);
                        MarkupCall::call(cells, said.build(), telar_components::cell)?;
                    }
                    Ok(())
                });
                let row = TableRowProps::props().key(name).children(cells);
                MarkupCall::call(files, row.build(), table_row)?;
            }
            Ok(())
        });
        let files = TableProps::props()
            .children(files)
            .selection(chosen)
            .label("Files");
        Ok(box_item(Container::new(
            LayoutStyle::new()
                .flex_column()
                .width(f32::from(COLS) * CellSize::default().width())
                .height(f32::from(ROWS) * CellSize::default().height()),
            vec![table(files.build())?],
        )?))
    });
    terminal.tree.commands();
    let shown = terminal.rows().join("\n");
    let at = |text: &str| terminal.at(text);
    assert_eq!(at("Files").1, at("Sort").1, "{shown}");
    let (name, name_row) = at("main.rs");
    let (details, details_row) = at("Rust · Monday");
    assert_eq!((details, details_row), (name, name_row + 1), "{shown}");
    assert!(at("12 KB").0 > name + 20, "{shown}");
    assert!(at("icon.png").1 > details_row, "{shown}");
    assert!(
        !shown.contains("Kind") && !shown.contains("Size"),
        "{shown}"
    );

    terminal.click("Image · Friday");
    assert_eq!(chosen.get(), Some("icon.png"));
}
