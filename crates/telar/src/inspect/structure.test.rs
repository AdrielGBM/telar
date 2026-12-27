use super::super::a11y::{Report, Rule};
use crate::preview::{Play, PreviewContext, PreviewEntry};
use crate::{
    Accessible, Color, HeadingLevel, LayoutError, LayoutItem, LayoutStyle, NumericValue, RectStyle,
    Role, StyledContainer, Text, TextStyle, box_item,
};

type Item = Box<dyn LayoutItem>;
type Built = Result<Item, LayoutError>;

fn words(text: &'static str) -> Item {
    box_item(
        Text::new(
            move || text.to_string(),
            LayoutStyle::new(),
            || TextStyle::new(16.0, Color::BLACK),
        )
        .unwrap(),
    )
}

fn plain(children: Vec<Item>) -> StyledContainer {
    StyledContainer::new(
        LayoutStyle::new()
            .flex_column()
            .gap(16.0)
            .min_width(64.0)
            .min_height(32.0),
        |_| RectStyle::default(),
        children,
    )
    .unwrap()
}

fn boxed(role: Role, name: &'static str, children: Vec<Item>) -> Item {
    box_item(plain(children).role(role).a11y_label(move || name))
}

fn item(text: &'static str) -> Item {
    box_item(plain(vec![words(text)]).a11y_role(Role::ListItem))
}

fn heading(level: HeadingLevel, text: &'static str) -> Item {
    box_item(plain(vec![words(text)]).role(Role::Heading(level)))
}

fn report(build: fn(&PreviewContext) -> Built) -> Report {
    let entry = PreviewEntry::new("a11y--case--default", "case", "Default", build)
        .bg(Color::WHITE)
        .locale(const { &crate::locale_tag!("en") });
    Play::mount(&entry).unwrap().check_a11y()
}

fn messages(report: &Report, rule: Rule) -> Vec<&str> {
    report
        .of(rule)
        .map(|violation| violation.message.as_str())
        .collect()
}

#[test]
fn a_list_holds_its_items_and_nothing_else_a_reader_is_told() {
    fn ruled(_: &PreviewContext) -> Built {
        let rule = box_item(plain(vec![]).role(Role::Separator));
        Ok(boxed(
            Role::List,
            "Files",
            vec![item("Poster"), rule, item("Colors")],
        ))
    }
    fn quiet(_: &PreviewContext) -> Built {
        let rule = box_item(plain(vec![]).role(Role::Separator).a11y_hidden());
        let wrapped = box_item(plain(vec![item("Colors")]));
        Ok(boxed(
            Role::List,
            "Files",
            vec![item("Poster"), rule, wrapped],
        ))
    }
    let ruled = report(ruled);
    assert_eq!(
        messages(&ruled, Rule::Structure),
        [
            "an unnamed separator stands in list \"Files\", which holds only listitem: a reader counts and walks what it holds by those"
        ],
        "{ruled}"
    );
    let quiet = report(quiet);
    assert!(messages(&quiet, Rule::Structure).is_empty(), "{quiet}");
}

#[test]
fn an_item_outside_any_set_is_reported() {
    fn stray(_: &PreviewContext) -> Built {
        Ok(box_item(plain(vec![item("Poster")])))
    }
    let stray = report(stray);
    assert_eq!(messages(&stray, Rule::Structure).len(), 1, "{stray}");
}

#[test]
fn a_blank_cell_keeps_its_row_whole() {
    fn week(_: &PreviewContext) -> Built {
        let blank = box_item(plain(vec![]).role(Role::Cell));
        let day = box_item(plain(vec![words("1")]).role(Role::Cell));
        let row = box_item(plain(vec![blank, day]).role(Role::Row));
        Ok(boxed(Role::Table, "March", vec![row]))
    }
    let entry = PreviewEntry::new("a11y--case--default", "case", "Default", week).bg(Color::WHITE);
    let play = Play::mount(&entry).unwrap();
    let cells = play
        .snapshot()
        .into_iter()
        .filter(|node| node.role == Role::Cell)
        .count();
    assert_eq!(cells, 2);
}

