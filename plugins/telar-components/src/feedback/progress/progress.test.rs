use telar::{
    BorderRadius, Color, ControlSize, Direction, LayoutItem, NodeId, RectStyle, Role, ShapeStyle,
    Tone, signal,
};

use crate::{ProgressProps, ProgressTokens, progress};

fn lay_out(node: NodeId) {
    telar::testing::lay_out(node, 300.0, 100.0);
}

#[test]
fn uncontrolled_progress_builds_with_default_value() {
    crate::test_support::fresh_layout_runtime();
    let result = progress(ProgressProps::props().label("Upload").build());
    assert!(
        result.is_ok(),
        "an uncontrolled progress builds from its default"
    );
}

#[test]
fn controlled_progress_builds_and_layouts() {
    crate::test_support::fresh_layout_runtime();
    let value = signal(0.3f32);
    let widget = progress(ProgressProps::props().label("Upload").value(value).build()).unwrap();
    lay_out(widget.layout_node());
    assert_eq!(value.get(), 0.3);
}

#[test]
fn setting_value_after_build_does_not_panic() {
    crate::test_support::fresh_layout_runtime();
    let value = signal(0.0f32);
    let widget = progress(ProgressProps::props().label("Upload").value(value).build()).unwrap();
    lay_out(widget.layout_node());
    value.set(0.75);
    value.set(1.5);
    assert_eq!(value.get(), 1.5);
}

/// The reason this prop is a closure. A reading derived from two services has no signal behind it, and a bar that insisted on one is a bar an application reimplements next to the catalog.
#[test]
fn a_derived_reading_can_drive_the_bar() {
    crate::test_support::fresh_layout_runtime();
    let used = signal(3.0f32);
    let total = signal(4.0f32);
    let fraction = telar::memo(move || used.get() / total.get());
    let _read = fraction;
    let bar = progress(
        ProgressProps::props()
            .label("Upload")
            .value(fraction)
            .build(),
    );
    assert!(bar.is_ok(), "a derivation drives it");
    used.set(1.0);
    assert_eq!(fraction.get(), 0.25, "and keeps following its sources");
}

fn bar(props: ProgressProps) -> telar::testing::Scoped<telar::ComponentList> {
    crate::test_support::fresh_layout_runtime();
    telar::testing::scoped(|| {
        let widget = progress(props).unwrap();
        lay_out(widget.layout_node());
        telar::ComponentList::new(widget)
    })
}

/// A bar its call places at the full width of what holds it, as `width:100%` on the call does.
fn full_width_bar(props: ProgressProps) -> telar::testing::Scoped<telar::ComponentList> {
    crate::test_support::fresh_layout_runtime();
    telar::testing::scoped(|| {
        let widget = progress(props).unwrap();
        telar::place_item(widget.layout_node(), |style| {
            style.width(telar::SizeDimension::Percent(1.0))
        })
        .unwrap();
        lay_out(widget.layout_node());
        telar::ComponentList::new(widget)
    })
}

#[test]
fn the_bar_is_a_pill_until_the_tokens_name_a_radius() {
    telar::set_theme(crate::test_support::TokensTheme::<ProgressTokens> {
        role: 7.0,
        tokens: None,
    });
    let tree = bar(ProgressProps::props().label("Upload").build());
    assert_eq!(
        crate::test_support::first_painted(&tree).radius,
        BorderRadius::all(crate::metrics::gap_md(ControlSize::Regular) / 2.0),
        "fully rounded at whatever thickness it is laid out"
    );

    telar::set_theme(crate::test_support::TokensTheme {
        role: 7.0,
        tokens: Some(ProgressTokens {
            radius: Some(2.0),
            ..ProgressTokens::default()
        }),
    });
    assert_eq!(
        crate::test_support::first_painted(&tree).radius,
        BorderRadius::all(2.0)
    );
}

