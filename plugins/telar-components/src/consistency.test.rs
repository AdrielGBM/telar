//! The guardrails that hold the catalog to one set of proportions at every size: every single-line control is [`metrics::control_height`] tall and rounds by `radius_control`; every selection control stands a control height tall round a box scaled to the size; every list, menu, select, tree and context menu stands its rows at [`metrics::row_height`]; and every floating panel rounds by its role, `radius_surface` for a popup, a tooltip, a toast, a context menu or a code block and `radius_dialog` for a dialog, a drawer or the command menu.

use telar::testing::{Scoped, center, moved, route, scoped};
use telar::{
    AvailableSpace, BorderRadius, Children, ComponentList, DrawCommand, LayoutError, LayoutItem,
    LayoutStyle, Rect, ThemeTokens, compute_layout, focus::Role, layout_signal, relayout_if_dirty,
    set_theme,
};

use crate::metrics;
use crate::test_support::{drawn, fresh_layout_runtime};
use telar::{ControlSize, ReadSignal};

/// One control in the row: how to build it, and where its principal surface is drawn.
struct Probe {
    name: &'static str,
    build: fn(ControlSize) -> Result<Box<dyn LayoutItem>, LayoutError>,
    surface: Surface,
}

/// Where to find a probe's principal surface among what the row draws.
#[derive(Clone)]
enum Surface {
    /// The control's own box.
    Root,
    /// The first focusable of this role inside the control: a tab of a tab list.
    First(Role),
}

impl Surface {
    /// Where the surface is drawn, in a control laid out at `own`.
    fn located(&self, own: Rect) -> Option<Rect> {
        match self {
            Self::Root => Some(own),
            Self::First(role) => drawn(role.clone()).into_iter().next(),
        }
    }
}

/// A theme whose control radius no primitive step happens to equal, so a component rounding by `radius()`, `radius_md()` or a factor of either shows up as a mismatch.
#[derive(Clone)]
struct Distinct;

impl ThemeTokens for Distinct {
    fn radius(&self) -> f32 {
        4.0
    }
    fn radius_control(&self) -> f32 {
        7.0
    }
    fn radius_surface(&self) -> f32 {
        9.0
    }
    fn radius_dialog(&self) -> f32 {
        13.0
    }
}

/// A text input for a query, as the catalog's places for one draw it: the glass as its `leading` and a clear button.
fn searching(
    size: ControlSize,
) -> crate::controls::text_input::text_input::TextInputPropsBuilder<telar::Reactive<String>> {
    crate::TextInputProps::props()
        .label("Search")
        .label_hidden(true)
        .placeholder("Search")
        .leading(Children::one(move || {
            crate::mark(
                crate::MarkProps::props()
                    .name(crate::Mark::Search)
                    .size(size)
                    .build(),
            )
        }))
        .on_clear(|| {})
        .size(size)
}

