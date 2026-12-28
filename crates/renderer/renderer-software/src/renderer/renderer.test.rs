use std::iter;
use std::sync::Arc;

use geometry_core::{Point, Rect};
use platform_headless::HeadlessWindow;
use renderer_core::dirty::FrameDiff;
use renderer_core::dirty_scenarios::{self, Plan, Scenario};
use renderer_core::{
    BackdropBlur, BlendMode, BorderRadius, Color, DrawCommand, Element, ElementId, FontMetrics,
    PathData, PathStyle, RectStyle, RenderBackend, Semantics, Shadow, ShapeStyle, Stroke,
};

use super::SoftwareRenderer;
use super::pixels::{PixelBounds, clamp_to_pixels};
use super::present::FrameOp;
use crate::SoftwareRendererConfig;

// The caches are a thread-local, so which thread builds them decides whether the renderer sees its own fonts. Building them in the constructor furnished the UI thread for a renderer drawing on another. Run on a fresh thread, because the test binary's main thread may already have caches from another case.
#[test]
fn the_drawing_thread_builds_the_caches_not_the_constructing_one() {
    std::thread::spawn(|| {
        assert!(!crate::caches::initialized(), "a fresh thread starts empty");

        let mut renderer = SoftwareRenderer::<HeadlessWindow, HeadlessWindow>::new_headless(
            8,
            8,
            SoftwareRendererConfig::default(),
        );
        assert!(
            !crate::caches::initialized(),
            "constructing must not load fonts on this thread"
        );

        renderer.begin_frame(8, 8, 1.0, 0).unwrap();
        assert!(
            crate::caches::initialized(),
            "the first frame builds them, on the thread that draws"
        );
    })
    .join()
    .unwrap();
}

const UNTOUCHED: [u8; 4] = [255, 0, 255, 255];
const BACKGROUND: [u8; 4] = [10, 10, 10, 255];
const SMALL: (u32, u32) = (640, 400);

pub(super) struct Drawn {
    pub(super) pixels: Vec<u8>,
    pub(super) frame_op: FrameOp,
}

// With `poison`, every frame after the first starts from a color no frame draws, so the pixels still wearing it are the ones the renderer chose not to repaint.
pub(super) fn draw(size: (u32, u32), frames: &[&[DrawCommand]], poison: bool) -> Drawn {
    let (width, height) = size;
    let mut renderer = SoftwareRenderer::<HeadlessWindow, HeadlessWindow>::new_headless(
        width,
        height,
        SoftwareRendererConfig::default(),
    );
    let [r, g, b, _] = BACKGROUND;
    let mut frame_op = FrameOp::NoChange;
    for (generation, frame) in frames.iter().enumerate() {
        if poison && generation > 0 {
            let [r, g, b, a] = UNTOUCHED;
            renderer
                .target
                .pixmap
                .as_mut()
                .expect("a frame was drawn")
                .fill(tiny_skia::Color::from_rgba8(r, g, b, a));
        }
        renderer
            .begin_frame(width, height, 1.0, generation as u64)
            .unwrap();
        frame_op = renderer
            .render(frame, Some(Color::from_rgb_u8(r, g, b)))
            .expect("the frame has a buffer");
    }
    Drawn {
        pixels: renderer
            .pixmap()
            .expect("a frame was drawn")
            .data()
            .to_vec(),
        frame_op,
    }
}

fn pixel(drawn: &Drawn, width: u32, x: u32, y: u32) -> [u8; 4] {
    let at = ((y * width + x) * 4) as usize;
    drawn.pixels[at..at + 4].try_into().unwrap()
}

fn on_pixels(rects: &[Rect], (width, height): (u32, u32)) -> Vec<PixelBounds> {
    let mut bounds: Vec<PixelBounds> = rects
        .iter()
        .filter_map(|rect| clamp_to_pixels(*rect, width, height))
        .collect();
    bounds.sort_unstable();
    bounds
}

// A blit changes its whole clip but repaints only the band it exposed.
fn regions_of(plan: &Plan) -> (Vec<Rect>, Vec<Rect>) {
    match plan {
        Plan::Damage(rects) => (rects.clone(), rects.clone()),
        Plan::Scroll {
            clip,
            exposed,
            extra,
            ..
        } => (
            iter::once(*exposed).chain(extra.iter().copied()).collect(),
            iter::once(*clip).chain(extra.iter().copied()).collect(),
        ),
    }
}

fn diffed(old: &[DrawCommand], new: &[DrawCommand]) -> (Vec<Rect>, Vec<Rect>) {
    let change = FrameDiff::default().compare(new, old, None, |cmd, matrix| {
        renderer_core::culling::command_visual_rect(cmd, matrix, &FontMetrics::default())
    });
    assert!(change.scroll.is_none(), "these frames do not scroll");
    let damage = change.damage.to_vec();
    (damage.clone(), damage)
}

fn assert_exact_repaint(
    what: &str,
    size: (u32, u32),
    old: &[DrawCommand],
    new: &[DrawCommand],
    (repainted, declared): (Vec<Rect>, Vec<Rect>),
) {
    let width = size.0;
    let incremental = draw(size, &[old, new], false);
    let fresh = draw(size, &[new], false);
    let stale = incremental
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .zip(fresh.pixels.as_chunks::<4>().0)
        .position(|(a, b)| a != b)
        .map(|i| (i as u32 % width, i as u32 / width));
    assert!(
        stale.is_none(),
        "{what}: pixel {stale:?} differs from the new frame drawn from scratch"
    );

    let regions = on_pixels(&repainted, size);
    let poisoned = draw(size, &[old, new], true);
    let disagreement = poisoned
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .find_map(|(i, px)| {
            let (x, y) = (i as u32 % width, i as u32 / width);
            let planned = regions
                .iter()
                .any(|&(x0, y0, x1, y1)| (x0..x1).contains(&x) && (y0..y1).contains(&y));
            let touched = *px != UNTOUCHED;
            (touched != planned).then_some((x, y, touched))
        });
    assert!(
        disagreement.is_none(),
        "{what}: (x, y, repainted) {disagreement:?} disagrees with the planned regions {repainted:?}"
    );

    let FrameOp::Regions(changed) = &incremental.frame_op else {
        panic!(
            "{what}: an incremental frame declares regions, not {:?}",
            incremental.frame_op
        );
    };
    assert_eq!(
        on_pixels(changed, size),
        on_pixels(&declared, size),
        "{what}: the present declares what the plan changed"
    );
}

