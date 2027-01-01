use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use super::*;
use crate::preview::{Play, PreviewContext, PreviewEntry};
use crate::{
    Accessible, Border, CellSize, Clip, ClippedItem, Container, Declared, FixedLayer, LayoutError,
    LayoutGrid, LayoutItem, LayoutStyle, PathData, PathStyle, Point, RectStyle, ShapeStyle,
    StyledContainer, Text, TextRun, TextStyle, box_item,
};

type Built = Result<Box<dyn LayoutItem>, LayoutError>;

const INK: Color = Color::BLACK;
const PAPER: Color = Color::WHITE;
/// 3.04:1 on white: enough for large text and not for body text.
const GRAY: Color = Color::rgb(148.0 / 255.0, 148.0 / 255.0, 148.0 / 255.0);

fn label(text: &'static str, size: f32, color: Color) -> Box<dyn LayoutItem> {
    box_item(
        Text::new(
            move || text.to_string(),
            LayoutStyle::new(),
            move || TextStyle::new(size, color),
        )
        .unwrap(),
    )
}

fn button(text: Option<&'static str>, width: f32, height: f32) -> Box<dyn LayoutItem> {
    let children = text
        .map(|text| label(text, 12.0, INK))
        .into_iter()
        .collect();
    box_item(
        StyledContainer::new(
            LayoutStyle::new().width(width).height(height),
            |_| RectStyle::default(),
            children,
        )
        .unwrap()
        .stop(Role::Button)
        .on_press(|_| {}),
    )
}

fn square() -> crate::Path {
    let data = Arc::new(PathData::polygon(&[
        Point::new(0.0, 0.0),
        Point::new(32.0, 0.0),
        Point::new(32.0, 32.0),
        Point::new(0.0, 32.0),
    ]));
    crate::Path::new(LayoutStyle::new().width(32.0).height(32.0), move |_| {
        (Arc::clone(&data), PathStyle::default().with_fill(INK))
    })
    .unwrap()
}

fn column(children: Vec<Box<dyn LayoutItem>>) -> Built {
    Ok(box_item(Container::new(
        LayoutStyle::new().flex_column().gap(16.0),
        children,
    )?))
}

fn row(style: LayoutStyle, children: Vec<Box<dyn LayoutItem>>) -> Built {
    Ok(box_item(Container::new(style, children)?))
}

fn report(build: fn(&PreviewContext) -> Built) -> Report {
    report_of(entry(build).locale(const { &crate::locale_tag!("en") }))
}

fn entry(build: fn(&PreviewContext) -> Built) -> PreviewEntry {
    PreviewEntry::new("a11y--case--default", "case", "Default", build).bg(PAPER)
}

fn report_of(entry: PreviewEntry) -> Report {
    Play::mount(&entry).unwrap().check_a11y()
}

fn found(report: &Report, rule: Rule) -> usize {
    report.of(rule).count()
}

#[test]
fn a_cell_of_a_grid_may_be_blank() {
    fn blank(_: &PreviewContext) -> Built {
        let cell = StyledContainer::new(
            LayoutStyle::new().width(40.0).height(40.0),
            |_| RectStyle::default(),
            Vec::new(),
        )?;
        column(vec![box_item(cell.stop(Role::GridCell).on_press(|_| {}))])
    }
    assert_eq!(found(&report(blank), Rule::UnnamedControl), 0);
}

#[test]
fn a_control_that_draws_no_words_is_unnamed() {
    fn icon_only(_: &PreviewContext) -> Built {
        column(vec![button(None, 40.0, 40.0)])
    }
    fn labeled(_: &PreviewContext) -> Built {
        column(vec![button(Some("Save"), 40.0, 40.0)])
    }
    fn named_by_the_app(_: &PreviewContext) -> Built {
        column(vec![button(None, 40.0, 40.0).a11y_label(|| "Save")])
    }
    fn inside_a_named_box(_: &PreviewContext) -> Built {
        let named = Container::new(LayoutStyle::new(), vec![button(None, 40.0, 40.0)])?
            .a11y_label(|| "Save");
        column(vec![box_item(named)])
    }
    assert_eq!(found(&report(icon_only), Rule::UnnamedControl), 1);
    assert_eq!(found(&report(labeled), Rule::UnnamedControl), 0);
    assert_eq!(found(&report(named_by_the_app), Rule::UnnamedControl), 0);
    assert_eq!(
        found(&report(inside_a_named_box), Rule::UnnamedControl),
        1,
        "a box around a control names the box, never the control"
    );
}

fn chart() -> crate::Canvas {
    crate::Canvas::new(LayoutStyle::new().width(120.0).height(80.0), |rect| {
        let bar = |x: f32, height: f32| {
            let data = PathData::polygon(&[
                Point::new(x, rect.height - 16.0 - height),
                Point::new(x + 20.0, rect.height - 16.0 - height),
                Point::new(x + 20.0, rect.height - 16.0),
                Point::new(x, rect.height - 16.0),
            ]);
            crate::RenderNode::path(Arc::new(data), PathStyle::default().with_fill(INK))
        };
        crate::RenderNode::group([
            bar(10.0, 40.0),
            bar(50.0, 24.0),
            crate::RenderNode::text(
                "Jan  Feb",
                Rect::new(10.0, rect.height - 14.0, 100.0, 14.0),
                TextStyle::new(11.0, INK),
            ),
        ])
    })
    .unwrap()
}

fn heard(play: &Play) -> Vec<(Role, String)> {
    play.snapshot()
        .into_iter()
        .map(|node| (node.role, node.name))
        .collect()
}

#[test]
fn a_named_canvas_is_one_picture_whatever_it_draws() {
    fn named(_: &PreviewContext) -> Built {
        column(vec![box_item(chart().a11y_label(|| "Sales by month"))])
    }
    let entry = entry(named).locale(const { &crate::locale_tag!("en") });
    let play = Play::mount(&entry).unwrap();
    assert_eq!(
        heard(&play),
        [(Role::Drawing, "Sales by month".to_string())],
        "the bars and the words drawn under them are the one picture its name stands for"
    );
    assert!(play.check_a11y().is_clean(), "{}", play.check_a11y());
}

#[test]
fn an_unnamed_canvas_is_reported_once_and_its_words_are_not_read() {
    fn bare(_: &PreviewContext) -> Built {
        column(vec![box_item(chart())])
    }
    let entry = entry(bare).locale(const { &crate::locale_tag!("en") });
    let play = Play::mount(&entry).unwrap();
    assert_eq!(heard(&play), []);
    assert_eq!(found(&play.check_a11y(), Rule::UnnamedPicture), 1);
}

