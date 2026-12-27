use telar::testing::Scoped;
use telar::{
    Canvas, Color, ComponentList, DrawCommand, RectStyle, RenderNode, Role, RwSignal, signal,
};

use super::*;
use crate::*;

type Built = Result<Box<dyn LayoutItem>, LayoutError>;
type OpenMark = Template<Reactive<bool>>;

/// What the tests hand an `open_mark`, no color of the catalog's.
const HANDED: Color = Color::rgb(1.0, 0.0, 1.0);

fn opening(open: RwSignal<bool>, control: impl Fn() -> Built + 'static) -> Built {
    let trigger = Children::one(control);
    collapsible(
        CollapsibleProps::props()
            .open(open)
            .trigger(trigger)
            .build(),
    )
}

fn button_in(open: RwSignal<bool>, mark: OpenMark) -> Built {
    opening(open, move || {
        button(ButtonProps::props().label("Layers").open_mark(mark).build())
    })
}

fn tag_in(open: RwSignal<bool>, mark: OpenMark) -> Built {
    opening(open, move || {
        tag(TagProps::props().label("Layers").open_mark(mark).build())
    })
}

fn card_in(open: RwSignal<bool>, mark: OpenMark) -> Built {
    opening(open, move || {
        card(CardProps::props().title("Layers").open_mark(mark).build())
    })
}

fn list_in(open: RwSignal<bool>, mark: OpenMark) -> Built {
    opening(open, move || {
        let rows: Rows<&str> = telar::__markup::markup(|rows| {
            let row = ItemProps::props().key("layers").label("Layers").build();
            telar::__markup::MarkupCall::call(rows, row, item)
        });
        let list = list(
            ListProps::props()
                .label("Panels")
                .children(rows)
                .open_mark(mark)
                .build(),
        )?;
        let framed = Container::new(LayoutStyle::column().height(60.0), vec![list])?;
        Ok(box_item(framed))
    })
}

fn activity_item_in(open: RwSignal<bool>, mark: OpenMark) -> Built {
    opening(open, move || {
        activity_item(
            ActivityItemProps::props()
                .label("Layers")
                .open_mark(mark)
                .build(),
        )
    })
}

fn breadcrumb_item_in(open: RwSignal<bool>, mark: OpenMark) -> Built {
    let crumb = Children::one(move || {
        breadcrumb_item(
            BreadcrumbItemProps::props()
                .label("Layers")
                .open_mark(mark)
                .build(),
        )
    });
    let crumbs = Children::new(move || {
        crumb.build_with_membership(TriggerContext::disclosure(open.into(), Reactive::default()))
    });
    breadcrumb(BreadcrumbProps::props().children(crumbs).build())
}

fn accordion_item_in(open: RwSignal<bool>, mark: OpenMark) -> Built {
    accordion_item(
        AccordionItemProps::props()
            .title("Layers")
            .open(open)
            .open_mark(mark)
            .build(),
    )
}

fn navigation_menu_item_in(open: RwSignal<bool>, mark: OpenMark) -> Built {
    let items = Children::one(move || {
        let panel = Children::one(|| Ok(box_item(Container::new(LayoutStyle::new(), vec![])?)));
        let item = NavigationMenuItemProps::props().label("Layers").open(open);
        navigation_menu_item(item.children(panel).open_mark(mark).build())
    });
    navigation_menu(
        NavigationMenuProps::props()
            .label("Main")
            .children(items)
            .build(),
    )
}

fn below() -> Children {
    Children::one(|| sidebar_item(SidebarItemProps::props().label("Shapes").build()))
}

fn sidebar_group_in(open: RwSignal<bool>, mark: OpenMark) -> Built {
    let group = SidebarGroupProps::props()
        .label("Layers")
        .collapsible(true)
        .open(open);
    sidebar_group(group.children(below()).open_mark(mark).build())
}

fn sidebar_item_in(open: RwSignal<bool>, mark: OpenMark) -> Built {
    let item = SidebarItemProps::props().label("Layers").open(open);
    sidebar_item(item.children(below()).open_mark(mark).build())
}

fn sidebar_link_in(open: RwSignal<bool>, mark: OpenMark) -> Built {
    let item = SidebarItemProps::props().label("Layers").open(open);
    let to = telar::Location::root().segment("layers");
    sidebar_item(item.to(to).children(below()).open_mark(mark).build())
}

fn tree_view_in(open: RwSignal<bool>, mark: OpenMark) -> Built {
    let branch = TreeNode::new("layers", "Layers").with_children([TreeNode::new("shape", "Shape")]);
    let expanded = signal(std::collections::HashSet::new());
    telar::effect(move || {
        let shown = open.get().then_some("layers");
        expanded.set(shown.into_iter().collect());
    });
    let tree = TreeViewProps::props().label("Layers").items(vec![branch]);
    let tree = tree_view(tree.expanded(expanded).open_mark(mark).build())?;
    let framed = Container::new(LayoutStyle::column().height(120.0), vec![tree])?;
    Ok(box_item(framed))
}