fn scenario(name: &str) -> Scenario {
    dirty_scenarios::all()
        .into_iter()
        .find(|scenario| scenario.name == name)
        .expect("a shared scenario by that name")
}

fn open(id: u64) -> DrawCommand {
    DrawCommand::PushElement {
        element: Arc::new(Element::new(
            ElementId(id),
            Semantics::group(),
            "",
            Rect::default(),
        )),
    }
}

fn boxed(x: f32, y: f32, width: f32, height: f32, style: RectStyle) -> DrawCommand {
    DrawCommand::Rect {
        rect: Rect::new(x, y, width, height),
        style: Arc::new(style),
    }
}

fn circle(cx: f32, cy: f32, r: f32) -> PathData {
    let k = r * 0.552_284_8;
    PathData::new()
        .move_to(Point::new(cx + r, cy))
        .cubic_to(
            Point::new(cx + r, cy + k),
            Point::new(cx + k, cy + r),
            Point::new(cx, cy + r),
        )
        .cubic_to(
            Point::new(cx - k, cy + r),
            Point::new(cx - r, cy + k),
            Point::new(cx - r, cy),
        )
        .cubic_to(
            Point::new(cx - r, cy - k),
            Point::new(cx - k, cy - r),
            Point::new(cx, cy - r),
        )
        .cubic_to(
            Point::new(cx + k, cy - r),
            Point::new(cx + r, cy - k),
            Point::new(cx + r, cy),
        )
        .close()
}

#[test]
fn every_shared_scenario_repaints_exactly_its_plan_and_matches_a_fresh_frame() {
    for scenario in dirty_scenarios::all() {
        assert_exact_repaint(
            scenario.name,
            scenario.size,
            &scenario.old,
            &scenario.new,
            regions_of(&scenario.plan),
        );
    }
}

#[test]
fn a_translucent_layer_draws_only_inside_the_clip_it_is_in() {
    let scenario = scenario("a translucent layer spilling past its clip");
    let drawn = draw(scenario.size, &[&scenario.new], false);
    let at = |x, y| pixel(&drawn, scenario.size.0, x, y);
    assert_ne!(at(700, 680), BACKGROUND, "inside the clip the layer shows");
    assert_eq!(at(820, 680), BACKGROUND, "right of the clip");
    assert_eq!(at(700, 720), BACKGROUND, "below the clip");
}

#[test]
fn a_layer_nested_in_a_rounded_clip_keeps_to_its_corners() {
    let scenario = scenario("a layer nested in a rounded clip");
    let drawn = draw(scenario.size, &[&scenario.new], false);
    let at = |x, y| pixel(&drawn, scenario.size.0, x, y);
    assert_ne!(
        at(1000, 300),
        BACKGROUND,
        "the outer layer shows in the clip"
    );
    assert_ne!(
        at(920, 260),
        at(1000, 300),
        "the nested layer shows over it"
    );
    assert_eq!(at(901, 201), BACKGROUND, "outside the top-left corner");
    assert_eq!(at(1098, 318), BACKGROUND, "outside the bottom-right corner");
    assert_eq!(at(890, 260), BACKGROUND, "the nested layer past the clip");
}

#[test]
fn antialiased_edges_crossing_a_repainted_region_match_a_fresh_frame() {
    let frame = |accent: Color| {
        vec![
            boxed(
                100.3,
                80.6,
                300.5,
                180.2,
                RectStyle::filled(Color::from_rgba_u8(90, 160, 220, 190), 37.7),
            ),
            DrawCommand::Path {
                data: Arc::new(circle(400.4, 100.7, 30.3)),
                style: Arc::new(
                    PathStyle::default()
                        .with_fill(Color::from_rgba_u8(240, 90, 60, 160))
                        .with_stroke(Stroke::new(Color::from_rgb_u8(240, 240, 240), 3.5)),
                ),
            },
            open(1),
            boxed(370.0, 70.0, 48.0, 60.0, RectStyle::filled(accent, 0.0)),
            DrawCommand::PopElement,
        ]
    };
    let old = frame(Color::from_rgba_u8(60, 200, 90, 120));
    let new = frame(Color::from_rgba_u8(200, 60, 160, 120));
    assert_exact_repaint(
        "antialiased edges crossing the region",
        SMALL,
        &old,
        &new,
        diffed(&old, &new),
    );
}

#[test]
fn a_shadow_crossing_a_repainted_region_matches_a_fresh_frame() {
    let card = RectStyle::filled(Color::from_rgb_u8(230, 230, 235), 12.0).with_shadow(
        Shadow::new(6.0, 9.0, 18.0, Color::from_rgba_u8(0, 0, 0, 140)).with_spread(2.0),
    );
    let frame = |accent: Color| {
        vec![
            boxed(120.0, 90.0, 260.0, 160.0, card),
            open(1),
            boxed(360.0, 230.0, 40.0, 50.0, RectStyle::filled(accent, 0.0)),
            DrawCommand::PopElement,
        ]
    };
    let old = frame(Color::from_rgba_u8(60, 200, 90, 90));
    let new = frame(Color::from_rgba_u8(200, 60, 160, 90));
    assert_exact_repaint(
        "a shadow crossing the region",
        SMALL,
        &old,
        &new,
        diffed(&old, &new),
    );
}

#[test]
fn a_change_beneath_a_backdrop_blur_repaints_the_whole_blur_exactly() {
    let frame = |accent: Color| {
        vec![
            boxed(
                0.0,
                0.0,
                640.0,
                400.0,
                RectStyle::filled(Color::from_rgb_u8(40, 44, 52), 0.0),
            ),
            open(1),
            boxed(300.0, 180.0, 40.0, 40.0, RectStyle::filled(accent, 0.0)),
            DrawCommand::PopElement,
            open(2),
            DrawCommand::PushLayer {
                opacity: 1.0,
                backdrop_blur: Some(BackdropBlur {
                    radius: 8.0,
                    area: Rect::new(260.0, 150.0, 200.0, 120.0),
                }),
                blend: BlendMode::Normal,
                mask: renderer_core::LayerMask::None,
            },
            boxed(
                260.0,
                150.0,
                200.0,
                120.0,
                RectStyle::filled(Color::from_rgba_u8(255, 255, 255, 60), 16.0),
            ),
            DrawCommand::PopLayer,
            DrawCommand::PopElement,
        ]
    };
    let old = frame(Color::from_rgb_u8(220, 40, 40));
    let new = frame(Color::from_rgb_u8(40, 220, 90));
    let planned = diffed(&old, &new);
    let blur = Rect::new(260.0, 150.0, 200.0, 120.0);
    assert!(
        planned.0.iter().any(|region| region.x <= blur.x
            && region.y <= blur.y
            && region.x + region.width >= blur.x + blur.width
            && region.y + region.height >= blur.y + blur.height),
        "the plan grows to the whole blur the change reaches: {:?}",
        planned.0
    );
    assert_exact_repaint(
        "a change beneath a backdrop blur",
        SMALL,
        &old,
        &new,
        planned,
    );
}