#[test]
fn a_canvas_is_a_picture_whatever_shapes_it_paints() {
    fn meter() -> Result<crate::Canvas, LayoutError> {
        crate::Canvas::new(LayoutStyle::new().width(120.0).height(12.0), |rect| {
            crate::RenderNode::group([
                crate::RenderNode::rect(rect, RectStyle::default().with_fill(GRAY)),
                crate::RenderNode::rect(
                    Rect::new(0.0, 0.0, rect.width * 0.4, rect.height),
                    RectStyle::default().with_fill(INK),
                ),
            ])
        })
    }
    fn bare(_: &PreviewContext) -> Built {
        column(vec![box_item(meter()?)])
    }
    fn named(_: &PreviewContext) -> Built {
        column(vec![box_item(meter()?.a11y_label(|| "40% full"))])
    }
    assert_eq!(found(&report(bare), Rule::UnnamedPicture), 1);
    assert_eq!(found(&report(named), Rule::UnnamedPicture), 0);
}

#[cfg(feature = "svg")]
#[test]
fn a_named_svg_is_one_picture() {
    fn named(_: &PreviewContext) -> Built {
        let shape = |points: &[Point]| crate::VectorCommand::Path {
            data: Arc::new(PathData::polygon(points)),
            style: Arc::new(PathStyle::default().with_fill(INK)),
            unit: 1.0,
        };
        let data = Arc::new(crate::SvgData::from_baked_vector(
            (24.0, 24.0),
            vec![
                shape(&[
                    Point::new(2.0, 2.0),
                    Point::new(22.0, 2.0),
                    Point::new(12.0, 22.0),
                ]),
                shape(&[
                    Point::new(10.0, 6.0),
                    Point::new(14.0, 6.0),
                    Point::new(12.0, 10.0),
                ]),
            ],
        ));
        let svg = crate::Svg::new(
            LayoutStyle::new(),
            move || Arc::clone(&data),
            || None,
            || crate::ObjectFit::Contain,
        )?;
        column(vec![box_item(svg.a11y_label(|| "Warning"))])
    }
    let entry = entry(named).locale(const { &crate::locale_tag!("en") });
    let play = Play::mount(&entry).unwrap();
    assert_eq!(heard(&play), [(Role::Drawing, "Warning".to_string())]);
    assert!(play.check_a11y().is_clean(), "{}", play.check_a11y());
}

#[test]
fn a_picture_needs_a_name_or_to_be_hidden() {
    fn bare(_: &PreviewContext) -> Built {
        column(vec![box_item(square())])
    }
    fn named(_: &PreviewContext) -> Built {
        column(vec![box_item(square().a11y_label(|| "Logo"))])
    }
    fn hidden(_: &PreviewContext) -> Built {
        column(vec![box_item(square().a11y_hidden())])
    }
    fn hidden_with_its_group(_: &PreviewContext) -> Built {
        column(vec![box_item(
            Container::new(LayoutStyle::new(), vec![box_item(square())])?.a11y_hidden(),
        )])
    }
    fn inside_a_control(_: &PreviewContext) -> Built {
        column(vec![box_item(
            StyledContainer::new(
                LayoutStyle::new().width(48.0).height(48.0),
                |_| RectStyle::default(),
                vec![box_item(square()), label("Save", 12.0, INK)],
            )?
            .stop(Role::Button)
            .on_press(|_| {}),
        )])
    }
    fn inside_a_control_under_a_dialog(_: &PreviewContext) -> Built {
        let control = StyledContainer::new(
            LayoutStyle::new().width(48.0).height(48.0),
            |_| RectStyle::default(),
            vec![box_item(square()), label("Save", 12.0, INK)],
        )?
        .stop(Role::Button)
        .on_press(|_| {});
        let dialog = crate::Overlay::new(LayoutStyle::new().flex_column(), || {
            Ok(vec![button(Some("Close"), 48.0, 48.0)])
        })?;
        column(vec![box_item(control), box_item(dialog)])
    }
    assert_eq!(found(&report(bare), Rule::UnnamedPicture), 1);
    assert_eq!(found(&report(named), Rule::UnnamedPicture), 0);
    assert_eq!(found(&report(hidden), Rule::UnnamedPicture), 0);
    assert_eq!(
        found(&report(hidden_with_its_group), Rule::UnnamedPicture),
        0
    );
    assert_eq!(found(&report(inside_a_control), Rule::UnnamedPicture), 0);
    assert_eq!(
        found(
            &report(inside_a_control_under_a_dialog),
            Rule::UnnamedPicture
        ),
        0,
        "a picture stays its control's while a dialog keeps a reader away from both"
    );
}

#[test]
fn faint_body_text_fails_contrast_where_the_same_ink_passes_as_large_text() {
    fn faint_body(_: &PreviewContext) -> Built {
        column(vec![label("Fine print", 14.0, GRAY)])
    }
    fn faint_large(_: &PreviewContext) -> Built {
        column(vec![label("Heading", 24.0, GRAY)])
    }
    fn dark_body(_: &PreviewContext) -> Built {
        column(vec![label("Body", 14.0, INK)])
    }
    let report_of_faint = report(faint_body);
    let violations: Vec<&Violation> = report_of_faint.of(Rule::Contrast).collect();
    assert_eq!(violations.len(), 1, "{report_of_faint}");
    assert!(violations[0].message.contains("Fine print"));
    assert_eq!(found(&report(faint_large), Rule::Contrast), 0);
    assert_eq!(found(&report(dark_body), Rule::Contrast), 0);
}

#[test]
fn contrast_is_measured_against_the_fill_behind_the_text() {
    fn light_on_dark(_: &PreviewContext) -> Built {
        column(vec![box_item(StyledContainer::new(
            LayoutStyle::new().pad(8.0),
            |_| RectStyle::default().with_fill(INK),
            vec![label("Inverted", 14.0, PAPER)],
        )?)])
    }
    fn gray_on_a_translucent_veil(_: &PreviewContext) -> Built {
        column(vec![box_item(StyledContainer::new(
            LayoutStyle::new().pad(8.0),
            |_| RectStyle::default().with_fill(Color::rgba(0.0, 0.0, 0.0, 0.5)),
            vec![label("Veiled", 24.0, GRAY)],
        )?)])
    }
    assert_eq!(found(&report(light_on_dark), Rule::Contrast), 0);
    assert_eq!(
        found(&report(gray_on_a_translucent_veil), Rule::Contrast),
        1,
        "gray on white darkened by half no longer reaches 3:1"
    );
}

#[test]
fn each_run_of_a_text_is_measured_in_its_own_ink_on_its_own_ground() {
    fn runs(spans: Vec<TextRun>) -> Built {
        let body = |_: TextStyle| TextStyle::new(14.0, INK);
        column(vec![box_item(Text::runs(spans, LayoutStyle::new(), body)?)])
    }
    fn said(words: &'static str) -> TextRun {
        TextRun::new(move || words.to_string())
    }
    fn readable(_: &PreviewContext) -> Built {
        runs(vec![
            said("Plain and then "),
            said("in the middle, reversed")
                .declaring(|| Declared::default().with_color(PAPER))
                .fill(|| INK),
            said(" and on"),
        ])
    }
    fn unreadable(_: &PreviewContext) -> Built {
        runs(vec![
            said("Plain and "),
            said("faint").declaring(|| Declared::default().with_color(GRAY)),
            said(" and "),
            said("lost").fill(|| INK),
        ])
    }
    let report_of_readable = report(readable);
    assert_eq!(
        found(&report_of_readable, Rule::Contrast),
        0,
        "{report_of_readable}"
    );
    let report_of_unreadable = report(unreadable);
    let told: Vec<&str> = report_of_unreadable
        .of(Rule::Contrast)
        .map(|violation| violation.message.as_str())
        .collect();
    assert_eq!(told.len(), 2, "{told:?}");
    assert!(
        told[0].contains("faint") && told[1].contains("lost"),
        "{told:?}"
    );
}

