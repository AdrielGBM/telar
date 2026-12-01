use telar::{
    AvailableSpace, Color, ComponentList, DrawCommand, IntoReading, compute_layout, new_container,
};

use super::*;

/// A row's hint is quieter than the label beside it — which means quieter than whatever that label is written in, not a fixed fraction of the theme's own ink. A menu in a region that declared its color used to get a hint in the theme's near-black however light the rest of the region was.
#[test]
fn a_hint_fades_the_ink_of_the_row_it_trails() {
    crate::test_support::fresh_layout_runtime();
    let row = item(
        ItemProps::props()
            .label("Move")
            .hint("⌘G".into_reading())
            .build(),
    )
    .unwrap();
    let root = new_container(
        LayoutStyle::new().flex_column().width(400.0).height(100.0),
        &[row.layout_node()],
    )
    .unwrap();
    let declared = Color::rgba(0.9, 0.2, 0.1, 1.0);
    telar::declare(root, telar::Declared::default().with_color(declared));
    compute_layout(
        root,
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();

    let tree = ComponentList::new(row);
    let ink = tree
        .commands()
        .iter()
        .find_map(|c| match c {
            DrawCommand::Text { text, style, .. } if text.as_ref() == "⌘G" => {
                Some(style.color.solid_color())
            }
            _ => None,
        })
        .expect("the row drew its hint");
    assert_eq!(ink, declared.with_alpha(shared::QUIET_ALPHA));
}

/// A row of every list is the shared row height at its own size: smaller written small, larger written large, and the same number every other list's rows of that size are.
#[test]
fn a_row_stands_at_the_shared_row_height_at_every_size() {
    use telar::track_layout;

    let height_at = |size: ControlSize| {
        crate::test_support::fresh_layout_runtime();
        let wanted = ListTokens::current().row_height(size);
        let row = item(ItemProps::props().label("Move").size(size).build()).unwrap();
        let rect = track_layout(row.layout_node()).unwrap();
        compute_layout(
            row.layout_node(),
            AvailableSpace::Definite(400.0),
            AvailableSpace::Definite(100.0),
        )
        .unwrap();
        let _tree = ComponentList::new(row);
        (rect.get().height, wanted)
    };
    let sizes = [ControlSize::Small, ControlSize::Regular, ControlSize::Large];
    let heights: Vec<(f32, f32)> = sizes.into_iter().map(height_at).collect();
    for (height, wanted) in &heights {
        assert_eq!(height, wanted, "{heights:?}");
    }
    assert!(
        heights.windows(2).all(|pair| pair[0].0 < pair[1].0),
        "rows grow with their size: {heights:?}"
    );
}

/// Rows of a list searched by typing, laid out in a window of their own, with the query they are searched by.
struct Searched {
    query: RwSignal<String>,
    tree: ComponentList,
}

impl Searched {
    fn of(rows: Children) -> Self {
        crate::test_support::fresh_layout_runtime();
        let query = signal(String::new());
        let list = ListContext::new(
            Handler::from(|_: usize| {}),
            signal(None),
            None,
            None,
            Some(query),
        );
        let column = Container::column(rows.build_with(list.clone()).unwrap()).unwrap();
        list.claimed_all();
        let root = new_container(
            LayoutStyle::new().flex_column().width(400.0).height(600.0),
            &[column.layout_node()],
        )
        .unwrap();
        compute_layout(
            root,
            AvailableSpace::Definite(400.0),
            AvailableSpace::Definite(600.0),
        )
        .unwrap();
        Self {
            query,
            tree: ComponentList::new(box_item(column)),
        }
    }

    /// The rows, rules and groups a reader finds once `query` is typed, a group by its name.
    fn read(&self, query: &str) -> Vec<(Role, String)> {
        self.query.set(query.to_owned());
        telar::relayout_if_dirty();
        telar::inspect::snapshot(&self.tree.commands())
            .into_iter()
            .filter_map(|node| match node.role {
                Role::FieldGroup => Some((node.role, node.name)),
                Role::Separator => Some((node.role, String::new())),
                Role::MenuItem => Some((node.role, node.name)),
                _ => None,
            })
            .collect()
    }
}

fn row(
    label: &'static str,
    keywords: &'static [&'static str],
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    item(
        ItemProps::props()
            .label(label)
            .keywords(
                keywords
                    .iter()
                    .map(|word| word.to_string())
                    .collect::<Vec<_>>(),
            )
            .build(),
    )
}

fn rule() -> Result<Box<dyn LayoutItem>, LayoutError> {
    crate::separator(crate::SeparatorProps::props().build())
}

fn named_group(label: &'static str, rows: Children) -> Result<Box<dyn LayoutItem>, LayoutError> {
    group(GroupProps::props().label(label).children(rows).build())
}

fn rows(build: impl Fn() -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> + 'static) -> Children {
    Children::new(build)
}

fn said(role: Role, name: &str) -> (Role, String) {
    (role, name.to_owned())
}

fn row_read(name: &str) -> (Role, String) {
    said(Role::MenuItem, name)
}

fn rule_read() -> (Role, String) {
    said(Role::Separator, "")
}

/// A rule stands only between rows the search shows: none before the first of them or after the last, and one where several would meet. Only Apple and Damson are found by "kept", and Cherry alone by "alone".
#[test]
fn a_rule_stands_only_between_rows_the_search_shows() {
    let searched = Searched::of(rows(|| {
        Ok(vec![
            row("Apple", &["kept"])?,
            row("Banana", &[])?,
            rule()?,
            row("Cherry", &["alone"])?,
            rule()?,
            row("Damson", &["kept"])?,
        ])
    }));
    assert_eq!(
        searched.read("kept"),
        [row_read("Apple"), rule_read(), row_read("Damson")]
    );
    assert_eq!(searched.read("alone"), [row_read("Cherry")]);
    assert_eq!(
        searched.read("").len(),
        6,
        "with nothing typed every row and rule shows"
    );
}

/// A group the search finds none of the rows of is hidden with its heading and its rule, and the group after it keeps its own rule.
#[test]
fn a_group_the_search_finds_nothing_in_is_hidden_with_its_heading_and_rule() {
    let searched = Searched::of(rows(|| {
        Ok(vec![
            named_group(
                "Fruit",
                rows(|| Ok(vec![row("Apple", &["kept"])?, row("Banana", &[])?])),
            )?,
            named_group("Berries", rows(|| Ok(vec![row("Cherry", &[])?])))?,
            named_group("Plums", rows(|| Ok(vec![row("Damson", &["kept"])?])))?,
        ])
    }));
    assert_eq!(
        searched.read("kept"),
        [
            said(Role::FieldGroup, "Fruit"),
            row_read("Apple"),
            said(Role::FieldGroup, "Plums"),
            rule_read(),
            row_read("Damson"),
        ]
    );
    assert_eq!(
        searched.read("cherry"),
        [said(Role::FieldGroup, "Berries"), row_read("Cherry")]
    );
}

/// Rows written straight after a group the search hides meet the rows before it with no rule, as they did the group.
#[test]
fn rows_after_a_hidden_group_take_no_rule_from_it() {
    let searched = Searched::of(rows(|| {
        Ok(vec![
            row("Apple", &["kept"])?,
            named_group("Berries", rows(|| Ok(vec![row("Cherry", &[])?])))?,
            row("Damson", &["kept"])?,
        ])
    }));
    assert_eq!(searched.read("kept"), [row_read("Apple"), row_read("Damson")]);
}