#[test]
fn many_small_changes_repaint_a_bounded_set_of_regions_exactly() {
    let frame = |shade: u8| {
        let mut commands = vec![boxed(
            0.0,
            0.0,
            640.0,
            400.0,
            RectStyle::filled(Color::from_rgb_u8(20, 20, 24), 0.0),
        )];
        for row in 0..8u8 {
            for column in 0..8u8 {
                let accent = if (row + column) % 2 == 0 {
                    Color::from_rgb_u8(shade, 90, 200)
                } else {
                    Color::from_rgb_u8(90, shade, 120)
                };
                commands.extend([
                    open(u64::from(row) * 8 + u64::from(column) + 1),
                    boxed(
                        12.0 + f32::from(column) * 78.0,
                        10.0 + f32::from(row) * 48.0,
                        30.5,
                        20.25,
                        RectStyle::filled(accent, 6.0),
                    ),
                    DrawCommand::PopElement,
                ]);
            }
        }
        commands
    };
    let old = frame(60);
    let new = frame(220);
    let drawn = draw(SMALL, &[&old, &new], false);
    let FrameOp::Regions(changed) = &drawn.frame_op else {
        panic!("an incremental frame, not {:?}", drawn.frame_op);
    };
    assert!(
        !changed.spilled(),
        "sixty-four changes present as a bounded set of regions: {changed:?}"
    );
    assert_exact_repaint(
        "sixty-four small changes",
        SMALL,
        &old,
        &new,
        diffed(&old, &new),
    );
}

// A blur off the frame thread lands a frame or two later, and the frames in between plan nothing at all.
fn render_until_something_changes(
    renderer: &mut SoftwareRenderer<HeadlessWindow, HeadlessWindow>,
    (width, height): (u32, u32),
    commands: &[DrawCommand],
) -> FrameOp {
    let [r, g, b, _] = BACKGROUND;
    for _ in 0..200 {
        renderer.begin_frame(width, height, 1.0, 0).unwrap();
        match renderer
            .render(commands, Some(Color::from_rgb_u8(r, g, b)))
            .expect("the frame has a buffer")
        {
            FrameOp::NoChange => std::thread::sleep(std::time::Duration::from_millis(5)),
            op => return op,
        }
    }
    panic!("nothing changed in two hundred frames, so this case proves nothing");
}

// Where a box and the shadow it casts paint, which is what the dirty tracker measures everywhere else.
fn shadow_footprint(rect: Rect, shadow: Shadow) -> Rect {
    renderer_core::culling::expand_for_shadow(
        rect,
        shadow.blur_radius,
        shadow.spread,
        shadow.offset_x,
        shadow.offset_y,
    )
}

#[test]
fn a_shadow_that_finished_blurring_repaints_its_own_footprint() {
    let rect = Rect::new(100.0, 40.0, 300.0, 300.0);
    // Its pixmap clears `ASYNC_SHADOW_THRESHOLD`, so the blur goes to a worker and its result lands on a frame carrying the very same commands as the one before it.
    let shadow = Shadow::new(0.0, 0.0, 12.0, Color::from_rgba_u8(9, 4, 13, 210));
    let commands = vec![boxed(
        rect.x,
        rect.y,
        rect.width,
        rect.height,
        RectStyle::filled(Color::from_rgb_u8(230, 230, 235), 12.0).with_shadow(shadow),
    )];
    let mut renderer = SoftwareRenderer::<HeadlessWindow, HeadlessWindow>::new_headless(
        SMALL.0,
        SMALL.1,
        SoftwareRendererConfig::default(),
    );

    let first = render_until_something_changes(&mut renderer, SMALL, &commands);
    assert_eq!(
        first,
        FrameOp::Full,
        "the first frame has no previous one to diff against"
    );

    let landed = render_until_something_changes(&mut renderer, SMALL, &commands);
    let FrameOp::Regions(changed) = &landed else {
        panic!("a shadow arriving is a bounded change, not {landed:?}");
    };
    assert_eq!(
        on_pixels(changed, SMALL),
        on_pixels(&[shadow_footprint(rect, shadow)], SMALL),
        "the frame the blur lands on repaints where that shadow paints and nothing else"
    );
}

#[test]
fn a_frame_short_of_a_shadow_still_blurring_says_so_until_the_shadow_is_drawn() {
    let shadow = Shadow::new(0.0, 0.0, 12.0, Color::from_rgba_u8(21, 5, 17, 205));
    let style = RectStyle::filled(Color::from_rgb_u8(235, 232, 228), 10.0).with_shadow(shadow);
    let commands = [boxed(40.0, 40.0, 300.0, 300.0, style)];
    let size = (420, 420);
    let config = |synchronous_shadows| SoftwareRendererConfig {
        synchronous_shadows,
        ..Default::default()
    };
    let draw = |renderer: &mut SoftwareRenderer<HeadlessWindow, HeadlessWindow>| {
        renderer.begin_frame(size.0, size.1, 1.0, 0).unwrap();
        renderer
            .render_frame(&commands, Some(Color::BLACK))
            .unwrap();
        (
            renderer.is_unfinished(),
            renderer.read_rgba().unwrap().to_vec(),
        )
    };
    let mut renderer = SoftwareRenderer::new_headless(size.0, size.1, config(false));

    let (is_unfinished, mut shown) = draw(&mut renderer);
    assert!(is_unfinished, "a blur this large is left to a worker");
    for _ in 0..2000 {
        if !renderer.is_unfinished() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
        shown = draw(&mut renderer).1;
    }

    let whole = draw(&mut SoftwareRenderer::new_headless(
        size.0,
        size.1,
        config(true),
    ));
    assert!(!whole.0);
    assert!(
        shown == whole.1,
        "the frame that says it is whole has the shadow in it"
    );
}