/// Two buttons `side` across and `gap` apart in a strip that clips them, or in a plain row.
fn pair(side: f32, gap: f32, clipped: bool) -> Built {
    let pair = row(
        LayoutStyle::new().flex_row().gap(gap),
        vec![button(Some("A"), side, side), button(Some("B"), side, side)],
    )?;
    column(vec![match clipped {
        true => box_item(ClippedItem::new(pair, Clip::both())),
        false => pair,
    }])
}

/// Two 16 px buttons 2 px apart each win only their own side of the gap, so the pointer finds neither across the minimum target, and each is within reach of the other.
#[test]
fn small_targets_fail_only_when_something_else_is_within_reach() {
    fn crowded(_: &PreviewContext) -> Built {
        pair(16.0, 2.0, false)
    }
    fn spaced(_: &PreviewContext) -> Built {
        pair(16.0, 40.0, false)
    }
    fn large(_: &PreviewContext) -> Built {
        pair(32.0, 0.0, false)
    }
    assert_eq!(found(&report(crowded), Rule::TargetSize), 2);
    assert_eq!(found(&report(spaced), Rule::TargetSize), 0);
    assert_eq!(found(&report(large), Rule::TargetSize), 0);
}

/// Two 16 px buttons 8 px apart each have room for the minimum target the pointer finds them across, unless a clip around them takes it away.
#[test]
fn a_small_control_is_measured_by_the_minimum_target_the_pointer_finds_it_across() {
    fn room(_: &PreviewContext) -> Built {
        pair(16.0, 8.0, false)
    }
    fn clipped(_: &PreviewContext) -> Built {
        pair(16.0, 8.0, true)
    }
    assert_eq!(found(&report(room), Rule::TargetSize), 0);
    assert_eq!(found(&report(clipped), Rule::TargetSize), 2);
}

/// A list a layer fixed over the page draws over the small control that opened it, as a select's long list opens over its trigger: the trigger is covered while the list is open, not crowded by it.
#[test]
fn a_list_drawn_over_its_trigger_does_not_crowd_it() {
    fn open(_: &PreviewContext) -> Built {
        let padding = crate::preview::host::PAGE_PADDING;
        let list = FixedLayer::new(
            LayoutStyle::new()
                .flex_column()
                .pad_top(padding)
                .pad_left(padding),
            || {
                Ok(vec![
                    button(Some("First"), 80.0, 24.0),
                    button(Some("Second"), 80.0, 24.0),
                ])
            },
        )?;
        column(vec![button(Some("Open"), 16.0, 16.0), box_item(list)])
    }
    assert_eq!(found(&report(open), Rule::TargetSize), 0);
}

#[test]
fn a_tab_stop_hidden_from_readers_is_reported() {
    fn hidden(_: &PreviewContext) -> Built {
        column(vec![box_item(
            Container::new(LayoutStyle::new(), vec![button(Some("Ghost"), 40.0, 40.0)])?
                .a11y_hidden(),
        )])
    }
    fn shown(_: &PreviewContext) -> Built {
        column(vec![button(Some("Shown"), 40.0, 40.0)])
    }
    assert_eq!(found(&report(hidden), Rule::HiddenFocusable), 1);
    assert_eq!(found(&report(shown), Rule::HiddenFocusable), 0);
}

#[test]
fn tab_moving_back_against_the_reading_order_is_reported() {
    fn reversed(_: &PreviewContext) -> Built {
        column(vec![row(
            LayoutStyle::new().flex_row_reverse(),
            vec![
                button(Some("Second"), 40.0, 40.0),
                button(Some("First"), 40.0, 40.0),
            ],
        )?])
    }
    fn in_order(_: &PreviewContext) -> Built {
        column(vec![
            row(
                LayoutStyle::new().flex_row(),
                vec![
                    button(Some("One"), 40.0, 40.0),
                    button(Some("Two"), 40.0, 40.0),
                ],
            )?,
            button(Some("Three"), 40.0, 40.0),
        ])
    }
    let report_of_reversed = report(reversed);
    let violations: Vec<&Violation> = report_of_reversed.of(Rule::FocusOrder).collect();
    assert_eq!(violations.len(), 1, "{report_of_reversed}");
    assert!(violations[0].message.contains("\"First\""));
    assert_eq!(found(&report(in_order), Rule::FocusOrder), 0);
}

#[test]
fn right_to_left_reading_order_is_not_reported_as_backwards() {
    fn row_of_two(_: &PreviewContext) -> Built {
        column(vec![row(
            LayoutStyle::new().flex_row(),
            vec![
                button(Some("One"), 40.0, 40.0),
                button(Some("Two"), 40.0, 40.0),
            ],
        )?])
    }
    let rtl = entry(row_of_two)
        .locale(const { &crate::locale_tag!("ar") })
        .dir(crate::Direction::Rtl);
    assert_eq!(found(&report_of(rtl), Rule::FocusOrder), 0);
}

/// A step between two stops is read in the direction of the innermost box holding both: here a left-to-right row, which holds a right-to-left pair after its first stop, inside a right-to-left page.
#[test]
fn each_step_of_tab_reads_in_the_direction_of_the_box_holding_both_stops() {
    fn nested(_: &PreviewContext) -> Built {
        let pair = Container::new(
            LayoutStyle::new().flex_row(),
            vec![
                button(Some("Two"), 40.0, 40.0),
                button(Some("Three"), 40.0, 40.0),
            ],
        )?
        .dir(crate::Direction::Rtl);
        let row = Container::new(
            LayoutStyle::new().flex_row(),
            vec![button(Some("One"), 40.0, 40.0), box_item(pair)],
        )?
        .dir(crate::Direction::Ltr);
        column(vec![box_item(row)])
    }
    let rtl = entry(nested)
        .locale(const { &crate::locale_tag!("ar") })
        .dir(crate::Direction::Rtl);
    let report = report_of(rtl);
    assert_eq!(found(&report, Rule::FocusOrder), 0, "{report}");
}

#[test]
fn a_canvas_with_text_and_no_language_is_reported() {
    fn text(_: &PreviewContext) -> Built {
        column(vec![label("Hello", 14.0, INK)])
    }
    assert_eq!(found(&report_of(entry(text)), Rule::MissingLang), 1);
    assert_eq!(found(&report(text), Rule::MissingLang), 0);
}