#[test]
fn the_tokens_lengths_are_the_bars_scaled_to_its_size() {
    telar::set_theme(crate::test_support::TokensTheme {
        role: 7.0,
        tokens: Some(ProgressTokens {
            width: Some(150.0),
            height: Some(6.0),
            ..ProgressTokens::default()
        }),
    });
    let track = |tree: &telar::ComponentList| {
        tree.commands()
            .iter()
            .find_map(|command| match command {
                telar::DrawCommand::Rect { rect, .. } => Some((rect.width, rect.height)),
                _ => None,
            })
            .expect("the track is drawn")
    };
    assert_eq!(
        track(&bar(ProgressProps::props().label("Upload").build())),
        (150.0, 6.0)
    );
    let (width, height) = track(&bar(ProgressProps::props()
        .label("Upload")
        .size(ControlSize::Small)
        .build()));
    assert_eq!(width, (150.0 * ControlSize::Small.text_scale()).round());
    assert!(
        (height - 6.0 * ControlSize::Small.scale()).abs() <= 0.5,
        "the tokens' lengths are the regular size's, scaled to the bar's, snapped to the pixel grid: {height}"
    );
}

/// An unset bar is the measure and the medium gap of its own size.
#[test]
fn the_bar_scales_with_its_size() {
    telar::set_theme(crate::test_support::TokensTheme::<ProgressTokens> {
        role: 7.0,
        tokens: None,
    });
    for size in [ControlSize::Small, ControlSize::Regular, ControlSize::Large] {
        let tree = bar(ProgressProps::props().label("Upload").size(size).build());
        let track = tree
            .commands()
            .iter()
            .find_map(|command| match command {
                telar::DrawCommand::Rect { rect, .. } => Some((rect.width, rect.height)),
                _ => None,
            })
            .expect("the track is drawn");
        assert_eq!(
            track,
            (
                crate::metrics::measure(size, 16.0),
                crate::metrics::gap_md(size)
            ),
            "{size:?}"
        );
    }
}

fn named_bar(value: f32, label_hidden: bool) -> telar::testing::Scoped<telar::ComponentList> {
    crate::test_support::fresh_layout_runtime();
    telar::testing::scoped(|| {
        let widget = progress(
            ProgressProps::props()
                .label("Upload")
                .label_hidden(label_hidden)
                .value(value)
                .build(),
        )
        .unwrap();
        lay_out(widget.layout_node());
        telar::ComponentList::new(widget)
    })
}

/// A reader hears the bar as what it is, its label once, whether the caption is drawn or not, and how far it has filled, though the keyboard never stops at it.
#[test]
fn a_reader_hears_the_bar_its_name_and_how_far_it_has_filled() {
    for hidden in [false, true] {
        let tree = named_bar(0.4, hidden);
        let nodes = telar::inspect::snapshot(&tree.commands());
        let [node] = &nodes[..] else {
            panic!("the bar is read as one node, its caption inside its name: {nodes:?}");
        };
        assert_eq!(node.role, Role::ProgressBar);
        assert_eq!(node.name, "Upload", "hidden: {hidden}");
        let reading = node
            .value
            .as_ref()
            .and_then(telar::Value::reading)
            .expect("the bar carries a number");
        assert!((reading.now() - 40.0).abs() < 1e-3, "{reading:?}");
        assert_eq!((reading.min(), reading.max()), (0.0, 100.0));
        assert_eq!(node.id, None, "no keyboard stop");
    }
}

/// Which edges of the track the fill of a bar 40% full touches on a surface reading `direction`: its left, its right.
fn fill_touches(direction: Direction) -> (bool, bool) {
    telar::set_direction(direction);
    let tree = named_bar(0.4, false);
    let mut drawn = Vec::new();
    telar::backend::for_each_with_matrix(&tree.commands(), |command, matrix| {
        if let telar::DrawCommand::Rect { rect, .. } = command {
            drawn.push(telar::backend::transform_clip_rect(matrix, *rect));
        }
    });
    telar::set_direction(Direction::Ltr);
    let [track, fill] = drawn[..] else {
        panic!("the track and its fill are drawn: {drawn:?}");
    };
    let near = |a: f32, b: f32| (a - b).abs() < 0.5;
    (
        near(fill.x, track.x),
        near(fill.x + fill.width, track.x + track.width),
    )
}