#[test]
fn one_blur_waited_on_twice_repaints_both_places_it_is_drawn() {
    let size = (1024u32, 420u32);
    let shadow = Shadow::new(0.0, 0.0, 12.0, Color::from_rgba_u8(11, 5, 17, 205));
    let style = RectStyle::filled(Color::from_rgb_u8(235, 232, 228), 10.0).with_shadow(shadow);
    // Identical boxes, so one cache key and one worker serve both of them: the key holds the shadow's shape and not its position.
    let cards = [
        Rect::new(40.0, 40.0, 300.0, 300.0),
        Rect::new(500.0, 40.0, 300.0, 300.0),
    ];
    let commands: Vec<DrawCommand> = cards
        .iter()
        .map(|card| boxed(card.x, card.y, card.width, card.height, style))
        .collect();
    let mut renderer = SoftwareRenderer::<HeadlessWindow, HeadlessWindow>::new_headless(
        size.0,
        size.1,
        SoftwareRendererConfig::default(),
    );

    let first = render_until_something_changes(&mut renderer, size, &commands);
    assert_eq!(first, FrameOp::Full, "the first frame draws everything");

    let landed = render_until_something_changes(&mut renderer, size, &commands);
    let FrameOp::Regions(changed) = &landed else {
        panic!("a shadow arriving is a bounded change, not {landed:?}");
    };
    let reached = shadow_footprint(cards[0], shadow).union(shadow_footprint(cards[1], shadow));
    assert_eq!(
        on_pixels(changed, size),
        on_pixels(&[reached], size),
        "neither box is left with the stand-in its shared blur replaced"
    );
}

// The pixels of one box, laid out as the pixmap a layer over it would hold, so blurring them is the blur the renderer ran.
fn cropped(pixels: &[u8], width: u32, (x, y, w, h): (u32, u32, u32, u32)) -> Vec<u8> {
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for row in y..y + h {
        let start = ((row * width + x) * 4) as usize;
        out.extend_from_slice(&pixels[start..start + (w * 4) as usize]);
    }
    out
}

const FROSTED: (u32, u32, u32, u32) = (48, 24, 96, 80);

fn half_white() -> Vec<DrawCommand> {
    vec![boxed(
        0.0,
        0.0,
        96.0,
        128.0,
        RectStyle::filled(Color::WHITE, 0.0),
    )]
}

fn frosted(radius: f32, inside: &[DrawCommand]) -> Vec<DrawCommand> {
    let (x, y, w, h) = FROSTED;
    let mut commands = half_white();
    commands.push(DrawCommand::PushLayer {
        opacity: 1.0,
        backdrop_blur: Some(BackdropBlur {
            radius,
            area: Rect::new(x as f32, y as f32, w as f32, h as f32),
        }),
        blend: BlendMode::Normal,
        mask: renderer_core::LayerMask::None,
    });
    commands.extend_from_slice(inside);
    commands.push(DrawCommand::PopLayer);
    commands
}

fn blurred_crop(pixels: &[u8], width: u32, area: (u32, u32, u32, u32), sigma: f32) -> Vec<u8> {
    let mut crop = cropped(pixels, width, area);
    let mut scratch = vec![0; crop.len()];
    crate::primitives::gaussian_blur(&mut crop, area.2, area.3, sigma, &mut scratch);
    crop
}

#[test]
fn a_backdrop_blur_spreads_by_the_sigma_its_radius_converts_to() {
    const RADIUS: f32 = 12.0;
    let size = (192u32, 128u32);
    let plain = draw(size, &[&half_white()], false);
    let blurred = draw(size, &[&frosted(RADIUS, &[])], false);

    let by_radius = blurred_crop(
        &plain.pixels,
        size.0,
        FROSTED,
        renderer_core::blur_sigma(RADIUS),
    );
    let as_sigma = blurred_crop(&plain.pixels, size.0, FROSTED, RADIUS);
    assert_ne!(
        by_radius, as_sigma,
        "a radius and a deviation blur by visibly different amounts, so this case can tell them apart"
    );
    assert_eq!(
        cropped(&blurred.pixels, size.0, FROSTED),
        by_radius,
        "a backdrop blurs by what the shared conversion makes of its radius, as shadows and the hardware backend do"
    );
}

#[test]
fn a_backdrop_blur_covers_exactly_the_area_its_box_declares_whatever_the_layer_paints() {
    const RADIUS: f32 = 12.0;
    let size = (192u32, 128u32);
    let (x, y, w, h) = FROSTED;
    let outside = (150u32, 100u32, 20u32, 20u32);
    let red = Color::from_rgb_u8(220, 40, 40);
    let plain = draw(size, &[&half_white()], false);
    let expected_blur = blurred_crop(
        &plain.pixels,
        size.0,
        FROSTED,
        renderer_core::blur_sigma(RADIUS),
    );
    let in_area = |px: u32, py: u32| px >= x && px < x + w && py >= y && py < y + h;
    let in_outside = |px: u32, py: u32| {
        px >= outside.0
            && px < outside.0 + outside.2
            && py >= outside.1
            && py < outside.1 + outside.3
    };

    for (what, inside) in [
        ("a layer that paints nothing", vec![]),
        (
            "a layer that paints only outside the area",
            vec![boxed(
                outside.0 as f32,
                outside.1 as f32,
                outside.2 as f32,
                outside.3 as f32,
                RectStyle::filled(red, 0.0),
            )],
        ),
    ] {
        let drawn = draw(size, &[&frosted(RADIUS, &inside)], false);
        assert_eq!(
            cropped(&drawn.pixels, size.0, FROSTED),
            expected_blur,
            "{what}: the declared area is the backdrop blurred"
        );
        for py in 0..size.1 {
            for px in 0..size.0 {
                if in_area(px, py) {
                    continue;
                }
                let expected = if !inside.is_empty() && in_outside(px, py) {
                    [220, 40, 40, 255]
                } else {
                    pixel(&plain, size.0, px, py)
                };
                assert_eq!(
                    pixel(&drawn, size.0, px, py),
                    expected,
                    "{what}: ({px}, {py}) lies outside the area, so nothing blurs it"
                );
            }
        }
    }
}

#[test]
fn a_rounded_clip_cuts_the_corners_of_what_a_clip_inside_it_draws() {
    let inner = Rect::new(100.0, 100.0, 60.0, 60.0);
    let commands = vec![
        DrawCommand::PushClip {
            rect: Rect::new(100.0, 100.0, 200.0, 200.0),
            radius: BorderRadius::all(40.0),
        },
        DrawCommand::PushClip {
            rect: inner,
            radius: BorderRadius::zero(),
        },
        boxed(
            inner.x,
            inner.y,
            inner.width,
            inner.height,
            RectStyle::filled(Color::WHITE, 0.0),
        ),
        DrawCommand::PopClip,
        DrawCommand::PopClip,
    ];
    let drawn = draw(SMALL, &[&commands], false);
    let at = |x, y| pixel(&drawn, SMALL.0, x, y);

    // 53 px from the corner's center, where a radius of 40 covers nothing.
    assert_eq!(
        at(102, 102),
        BACKGROUND,
        "the corner of the clip above cuts the square clip inside it"
    );
    assert_ne!(at(150, 150), BACKGROUND, "well inside both clips it paints");
}