type Control = (&'static str, fn(RwSignal<bool>, OpenMark) -> Built);

/// Everything that draws a mark saying it opens something and takes another in its place.
const CONTROLS: [Control; 12] = [
    ("button", button_in),
    ("tag", tag_in),
    ("card", card_in),
    ("list", list_in),
    ("activity_item", activity_item_in),
    ("breadcrumb_item", breadcrumb_item_in),
    ("accordion_item", accordion_item_in),
    ("navigation_menu_item", navigation_menu_item_in),
    ("sidebar_group", sidebar_group_in),
    ("sidebar_item", sidebar_item_in),
    ("sidebar_item with a `to`", sidebar_link_in),
    ("tree_view", tree_view_in),
];

/// A control drawn with what its `open_mark` is handed, whatever runs as it is built stopped as this goes.
struct Shown(Scoped<ComponentList>);

impl Shown {
    fn new(build: impl FnOnce() -> Built) -> Self {
        crate::test_support::fresh_layout_runtime();
        let shown = Self(telar::testing::scoped(|| {
            let row = Container::new(LayoutStyle::column().width(300.0), vec![build().unwrap()]);
            let row = row.unwrap();
            telar::testing::lay_out(row.layout_node(), 300.0, 400.0);
            ComponentList::new(row)
        }));
        shown.settle();
        shown
    }

    fn settle(&self) {
        for _ in 0..3 {
            let _ = self.0.commands();
            telar::relayout_if_dirty();
        }
    }

    /// How many of the catalog's marks are drawn.
    fn marks(&self) -> usize {
        let commands = self.0.commands();
        let paths = commands.iter();
        paths
            .filter(|command| matches!(command, DrawCommand::Path { .. }))
            .count()
    }

    /// The width of what was handed, where it is drawn.
    fn handed(&self) -> Option<f32> {
        self.0.commands().iter().find_map(|command| match command {
            DrawCommand::Rect { rect, style } => {
                let fill = style.fill.as_ref()?.solid_color();
                (fill == HANDED).then_some(rect.width)
            }
            _ => None,
        })
    }

    fn heard(&self) -> Vec<(Role, String, Option<bool>)> {
        telar::inspect::snapshot(&self.0.commands())
            .into_iter()
            .map(|node| (node.role, node.name, node.expanded))
            .collect()
    }
}

/// A mark eight wide while what it marks is open, and four while it is shut.
fn block() -> OpenMark {
    Template::one(|open: Reactive<bool>| {
        let style = move || {
            LayoutStyle::new()
                .height(4.0)
                .width(if open.get() { 8.0 } else { 4.0 })
        };
        let canvas = Canvas::new(style(), |rect| {
            RenderNode::rect(rect, RectStyle::filled(HANDED, 0.0))
        })?;
        telar::style_follows(canvas.layout_node(), style);
        Ok(box_item(canvas))
    })
}

#[test]
fn a_control_that_opens_something_draws_the_catalogs_mark_by_itself() {
    for (name, control) in CONTROLS {
        let shown = Shown::new(|| control(signal(false), Template::default()));
        assert_eq!((shown.marks(), shown.handed()), (1, None), "{name}");
    }
}

#[test]
fn an_open_mark_stands_in_the_catalogs_place_and_reads_whether_it_is_open() {
    for (name, control) in CONTROLS {
        let open = signal(false);
        let shown = Shown::new(|| control(open, block()));
        assert_eq!((shown.marks(), shown.handed()), (0, Some(4.0)), "{name}");
        open.set(true);
        shown.settle();
        assert_eq!(shown.handed(), Some(8.0), "{name} once it is open");
    }
}

#[test]
fn an_empty_open_mark_leaves_the_mark_out() {
    for (name, control) in CONTROLS {
        let shown = Shown::new(|| control(signal(false), Template::empty()));
        assert_eq!((shown.marks(), shown.handed()), (0, None), "{name}");
    }
}

#[test]
fn a_control_is_heard_alike_whatever_its_open_mark() {
    for (name, control) in CONTROLS {
        for is_open in [false, true] {
            let heard =
                |mark: fn() -> OpenMark| Shown::new(|| control(signal(is_open), mark())).heard();
            let own = heard(Template::default);
            assert!(
                own.iter().any(|(_, name, _)| name == "Layers"),
                "{name}: {own:?}"
            );
            assert_eq!(heard(block), own, "{name} with a mark of its own");
            assert_eq!(heard(Template::empty), own, "{name} with none");
        }
    }
}

#[test]
fn an_open_mark_is_drawn_only_by_a_control_that_opens_something() {
    let alone = Shown::new(|| {
        button(
            ButtonProps::props()
                .label("Save")
                .open_mark(block())
                .build(),
        )
    });
    assert_eq!(alone.handed(), None);
    drop(alone);

    let trigger = Children::one(|| {
        button(
            ButtonProps::props()
                .label("Rename")
                .open_mark(block())
                .build(),
        )
    });
    let dialog = || {
        let props = DialogProps::props().title("Rename").open(signal(false));
        dialog(props.trigger(trigger).build())
    };
    let shown = Shown::new(dialog);
    assert_eq!(
        shown.handed(),
        Some(4.0),
        "a dialog's trigger has no mark by itself"
    );
}

/// How wide the control `build` makes is, in a row it may be narrower than.
fn control_width(build: impl FnOnce() -> Built) -> f32 {
    let _shown = Shown::new(|| {
        let row = Container::new(LayoutStyle::row(), vec![build()?])?;
        Ok(box_item(row))
    });
    crate::test_support::drawn(Role::Button)[0].width
}

#[test]
fn a_mark_left_out_takes_no_room() {
    let shut = || signal(false);
    let button_alone = control_width(|| button(ButtonProps::props().label("Layers").build()));
    assert_eq!(
        control_width(|| button_in(shut(), Template::empty())),
        button_alone
    );
    assert!(control_width(|| button_in(shut(), Template::default())) > button_alone);

    let card_alone =
        control_width(|| card(CardProps::props().title("Layers").on_press(|_| {}).build()));
    assert_eq!(
        control_width(|| card_in(shut(), Template::empty())),
        card_alone
    );
}
