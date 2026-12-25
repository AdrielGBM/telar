use super::*;
use crate::preview::PreviewContext;
use crate::{Container, LayoutError, LayoutItem, LayoutStyle};

fn empty(_: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    Ok(Box::new(Container::new(LayoutStyle::new(), Vec::new())?))
}

#[test]
fn distinct_ids_are_fine() {
    let entries = [
        PreviewEntry::new("demo--card--a", "card", "A", empty),
        PreviewEntry::new("demo--card--b", "card", "B", empty),
    ];
    assert_eq!(duplicate_ids(&entries), None);
}

#[test]
fn a_repeated_id_names_where_each_of_its_previews_is_written() {
    let entries = [
        PreviewEntry::new("demo--card--a", "card", "A", empty).location("/src/a.rs", 3),
        PreviewEntry::new("demo--card--b", "card", "B", empty),
        PreviewEntry::new("demo--card--a", "card", "a", empty).location("/src/b.rs", 9),
    ];
    assert_eq!(
        duplicate_ids(&entries).as_deref(),
        Some(
            "preview id `demo--card--a` names 2 previews (/src/a.rs:3, /src/b.rs:9); rename all but one"
        )
    );
}

#[test]
fn a_preview_with_no_file_is_named_instead() {
    let entries = [
        PreviewEntry::new("demo--card--a", "card", "A", empty),
        PreviewEntry::new("demo--card--a", "card", "a", empty),
    ];
    let message = duplicate_ids(&entries).unwrap();
    assert!(message.contains("(\"A\", \"a\")"), "{message}");
}

#[test]
fn a_canvas_for_an_entry_is_seeded_from_its_env() {
    let entry = PreviewEntry::new("demo--card--a", "card", "A", empty)
        .locale(const { &crate::locale_tag!("ar") });
    let ctx = PreviewContext::for_entry(&entry).unwrap();
    assert_eq!(ctx.globals().locale().get(), Some(crate::locale_tag!("ar")));
    assert_eq!(ctx.globals().mode().get(), None);
    assert_eq!(ctx.actions().count(), 0);
}

#[test]
fn a_host_shares_its_log_and_globals_with_every_canvas_it_builds() {
    let actions = crate::preview::ActionLog::new();
    let globals = crate::preview::Globals::new();
    let ctx = PreviewContext::default()
        .with_actions(actions)
        .with_globals(globals);
    ctx.clone().actions().log("on_press", Vec::new());
    let dark = crate::register_mode("dark", || {});
    ctx.globals().mode().set(Some(dark.clone()));
    assert_eq!(actions.count_of("on_press"), 1);
    assert_eq!(globals.mode().get(), Some(dark));
}

fn titled(id: &'static str, component: &'static str, title: &'static str) -> PreviewEntry {
    PreviewEntry::new(id, component, "A", empty).title(title)
}

#[test]
fn a_blank_request_names_nothing() {
    assert_eq!(
        PreviewRequest::new(Some(" "), Some("")),
        PreviewRequest::default()
    );
    assert_eq!(PreviewRequest::new(None, None), PreviewRequest::default());
}

#[test]
fn a_request_carries_the_id_and_the_component() {
    let request = PreviewRequest::new(Some("demo--card--a"), Some("card"));
    assert_eq!(request.id.as_deref(), Some("demo--card--a"));
    assert_eq!(request.component.as_deref(), Some("card"));
}

#[test]
fn a_component_matches_by_name_or_by_the_title_last_segment() {
    let request = PreviewRequest::new(None, Some("Button"));
    assert!(request.matches_component(&titled("a", "Button", "Inputs/Button")));
    assert!(request.matches_component(&titled("b", "primary", "Inputs/Button")));
    assert!(!request.matches_component(&titled("c", "field", "Inputs/Field")));
    assert!(PreviewRequest::default().matches_component(&titled("c", "field", "Inputs/Field")));
}