#[test]
fn a_rounded_clip_cut_by_another_is_square_where_it_is_cut() {
    let commands = vec![
        DrawCommand::PushClip {
            rect: Rect::new(100.0, 100.0, 200.0, 200.0),
            radius: BorderRadius::zero(),
        },
        DrawCommand::PushClip {
            rect: Rect::new(40.0, 40.0, 160.0, 160.0),
            radius: BorderRadius::all(40.0),
        },
        boxed(0.0, 0.0, 400.0, 400.0, RectStyle::filled(Color::WHITE, 0.0)),
        DrawCommand::PopClip,
        DrawCommand::PopClip,
    ];
    let drawn = draw(SMALL, &[&commands], false);
    let at = |x, y| pixel(&drawn, SMALL.0, x, y);

    assert_ne!(at(101, 101), BACKGROUND, "where the clip around it cuts it");
    assert_eq!(at(198, 198), BACKGROUND, "in the corner that is its own");
    assert_eq!(at(99, 150), BACKGROUND, "outside the clip around it");
}

#[test]
fn a_dashed_stroke_paints_its_dashes_and_leaves_its_gaps() {
    const SIZE: (u32, u32) = (64, 64);
    const WHITE: [u8; 4] = [255, 255, 255, 255];
    let dashed = Stroke::new(Color::WHITE, 2.0).with_dash(&[4.0, 4.0], 0.0);
    let path = PathData::new()
        .move_to(Point::new(10.0, 20.0))
        .line_to(Point::new(42.0, 20.0));
    let commands = vec![
        DrawCommand::Path {
            data: Arc::new(path),
            style: Arc::new(PathStyle::default().with_stroke(dashed)),
        },
        DrawCommand::Line {
            p1: Point::new(10.0, 40.0),
            p2: Point::new(42.0, 40.0),
            style: Arc::new(dashed),
        },
    ];
    let drawn = draw(SIZE, &[&commands], false);
    let at = |x, y| pixel(&drawn, SIZE.0, x, y);

    for (what, row) in [("a path", 20), ("a line", 40)] {
        for start in [10, 18, 26, 34] {
            assert_eq!(
                at(start + 1, row),
                WHITE,
                "{what} paints the dash at {start}"
            );
            assert_eq!(
                at(start + 2, row - 1),
                WHITE,
                "{what} paints the dash at {start}"
            );
            assert_eq!(
                at(start + 5, row),
                BACKGROUND,
                "{what} leaves the gap after {start}"
            );
            assert_eq!(
                at(start + 6, row - 1),
                BACKGROUND,
                "{what} leaves the gap after {start}"
            );
        }
    }
}

// Draws `old`, then `new` with a draw that panics before its first command, as the render thread would catch it, then `new` again, which has to match a fresh frame.
fn assert_recovers_from_a_frame_that_panics(
    what: &str,
    renderer: &mut SoftwareRenderer<HeadlessWindow, HeadlessWindow>,
    scenario: &Scenario,
) {
    let [r, g, b, _] = BACKGROUND;
    let clear = Some(Color::from_rgb_u8(r, g, b));
    let (width, height) = scenario.size;
    renderer.begin_frame(width, height, 1.0, 0).unwrap();
    renderer.render_frame(&scenario.old, clear).unwrap();

    renderer.fail_after = Some(0);
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        renderer.begin_frame(width, height, 1.0, 1).unwrap();
        renderer.render_frame(&scenario.new, clear)
    }));
    assert!(failed.is_err(), "{what}: the frame panicked");

    renderer.begin_frame(width, height, 1.0, 2).unwrap();
    renderer.render_frame(&scenario.new, clear).unwrap();
    let fresh = draw(scenario.size, &[&scenario.new], false).pixels;
    let drawn = renderer.read_rgba().expect("a frame was drawn");
    let first_difference = drawn
        .as_chunks::<4>()
        .0
        .iter()
        .zip(fresh.as_chunks::<4>().0)
        .position(|(a, b)| a != b)
        .map(|i| (i as u32 % width, i as u32 / width));
    assert!(
        first_difference.is_none(),
        "{what}: pixel {first_difference:?} is left from the frame that panicked"
    );
}

#[test]
fn a_frame_that_panics_part_way_leaves_nothing_behind_in_the_pixmap() {
    for scenario in dirty_scenarios::all() {
        let mut renderer = SoftwareRenderer::<HeadlessWindow, HeadlessWindow>::new_headless(
            scenario.size.0,
            scenario.size.1,
            SoftwareRendererConfig::default(),
        );
        assert_recovers_from_a_frame_that_panics(scenario.name, &mut renderer, &scenario);
    }
}

#[cfg(target_os = "linux")]
mod in_place {
    use std::sync::{Arc, Mutex};

    use platform_headless::HeadlessWindow;
    use renderer_core::perf::{self, Phase};
    use renderer_core::{Color, DrawCommand, RenderBackend, dirty_scenarios};

    use super::super::SoftwareRenderer;
    use super::super::swapchain::{ShmLayout, ShmPresenter};
    use super::super::test_frames::{Compositor, MemoryWire, Screen};
    use super::{BACKGROUND, assert_recovers_from_a_frame_that_panics, draw};

    type Renderer = SoftwareRenderer<HeadlessWindow, HeadlessWindow>;

    fn presenting(
        size: (u32, u32),
        compositor: Compositor,
        layout: ShmLayout,
    ) -> (Renderer, Arc<Mutex<Screen>>) {
        let (wire, screen) = MemoryWire::new(compositor);
        let presenter = Box::new(ShmPresenter::new(wire, layout));
        (
            Renderer::presenting_through(size.0, size.1, presenter),
            screen,
        )
    }

    fn frame(renderer: &mut Renderer, size: (u32, u32), commands: &[DrawCommand]) {
        let [r, g, b, _] = BACKGROUND;
        renderer.begin_frame(size.0, size.1, 1.0, 0).unwrap();
        renderer
            .render_frame(commands, Some(Color::from_rgb_u8(r, g, b)))
            .unwrap();
    }