#[test]
fn a_clean_canvas_reports_nothing() {
    fn form(_: &PreviewContext) -> Built {
        column(vec![
            label("Sign in", 24.0, INK),
            row(
                LayoutStyle::new().flex_row().gap(16.0),
                vec![
                    button(Some("Cancel"), 80.0, 32.0),
                    button(Some("Continue"), 80.0, 32.0),
                ],
            )?,
        ])
    }
    let report = report(form);
    assert!(report.is_clean(), "{report}");
}

#[test]
fn ignoring_a_rule_drops_its_findings_and_keeps_the_rest() {
    fn both(_: &PreviewContext) -> Built {
        column(vec![
            button(None, 40.0, 40.0),
            label("Fine print", 14.0, GRAY),
        ])
    }
    let ignored = report_of(
        entry(both)
            .locale(const { &crate::locale_tag!("en") })
            .a11y_ignore(&[Rule::UnnamedControl]),
    );
    assert_eq!(found(&ignored, Rule::UnnamedControl), 0);
    assert_eq!(found(&ignored, Rule::Contrast), 1);
    assert_eq!(ignored.worst(), Some(Severity::Error));
}

#[test]
fn each_rule_has_a_severity_and_a_name_that_reads_back() {
    for rule in Rule::ALL {
        assert_eq!(Rule::from_id(rule.id()), Some(rule));
    }
    assert_eq!(Rule::Contrast.severity(), Severity::Error);
    assert_eq!(Rule::TargetSize.severity(), Severity::Warning);
    assert!(Severity::Error > Severity::Warning);
}

/// Before and After in a column 80 px apart, with a layer fixed over the page declared between them holding Inside at `inside_top`: the frame draws Inside last, and Tab reaches it where it was declared.
fn layered(inside_top: f32) -> Built {
    let layer = FixedLayer::new(
        LayoutStyle::new()
            .flex_column()
            .pad_top(inside_top)
            .pad_left(crate::preview::host::PAGE_PADDING),
        || Ok(vec![button(Some("Inside"), 40.0, 40.0)]),
    )?;
    Ok(box_item(Container::new(
        LayoutStyle::new().flex_column().gap(80.0),
        vec![
            button(Some("Before"), 40.0, 40.0),
            box_item(layer),
            button(Some("After"), 40.0, 40.0),
        ],
    )?))
}

#[test]
fn focus_order_follows_tab_and_not_the_order_the_frame_draws_in() {
    fn read_in_place(_: &PreviewContext) -> Built {
        layered(76.0)
    }
    fn read_out_of_place(_: &PreviewContext) -> Built {
        layered(300.0)
    }
    let play =
        Play::mount(&entry(read_in_place).locale(const { &crate::locale_tag!("en") })).unwrap();
    let frame = play.frame();
    let access = frame
        .access
        .as_deref()
        .expect("a captured frame keeps what Tab walks");
    let tabbed: Vec<&str> = access
        .tab_order
        .iter()
        .map(|stop| {
            let node = access
                .snapshot
                .iter()
                .find(|node| node.id == Some(crate::AccessId::own(stop.id)));
            node.map_or("", |node| node.name.as_str())
        })
        .collect();
    assert_eq!(tabbed, ["Before", "Inside", "After"]);
    let drawn: Vec<&str> = frame
        .texts()
        .filter(|text| ["Before", "Inside", "After"].contains(text))
        .collect();
    assert_eq!(
        drawn,
        ["Before", "After", "Inside"],
        "the layer is drawn over the page"
    );
    let rect_of = |name: &str| {
        access
            .snapshot
            .iter()
            .find(|node| node.name == name)
            .expect("read")
            .rect
    };
    assert!(
        reads_before(rect_of("Inside"), rect_of("After"), Direction::Ltr),
        "walked in draw order, Tab would seem to go back up from After to Inside"
    );
    let in_place = play.check_a11y();
    assert_eq!(found(&in_place, Rule::FocusOrder), 0, "{in_place}");

    let out_of_place = report(read_out_of_place);
    let violations: Vec<&Violation> = out_of_place.of(Rule::FocusOrder).collect();
    assert_eq!(violations.len(), 1, "{out_of_place}");
    assert!(
        violations[0]
            .message
            .contains("from button \"Inside\" to button \"After\"")
    );
}

/// A list whose last row is scrolled out of its area, over a bar that stays put under it.
fn a_long_list_over_a_bar(_: &PreviewContext) -> Built {
    column(vec![
        below_in_a_scroll(600.0, button(Some("Last row"), 60.0, 40.0))?,
        button(Some("Settings"), 60.0, 40.0),
    ])
}

/// The same list with the bar before it and walked after it.
fn a_long_list_after_a_bar(_: &PreviewContext) -> Built {
    Ok(box_item(Container::new(
        LayoutStyle::new().flex_row_reverse(),
        vec![
            below_in_a_scroll(600.0, button(Some("Last row"), 60.0, 40.0))?,
            button(Some("Settings"), 60.0, 40.0),
        ],
    )?))
}

/// Two cards that clip what they hold, one under the other in an area that shows only the first.
fn cards_in_a_scroll(_: &PreviewContext) -> Built {
    Ok(box_item(crate::LayoutScrollArea::new(
        LayoutStyle::new().width(200.0).height(200.0),
        row(
            LayoutStyle::new().flex_column(),
            vec![
                below_in_a_scroll(100.0, button(Some("Open the first"), 60.0, 40.0))?,
                below_in_a_scroll(0.0, button(Some("Open the second"), 60.0, 40.0))?,
            ],
        )?,
    )?))
}

#[test]
fn what_a_card_out_of_view_holds_is_read_after_the_cards_before_it() {
    let report = report(cards_in_a_scroll);
    assert_eq!(found(&report, Rule::FocusOrder), 0, "{report}");
}

#[test]
fn a_row_scrolled_out_of_its_list_is_read_where_the_list_brings_it() {
    let onward = report(a_long_list_over_a_bar);
    assert_eq!(found(&onward, Rule::FocusOrder), 0, "{onward}");
    let back = report(a_long_list_after_a_bar);
    assert_eq!(found(&back, Rule::FocusOrder), 1, "{back}");
}

fn troubled(_: &PreviewContext) -> Built {
    column(vec![
        box_item(square()),
        button(None, 40.0, 40.0),
        box_item(
            Container::new(LayoutStyle::new(), vec![button(Some("Ghost"), 40.0, 40.0)])?
                .a11y_hidden(),
        ),
        row(
            LayoutStyle::new().flex_row_reverse(),
            vec![
                button(Some("Second"), 40.0, 40.0),
                button(Some("First"), 40.0, 40.0),
            ],
        )?,
    ])
}