#[test]
fn a_heading_may_go_one_level_deeper_and_no_more() {
    fn skips(_: &PreviewContext) -> Built {
        Ok(box_item(plain(vec![
            heading(HeadingLevel::One, "Files"),
            heading(HeadingLevel::Three, "Recent"),
        ])))
    }
    fn steps(_: &PreviewContext) -> Built {
        Ok(box_item(plain(vec![
            heading(HeadingLevel::Three, "Files"),
            heading(HeadingLevel::Four, "Recent"),
            heading(HeadingLevel::Two, "Trash"),
        ])))
    }
    let skips = report(skips);
    assert_eq!(messages(&skips, Rule::HeadingOrder).len(), 1, "{skips}");
    let steps = report(steps);
    assert!(messages(&steps, Rule::HeadingOrder).is_empty(), "{steps}");
}

#[test]
fn regions_are_told_apart_by_their_names() {
    fn alike(_: &PreviewContext) -> Built {
        Ok(box_item(plain(vec![
            boxed(Role::Section, "Result", vec![words("One")]),
            boxed(Role::Section, "Result", vec![words("Two")]),
        ])))
    }
    fn apart(_: &PreviewContext) -> Built {
        Ok(box_item(plain(vec![
            boxed(Role::Section, "First result", vec![words("One")]),
            boxed(Role::Section, "Second result", vec![words("Two")]),
            boxed(Role::NamedGroup, "Second result", vec![words("Three")]),
        ])))
    }
    let alike = report(alike);
    assert_eq!(messages(&alike, Rule::Landmark).len(), 1, "{alike}");
    let apart = report(apart);
    assert!(messages(&apart, Rule::Landmark).is_empty(), "{apart}");
}

#[test]
fn a_surface_has_one_main_region_and_it_stands_in_no_other() {
    fn inside(_: &PreviewContext) -> Built {
        let main = boxed(Role::Main, "Files", vec![words("Poster")]);
        Ok(boxed(Role::Section, "Workspace", vec![main]))
    }
    fn beside(_: &PreviewContext) -> Built {
        Ok(box_item(plain(vec![
            boxed(Role::Main, "Files", vec![words("Poster")]),
            boxed(Role::Main, "Trash", vec![words("Colors")]),
        ])))
    }
    fn complemented(_: &PreviewContext) -> Built {
        let aside = boxed(Role::Complementary, "Details", vec![words("2 MB")]);
        Ok(boxed(Role::Main, "Files", vec![aside]))
    }
    for broken in [report(inside), report(beside)] {
        assert_eq!(messages(&broken, Rule::Landmark).len(), 1, "{broken}");
    }
    let complemented = report(complemented);
    assert!(
        messages(&complemented, Rule::Landmark).is_empty(),
        "{complemented}"
    );
}

#[test]
fn a_control_that_leaves_out_its_state_is_reported() {
    fn silent(_: &PreviewContext) -> Built {
        Ok(box_item(plain(vec![
            box_item(plain(vec![words("Sync")]).stop(Role::Switch)),
            box_item(plain(vec![]).stop(Role::Slider).a11y_label(|| "Volume")),
            box_item(
                plain(vec![words("PNG")])
                    .stop(Role::ComboBox)
                    .expanded(|| true)
                    .a11y_label(|| "Format"),
            ),
        ])))
    }
    fn said(_: &PreviewContext) -> Built {
        Ok(box_item(plain(vec![
            box_item(
                plain(vec![words("Sync")])
                    .stop(Role::Switch)
                    .toggled(|| false),
            ),
            box_item(
                plain(vec![])
                    .stop(Role::Slider)
                    .valued(|| NumericValue::new(0.0..=1.0, 0.5).ok())
                    .a11y_label(|| "Volume"),
            ),
            box_item(
                plain(vec![words("PNG")])
                    .stop(Role::ComboBox)
                    .expanded(|| false)
                    .a11y_label(|| "Format"),
            ),
        ])))
    }
    let silent = report(silent);
    assert_eq!(messages(&silent, Rule::MissingState).len(), 3, "{silent}");
    let said = report(said);
    assert!(messages(&said, Rule::MissingState).is_empty(), "{said}");
}