    fn assert_shows_a_fresh_frame(
        what: &str,
        renderer: &Renderer,
        screen: &Mutex<Screen>,
        size: (u32, u32),
        commands: &[DrawCommand],
    ) {
        let fresh = draw(size, &[commands], false).pixels;
        let drawn = renderer.read_rgba().expect("a presented frame");
        let first_difference = drawn
            .as_chunks::<4>()
            .0
            .iter()
            .zip(fresh.as_chunks::<4>().0)
            .position(|(a, b)| a != b)
            .map(|i| (i as u32 % size.0, i as u32 / size.0));
        assert!(
            first_difference.is_none(),
            "{what}: pixel {first_difference:?} differs from the frame drawn from scratch"
        );
        assert!(
            screen.lock().unwrap().bytes() == fresh,
            "{what}: the damage declared brings the compositor up to the frame"
        );
    }

    #[test]
    fn every_shared_scenario_drawn_in_place_matches_a_fresh_frame() {
        for compositor in [Compositor::Copies, Compositor::Holds] {
            for scenario in dirty_scenarios::all() {
                let (mut renderer, screen) = presenting(scenario.size, compositor, ShmLayout::Rgba);
                // Back and forth, so a held front sends frames to a buffer two presents old.
                for (step, commands) in [&scenario.old, &scenario.new, &scenario.old, &scenario.new]
                    .into_iter()
                    .enumerate()
                {
                    frame(&mut renderer, scenario.size, commands);
                    assert_shows_a_fresh_frame(
                        &format!("{} ({compositor:?}, step {step})", scenario.name),
                        &renderer,
                        &screen,
                        scenario.size,
                        commands,
                    );
                }
                assert!(
                    renderer.pixmap().is_none(),
                    "{}: the present buffers are the only frame",
                    scenario.name
                );
            }
        }
    }

    #[test]
    fn releasing_idle_buffers_and_making_them_again_keeps_every_pixel() {
        let scenario = dirty_scenarios::all()
            .into_iter()
            .next()
            .expect("a shared scenario");
        let size = scenario.size;
        for layout in [ShmLayout::Rgba, ShmLayout::Argb] {
            let (mut renderer, screen) = presenting(size, Compositor::Holds, layout);
            frame(&mut renderer, size, &scenario.old);
            frame(&mut renderer, size, &scenario.new);
            assert_eq!(
                screen.lock().unwrap().alive,
                2,
                "{layout:?}: a held front needs a second buffer"
            );

            renderer.release_idle_buffers();
            assert_eq!(
                screen.lock().unwrap().alive,
                1,
                "{layout:?}: idle keeps only the front"
            );
            assert!(renderer.clip_mask.is_none() && renderer.damage_mask.is_none());
            assert!(renderer.mask_pool.is_empty() && renderer.pixmap_pool.is_empty());

            for (step, commands) in [&scenario.old, &scenario.new].into_iter().enumerate() {
                frame(&mut renderer, size, commands);
                if layout == ShmLayout::Rgba {
                    assert_shows_a_fresh_frame(
                        &format!("after going idle, step {step}"),
                        &renderer,
                        &screen,
                        size,
                        commands,
                    );
                } else {
                    let fresh = draw(size, &[commands], false).pixels;
                    assert!(
                        renderer.read_rgba() == Some(fresh.as_slice()),
                        "step {step}"
                    );
                }
            }
            assert_eq!(
                screen.lock().unwrap().alive,
                2,
                "{layout:?}: made again on the next change"
            );
        }
    }

    #[test]
    fn convert_leaves_the_frame_where_it_is_drawn_in_place() {
        let scenario = dirty_scenarios::all()
            .into_iter()
            .next()
            .expect("a shared scenario");
        let size = scenario.size;
        for (layout, converts) in [(ShmLayout::Rgba, 0), (ShmLayout::Argb, 1)] {
            let (mut renderer, _screen) = presenting(size, Compositor::Copies, layout);
            frame(&mut renderer, size, &scenario.old);
            renderer.begin_frame(size.0, size.1, 1.0, 0).unwrap();
            let ((), recorded) = perf::capture(|| {
                renderer
                    .render_frame(&scenario.new, Some(Color::BLACK))
                    .unwrap()
            });
            assert_eq!(recorded.count(Phase::Convert), converts, "{layout:?}");
            assert_eq!(recorded.count(Phase::Acquire), 1, "{layout:?}");
            assert_eq!(recorded.count(Phase::Present), 1, "{layout:?}");
            assert_eq!(recorded.count(Phase::Interpret), 1, "{layout:?}");
        }
    }

    #[test]
    fn a_frame_with_no_buffer_to_go_in_says_so_and_is_shown_when_drawn_again() {
        let scenario = dirty_scenarios::all()
            .into_iter()
            .next()
            .expect("a shared scenario");
        let size = scenario.size;
        for layout in [ShmLayout::Rgba, ShmLayout::Argb] {
            let (mut renderer, screen) = presenting(size, Compositor::Copies, layout);
            screen.lock().unwrap().refuse_buffers = true;
            let [r, g, b, _] = BACKGROUND;
            renderer.begin_frame(size.0, size.1, 1.0, 0).unwrap();
            let refused = renderer.render_frame(&scenario.new, Some(Color::from_rgb_u8(r, g, b)));
            assert!(
                matches!(
                    refused,
                    Err(renderer_core::RendererError::SurfaceUnavailable(_))
                ),
                "{layout:?}: {refused:?}"
            );

            screen.lock().unwrap().refuse_buffers = false;
            frame(&mut renderer, size, &scenario.new);
            assert_eq!(screen.lock().unwrap().commits.len(), 1, "{layout:?}");
        }
    }

    #[test]
    fn a_frame_that_panics_part_way_leaves_nothing_behind_in_the_buffers() {
        for (compositor, layout) in [
            (Compositor::Copies, ShmLayout::Rgba),
            (Compositor::Holds, ShmLayout::Rgba),
            (Compositor::Holds, ShmLayout::Argb),
        ] {
            for scenario in dirty_scenarios::all() {
                let (mut renderer, screen) = presenting(scenario.size, compositor, layout);
                let what = format!("{} ({compositor:?}, {layout:?})", scenario.name);
                assert_recovers_from_a_frame_that_panics(&what, &mut renderer, &scenario);
                if layout == ShmLayout::Rgba {
                    let fresh = draw(scenario.size, &[&scenario.new], false).pixels;
                    assert!(screen.lock().unwrap().bytes() == fresh, "{what}");
                }
            }
        }
    }