/// Product and Pricing side by side, and the panel Product discloses, holding Design, drawn under them: Tab goes from Product into the panel and from Design back up to Pricing, which follows Product.
fn disclosing(_: &PreviewContext) -> Built {
    let product = button(Some("Product"), 60.0, 40.0);
    let owner = product.layout_node();
    let panel = crate::Overlay::disclosed(
        LayoutStyle::new()
            .flex_column()
            .pad_top(120.0)
            .pad_left(crate::preview::host::PAGE_PADDING),
        |_: crate::CloseRequest| {},
        crate::PressAway::DismissesOnRelease,
        || Ok(vec![button(Some("Design"), 60.0, 40.0)]),
    )?
    .owned_by(owner);
    Ok(box_item(Container::new(
        LayoutStyle::new().flex_row().gap(16.0),
        vec![
            product,
            button(Some("Pricing"), 60.0, 40.0),
            box_item(panel),
        ],
    )?))
}

#[test]
fn tab_out_of_what_a_control_discloses_to_what_follows_that_control_is_in_order() {
    let report = report(disclosing);
    assert_eq!(found(&report, Rule::FocusOrder), 0, "{report}");
}

#[test]
fn a_captured_frame_is_checked_the_same_once_its_canvas_is_gone() {
    let play = Play::mount(&entry(troubled).locale(const { &crate::locale_tag!("en") })).unwrap();
    let live = play.check_a11y();
    for rule in [
        Rule::UnnamedPicture,
        Rule::UnnamedControl,
        Rule::HiddenFocusable,
        Rule::FocusOrder,
    ] {
        assert_eq!(found(&live, rule), 1, "{rule}: {live}");
    }
    let frame = play.frame();
    drop(play);

    let snapshot = &frame.access.as_deref().expect("captured").snapshot;
    assert_eq!(check(&frame, snapshot), live);
}

#[test]
fn a_frame_made_from_commands_alone_is_read_against_the_surface_entered() {
    let play = Play::mount(&entry(troubled).locale(const { &crate::locale_tag!("en") })).unwrap();
    let captured = play.frame();
    let bare = Frame::new(Arc::clone(&captured.commands), captured.size)
        .with_lang(captured.lang.clone())
        .with_direction(captured.direction);
    assert!(bare.access.is_none());
    let snapshot = &captured.access.as_deref().expect("captured").snapshot;

    play.canvas().with_entered(|| {
        assert_eq!(check(&bare, snapshot), check(&captured, snapshot));
    })
}

#[test]
fn a_pressable_named_only_by_symbols_is_reported() {
    fn close_glyph(_: &PreviewContext) -> Built {
        column(vec![button(Some("\u{2715}"), 40.0, 40.0)])
    }
    fn ellipsis(_: &PreviewContext) -> Built {
        column(vec![button(Some("\u{22ef}"), 40.0, 40.0)])
    }
    fn glyph_named_by_the_app(_: &PreviewContext) -> Built {
        column(vec![
            button(Some("\u{2715}"), 40.0, 40.0).a11y_label(|| "Close"),
        ])
    }
    fn word(_: &PreviewContext) -> Built {
        column(vec![button(Some("Close"), 40.0, 40.0)])
    }
    fn number(_: &PreviewContext) -> Built {
        column(vec![button(Some("+1"), 40.0, 40.0)])
    }
    fn icon_only(_: &PreviewContext) -> Built {
        column(vec![button(None, 40.0, 40.0)])
    }
    assert_eq!(found(&report(close_glyph), Rule::SymbolOnlyName), 1);
    assert_eq!(found(&report(ellipsis), Rule::SymbolOnlyName), 1);
    assert_eq!(
        found(&report(glyph_named_by_the_app), Rule::SymbolOnlyName),
        0
    );
    assert_eq!(found(&report(word), Rule::SymbolOnlyName), 0);
    assert_eq!(found(&report(number), Rule::SymbolOnlyName), 0);
    assert_eq!(found(&report(icon_only), Rule::SymbolOnlyName), 0);
    assert_eq!(
        report(close_glyph)
            .of(Rule::SymbolOnlyName)
            .next()
            .map(|violation| violation.severity),
        Some(Severity::Error)
    );
}

/// 1.25:1 on white: an edge nobody sees.
const FAINT: Color = Color::rgb(230.0 / 255.0, 230.0 / 255.0, 230.0 / 255.0);

fn progress_bar() -> StyledContainer {
    StyledContainer::new(
        LayoutStyle::new().width(80.0).height(8.0),
        |_| RectStyle::default().with_fill(INK),
        vec![],
    )
    .unwrap()
    .role(Role::ProgressBar)
}

fn tab_list() -> StyledContainer {
    let tab = StyledContainer::new(
        LayoutStyle::new().width(80.0).height(32.0),
        |_| RectStyle::default(),
        vec![label("Overview", 12.0, INK)],
    )
    .unwrap()
    .stop(Role::Tab)
    .on_press(|_| {});
    StyledContainer::new(
        LayoutStyle::new().flex_row(),
        |_| RectStyle::default(),
        vec![box_item(tab)],
    )
    .unwrap()
    .role(Role::TabList)
}

#[test]
fn a_progress_bar_and_a_tab_list_need_a_name() {
    fn unnamed(_: &PreviewContext) -> Built {
        column(vec![box_item(progress_bar()), box_item(tab_list())])
    }
    fn named(_: &PreviewContext) -> Built {
        column(vec![
            box_item(progress_bar().a11y_label(|| "Uploading")),
            box_item(tab_list().a11y_label(|| "Sections")),
        ])
    }
    let unnamed = report(unnamed);
    let roles: Vec<&str> = unnamed
        .of(Rule::UnnamedWidget)
        .map(|violation| violation.message.split_whitespace().nth(1).unwrap_or(""))
        .collect();
    assert_eq!(roles, ["progressbar", "tablist"], "{unnamed}");
    assert_eq!(found(&report(named), Rule::UnnamedWidget), 0);
    assert_eq!(Rule::UnnamedWidget.severity(), Severity::Error);
}

fn field(paint: fn() -> RectStyle) -> Box<dyn LayoutItem> {
    box_item(
        StyledContainer::new(
            LayoutStyle::new().width(160.0).height(32.0),
            move |_| paint(),
            vec![],
        )
        .unwrap()
        .stop(Role::TextInput)
        .a11y_label(|| "Name"),
    )
}

#[test]
fn a_field_needs_an_edge_or_a_fill_that_stands_out_from_the_page() {
    fn faint_edge(_: &PreviewContext) -> Built {
        column(vec![field(|| {
            RectStyle::default().with_border(Border::uniform(FAINT, 1.0))
        })])
    }
    fn no_edge(_: &PreviewContext) -> Built {
        column(vec![field(RectStyle::default)])
    }
    fn dark_edge(_: &PreviewContext) -> Built {
        column(vec![field(|| {
            RectStyle::default().with_border(Border::uniform(INK, 1.0))
        })])
    }
    fn dark_fill(_: &PreviewContext) -> Built {
        column(vec![field(|| RectStyle::default().with_fill(INK))])
    }
    let faint = report(faint_edge);
    let violations: Vec<&Violation> = faint.of(Rule::BoundaryContrast).collect();
    assert_eq!(violations.len(), 1, "{faint}");
    assert!(violations[0].message.contains("1.25:1"), "{faint}");
    assert_eq!(found(&report(no_edge), Rule::BoundaryContrast), 1);
    assert_eq!(found(&report(dark_edge), Rule::BoundaryContrast), 0);
    assert_eq!(found(&report(dark_fill), Rule::BoundaryContrast), 0);
}