fn probes() -> Vec<Probe> {
    #[allow(unused_mut)]
    let mut probes = vec![
        Probe {
            name: "button",
            build: |size| {
                crate::button(crate::ButtonProps::props().label("Save").size(size).build())
            },
            surface: Surface::First(Role::Button),
        },
        Probe {
            name: "text_input",
            build: |size| {
                crate::text_input(
                    crate::TextInputProps::props()
                        .label("Name")
                        .label_hidden(true)
                        .placeholder("Name")
                        .size(size)
                        .build(),
                )
            },
            surface: Surface::Root,
        },
        Probe {
            name: "text_input for a query",
            build: |size| crate::text_input(searching(size).build()),
            surface: Surface::Root,
        },
        Probe {
            name: "multiline text_input of one row",
            build: |size| {
                crate::text_input(
                    crate::TextInputProps::props()
                        .label("Name")
                        .label_hidden(true)
                        .multiline(true)
                        .rows(1)
                        .size(size)
                        .build(),
                )
            },
            surface: Surface::Root,
        },
        Probe {
            name: "combobox",
            build: |size| {
                crate::combobox(
                    crate::ComboboxProps::<&'static str>::props()
                        .label("Choice")
                        .label_hidden(true)
                        .size(size)
                        .children(two_choices())
                        .build(),
                )
            },
            surface: Surface::Root,
        },
        Probe {
            name: "select",
            build: |size| {
                crate::select(
                    crate::SelectProps::<&'static str>::props()
                        .label("Choice")
                        .label_hidden(true)
                        .size(size)
                        .children(two_choices())
                        .build(),
                )
            },
            surface: Surface::Root,
        },
        Probe {
            name: "tab",
            build: |size| {
                crate::tabs(
                    crate::TabsProps::props()
                        .value(telar::signal("One"))
                        .label("Sections")
                        .size(size)
                        .children(crate::test_support::tabs_named(&["One", "Two"]))
                        .build(),
                )
            },
            surface: Surface::First(Role::Tab),
        },
        Probe {
            name: "number_input",
            build: |size| {
                crate::number_input(
                    crate::NumberInputProps::props()
                        .label("Amount")
                        .label_hidden(true)
                        .size(size)
                        .build(),
                )
            },
            surface: Surface::Root,
        },
    ];
    probes.push(Probe {
        name: "button with an icon",
        build: |size| {
            crate::button(
                crate::test_support::ghost_ink_button()
                    .icon("lucide:search")
                    .label("Find")
                    .size(size)
                    .build(),
            )
        },
        surface: Surface::First(Role::Button),
    });
    probes
}

/// What one probe measured at one size.
#[derive(Debug)]
struct Measured {
    height: f32,
    radius: Option<BorderRadius>,
}

/// What `build` makes at `size`, alone in a row of an 800×600 window, laid out and mounted on a fresh layout runtime, with the signal its own rect is published through.
fn in_a_row(
    size: ControlSize,
    build: fn(ControlSize) -> Result<Box<dyn LayoutItem>, LayoutError>,
) -> Scoped<(ReadSignal<Rect>, ComponentList)> {
    fresh_layout_runtime();
    set_theme(Distinct);
    scoped(|| {
        let control = build(size).expect("the control builds");
        let rect = layout_signal(control.layout_node()).expect("the control has a node");
        let row = telar::Container::new(
            LayoutStyle::new()
                .flex_row()
                .align(telar::AlignItems::START),
            vec![Box::new(control)],
        )
        .expect("the row builds");
        compute_layout(
            row.layout_node(),
            AvailableSpace::Definite(800.0),
            AvailableSpace::Definite(600.0),
        )
        .expect("the row lays out");
        relayout_if_dirty();
        (rect, ComponentList::new(telar::box_item(row)))
    })
}

fn measure(probe: &Probe, size: ControlSize) -> Measured {
    let mut built = in_a_row(size, probe.build);
    let (rect, tree) = &mut *built;
    let root = rect.get();
    let surface = probe.surface.located(root);
    // A ghost control paints its shape only under the pointer, so every corner is read there.
    if let Some(surface) = surface {
        let (x, y) = center(surface);
        route(tree, &moved(x, y));
    }
    let radius = surface
        .and_then(|surface| crate::test_support::drawn_at(tree, surface))
        .map(|style| style.radius);
    let measured = Measured {
        height: surface.map_or(root.height, |surface| surface.height),
        radius,
    };
    drop(built);
    measured
}

fn expected_height(size: ControlSize) -> f32 {
    fresh_layout_runtime();
    set_theme(Distinct);
    metrics::control_height(size)
}

const SIZES: &[ControlSize] = &[ControlSize::Small, ControlSize::Regular, ControlSize::Large];