    #[test]
    fn an_unchanged_frame_takes_no_buffer_and_commits_nothing() {
        let scenario = dirty_scenarios::all()
            .into_iter()
            .next()
            .expect("a shared scenario");
        let size = scenario.size;
        for layout in [ShmLayout::Rgba, ShmLayout::Argb] {
            let (mut renderer, screen) = presenting(size, Compositor::Holds, layout);
            frame(&mut renderer, size, &scenario.old);
            frame(&mut renderer, size, &scenario.new);
            assert_eq!(renderer.release_idle_buffers(), None);
            let before = {
                let screen = screen.lock().unwrap();
                assert_eq!(screen.alive, 1, "{layout:?}: only the held front is left");
                (screen.created, screen.commits.len())
            };

            frame(&mut renderer, size, &scenario.new);
            let screen = screen.lock().unwrap();
            assert_eq!(screen.alive, 1, "{layout:?}");
            assert_eq!(
                (screen.created, screen.commits.len()),
                before,
                "{layout:?}: the frame on screen is left as it is"
            );
        }
    }

    #[test]
    fn an_unchanged_frame_that_is_owed_commits_the_surface_without_a_buffer() {
        let scenario = dirty_scenarios::all()
            .into_iter()
            .next()
            .expect("a shared scenario");
        let size = scenario.size;
        for layout in [ShmLayout::Rgba, ShmLayout::Argb] {
            let (mut renderer, screen) = presenting(size, Compositor::Holds, layout);
            frame(&mut renderer, size, &scenario.new);
            let before = {
                let screen = screen.lock().unwrap();
                (screen.created, screen.commits.len())
            };

            frame(&mut renderer, size, &scenario.new);
            assert_eq!(screen.lock().unwrap().state_commits, 0, "{layout:?}");

            renderer.owe_present();
            frame(&mut renderer, size, &scenario.new);
            frame(&mut renderer, size, &scenario.new);
            let screen = screen.lock().unwrap();
            assert_eq!(
                screen.state_commits, 1,
                "{layout:?}: owed once, committed once"
            );
            assert_eq!(
                (screen.created, screen.commits.len()),
                before,
                "{layout:?}: no buffer was taken for it"
            );
        }
    }

    #[test]
    fn a_buffer_still_held_when_the_window_goes_idle_is_freed_once_released() {
        let scenario = dirty_scenarios::all()
            .into_iter()
            .next()
            .expect("a shared scenario");
        let size = scenario.size;
        let (mut renderer, screen) = presenting(size, Compositor::Lags, ShmLayout::Rgba);
        frame(&mut renderer, size, &scenario.old);
        frame(&mut renderer, size, &scenario.new);

        let retry = renderer.release_idle_buffers();
        assert!(
            retry.is_some(),
            "the compositor has not released the back yet"
        );
        assert_eq!(screen.lock().unwrap().alive, 2);
        assert!(
            renderer.release_idle_buffers() > retry,
            "each retry waits longer"
        );

        screen.lock().unwrap().release_lagging();
        assert_eq!(renderer.release_idle_buffers(), None);
        assert_eq!(screen.lock().unwrap().alive, 1);
    }

    #[test]
    fn a_compositor_that_never_releases_is_retried_a_bounded_number_of_times() {
        let scenario = dirty_scenarios::all()
            .into_iter()
            .next()
            .expect("a shared scenario");
        let size = scenario.size;
        let (mut renderer, _screen) = presenting(size, Compositor::Lags, ShmLayout::Rgba);
        frame(&mut renderer, size, &scenario.old);
        frame(&mut renderer, size, &scenario.new);
        let retries = std::iter::from_fn(|| renderer.release_idle_buffers())
            .take(100)
            .count();
        assert_eq!(retries, 8);

        frame(&mut renderer, size, &scenario.old);
        assert!(
            renderer.release_idle_buffers().is_some(),
            "a frame starts a new idle stretch, with its own retries"
        );
    }
}

fn masked(source: Vec<DrawCommand>, content: Vec<DrawCommand>) -> Vec<DrawCommand> {
    let layer = |mask| DrawCommand::PushLayer {
        opacity: 1.0,
        backdrop_blur: None,
        blend: BlendMode::Normal,
        mask,
    };
    iter::once(layer(renderer_core::LayerMask::Source))
        .chain(source)
        .chain([
            DrawCommand::PopLayer,
            layer(renderer_core::LayerMask::Apply),
        ])
        .chain(content)
        .chain([DrawCommand::PopLayer])
        .collect()
}

#[test]
fn a_mask_shows_its_content_only_where_it_drew_and_is_never_shown_itself() {
    let red = RectStyle::filled(Color::from_rgb_u8(255, 0, 0), 0.0);
    let blue = RectStyle::filled(Color::from_rgb_u8(0, 0, 255), 0.0);
    let half = RectStyle::filled(Color::rgba(1.0, 1.0, 1.0, 0.5), 0.0);
    let frame = masked(
        vec![
            boxed(100.0, 100.0, 50.0, 50.0, red),
            boxed(300.0, 100.0, 50.0, 50.0, half),
        ],
        vec![boxed(0.0, 0.0, 640.0, 400.0, blue)],
    );
    let drawn = draw(SMALL, &[&frame], false);
    let at = |x, y| pixel(&drawn, SMALL.0, x, y);
    assert_eq!(
        at(120, 120),
        [0, 0, 255, 255],
        "the content, where the mask drew opaquely"
    );
    assert_eq!(
        at(500, 300),
        BACKGROUND,
        "and none of it where the mask drew nothing"
    );
    let [r, _, b, _] = at(320, 120);
    assert!(
        (120..=135).contains(&b) && r < 20,
        "half the content where the mask was half opaque, not the mask's own white: {:?}",
        at(320, 120)
    );
}

#[test]
fn a_mask_that_draws_nothing_hides_everything() {
    let blue = RectStyle::filled(Color::from_rgb_u8(0, 0, 255), 0.0);
    let frame = masked(Vec::new(), vec![boxed(0.0, 0.0, 640.0, 400.0, blue)]);
    let drawn = draw(SMALL, &[&frame], false);
    assert_eq!(pixel(&drawn, SMALL.0, 320, 200), BACKGROUND);
}