#[test]
fn an_id_resolves_before_a_component() {
    let entries = [
        titled("a", "button", "Inputs/Button"),
        titled("b", "field", "Inputs/Field"),
    ];
    let both = PreviewRequest::new(Some("b"), Some("button"));
    assert_eq!(both.resolve(&entries).map(|entry| entry.id), Some("b"));
    let component = PreviewRequest::new(Some("gone"), Some("field"));
    assert_eq!(component.resolve(&entries).map(|entry| entry.id), Some("b"));
    assert!(
        PreviewRequest::new(None, Some("gone"))
            .resolve(&entries)
            .is_none()
    );
}

/// A padded page is a column aligned to its start, and a column's cross-axis start is the inline start: under RTL the preview sits in the top-right corner, inside the padding.
#[test]
fn a_padded_preview_starts_at_the_inline_start_corner_under_rtl() {
    use crate::{AvailableSpace, Direction, compute_layout, set_direction, signal};

    for (direction, x) in [
        (Direction::Ltr, PAGE_PADDING),
        (Direction::Rtl, 300.0 - PAGE_PADDING - 80.0),
    ] {
        crate::reset_layout_runtime();
        set_direction(direction);
        let placed = crate::testing::scoped(|| {
            let preview = Container::new(LayoutStyle::new().width(80.0).height(40.0), Vec::new())
                .map(|preview| Box::new(preview) as Box<dyn LayoutItem>)
                .unwrap();
            let node = preview.layout_node();
            let page = page(Layout::Padded, signal(None), preview, None, None).unwrap();
            compute_layout(
                page.layout_node(),
                AvailableSpace::Definite(300.0),
                AvailableSpace::Definite(200.0),
            )
            .unwrap();
            crate::use_absolute_rect(node).unwrap()
        });
        set_direction(Direction::Ltr);
        assert_eq!((placed.x, placed.y), (x, PAGE_PADDING), "{direction:?}");
    }
}

#[test]
fn a_measured_page_reports_the_preview_height_with_its_padding_and_a_fullscreen_one_reports_nothing()
 {
    use crate::{AvailableSpace, compute_layout, signal};

    for (layout, expected) in [
        (Layout::Padded, 40.0 + 2.0 * PAGE_PADDING),
        (Layout::Centered, 40.0 + 2.0 * PAGE_PADDING),
        (Layout::Fullscreen, 0.0),
    ] {
        crate::reset_layout_runtime();
        let measured = signal(0.0);
        let _page = crate::testing::scoped(|| {
            let preview = Container::new(LayoutStyle::new().width(80.0).height(40.0), Vec::new())
                .map(|preview| Box::new(preview) as Box<dyn LayoutItem>)
                .unwrap();
            let page = page(layout, signal(None), preview, Some(measured), None).unwrap();
            compute_layout(
                page.layout_node(),
                AvailableSpace::Definite(300.0),
                AvailableSpace::Definite(200.0),
            )
            .unwrap();
            page
        });
        assert_eq!(measured.get(), expected, "{layout:?}");
    }
}

/// A preview that would rather be wider than its canvas is given no more than the canvas, so one that makes room for itself does as the canvas narrows.
#[test]
fn a_preview_is_never_given_more_width_than_its_canvas() {
    use crate::{AvailableSpace, SizeDimension, compute_layout, signal};

    for layout in [Layout::Padded, Layout::Centered] {
        crate::reset_layout_runtime();
        let placed = crate::testing::scoped(|| {
            let preview = Container::new(
                LayoutStyle::new()
                    .width(300.0)
                    .max_width(SizeDimension::Percent(1.0))
                    .min_width(0.0)
                    .height(40.0),
                Vec::new(),
            )
            .map(|preview| Box::new(preview) as Box<dyn LayoutItem>)
            .unwrap();
            let node = preview.layout_node();
            let page = page(layout, signal(None), preview, None, None).unwrap();
            compute_layout(
                page.layout_node(),
                AvailableSpace::Definite(180.0),
                AvailableSpace::Definite(200.0),
            )
            .unwrap();
            crate::use_absolute_rect(node).unwrap()
        });
        let room = match layout {
            Layout::Padded => 180.0 - 2.0 * PAGE_PADDING,
            _ => 180.0,
        };
        assert_eq!(placed.width, room, "{layout:?}");
    }
}
