use telar::testing::{Scoped, mount};
use telar::{
    Color, ComponentList, Container, DrawCommand, LayoutScrollArea, LayoutStyle, Rect, RectStyle,
    SizeDimension, StyledContainer, relayout_if_dirty, reset_layout_runtime,
};

use super::*;
use crate::page::tests::Numbered;

const WIDTH: f32 = 400.0;
const HEIGHT: f32 = 300.0;
const CONTENT: Color = Color::rgb(0.8, 0.1, 0.1);

fn page(tab: &u8) -> Result<Box<dyn LayoutItem>, LayoutError> {
    if *tab == 0 {
        return filled(vec![]);
    }
    let scroll = LayoutScrollArea::new(
        LayoutStyle::new()
            .width(SizeDimension::Percent(1.0))
            .height(SizeDimension::Percent(1.0)),
        box_item(StyledContainer::new(
            LayoutStyle::new()
                .width(SizeDimension::Percent(1.0))
                .height(3000.0),
            |_| RectStyle::filled(CONTENT, 0.0),
            vec![],
        )?),
    )?;
    filled(vec![box_item(scroll)])
}

fn mount_tabs(transition: NavTransition) -> (Scoped<ComponentList>, TabStacks<u8, Numbered>) {
    reset_layout_runtime();
    let stacks = TabStacks::new(signal(0u8), &[0, 1], |_| Navigator::new(Numbered(0)));
    let host_stacks = stacks.clone();
    let tree = mount(
        move || {
            let host: TabHost<_, _> = TabHost::new(
                host_stacks,
                |tab: &u8, _: PageEntry<Numbered>| page(tab),
                TabSettings::default(),
            )
            .unwrap()
            .with_tab_transition(transition);
            Container::new(
                LayoutStyle::new()
                    .flex_column()
                    .width(SizeDimension::Percent(1.0))
                    .height(SizeDimension::Percent(1.0)),
                vec![box_item(host)],
            )
            .unwrap()
        },
        WIDTH as u32,
        HEIGHT as u32,
    );
    (tree, stacks)
}

fn frame(tree: &ComponentList) -> Vec<DrawCommand> {
    relayout_if_dirty();
    tree.commands().clone()
}

/// Where each fill of `color` shows on the surface: its rect cut to every clip drawn around it.
fn shown(commands: &[DrawCommand], color: Color) -> Vec<Rect> {
    let mut clips: Vec<Rect> = Vec::new();
    let mut found = Vec::new();
    telar::backend::for_each_with_matrix(commands, |command, matrix| match command {
        DrawCommand::PushClip { rect, .. } => {
            let rect = telar::backend::transform_clip_rect(matrix, *rect);
            let within = match clips.last() {
                Some(outer) => outer.intersect(rect).unwrap_or_default(),
                None => rect,
            };
            clips.push(within);
        }
        DrawCommand::PopClip => {
            clips.pop();
        }
        DrawCommand::Rect { rect, style, .. } if style.fill == Some(color.into()) => {
            let rect = telar::backend::transform_clip_rect(matrix, *rect);
            let seen = match clips.last() {
                Some(clip) => clip.intersect(rect),
                None => Some(rect),
            };
            found.extend(seen);
        }
        _ => {}
    });
    found
}

fn assert_within_surface(commands: &[DrawCommand], frame: usize) {
    let fills = shown(commands, CONTENT);
    assert!(!fills.is_empty(), "frame {frame} draws the tall content");
    for fill in fills {
        assert!(
            fill.y >= 0.0
                && fill.y + fill.height <= HEIGHT
                && fill.x >= 0.0
                && fill.x + fill.width <= WIDTH,
            "frame {frame} shows the scroll's content at {fill:?}, past the {WIDTH}x{HEIGHT} surface"
        );
    }
}

#[test]
fn a_tall_scroll_in_a_tab_fits_the_surface_from_its_first_frame() {
    for transition in [NavTransition::None, NavTransition::Fade] {
        let (tree, stacks) = mount_tabs(transition);
        frame(&tree);
        stacks.select(1);
        for n in 0..3 {
            assert_within_surface(&frame(&tree), n);
        }
        drop(tree);
    }
}

const FRAME: std::time::Duration = std::time::Duration::from_nanos(1_000_000_000 / 60);

/// One pass of the runner's loop: time moves a frame, then due timers and the motion tick run inside the loop's batch, whose writes flush only once it lifts, before layout and the draw.
fn runner_frame(tree: &ComponentList) -> Vec<DrawCommand> {
    telar::batch(|| {
        telar::testing::advance_time(FRAME);
        telar::motion::tick();
    });
    frame(tree)
}

/// How opaque, and how far right of its resting place, the incoming tab's content is drawn: `None` while nothing of it is drawn.
fn incoming(commands: &[DrawCommand]) -> Option<(f32, f32)> {
    let mut layers = vec![1.0f32];
    let mut seen = None;
    telar::backend::for_each_with_matrix(commands, |command, matrix| match command {
        DrawCommand::PushLayer { opacity, .. } => {
            let around = layers.last().copied().unwrap_or(1.0);
            layers.push(around * opacity);
        }
        DrawCommand::PopLayer => {
            layers.pop();
        }
        DrawCommand::Rect { rect, style, .. }
            if seen.is_none() && style.fill == Some(CONTENT.into()) =>
        {
            let at = telar::backend::transform_clip_rect(matrix, *rect);
            seen = Some((layers.last().copied().unwrap_or(1.0), at.x));
        }
        _ => {}
    });
    seen
}

/// A tab a timer selects is drawn at its entrance's start on the frame of the switch, and one step into it on the next, for a fade and for a slide alike.
#[test]
fn a_timer_driven_switch_shows_the_entrance_moving_on_the_frame_after_it() {
    for transition in [NavTransition::Fade, NavTransition::SlideHorizontal] {
        let (tree, stacks) = mount_tabs(transition);
        frame(&tree);
        let _switch = telar::run_after(FRAME, move || stacks.select(1));
        let switched = incoming(&runner_frame(&tree)).expect("the switch draws the incoming tab");
        let next = incoming(&runner_frame(&tree)).expect("the entrance keeps drawing it");
        match transition {
            NavTransition::Fade => {
                assert_eq!(
                    switched.0, 0.0,
                    "the frame of the switch draws the fade's start"
                );
                assert!(
                    next.0 > 0.0 && next.0 < 1.0,
                    "the frame after the switch draws the fade's first step, not {}",
                    next.0
                );
            }
            _ => {
                assert_eq!(
                    switched.1, WIDTH,
                    "the frame of the switch draws the slide's start"
                );
                assert!(
                    next.1 > 0.0 && next.1 < WIDTH,
                    "the frame after the switch draws the slide's first step, not x = {}",
                    next.1
                );
            }
        }
        drop(tree);
    }
}