/// A field that draws nothing itself, 8 px inside a frame of `edge`: 48 px tall in all.
fn frame_around_field(edge: Color) -> Box<dyn LayoutItem> {
    box_item(
        StyledContainer::new(
            LayoutStyle::new().pad(8.0),
            move |_| RectStyle::default().with_border(Border::uniform(edge, 1.0)),
            vec![field(RectStyle::default)],
        )
        .unwrap(),
    )
}

fn framed(edge: Color) -> Built {
    column(vec![frame_around_field(edge)])
}

/// `content` under `above` px of empty room in a scroll area 200 px tall, which opens scrolled to its top.
fn below_in_a_scroll(above: f32, content: Box<dyn LayoutItem>) -> Built {
    let room = box_item(Container::new(
        LayoutStyle::new().width(180.0).height(above),
        vec![],
    )?);
    let scroll = crate::LayoutScrollArea::new(
        LayoutStyle::new().width(200.0).height(200.0),
        row(LayoutStyle::new().flex_column(), vec![room, content])?,
    )?;
    Ok(box_item(scroll))
}

fn dark_edged_field() -> Box<dyn LayoutItem> {
    field(|| RectStyle::default().with_border(Border::uniform(INK, 1.0)))
}

#[test]
fn a_field_scrolled_out_of_view_is_not_judged() {
    fn dark_edge(_: &PreviewContext) -> Built {
        below_in_a_scroll(600.0, dark_edged_field())
    }
    fn no_edge(_: &PreviewContext) -> Built {
        below_in_a_scroll(600.0, field(RectStyle::default))
    }
    let dark = report(dark_edge);
    assert_eq!(found(&dark, Rule::BoundaryContrast), 0, "{dark}");
    let bare = report(no_edge);
    assert_eq!(found(&bare, Rule::BoundaryContrast), 0, "{bare}");
}

#[test]
fn a_field_in_view_of_a_scroll_that_shows_no_edge_is_reported() {
    fn no_edge(_: &PreviewContext) -> Built {
        below_in_a_scroll(0.0, field(RectStyle::default))
    }
    fn dark_edge(_: &PreviewContext) -> Built {
        below_in_a_scroll(0.0, dark_edged_field())
    }
    let bare = report(no_edge);
    let violations: Vec<&Violation> = bare.of(Rule::BoundaryContrast).collect();
    assert_eq!(violations.len(), 1, "{bare}");
    assert!(violations[0].message.contains("\"Name\""), "{bare}");
    assert_eq!(found(&report(dark_edge), Rule::BoundaryContrast), 0);
}

#[test]
fn a_field_half_in_view_is_judged_by_the_part_that_shows() {
    fn dark_frame(_: &PreviewContext) -> Built {
        below_in_a_scroll(176.0, frame_around_field(INK))
    }
    fn faint_frame(_: &PreviewContext) -> Built {
        below_in_a_scroll(176.0, frame_around_field(FAINT))
    }
    let dark = report(dark_frame);
    assert_eq!(found(&dark, Rule::BoundaryContrast), 0, "{dark}");
    let faint = report(faint_frame);
    assert_eq!(found(&faint, Rule::BoundaryContrast), 1, "{faint}");
}

/// A frame drawn in two bands, as a focus ring is so that one of them always shows, is judged by the better one, whichever is the inner; a frame standing further out is another box's.
#[test]
fn a_frame_drawn_in_two_bands_is_judged_by_both() {
    fn frame(edge: Color, pad: f32, held: Box<dyn LayoutItem>) -> Box<dyn LayoutItem> {
        box_item(
            StyledContainer::new(
                LayoutStyle::new().pad(pad),
                move |_| RectStyle::default().with_border(Border::uniform(edge, 2.0)),
                vec![held],
            )
            .unwrap(),
        )
    }
    fn faint_inside(_: &PreviewContext) -> Built {
        column(vec![frame(INK, 2.0, frame_around_field(FAINT))])
    }
    fn faint_outside(_: &PreviewContext) -> Built {
        column(vec![frame(FAINT, 2.0, frame_around_field(INK))])
    }
    fn dark_further_out(_: &PreviewContext) -> Built {
        column(vec![frame(INK, 12.0, frame_around_field(FAINT))])
    }
    assert_eq!(found(&report(faint_inside), Rule::BoundaryContrast), 0);
    assert_eq!(found(&report(faint_outside), Rule::BoundaryContrast), 0);
    assert_eq!(found(&report(dark_further_out), Rule::BoundaryContrast), 1);
}

#[test]
fn a_field_that_draws_nothing_itself_is_judged_by_the_frame_around_it() {
    fn faint(_: &PreviewContext) -> Built {
        framed(FAINT)
    }
    fn dark(_: &PreviewContext) -> Built {
        framed(INK)
    }
    assert_eq!(found(&report(faint), Rule::BoundaryContrast), 1);
    assert_eq!(found(&report(dark), Rule::BoundaryContrast), 0);
}

fn ringed(ring: fn(Rect) -> RectStyle) -> Box<dyn LayoutItem> {
    box_item(
        StyledContainer::new(
            LayoutStyle::new().width(80.0).height(32.0),
            |_| RectStyle::default().with_border(Border::uniform(INK, 1.0)),
            vec![label("Save", 12.0, INK)],
        )
        .unwrap()
        .stop(Role::Button)
        .on_press(|_| {})
        .focus_style(ring),
    )
}

#[test]
fn a_stop_has_to_show_where_the_keyboard_is() {
    fn unchanged(_: &PreviewContext) -> Built {
        column(vec![ringed(|_| {
            RectStyle::default().with_border(Border::uniform(INK, 1.0))
        })])
    }
    fn faint_ring(_: &PreviewContext) -> Built {
        column(vec![ringed(|_| {
            RectStyle::default().with_border(Border::uniform(FAINT, 2.0))
        })])
    }
    fn dark_ring(_: &PreviewContext) -> Built {
        column(vec![ringed(|_| {
            RectStyle::default().with_border(Border::uniform(INK, 3.0))
        })])
    }
    fn theme_ring(_: &PreviewContext) -> Built {
        column(vec![button(Some("Save"), 80.0, 32.0)])
    }
    let unchanged = report(unchanged);
    let violations: Vec<&Violation> = unchanged.of(Rule::FocusIndicator).collect();
    assert_eq!(violations.len(), 1, "{unchanged}");
    assert!(
        violations[0].message.contains("looks the same"),
        "{unchanged}"
    );
    let faint = report(faint_ring);
    let violations: Vec<&Violation> = faint.of(Rule::FocusIndicator).collect();
    assert_eq!(violations.len(), 1, "{faint}");
    assert!(violations[0].message.contains("1.25:1"), "{faint}");
    let dark = report(dark_ring);
    assert_eq!(found(&dark, Rule::FocusIndicator), 0, "{dark}");
    assert_eq!(found(&report(theme_ring), Rule::FocusIndicator), 0);
}

