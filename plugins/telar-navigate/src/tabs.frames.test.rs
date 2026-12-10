use telar::testing::{Scoped, mount};
use telar::{
    Color, ComponentList, Container, DrawCommand, LayoutScrollArea, LayoutStyle, Rect, RectStyle,
    SizeDimension, StyledContainer, relayout_if_dirty, reset_layout_runtime,
};

use super::*;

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

fn mount_tabs(transition: NavTransition) -> (Scoped<ComponentList>, TabStacks<u8, ()>) {
    reset_layout_runtime();
    let stacks = TabStacks::new(signal(0u8), &[0, 1], |_| Navigator::new(()));
    let host_stacks = stacks.clone();
    let tree = mount(
        move || {
            let host = TabHost::new(
                host_stacks,
                |tab: &u8, _: &()| page(tab),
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
    telar::for_each_with_matrix(commands, |command, matrix| match command {
        DrawCommand::PushClip { rect, .. } => {
            let rect = telar::transform_clip_rect(matrix, *rect);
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
            let rect = telar::transform_clip_rect(matrix, *rect);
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