#[test]
fn a_renderer_that_forgot_its_frames_holds_none_of_their_values_and_draws_the_next_in_full() {
    let style = Arc::new(RectStyle::filled(Color::WHITE, 0.0));
    let frame = [DrawCommand::Rect {
        rect: Rect::new(10.0, 10.0, 40.0, 40.0),
        style: Arc::clone(&style),
    }];
    let (width, height) = SMALL;
    let mut renderer = SoftwareRenderer::<HeadlessWindow, HeadlessWindow>::new_headless(
        width,
        height,
        SoftwareRendererConfig::default(),
    );
    renderer.begin_frame(width, height, 1.0, 0).unwrap();
    let _ = renderer.render(&frame, None);
    renderer.begin_frame(width, height, 1.0, 0).unwrap();
    assert!(
        matches!(renderer.render(&frame, None), Ok(FrameOp::NoChange)),
        "precondition: an unchanged frame is not drawn again"
    );
    assert!(
        Arc::strong_count(&style) > 2,
        "precondition: the renderer holds the frame"
    );

    renderer.forget_frames();
    assert_eq!(
        Arc::strong_count(&style),
        2,
        "only the frame here holds the style"
    );
    renderer.begin_frame(width, height, 1.0, 0).unwrap();
    assert!(matches!(renderer.render(&frame, None), Ok(FrameOp::Full)));
}

fn plain(rect: Rect) -> DrawCommand {
    let style = Arc::new(RectStyle::filled(Color::WHITE, 0.0));
    DrawCommand::Rect { rect, style }
}

fn clipped(clip: Rect, content: Vec<DrawCommand>) -> Vec<DrawCommand> {
    let radius = BorderRadius::zero();
    iter::once(DrawCommand::PushClip { rect: clip, radius })
        .chain(content)
        .chain([DrawCommand::PopClip])
        .collect()
}

fn scrolled(clip: Rect, by: f32, content: DrawCommand) -> Vec<DrawCommand> {
    let transform = geometry_core::Transform::translate(0.0, by);
    let moved = vec![
        DrawCommand::PushMatrix { transform },
        content,
        DrawCommand::PopMatrix,
    ];
    clipped(clip, moved)
}

#[track_caller]
fn assert_draws_over_as_from_scratch(before: &[DrawCommand], after: &[DrawCommand]) {
    let size = (40, 40);
    let over = draw(size, &[before, after], false).pixels;
    // On a thread of its own, since what the first one drew is cached for its thread.
    let fresh = std::thread::scope(|scope| {
        let drawn = scope.spawn(|| draw(size, &[after], false).pixels);
        drawn.join().expect("the frame is drawn")
    });
    assert!(
        over == fresh,
        "drawn over the frame before it, a frame is not the one drawn from scratch"
    );
}

#[test]
fn content_scrolled_into_view_from_past_the_edge_of_the_surface_is_drawn() {
    let view = Rect::new(0.0, 10.0, 40.0, 50.0);
    let content = || plain(Rect::new(0.0, 40.0, 40.0, 20.0));
    assert_draws_over_as_from_scratch(
        &scrolled(view, 0.0, content()),
        &scrolled(view, -10.0, content()),
    );
}

#[test]
fn content_scrolled_past_a_clip_ending_part_way_through_a_pixel_shows_as_drawn_from_scratch() {
    let view = Rect::new(0.0, 10.0, 40.0, 13.25);
    let content = || plain(Rect::new(0.0, 10.5, 40.0, 10.0));
    assert_draws_over_as_from_scratch(
        &scrolled(view, 0.0, content()),
        &scrolled(view, 13.0, content()),
    );
}

#[test]
fn content_scrolled_inside_a_rounded_panel_leaves_the_corners_of_the_panel_where_they_are() {
    let panel = Rect::new(4.0, 4.0, 32.0, 32.0);
    let in_panel = |by: f32| {
        let list = scrolled(panel, by, plain(Rect::new(0.0, 0.0, 40.0, 80.0)));
        let radius = BorderRadius::all(12.0);
        iter::once(DrawCommand::PushClip {
            rect: panel,
            radius,
        })
        .chain(list)
        .chain([DrawCommand::PopClip])
        .collect::<Vec<_>>()
    };
    assert_draws_over_as_from_scratch(&in_panel(-10.0), &in_panel(-17.0));
    assert_draws_over_as_from_scratch(&in_panel(-10.0), &in_panel(-3.0));
}

#[test]
fn a_thin_line_repainted_in_part_goes_on_as_the_line_it_was() {
    let line = || DrawCommand::Line {
        p1: Point::new(-20.0, -30.0),
        p2: Point::new(90.0, 57.0),
        style: Arc::new(Stroke::new(Color::WHITE, 1.0)),
    };
    let dot = |color| boxed(20.0, 0.0, 6.0, 40.0, RectStyle::filled(color, 0.0));
    let before = vec![dot(Color::BLACK), line()];
    let after = vec![dot(Color::TRANSPARENT), line()];
    assert_draws_over_as_from_scratch(&before, &after);
}

#[test]
fn a_clip_with_no_area_shows_nothing_of_its_content() {
    let nothing = clipped(
        Rect::new(10.5, 10.5, 0.0, 0.0),
        vec![plain(Rect::new(0.0, 0.0, 40.0, 40.0))],
    );
    assert_eq!(
        pixel(&draw((40, 40), &[&nothing], false), 40, 10, 10),
        BACKGROUND
    );
}

#[test]
fn a_shadow_looks_the_same_whatever_was_drawn_before_it() {
    let shadowed = |x: f32, width: f32| {
        let shadow = Shadow::new(0.0, 6.0, 0.0, Color::WHITE);
        let style = RectStyle::filled(Color::BLACK, 0.0).with_shadow(shadow);
        vec![boxed(x, 4.0, width, 10.0, style)]
    };
    assert_draws_over_as_from_scratch(&shadowed(4.0, 20.0), &shadowed(4.5, 19.25));
}

#[test]
fn a_backdrop_blur_a_new_clip_hides_is_repainted_without_it() {
    let beneath = plain(Rect::new(0.0, 0.0, 20.0, 40.0));
    let blur = BackdropBlur {
        area: Rect::new(10.0, 10.0, 20.0, 20.0),
        radius: 8.0,
    };
    let blurred = vec![
        open(2),
        DrawCommand::PushLayer {
            opacity: 1.0,
            backdrop_blur: Some(blur),
            blend: BlendMode::Normal,
            mask: renderer_core::LayerMask::None,
        },
        DrawCommand::PopLayer,
        DrawCommand::PopElement,
    ];
    let over_beneath = |content: Vec<DrawCommand>| {
        let around = vec![beneath.clone(), open(1)];
        [around, content, vec![DrawCommand::PopElement]].concat()
    };
    let hidden = clipped(Rect::default(), blurred.clone());
    assert_draws_over_as_from_scratch(&over_beneath(blurred), &over_beneath(hidden));
}