#[test]
fn the_fill_starts_at_the_inline_start_of_the_track() {
    assert_eq!(
        fill_touches(Direction::Ltr),
        (true, false),
        "from the left on a left-to-right surface"
    );
    assert_eq!(
        fill_touches(Direction::Rtl),
        (false, true),
        "from the right on a right-to-left one"
    );
}

#[test]
fn a_style_amendment_restyles_the_track() {
    let ink = Color::rgb(0.3, 0.3, 0.9);
    let tree = bar(ProgressProps::props()
        .label("Upload")
        .style(move |paint: RectStyle, _: telar::Rect| paint.with_fill(ink))
        .build());
    assert_eq!(
        crate::test_support::first_painted(&tree).fill,
        Some(ink.into())
    );
}

#[test]
fn a_bar_placed_at_the_full_width_is_as_wide_as_what_holds_it() {
    let tree = full_width_bar(ProgressProps::props().label("Upload").build());
    let width = tree.commands().iter().find_map(|command| match command {
        telar::DrawCommand::Rect { rect, .. } => Some(rect.width),
        _ => None,
    });
    assert_eq!(width, Some(300.0));
}

#[test]
fn a_tone_colors_the_fill_whole_and_the_track_with_a_wash_of_it() {
    let fills = |tone: Tone| {
        bar(ProgressProps::props().label("Upload").tone(tone).build())
            .commands()
            .iter()
            .filter_map(|command| match command {
                telar::DrawCommand::Rect { style, .. } => style.fill.map(|fill| fill.solid_color()),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let theme = telar::use_theme_tokens();
    for (tone, hue) in [
        (Tone::Danger, theme.error()),
        (Tone::default(), theme.primary()),
    ] {
        let [track, fill] = fills(tone)[..] else {
            panic!("the track and its fill are drawn");
        };
        assert_eq!(fill, hue);
        assert_eq!(track.with_alpha(hue.a), hue, "the same color");
        assert!(track.a < hue.a, "let through: {track:?}");
    }
}

fn rects(tree: &telar::ComponentList) -> Vec<(telar::Rect, RectStyle)> {
    tree.commands()
        .iter()
        .filter_map(|command| match command {
            telar::DrawCommand::Rect { rect, style } => Some((*rect, **style)),
            _ => None,
        })
        .collect()
}

/// The rect a clip cuts to, and its corner.
type Cut = (telar::Rect, BorderRadius);

/// Every box `tree` draws, with the cut it is drawn under, innermost, if any.
fn rects_and_cuts(tree: &telar::ComponentList) -> Vec<(telar::Rect, RectStyle, Option<Cut>)> {
    let mut cuts = Vec::new();
    let mut drawn = Vec::new();
    for command in tree.commands().iter() {
        match command {
            telar::DrawCommand::PushClip { rect, radius } => cuts.push((*rect, *radius)),
            telar::DrawCommand::PopClip => {
                cuts.pop();
            }
            telar::DrawCommand::Rect { rect, style } => {
                drawn.push((*rect, **style, cuts.last().copied()));
            }
            _ => {}
        }
    }
    drawn
}

#[test]
fn the_fill_is_a_rounded_bar_of_its_own_as_wide_as_the_reading_and_cut_by_the_track_s_corner() {
    let tree = full_width_bar(ProgressProps::props().label("Upload").value(0.25).build());
    let [
        (track, track_style, _),
        (fill, fill_style, Some((cut, corner))),
    ] = rects_and_cuts(&tree)[..]
    else {
        panic!("the track and its fill are drawn, the fill under a cut");
    };
    assert_eq!((track.width, fill.width), (300.0, 75.0));
    assert_eq!(fill.height, track.height);
    assert_eq!(cut, track, "the track cuts what it holds");
    assert_eq!(corner, track_style.radius, "along the corner it paints");
    assert!(
        (fill_style.radius.top_right - track_style.radius.top_right).abs() < 0.01,
        "its leading end is round as the track's ends are: {:?}",
        fill_style.radius
    );
}

/// The track cuts its fill, so whatever reshapes the track — the theme's tokens, a caller's amendment — reshapes the fill's outer ends with it, and a caller restyling the corner says so once.
#[test]
fn reshaping_the_track_reshapes_the_cut_of_its_fill() {
    let fill_cut = |tree: &telar::ComponentList| match rects_and_cuts(tree)[..] {
        [_, (_, _, Some((_, corner)))] => corner,
        _ => panic!("the fill is drawn under the track's cut"),
    };
    telar::set_theme(crate::test_support::TokensTheme {
        role: 7.0,
        tokens: Some(ProgressTokens {
            radius: Some(2.0),
            ..ProgressTokens::default()
        }),
    });
    assert_eq!(
        fill_cut(&bar(ProgressProps::props()
            .label("Upload")
            .value(0.5)
            .build())),
        BorderRadius::all(2.0)
    );

    let tree = bar(ProgressProps::props()
        .label("Upload")
        .value(0.5)
        .style(|paint: RectStyle, _: telar::Rect| paint.with_radius(BorderRadius::all(1.0)))
        .build());
    assert_eq!(fill_cut(&tree), BorderRadius::all(1.0));
}

#[test]
fn a_fill_style_restyles_the_fill_alone() {
    let ink = Color::rgb(0.3, 0.3, 0.9);
    let untouched = rects(&bar(ProgressProps::props()
        .label("Upload")
        .value(0.5)
        .build()))[0]
        .1
        .fill;
    let tree = bar(ProgressProps::props()
        .label("Upload")
        .value(0.5)
        .fill_style(move |paint: RectStyle, _: telar::Rect| paint.with_fill(ink))
        .build());
    let [(_, track), (_, fill)] = rects(&tree)[..] else {
        panic!("the track and its fill are drawn");
    };
    assert_eq!(fill.fill, Some(ink.into()));
    assert_eq!(track.fill, untouched);
}

/// The width the tokens give a bar is the one it takes where there is room: in a column narrower than that, it is the column's width rather than past its edge.
#[test]
fn a_bar_in_a_narrower_column_is_no_wider_than_it() {
    crate::test_support::fresh_layout_runtime();
    let tree = telar::testing::scoped(|| {
        let widget = progress(ProgressProps::props().label("Upload").build()).unwrap();
        let column =
            telar::Container::new(telar::LayoutStyle::column().width(80.0), vec![widget]).unwrap();
        lay_out(column.layout_node());
        telar::ComponentList::new(column)
    });
    let [(track, _), _] = rects(&tree)[..] else {
        panic!("the track and its fill are drawn");
    };
    assert_eq!(track.width, 80.0);
}

/// Which edges of the track the caption "Upload" touches on a surface reading `direction`: its left, its right.
fn caption_touches(direction: Direction) -> (bool, bool) {
    telar::set_direction(direction);
    let tree = named_bar(0.4, false);
    let mut track = None;
    let mut caption = None;
    telar::backend::for_each_with_matrix(&tree.commands(), |command, matrix| match command {
        telar::DrawCommand::Rect { rect, .. } if track.is_none() => {
            track = Some(telar::backend::transform_clip_rect(matrix, *rect));
        }
        telar::DrawCommand::Text { text, rect, .. } if text.as_ref() == "Upload" => {
            caption = Some(telar::backend::transform_clip_rect(matrix, *rect));
        }
        _ => {}
    });
    telar::set_direction(Direction::Ltr);
    let (track, caption) = (
        track.expect("the track is drawn"),
        caption.expect("the caption is drawn"),
    );
    let near = |a: f32, b: f32| (a - b).abs() < 0.5;
    (
        near(caption.x, track.x),
        near(caption.x + caption.width, track.x + track.width),
    )
}

#[test]
fn the_caption_stands_at_the_inline_start_of_the_bar() {
    assert_eq!(
        caption_touches(Direction::Ltr),
        (true, false),
        "at the left on a left-to-right surface"
    );
    assert_eq!(
        caption_touches(Direction::Rtl),
        (false, true),
        "at the right on a right-to-left one"
    );
}

/// The number a reader hears for the one node of `tree`, and the words for it.
fn heard(tree: &telar::ComponentList) -> Option<(f64, Option<String>)> {
    match telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .next()
        .expect("the bar is read")
        .value?
    {
        telar::Value::Number { reading, text } => {
            Some((reading.now(), text.map(|text| text.to_string())))
        }
        telar::Value::Text(text) => panic!("a bar is heard as a number: {text}"),
    }
}

#[test]
fn a_bar_between_bounds_of_its_own_is_heard_at_its_share_of_them_or_in_the_words_given() {
    let props = || {
        ProgressProps::props()
            .label("Files")
            .value(4.0)
            .min(2.0)
            .max(10.0)
    };
    assert_eq!(heard(&bar(props().build())), Some((25.0, None)));
    assert_eq!(
        heard(&bar(props()
            .format(|files| format!("{files} files"))
            .build())),
        Some((25.0, Some("4 files".to_string())))
    );
}

#[test]
fn a_bar_with_nothing_between_its_bounds_stands_empty() {
    let tree = bar(ProgressProps::props()
        .label("Files")
        .value(0.0)
        .max(0.0)
        .build());
    assert_eq!(heard(&tree), Some((0.0, None)));
}

/// Where the moving piece stands in its track, as shares of the track's width: its left edge, its right one.
fn piece(tree: &telar::ComponentList) -> (f32, f32) {
    let mut drawn = Vec::new();
    telar::backend::for_each_with_matrix(&tree.commands(), |command, matrix| {
        if let telar::DrawCommand::Rect { rect, .. } = command {
            drawn.push(telar::backend::transform_clip_rect(matrix, *rect));
        }
    });
    let [track, piece] = drawn[..] else {
        panic!("the track and the piece moving along it are drawn: {drawn:?}");
    };
    (
        (piece.x - track.x) / track.width,
        (piece.x + piece.width - track.x) / track.width,
    )
}

#[test]
fn work_that_cannot_say_how_far_it_has_come_moves_along_the_bar_and_is_heard_with_no_reading() {
    for (direction, forward) in [(Direction::Ltr, 1.0), (Direction::Rtl, -1.0)] {
        telar::set_direction(direction);
        let tree = bar(ProgressProps::props().label("Sync").build());
        assert_eq!(heard(&tree), None);
        telar::motion::tick();
        telar::testing::advance_clock(std::time::Duration::from_millis(500));
        telar::motion::tick();
        let before = piece(&tree).0;
        telar::testing::advance_clock(std::time::Duration::from_millis(300));
        telar::motion::tick();
        let after = piece(&tree).0;
        telar::set_direction(Direction::Ltr);
        assert!(
            (after - before) * forward > 0.0,
            "{direction:?}: {before} to {after}"
        );
    }
}

#[test]
fn the_moving_piece_stands_still_in_the_middle_where_less_motion_is_asked_for() {
    telar::set_reduced_motion_override(Some(true));
    let tree = bar(ProgressProps::props().label("Sync").build());
    telar::motion::tick();
    let before = piece(&tree);
    telar::testing::advance_clock(std::time::Duration::from_millis(300));
    telar::motion::tick();
    let after = piece(&tree);
    telar::set_reduced_motion_override(None);
    assert_eq!(before, after);
    assert!(
        (before.0 - (1.0 - before.1)).abs() < 0.01,
        "as much track on both sides: {before:?}"
    );
}

#[test]
fn a_bar_fills_as_soon_as_its_work_says_how_far_it_has_come() {
    let done = signal(None::<f32>);
    let tree = bar(ProgressProps::props().label("Sync").value(done).build());
    done.set(Some(0.5));
    telar::relayout_if_dirty();
    let (start, end) = piece(&tree);
    assert!(
        start.abs() < 0.01 && (end - 0.5).abs() < 0.01,
        "{start} to {end}"
    );
    assert_eq!(heard(&tree), Some((50.0, None)));
}