/// The report of `build` on a terminal's cells, where a line is a glyph over the color of the cell it is in.
fn report_in_cells(build: fn(&PreviewContext) -> Built) -> Report {
    ui_core::set_surface_conventions(platform_core::SurfaceConventions {
        grid: LayoutGrid::from(CellSize::default()),
        ..platform_core::SurfaceConventions::default()
    });
    report(build)
}

/// A button filled with `INK` on the white page, wearing `ring` over that fill while the keyboard is on it.
fn filled(ring: Color) -> Built {
    let filled = StyledContainer::new(
        LayoutStyle::new().width(80.0).height(48.0),
        |_| RectStyle::filled(INK, 0.0),
        vec![label("Save", 12.0, PAPER)],
    )?
    .stop(Role::Button)
    .on_press(|_| {})
    .focus_style(move |_| RectStyle::filled(INK, 0.0).with_border(Border::uniform(ring, 2.0)));
    column(vec![box_item(filled)])
}

#[test]
fn a_ring_is_judged_by_what_it_touches() {
    fn as_the_page(_: &PreviewContext) -> Built {
        filled(PAPER)
    }
    fn near_the_fill(_: &PreviewContext) -> Built {
        filled(Color::rgb(0.2, 0.2, 0.2))
    }
    fn faint_on_no_fill(_: &PreviewContext) -> Built {
        column(vec![ringed(|_| {
            RectStyle::default().with_border(Border::uniform(FAINT, 2.0))
        })])
    }
    let beside_the_page = report(as_the_page);
    assert_eq!(
        found(&beside_the_page, Rule::FocusIndicator),
        1,
        "{beside_the_page}"
    );
    let in_its_cells = report_in_cells(as_the_page);
    assert_eq!(
        found(&in_its_cells, Rule::FocusIndicator),
        0,
        "{in_its_cells}"
    );
    for hidden in [near_the_fill, faint_on_no_fill] {
        let hidden = report_in_cells(hidden);
        assert_eq!(found(&hidden, Rule::FocusIndicator), 1, "{hidden}");
    }
}

/// An option named `name` that wears the theme's ring while `ringed` holds a keyboard that shows.
fn option(name: &'static str, ringed: Rc<Cell<Option<focus::FocusId>>>) -> StyledContainer {
    StyledContainer::new(
        LayoutStyle::new().width(80.0).height(32.0),
        |_| RectStyle::default(),
        vec![label(name, 12.0, INK)],
    )
    .unwrap()
    .keyboard_cursor(move || {
        ringed
            .get()
            .is_some_and(focus::is_focus_visible)
            .then(crate::focus_ring)
    })
    .presented(Role::ListItem, || {})
}

/// A list box that draws no ring of its own, holding the keyboard with its cursor on its option "Shown", ringed or not, beside the option "Other", which is ringed instead.
fn list_with_its_cursor_on(ringed: bool) -> Built {
    let list: Rc<Cell<Option<focus::FocusId>>> = Rc::default();
    let shown = option("Shown", if ringed { list.clone() } else { Rc::default() });
    let other = option("Other", if ringed { Rc::default() } else { list.clone() });
    let cursor = shown.focus_id();
    let held = StyledContainer::new(
        LayoutStyle::new().flex_column().gap(16.0),
        |_| RectStyle::default(),
        vec![box_item(shown), box_item(other)],
    )?
    .stop(Role::ListBox)
    .focus_style(|_| RectStyle::default())
    .active_descendant(move || cursor)
    .a11y_label(|| "Fonts");
    list.set(held.focus_id());
    column(vec![box_item(held)])
}

#[test]
fn a_stop_whose_cursor_rests_on_one_of_its_items_shows_the_keyboard_on_that_item() {
    fn on_the_cursor(_: &PreviewContext) -> Built {
        list_with_its_cursor_on(true)
    }
    fn beside_the_cursor(_: &PreviewContext) -> Built {
        list_with_its_cursor_on(false)
    }
    let on = report(on_the_cursor);
    assert_eq!(found(&on, Rule::FocusIndicator), 0, "{on}");
    let beside = report(beside_the_cursor);
    let violations: Vec<&Violation> = beside.of(Rule::FocusIndicator).collect();
    assert_eq!(violations.len(), 1, "{beside}");
    assert!(violations[0].message.contains("nothing marks"), "{beside}");
}

#[test]
fn a_stop_pointing_into_a_list_beside_it_is_judged_by_its_own_ring() {
    fn field_over_a_list(_: &PreviewContext) -> Built {
        let list = option("Suggestion", Rc::default());
        let cursor = list.focus_id();
        let field = StyledContainer::new(
            LayoutStyle::new().width(120.0).height(32.0),
            |_| RectStyle::default(),
            vec![label("Find", 12.0, INK)],
        )?
        .stop(Role::Button)
        .on_press(|_| {})
        .active_descendant(move || cursor);
        column(vec![box_item(field), box_item(list)])
    }
    let report = report(field_over_a_list);
    assert_eq!(found(&report, Rule::FocusIndicator), 0, "{report}");
}

/// A scroll with `ringed` stops one under another, further down than its view shows, so the play opens on the first and the rest are out of view.
fn scrolled_out_of_view(ring: fn(Rect) -> RectStyle) -> Built {
    let stops = (0..8)
        .map(|_| {
            let spacer = box_item(
                Container::new(LayoutStyle::new().width(80.0).height(160.0), vec![]).unwrap(),
            );
            row(LayoutStyle::new().flex_column(), vec![spacer, ringed(ring)])
        })
        .collect::<Result<Vec<_>, _>>()?;
    let scroll = crate::LayoutScrollArea::new(
        LayoutStyle::new().width(200.0).height(200.0),
        column(stops)?,
    )?;
    Ok(box_item(scroll))
}

#[test]
fn a_stop_out_of_view_is_judged_by_the_ring_it_wears_in_view() {
    fn dark_ring(_: &PreviewContext) -> Built {
        scrolled_out_of_view(|_| RectStyle::default().with_border(Border::uniform(INK, 3.0)))
    }
    fn unchanged(_: &PreviewContext) -> Built {
        scrolled_out_of_view(|_| RectStyle::default().with_border(Border::uniform(INK, 1.0)))
    }
    let dark = report(dark_ring);
    assert_eq!(found(&dark, Rule::FocusIndicator), 0, "{dark}");
    assert_eq!(
        found(&report(unchanged), Rule::FocusIndicator),
        8,
        "every stop that shows nothing is still found"
    );
}