#[test]
fn every_single_line_control_is_one_height_and_one_corner_at_every_size() {
    let corner = Some(BorderRadius::all(Distinct.radius_control()));
    let mut failures = Vec::new();
    for probe in probes() {
        for &size in SIZES {
            let height = expected_height(size);
            let measured = measure(&probe, size);
            if (measured.height - height).abs() >= 0.5 || measured.radius != corner {
                failures.push(format!(
                    "`{}` at {size:?}: {measured:?}, want height {height} and corner {corner:?}",
                    probe.name
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A selection control — a checkbox, a radio, a switch — and the box it draws inside its row.
struct Selection {
    name: &'static str,
    build: fn(ControlSize) -> Result<Box<dyn LayoutItem>, LayoutError>,
    role: Role,
    /// The drawn box's size at a given size.
    drawn: fn(ControlSize) -> (f32, f32),
    /// The drawn box's corner at a given size, laid out at `rect`.
    corner: fn(ControlSize, Rect) -> BorderRadius,
}

fn selections() -> Vec<Selection> {
    vec![
        Selection {
            name: "checkbox",
            build: |size| {
                crate::checkbox(
                    crate::CheckboxProps::props()
                        .label("Agree")
                        .size(size)
                        .build(),
                )
            },
            role: Role::CheckBox,
            drawn: |size| (metrics::icon_size(size), metrics::icon_size(size)),
            corner: |size, _| BorderRadius::all(Distinct.radius_item() * size.scale()),
        },
        Selection {
            name: "radio",
            build: |size| {
                crate::radio_group(
                    crate::RadioGroupProps::<i32>::props()
                        .label("Size")
                        .size(size)
                        .children(telar::Children::one(|| {
                            crate::radio(crate::RadioProps::props().value(0).label("Small").build())
                        }))
                        .build(),
                )
            },
            role: Role::Radio,
            drawn: |size| (metrics::icon_size(size), metrics::icon_size(size)),
            corner: |_, rect| metrics::pill(rect),
        },
        Selection {
            name: "switch",
            build: |size| {
                crate::switch(
                    crate::SwitchProps::props()
                        .label("Wi-Fi")
                        .size(size)
                        .build(),
                )
            },
            role: Role::Switch,
            drawn: |size| {
                let (knob, inset) = (metrics::icon_size(size), metrics::gap_xs(size));
                (knob * 2.0 + inset * 2.0, knob + inset * 2.0)
            },
            corner: |_, rect| metrics::pill(rect),
        },
    ]
}

/// Whether a laid-out length is `want` once layout has snapped it to the pixel grid, which moves a fractional length or a center by up to half a pixel.
fn snapped(laid: f32, want: f32) -> bool {
    (laid - want).abs() <= 0.5
}

/// What `selection` asks of `size`, under the probes' theme.
fn expected_box(selection: &Selection, size: ControlSize) -> (f32, f32) {
    fresh_layout_runtime();
    set_theme(Distinct);
    (selection.drawn)(size)
}

/// A selection control's row stands a control height tall at every size, like a button beside it, and the box drawn in it scales with the size, is centered in the row and takes its corner from the theme's roles.
#[test]
fn every_selection_control_stands_a_control_height_tall_with_a_box_scaled_to_the_size() {
    let mut failures = Vec::new();
    for selection in selections() {
        for &size in SIZES {
            let height = expected_height(size);
            let (width, tall) = expected_box(&selection, size);
            let built = in_a_row(size, selection.build);
            let commands = built.1.commands();
            let Some(target) = drawn(selection.role.clone()).into_iter().next() else {
                failures.push(format!(
                    "`{}` at {size:?} exposes no control",
                    selection.name
                ));
                continue;
            };
            if (target.height - height).abs() >= 0.5 {
                failures.push(format!(
                    "`{}` at {size:?} is {} tall, want {height}",
                    selection.name, target.height
                ));
            }
            let painted = commands.iter().find_map(|command| match command {
                DrawCommand::Rect { rect, style, .. }
                    if snapped(rect.width, width) && snapped(rect.height, tall) =>
                {
                    Some((*rect, style.radius))
                }
                _ => None,
            });
            match painted {
                None => failures.push(format!(
                    "`{}` at {size:?} draws no {width}×{tall} box",
                    selection.name
                )),
                Some((rect, radius)) => {
                    let center = rect.y + rect.height / 2.0;
                    let row_center = target.y + target.height / 2.0;
                    if !snapped(center, row_center) {
                        failures.push(format!(
                            "`{}` at {size:?} draws its box off the row's center",
                            selection.name
                        ));
                    }
                    if radius != (selection.corner)(size, rect) {
                        failures.push(format!(
                            "`{}` at {size:?} rounds its box by {radius:?}",
                            selection.name
                        ));
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Lays `item` out in an 800×600 window and draws it until it settles.
fn mounted(item: Box<dyn LayoutItem>) -> ComponentList {
    let window = telar::Container::new(
        LayoutStyle::new()
            .flex_column()
            .align(telar::AlignItems::START),
        vec![item],
    )
    .expect("the window builds");
    compute_layout(
        window.layout_node(),
        AvailableSpace::Definite(800.0),
        AvailableSpace::Definite(600.0),
    )
    .expect("the window lays out");
    let tree = ComponentList::new(telar::box_item(window));
    settle(&tree);
    tree
}

fn settle(tree: &ComponentList) {
    for _ in 0..3 {
        relayout_if_dirty();
        let _ = tree.commands();
    }
}

/// Opens the list the focused trigger drops, from the keyboard.
fn open_from_keyboard(tree: &mut ComponentList) {
    telar::focus::focus_next();
    telar::testing::route(tree, &telar::testing::named(telar::NamedKey::Enter));
}

/// Opens the list of the field typed into that holds the keyboard, from the keyboard.
fn open_typed_into(tree: &mut ComponentList) {
    telar::focus::focus_next();
    telar::testing::route(tree, &telar::testing::named(telar::NamedKey::ArrowDown));
}

fn nothing_to_open(_: &mut ComponentList) {}

/// Two choices, for a select.
fn two_choices() -> crate::Rows<&'static str> {
    crate::test_support::options([("cut", "Cut"), ("copy", "Copy")])
}

fn two_items(size: ControlSize) -> crate::Rows<crate::NoKey> {
    telar::__markup::markup(move |rows| {
        for label in ["Cut", "Copy"] {
            let row = crate::ItemProps::props().label(label).size(size).build();
            telar::__markup::MarkupCall::call(rows, row, crate::item)?;
        }
        Ok(())
    })
}

/// A component that draws rows, how to show them, and where its first row is.
struct Rows {
    name: &'static str,
    build: fn(ControlSize) -> Result<Box<dyn LayoutItem>, LayoutError>,
    open: fn(&mut ComponentList),
    row: Surface,
}

fn row_probes() -> Vec<Rows> {
    #[allow(unused_mut)]
    let mut probes = vec![Rows {
        name: "select",
        build: |size| {
            crate::select(
                crate::SelectProps::<&'static str>::props()
                    .label("Choice")
                    .label_hidden(true)
                    .size(size)
                    .children(two_choices())
                    .build(),
            )
        },
        open: open_from_keyboard,
        row: Surface::First(Role::Option),
    }];
    probes.extend([
        Rows {
            name: "combobox",
            build: |size| {
                crate::combobox(
                    crate::ComboboxProps::<&'static str>::props()
                        .label("Choice")
                        .label_hidden(true)
                        .size(size)
                        .children(two_choices())
                        .build(),
                )
            },
            open: open_typed_into,
            row: Surface::First(Role::Option),
        },
        Rows {
            name: "menu",
            build: |size| {
                crate::menu(
                    crate::MenuProps::props()
                        .trigger(crate::test_support::menu_trigger("Edit"))
                        .size(size)
                        .children(two_items(size))
                        .build(),
                )
            },
            open: open_from_keyboard,
            row: Surface::First(Role::MenuItem),
        },
        Rows {
            name: "context menu",
            build: |size| {
                crate::context_menu(
                    crate::ContextMenuProps::props()
                        .target(crate::test_support::asked(crate::MenuPlace::At((
                            40.0, 30.0,
                        ))))
                        .on_close(|| {})
                        .size(size)
                        .children(two_items(size))
                        .build(),
                )
            },
            open: nothing_to_open,
            row: Surface::First(Role::MenuItem),
        },
    ]);
    probes.push(Rows {
        name: "tree",
        build: |size| {
            crate::tree_view(
                crate::TreeViewProps::props()
                    .items(vec![
                        crate::TreeNode::new("src", "src"),
                        crate::TreeNode::new("lib", "lib.rs"),
                    ])
                    .label("Files")
                    .size(size)
                    .build(),
            )
        },
        open: nothing_to_open,
        row: Surface::First(Role::TreeItem),
    });
    probes.extend([
        Rows {
            name: "list",
            build: |size| {
                crate::list(
                    crate::ListProps::props()
                        .children(telar::__markup::markup(|rows| {
                            let row = |key, label| {
                                crate::ItemProps::props().key(key).label(label).build()
                            };
                            telar::__markup::MarkupCall::call(
                                rows,
                                row("cut", "Cut"),
                                crate::item,
                            )?;
                            telar::__markup::MarkupCall::call(
                                rows,
                                row("copy", "Copy"),
                                crate::item,
                            )
                        }))
                        .label("Edit")
                        .size(size)
                        .build(),
                )
            },
            open: nothing_to_open,
            row: Surface::First(Role::Option),
        },
        Rows {
            name: "table",
            build: |size| {
                crate::table(
                    crate::TableProps::props()
                        .children(telar::__markup::markup(|table| {
                            let name = crate::TableColumnProps::props()
                                .key("name")
                                .label("Name")
                                .fixed(120.0)
                                .build();
                            telar::__markup::MarkupCall::call(table, name, crate::table_column)?;
                            let cells = telar::__markup::markup(|cells| {
                                let file = crate::CellProps::props()
                                    .column("name")
                                    .text("lib.rs")
                                    .build();
                                telar::__markup::MarkupCall::call(cells, file, crate::cell)
                            });
                            let row = crate::TableRowProps::props()
                                .key("a")
                                .children(cells)
                                .build();
                            telar::__markup::MarkupCall::call(table, row, crate::table_row)
                        }))
                        .on_activate(|_| {})
                        .label("Files")
                        .size(size)
                        .build(),
                )
            },
            open: nothing_to_open,
            row: Surface::First(Role::GridCell),
        },
    ]);
    probes
}

fn expected_row_height(size: ControlSize) -> f32 {
    fresh_layout_runtime();
    set_theme(Distinct);
    metrics::row_height(size)
}

/// Every list, menu, select, tree, context menu and data table stands its rows at the one row height of their size, so a menu and the list beside it cannot disagree about how tall a row is.
#[test]
fn every_row_of_every_list_is_the_one_row_height_at_every_size() {
    let mut failures = Vec::new();
    for probe in row_probes() {
        for &size in SIZES {
            let want = expected_row_height(size);
            fresh_layout_runtime();
            set_theme(Distinct);
            let mut built = scoped(|| {
                let item = (probe.build)(size).expect("the rows build");
                let own = layout_signal(item.layout_node()).expect("the rows have a node");
                (own, mounted(Box::new(item)))
            });
            let (own, tree) = &mut *built;
            (probe.open)(tree);
            settle(tree);
            let row = probe.row.located(own.get());
            match row {
                None => failures.push(format!("`{}` at {size:?} shows no row", probe.name)),
                Some(row) if (row.height - want).abs() >= 0.5 => failures.push(format!(
                    "`{}` at {size:?} stands a row {} tall, want {want}",
                    probe.name, row.height
                )),
                Some(_) => {}
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Which corner role a floating panel is rounded by.
#[derive(Clone, Copy, Debug)]
enum Corner {
    Surface,
    Dialog,
}

impl Corner {
    fn radius(self) -> f32 {
        match self {
            Corner::Surface => Distinct.radius_surface(),
            Corner::Dialog => Distinct.radius_dialog(),
        }
    }

    fn other(self) -> Corner {
        match self {
            Corner::Surface => Corner::Dialog,
            Corner::Dialog => Corner::Surface,
        }
    }
}

/// A floating panel, shown, and the role it is rounded by.
struct Panel {
    name: &'static str,
    corner: Corner,
    show: fn() -> Scoped<ComponentList>,
}

fn shown(
    build: impl FnOnce() -> Result<Box<dyn LayoutItem>, LayoutError>,
) -> Scoped<ComponentList> {
    scoped(|| mounted(build().expect("the panel builds")))
}

fn panel_probes() -> Vec<Panel> {
    #[allow(unused_mut)]
    let mut probes = vec![Panel {
        name: "popup",
        corner: Corner::Surface,
        show: || {
            let mut tree = shown(|| {
                crate::select(
                    crate::SelectProps::<&'static str>::props()
                        .label("Choice")
                        .label_hidden(true)
                        .children(two_choices())
                        .build(),
                )
            });
            open_from_keyboard(&mut tree);
            settle(&tree);
            tree
        },
    }];
    probes.extend([
        Panel {
            name: "tooltip",
            corner: Corner::Surface,
            show: || {
                let tree = shown(|| {
                    let trigger = Children::one(|| {
                        let trigger = telar::Container::new(
                            LayoutStyle::new().width(80.0).height(30.0),
                            vec![],
                        )?;
                        Ok(telar::box_item(trigger))
                    });
                    crate::tooltip(
                        crate::TooltipProps::props()
                            .text("Find")
                            .children(trigger)
                            .build(),
                    )
                });
                let mut tree = tree;
                tree.on_event(&telar::testing::moved(40.0, 15.0));
                telar::testing::advance_time(crate::HoverTokens::current().open_delay());
                settle(&tree);
                tree
            },
        },
        Panel {
            name: "toast",
            corner: Corner::Surface,
            show: || {
                let queue = crate::Toasts::new();
                let tree =
                    shown(|| crate::toaster(crate::ToasterProps::props().toasts(queue).build()));
                queue.push(crate::Toast::new("Saved").until_dismissed());
                settle(&tree);
                tree
            },
        },
        Panel {
            name: "context menu",
            corner: Corner::Surface,
            show: || {
                shown(|| {
                    crate::context_menu(
                        crate::ContextMenuProps::props()
                            .target(crate::test_support::asked(crate::MenuPlace::At((
                                40.0, 30.0,
                            ))))
                            .on_close(|| {})
                            .children(two_items(ControlSize::Regular))
                            .build(),
                    )
                })
            },
        },
        Panel {
            name: "dialog",
            corner: Corner::Dialog,
            show: || {
                shown(|| {
                    crate::dialog(
                        crate::DialogProps::props()
                            .open(telar::signal(true))
                            .title("Confirm")
                            .footer(telar::Children::one(|| {
                                crate::button(crate::ButtonProps::props().label("OK").build())
                            }))
                            .build(),
                    )
                })
            },
        },
        Panel {
            name: "drawer",
            corner: Corner::Dialog,
            show: || {
                shown(|| {
                    crate::drawer(
                        crate::DrawerProps::props()
                            .open(telar::signal(true))
                            .title("Filters")
                            .footer(telar::Children::one(|| {
                                crate::button(crate::ButtonProps::props().label("Apply").build())
                            }))
                            .build(),
                    )
                })
            },
        },
        Panel {
            name: "command menu",
            corner: Corner::Dialog,
            show: || {
                shown(|| {
                    crate::command_menu(
                        crate::CommandMenuProps::props()
                            .label("Commands")
                            .open(telar::signal(true))
                            .children(crate::test_support::menu_items(&["Save"]))
                            .build(),
                    )
                })
            },
        },
    ]);
    probes.push(Panel {
        name: "code view",
        corner: Corner::Surface,
        show: || {
            shown(|| {
                crate::code_view(
                    crate::CodeViewProps::props()
                        .label("Code")
                        .code("fn main() {}")
                        .copyable(false)
                        .build(),
                )
            })
        },
    });
    probes
}

/// Every corner a filled box in `tree` is drawn with.
fn filled_corners(tree: &ComponentList) -> Vec<f32> {
    tree.commands()
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Rect { style, .. } if style.fill.is_some() => Some(style.radius),
            _ => None,
        })
        .flat_map(|r| [r.top_left, r.top_right, r.bottom_right, r.bottom_left])
        .collect()
}

/// A panel floating over the page is rounded by the role for what it is — `radius_surface` for one that comes and goes beside what it is about, `radius_dialog` for one that takes the screen's attention — and never by the other one.
#[test]
fn every_floating_panel_rounds_by_its_role() {
    let mut failures = Vec::new();
    for probe in panel_probes() {
        fresh_layout_runtime();
        set_theme(Distinct);
        telar::backend::set_surface_size(telar::Size::new(800.0, 600.0));
        let tree = (probe.show)();
        let corners = filled_corners(&tree);
        let has = |corner: Corner| corners.iter().any(|r| (r - corner.radius()).abs() < 0.01);
        if !has(probe.corner) {
            failures.push(format!(
                "`{}` draws no {:?} corner ({}): {corners:?}",
                probe.name,
                probe.corner,
                probe.corner.radius()
            ));
        }
        if has(probe.corner.other()) {
            failures.push(format!(
                "`{}` draws a {:?} corner where it is a {:?}: {corners:?}",
                probe.name,
                probe.corner.other(),
                probe.corner
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Something a pointer operates, as the sweep of pointer targets mounts it: how to build it at a size and how to show what it holds.
struct Pointed {
    name: &'static str,
    build: fn(ControlSize) -> Result<Box<dyn LayoutItem>, LayoutError>,
    open: fn(&mut ComponentList),
}

/// Every probe above, and the controls drawn smaller than a target that only an outset holds at the smallest one: a selection control with no label or its label hidden, a slider's thumb, a field's clear button, a dialog's or a drawer's close button.
fn pointed() -> Vec<Pointed> {
    let mut pointed: Vec<Pointed> = probes()
        .into_iter()
        // A field of several lines takes presses on its text area alone, which at one row is a line tall inside the frame's padding; growing it reaches into the editor itself.
        .filter(|probe| probe.name != "multiline text_input of one row")
        .map(|probe| Pointed {
            name: probe.name,
            build: probe.build,
            open: nothing_to_open,
        })
        .chain(selections().into_iter().map(|selection| Pointed {
            name: selection.name,
            build: selection.build,
            open: nothing_to_open,
        }))
        .chain(row_probes().into_iter().map(|rows| Pointed {
            name: rows.name,
            build: rows.build,
            open: rows.open,
        }))
        .collect();
    pointed.extend([
        Pointed {
            name: "checkbox with its label hidden",
            build: |size| {
                crate::checkbox(
                    crate::CheckboxProps::props()
                        .label("Select Logo")
                        .label_hidden(true)
                        .size(size)
                        .build(),
                )
            },
            open: nothing_to_open,
        },
        Pointed {
            name: "radio with its label hidden",
            build: |size| {
                crate::radio_group(
                    crate::RadioGroupProps::<i32>::props()
                        .label("Size")
                        .size(size)
                        .children(telar::Children::one(|| {
                            crate::radio(
                                crate::RadioProps::props()
                                    .value(0)
                                    .label("Small")
                                    .label_hidden(true)
                                    .build(),
                            )
                        }))
                        .build(),
                )
            },
            open: nothing_to_open,
        },
        Pointed {
            name: "switch with its label hidden",
            build: |size| {
                crate::switch(
                    crate::SwitchProps::props()
                        .label("Wi-Fi")
                        .label_hidden(true)
                        .size(size)
                        .build(),
                )
            },
            open: nothing_to_open,
        },
        Pointed {
            name: "toggle group",
            build: |size| {
                crate::toggle_group(
                    crate::ToggleGroupProps::props()
                        .label("Align")
                        .value(telar::signal(None::<i32>))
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
                        .size(size)
                        .build(),
                )
            },
            open: nothing_to_open,
        },
        Pointed {
            name: "slider",
            build: |size| {
                crate::slider(
                    crate::SliderProps::props()
                        .value(telar::signal(0.5f32))
                        .label("Volume")
                        .size(size)
                        .build(),
                )
            },
            open: nothing_to_open,
        },
        Pointed {
            name: "text_input for a query, with text",
            build: |size| {
                crate::text_input(
                    searching(size)
                        .value(telar::signal(String::from("lib")))
                        .build(),
                )
            },
            open: nothing_to_open,
        },
    ]);
    pointed.push(Pointed {
        name: "accordion",
        build: |size| {
            crate::accordion(
                crate::AccordionProps::props()
                    .size(size)
                    .children(telar::Children::one(|| {
                        crate::accordion_item(
                            crate::AccordionItemProps::props().title("Details").build(),
                        )
                    }))
                    .build(),
            )
        },
        open: nothing_to_open,
    });
    pointed.push(Pointed {
        name: "dialog",
        build: |size| {
            crate::dialog(
                crate::DialogProps::props()
                    .open(telar::signal(true))
                    .title("Confirm")
                    .size(size)
                    .build(),
            )
        },
        open: nothing_to_open,
    });
    pointed.push(Pointed {
        name: "drawer",
        build: |size| {
            crate::drawer(
                crate::DrawerProps::props()
                    .open(telar::signal(true))
                    .title("Filters")
                    .size(size)
                    .build(),
            )
        },
        open: nothing_to_open,
    });
    pointed.push(Pointed {
        name: "window controls",
        build: |size| {
            crate::window_controls(
                crate::WindowControlsProps::props()
                    .on_close(|| {})
                    .size(size)
                    .build(),
            )
        },
        open: nothing_to_open,
    });
    pointed.push(Pointed {
        name: "color picker",
        build: |size| {
            crate::color_picker(
                crate::ColorPickerProps::props()
                    .alpha(true)
                    .children(telar::Children::new(|| {
                        Ok(vec![crate::toggle_item(
                            crate::ToggleItemProps::props()
                                .value(telar::Color::WHITE)
                                .label("White")
                                .build(),
                        )?])
                    }))
                    .label("Fill")
                    .size(size)
                    .build(),
            )
        },
        open: nothing_to_open,
    });
    pointed
}

/// Every control a pointer operates is found across at least [`telar::MIN_TARGET`] each way at every size, however small it is drawn: what a reader and a target-size check are told its rect is, the drawn box and the part of its grown area it wins against the controls beside it, so a control a neighbor crowds inside its own component fails here.
#[test]
fn every_pointer_target_is_at_least_the_smallest_target_at_every_size() {
    let mut failures = Vec::new();
    for pointed in pointed() {
        for &size in SIZES {
            fresh_layout_runtime();
            set_theme(Distinct);
            telar::backend::set_surface_size(telar::Size::new(800.0, 600.0));
            let mut built = scoped(|| {
                mounted(clear_of_the_edge(
                    (pointed.build)(size).expect("the control builds"),
                ))
            });
            (pointed.open)(&mut built);
            settle(&built);
            let small: Vec<String> = telar::inspect::snapshot(&built.commands())
                .into_iter()
                .filter(|node| node.id.is_some() && node.enabled)
                .filter(|node| {
                    node.rect.width + 0.01 < telar::MIN_TARGET
                        || node.rect.height + 0.01 < telar::MIN_TARGET
                })
                .map(|node| format!("{:?} {:?} {:?}", node.role, node.name, node.rect))
                .collect();
            if !small.is_empty() {
                failures.push(format!(
                    "`{}` at {size:?}: {}",
                    pointed.name,
                    small.join(", ")
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// `item` held [`telar::MIN_TARGET`] in from the window's edges, so the edge of the surface, which no pointer reaches past, cuts nothing the pointer finds it across.
fn clear_of_the_edge(item: Box<dyn LayoutItem>) -> Box<dyn LayoutItem> {
    telar::box_item(
        telar::Container::new(
            LayoutStyle::new()
                .flex_column()
                .align(telar::AlignItems::START)
                .pad(telar::MIN_TARGET),
            vec![item],
        )
        .expect("the margin builds"),
    )
}
