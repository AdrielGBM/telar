//! The demos whose box moves by a translation: it stays in the track it runs along whichever way the page reads.

use telar::testing::{Scoped, drawn_text, drawn_where, mount, press, release};
use telar::{
    ComponentList, Container, Direction, LayoutError, LayoutItem, LayoutStyle, Rect, Role, box_item,
};

use crate::core::theme::SandboxTheme;
use crate::features::input::drag::drag_to_value::{DragToValueProps, drag_to_value};
use crate::features::input::pointer_events::track_rect::{TrackRectProps, track_rect};
use crate::features::motion::reduced_motion::animations_follow::{
    AnimationsFollowProps, animations_follow,
};
use crate::features::motion::transitions::steps::{StepsProps, steps};
use crate::nav::center;

const WINDOW: f32 = 400.0;

fn either_way<L: LayoutItem + 'static>(
    demo: impl Fn() -> Result<L, LayoutError>,
    check: impl Fn(&mut Scoped<ComponentList>, Direction),
) {
    telar::backend::init_default_text_metrics();
    telar::set_theme(SandboxTheme::modern());
    telar::set_reduced_motion_override(Some(true));
    for direction in [Direction::Ltr, Direction::Rtl] {
        telar::set_direction(direction);
        let page = || {
            Container::new(
                LayoutStyle::column().pad(20.0),
                vec![box_item(demo().unwrap())],
            )
        };
        let mut tree = mount(|| page().unwrap(), WINDOW as u32, 300);
        check(&mut tree, direction);
    }
    telar::set_direction(Direction::Ltr);
    telar::set_reduced_motion_override(None);
}

/// Where the box `width` by `height` is drawn.
fn drawn(tree: &ComponentList, width: f32, height: f32) -> Rect {
    drawn_where(tree, |command| match command {
        telar::DrawCommand::Rect { rect, .. } => {
            ((rect.width, rect.height) == (width, height)).then_some(*rect)
        }
        _ => None,
    })
    .expect("the box is drawn")
    .rect
}

fn click(tree: &mut ComponentList, (x, y): (f64, f64)) {
    tree.on_event(&press(x, y));
    tree.on_event(&release(x, y));
    telar::relayout_if_dirty();
}

fn click_button(tree: &mut ComponentList, name: &str) {
    let button = telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.role == Role::Button && node.name == name)
        .expect("the demo has the button");
    click(tree, center(&button));
}

fn runs_to_the_right(before: Rect, after: Rect, direction: Direction) {
    assert!(
        before.x >= 0.0 && before.x < after.x && after.x + after.width <= WINDOW,
        "{direction:?}: from {before:?} to {after:?}"
    );
}

#[test]
fn a_dragged_thumb_stays_in_its_track_under_the_pointer() {
    either_way(
        || drag_to_value(DragToValueProps::props().build()),
        |tree, direction| {
            let track = drawn(tree, 280.0, 14.0);
            for share in [0.25, 0.75] {
                let x = track.x + share * track.width;
                click(tree, (f64::from(x), f64::from(track.y + 7.0)));
                let thumb = drawn(tree, 14.0, 14.0);
                assert!(
                    thumb.x <= x && x <= thumb.x + thumb.width,
                    "{direction:?}: {thumb:?} for a press at {x}"
                );
            }
        },
    );
}

#[test]
fn a_box_that_slides_stays_in_its_track() {
    either_way(
        || steps(StepsProps::props().build()),
        |tree, direction| {
            let before = drawn(tree, 24.0, 24.0);
            click_button(tree, "Move");
            runs_to_the_right(before, drawn(tree, 24.0, 24.0), direction);
        },
    );
    either_way(
        || animations_follow(AnimationsFollowProps::props().build()),
        |tree, direction| {
            let before = drawn(tree, 40.0, 12.0);
            click_button(tree, "Slide");
            runs_to_the_right(before, drawn(tree, 40.0, 12.0), direction);
        },
    );
}

#[test]
fn an_underline_stands_under_the_tab_it_marks() {
    either_way(
        || track_rect(TrackRectProps::props().build()),
        |tree, direction| {
            for name in ["Overview", "Details"] {
                let tab = drawn_text(tree, name).expect("the demo has the tab").rect;
                let middle = tab.x + tab.width / 2.0;
                click(tree, (f64::from(middle), f64::from(tab.y + 4.0)));
                let line = drawn_where(tree, |command| match command {
                    telar::DrawCommand::Rect { rect, .. } => (rect.height == 3.0).then_some(*rect),
                    _ => None,
                })
                .expect("the tab is underlined")
                .rect;
                assert!(
                    (line.x + line.width / 2.0 - middle).abs() < 1.0,
                    "{direction:?}: {line:?} under {tab:?}"
                );
            }
        },
    );
}