/// A dark-ringed stop under `above` px of empty room in a box 40 px tall that clips what it holds and does not scroll, so focus cannot bring what it hides into view.
fn below_in_a_clip(above: f32) -> Built {
    let room = box_item(Container::new(
        LayoutStyle::new().width(80.0).height(above).shrink(0.0),
        vec![],
    )?);
    let stop = row(
        LayoutStyle::new().shrink(0.0),
        vec![ringed(|_| {
            RectStyle::default().with_border(Border::uniform(INK, 3.0))
        })],
    )?;
    let held = Container::new(
        LayoutStyle::new().flex_column().width(200.0).height(40.0),
        vec![room, stop],
    )?;
    column(vec![box_item(crate::ClippedItem::new(
        box_item(held),
        crate::Clip::both(),
    ))])
}

#[test]
fn a_stop_focus_leaves_out_of_view_shows_nothing_and_one_partly_in_view_is_judged_by_what_shows() {
    fn hidden(_: &PreviewContext) -> Built {
        below_in_a_clip(120.0)
    }
    fn half_shown(_: &PreviewContext) -> Built {
        below_in_a_clip(24.0)
    }
    let hidden = report(hidden);
    let violations: Vec<&Violation> = hidden.of(Rule::FocusIndicator).collect();
    assert_eq!(violations.len(), 1, "{hidden}");
    assert!(violations[0].message.contains("out of view"), "{hidden}");
    let half = report(half_shown);
    assert_eq!(found(&half, Rule::FocusIndicator), 0, "{half}");
}

#[test]
fn checking_focus_leaves_it_where_the_play_put_it() {
    fn pair(_: &PreviewContext) -> Built {
        column(vec![
            button(Some("One"), 80.0, 32.0),
            button(Some("Two"), 80.0, 32.0),
        ])
    }
    let mut play = Play::mount(&entry(pair).locale(const { &crate::locale_tag!("en") })).unwrap();
    play.tab().unwrap();
    play.tab().unwrap();
    let before = play.frame();
    let _ = play.check_a11y();
    let focused = |frame: &Frame| -> Vec<String> {
        frame
            .access
            .as_deref()
            .expect("captured")
            .snapshot
            .iter()
            .filter(|node| node.focused)
            .map(|node| node.name.clone())
            .collect()
    };
    assert_eq!(focused(&before), ["Two"]);
    assert_eq!(focused(&play.frame()), ["Two"]);
    assert_eq!(&*play.frame().commands, &*before.commands);
}

/// A path drawn under a word: a triangle covering the word's top-left corner of the box, or the opposite triangle, whose bounds still cover the word.
fn over_triangle(covering: bool) -> Built {
    let corners = match covering {
        true => [
            Point::new(0.0, 0.0),
            Point::new(200.0, 0.0),
            Point::new(0.0, 40.0),
        ],
        false => [
            Point::new(200.0, 0.0),
            Point::new(200.0, 40.0),
            Point::new(0.0, 40.0),
        ],
    };
    let data = Arc::new(PathData::polygon(&corners));
    let triangle = crate::Path::new(LayoutStyle::new().absolute_fill(), move |_| {
        (Arc::clone(&data), PathStyle::default().with_fill(INK))
    })?
    .a11y_hidden();
    column(vec![box_item(Container::new(
        LayoutStyle::new().width(200.0).height(40.0),
        vec![box_item(triangle), label("Inverted", 14.0, PAPER)],
    )?)])
}

#[test]
fn text_over_a_filled_path_is_measured_against_the_path_where_its_shape_covers_the_text() {
    fn covered(_: &PreviewContext) -> Built {
        over_triangle(true)
    }
    fn beside(_: &PreviewContext) -> Built {
        over_triangle(false)
    }
    assert_eq!(found(&report(covered), Rule::Contrast), 0);
    let beside = report(beside);
    let violations: Vec<&Violation> = beside.of(Rule::Contrast).collect();
    assert_eq!(
        violations.len(),
        1,
        "white beside the triangle is on the white page: {beside}"
    );
    assert!(violations[0].message.contains("1.00:1"), "{beside}");
}

#[test]
fn findings_of_the_frame_and_of_focus_read_in_the_order_of_the_rules() {
    fn both(_: &PreviewContext) -> Built {
        column(vec![
            ringed(|_| RectStyle::default().with_border(Border::uniform(INK, 1.0))),
            label("Fine print", 14.0, GRAY),
            button(None, 40.0, 40.0),
        ])
    }
    let report = report(both);
    let rules: Vec<Rule> = report
        .violations
        .iter()
        .map(|violation| violation.rule)
        .collect();
    assert_eq!(
        rules,
        [Rule::UnnamedControl, Rule::Contrast, Rule::FocusIndicator],
        "{report}"
    );
}

fn saves(_: &PreviewContext) -> Built {
    column(vec![button(Some("Save"), 80.0, 40.0)])
}

fn presses_then_checks(canvas: &mut Play) -> crate::preview::PlayResult {
    canvas.press(crate::Key::Named(crate::NamedKey::Enter))?;
    canvas.expect_accessible()
}

#[test]
fn a_play_that_checks_itself_after_a_step_audits_once_and_ends() {
    let play_entry = entry(saves)
        .locale(const { &crate::locale_tag!("en") })
        .play(presses_then_checks);
    let mut play = Play::mount(&play_entry).unwrap();
    assert_eq!(play.run(), Ok(()));
    assert_eq!(
        play.steps().len(),
        2,
        "the press and the check, each once: the audit's replay is a copy"
    );
}

#[test]
fn a_play_that_checks_itself_still_fails_on_what_the_audit_finds() {
    let play_entry = entry(troubled)
        .locale(const { &crate::locale_tag!("en") })
        .play(presses_then_checks);
    let mut play = Play::mount(&play_entry).unwrap();
    let error = play.run().expect_err("the canvas has unnamed controls");
    assert!(error.message.contains("not accessible"), "{error}");
}

/// The pointer of a terminal points at a whole row, so a button one row tall is found wherever it shows however close the next one stands; across, a control narrower than the minimum target is still crowded by its neighbor.
#[test]
fn a_row_of_cells_is_as_tall_as_a_target_has_to_be() {
    fn stacked(_: &PreviewContext) -> Built {
        column(vec![
            button(Some("Save"), 80.0, 16.0),
            button(Some("Cancel"), 80.0, 16.0),
        ])
    }
    fn beside(_: &PreviewContext) -> Built {
        row(
            LayoutStyle::new().flex_row(),
            vec![button(Some("A"), 8.0, 16.0), button(Some("B"), 8.0, 16.0)],
        )
    }
    assert_eq!(found(&report_in_cells(stacked), Rule::TargetSize), 0);
    assert_eq!(found(&report_in_cells(beside), Rule::TargetSize), 2);
}
