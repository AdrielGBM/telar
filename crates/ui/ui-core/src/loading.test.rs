use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use layout_core::{AvailableSpace, LayoutStyle};
use platform_core::{Delivery, Event, PointerButton, PointerSource};
use reactive_core::signal;
use renderer_core::{Color, DrawCommand, GradientKind, Paint, RectStyle, ShapeStyle, TextStyle};
use theme_core::{LoadingMotion, ThemeTokens, set_theme};
use ui_tree::ComponentList;

use crate::OwnedBuild;
use crate::annotation::Accessible;
use crate::context::{compute_layout, reset_layout_runtime};
use crate::layout_item::{LayoutItem, box_item};
use crate::styled_container::StyledContainer;
use crate::test_support::tick_at;
use crate::text::Text;

const FRAME: Duration = Duration::from_millis(16);
const PERIOD: Duration = Duration::from_millis(800);
const OWN: Color = Color::RED;

#[derive(Clone)]
struct Loads(LoadingMotion);

impl ThemeTokens for Loads {
    fn loading_motion(&self) -> LoadingMotion {
        self.0
    }
    fn loading_fill(&self) -> Color {
        Color::BLACK
    }
    fn loading_highlight(&self) -> Color {
        Color::WHITE
    }
    fn loading_period(&self) -> Duration {
        PERIOD
    }
}

/// A tree shown under a theme moving as `motion` says, with the build that made it, which frees its nodes when dropped.
struct Shown {
    tree: ComponentList,
    _built: OwnedBuild,
}

fn shown<T: LayoutItem + 'static>(motion: LoadingMotion, build: impl FnOnce() -> T) -> Shown {
    set_theme(Loads(motion));
    reset_layout_runtime();
    let (item, built) = OwnedBuild::run(build);
    compute_layout(
        item.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(40.0),
    )
    .unwrap();
    let tree = ComponentList::new(item);
    let _ = tree.commands();
    Shown {
        tree,
        _built: built,
    }
}

fn own_box(children: Vec<Box<dyn LayoutItem>>) -> StyledContainer {
    StyledContainer::new(
        LayoutStyle::new().width(200.0).height(40.0),
        |_| RectStyle::default().with_fill(OWN),
        children,
    )
    .unwrap()
}

fn words(said: &'static str) -> Text {
    Text::new(
        move || said.to_string(),
        LayoutStyle::new(),
        || TextStyle::new(12.0, Color::BLACK),
    )
    .unwrap()
}

fn placeholder(motion: LoadingMotion, loading: impl Fn() -> bool + 'static) -> Shown {
    shown(motion, move || own_box(vec![]).skeleton(loading))
}

fn shimmering_in(motion: LoadingMotion, shimmering: impl Fn() -> bool + 'static) -> Shown {
    shown(motion, move || {
        Text::new(
            || "Thinking".to_string(),
            LayoutStyle::new().width(200.0),
            || TextStyle::new(12.0, Color::BLACK),
        )
        .unwrap()
        .shimmer(shimmering)
    })
}

impl Shown {
    fn fill(&self) -> Paint {
        self.tree
            .commands()
            .iter()
            .find_map(|command| match command {
                DrawCommand::Rect { style, .. } => style.fill,
                _ => None,
            })
            .expect("the box paints a fill")
    }

    /// The fill of every box the tree draws, the outermost first.
    fn fills(&self) -> Vec<Paint> {
        self.tree
            .commands()
            .iter()
            .filter_map(|command| match command {
                DrawCommand::Rect { style, .. } => style.fill,
                _ => None,
            })
            .collect()
    }

    fn ink(&self) -> Paint {
        self.tree
            .commands()
            .iter()
            .find_map(|command| match command {
                DrawCommand::Text { style, .. } => Some(style.color),
                _ => None,
            })
            .expect("the text is drawn")
    }

    fn draws(&self, words: &str) -> bool {
        self.tree.commands().iter().any(
            |command| matches!(command, DrawCommand::Text { text, .. } if text.as_ref() == words),
        )
    }

    fn tap(&self, x: f64, y: f64) {
        self.tree.dispatch(&Event::PointerPressed {
            x,
            y,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            count: None,
        });
        self.tree.dispatch(&Event::PointerReleased {
            x,
            y,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            delivery: Delivery::Direct,
        });
    }

    fn names(&self) -> Vec<String> {
        crate::accessibility::snapshot(&self.tree.commands())
            .into_iter()
            .map(|node| node.name)
            .collect()
    }
}

/// What `read` shows at each frame across `span`, as a runner's frames would show it.
fn across<T>(span: Duration, read: impl Fn() -> T) -> Vec<T> {
    let start = web_time::Instant::now();
    let frames = (span.as_millis() / FRAME.as_millis()) as u32;
    (0..=frames)
        .map(|frame| {
            tick_at(start + FRAME * frame);
            read()
        })
        .collect()
}

/// Where the middle of the band crossing a gradient paint stands.
fn band_middle(paint: Paint) -> f32 {
    match paint {
        Paint::Gradient(gradient) => match gradient.kind {
            GradientKind::Linear { start, end } => (start.x + end.x) / 2.0,
            GradientKind::Radial { .. } => panic!("a shimmer is a linear band"),
        },
        Paint::Solid(color) => panic!("a shimmer moving is a band, not {color:?}"),
    }
}

fn band_colors(paint: Paint) -> Vec<Color> {
    match paint {
        Paint::Gradient(band) => band.stops.active().iter().map(|stop| stop.color).collect(),
        Paint::Solid(color) => panic!("a band, not {color:?}"),
    }
}

/// What `read` shows across `span` of `shown` while the person asks for less motion, which they stop asking for while `shown` still stands, so nothing it read wakes after it is gone.
fn across_less_motion<T>(
    shown: impl FnOnce() -> Shown,
    span: Duration,
    read: impl Fn(&Shown) -> T,
) -> Vec<T> {
    preferences_core::set_reduced_motion_override(Some(true));
    let shown = shown();
    let seen = across(span, || read(&shown));
    assert!(
        !motion_core::has_active(),
        "a still placeholder asks for no frames"
    );
    preferences_core::set_reduced_motion_override(None);
    seen
}

#[test]
fn a_loading_box_is_filled_with_the_theme_s_loading_fill_in_place_of_its_own() {
    let shown = placeholder(LoadingMotion::Pulse, || true);
    assert_eq!(shown.fill(), Paint::Solid(Color::BLACK));
}

#[test]
fn a_box_whose_content_arrived_paints_its_own_fill_again() {
    let loading = signal(true);
    let shown = placeholder(LoadingMotion::Pulse, move || loading.get());
    assert_eq!(shown.fill(), Paint::Solid(Color::BLACK));
    loading.set(false);
    assert_eq!(shown.fill(), Paint::Solid(OWN));
}

#[test]
fn the_pulse_swells_toward_the_highlight_and_falls_back() {
    let shown = placeholder(LoadingMotion::Pulse, || true);
    let seen = across(PERIOD, || shown.fill().solid_color());
    let brightest = seen.iter().map(|color| color.r).fold(0.0, f32::max);
    assert_eq!(seen[0], Color::BLACK, "it starts in the fill");
    assert!(brightest > 0.9, "it reaches the highlight: {brightest}");
    assert!(
        seen.last().unwrap().r < 0.1,
        "and comes back to the fill a period later: {:?}",
        seen.last()
    );
}

#[test]
fn the_shimmer_sends_a_band_of_the_highlight_across_from_the_side_the_text_starts() {
    let shown = placeholder(LoadingMotion::Shimmer, || true);
    let middles = across(PERIOD - FRAME * 2, || band_middle(shown.fill()));
    assert!(middles[0] < 0.0, "it enters from the left: {middles:?}");
    assert!(
        middles.windows(2).all(|pair| pair[1] > pair[0]),
        "and crosses to the right: {middles:?}"
    );
    assert!(*middles.last().unwrap() > 150.0, "{middles:?}");
    assert_eq!(
        band_colors(shown.fill()),
        [Color::BLACK, Color::WHITE, Color::BLACK]
    );
}

#[test]
fn right_to_left_the_shimmer_crosses_from_the_right() {
    let shown = shown(LoadingMotion::Shimmer, || {
        own_box(vec![])
            .skeleton(|| true)
            .dir(i18n_core::Direction::Rtl)
    });
    let middles = across(PERIOD - FRAME * 2, || band_middle(shown.fill()));
    assert!(middles[0] > 200.0, "it enters from the right: {middles:?}");
    assert!(
        middles.windows(2).all(|pair| pair[1] < pair[0]),
        "and crosses to the left: {middles:?}"
    );
}

#[test]
fn a_still_theme_keeps_the_fill_and_asks_for_no_frames() {
    let shown = placeholder(LoadingMotion::Still, || true);
    let seen = across(PERIOD, || shown.fill());
    assert!(
        seen.iter()
            .all(|paint| *paint == Paint::Solid(Color::BLACK))
    );
    assert!(!motion_core::has_active());
}

#[test]
fn less_motion_holds_a_pulse_still_in_the_fill() {
    let seen = across_less_motion(
        || placeholder(LoadingMotion::Pulse, || true),
        PERIOD / 2,
        Shown::fill,
    );
    assert!(
        seen.iter()
            .all(|paint| *paint == Paint::Solid(Color::BLACK))
    );
}

#[test]
fn less_motion_holds_a_shimmer_still_in_the_fill() {
    let seen = across_less_motion(
        || placeholder(LoadingMotion::Shimmer, || true),
        PERIOD / 2,
        Shown::fill,
    );
    assert!(
        seen.iter()
            .all(|paint| *paint == Paint::Solid(Color::BLACK))
    );
}

#[test]
fn a_loading_box_and_what_it_holds_are_told_to_no_reader_until_its_content_arrives() {
    let loading = signal(true);
    let shown = shown(LoadingMotion::Pulse, move || {
        own_box(vec![box_item(words("Profile"))]).skeleton(move || loading.get())
    });
    assert!(!shown.names().contains(&"Profile".to_string()));
    loading.set(false);
    assert!(shown.names().contains(&"Profile".to_string()));
}

#[test]
fn a_loading_box_draws_what_it_holds_once_its_content_arrives() {
    let loading = signal(true);
    let shown = shown(LoadingMotion::Pulse, move || {
        own_box(vec![box_item(words("Profile"))]).skeleton(move || loading.get())
    });
    assert!(!shown.draws("Profile"), "the placeholder stands alone");
    loading.set(false);
    assert!(shown.draws("Profile"));
}

#[test]
fn what_a_loading_box_holds_takes_no_press_until_its_content_arrives() {
    let loading = signal(true);
    let presses = Rc::new(Cell::new(0));
    let counted = presses.clone();
    let shown = shown(LoadingMotion::Pulse, move || {
        let control = own_box(vec![]).on_press(move |_| counted.set(counted.get() + 1));
        own_box(vec![box_item(control)]).skeleton(move || loading.get())
    });
    shown.tap(20.0, 20.0);
    assert_eq!(presses.get(), 0);
    loading.set(false);
    shown.tap(20.0, 20.0);
    assert_eq!(presses.get(), 1);
}

#[test]
fn placeholders_that_started_loading_at_different_moments_move_in_step() {
    let later = signal(false);
    let shown = shown(LoadingMotion::Pulse, move || {
        own_box(vec![
            box_item(own_box(vec![]).skeleton(|| true)),
            box_item(own_box(vec![]).skeleton(move || later.get())),
        ])
    });
    let _ = across(PERIOD / 3, || ());
    later.set(true);
    let seen = across(PERIOD, || shown.fills());
    assert!(
        seen.iter().all(|fills| fills[1] == fills[2]),
        "{:?}",
        seen.iter()
            .map(|fills| (fills[1], fills[2]))
            .collect::<Vec<_>>()
    );
    assert!(
        seen.windows(2).any(|pair| pair[0][2] != pair[1][2]),
        "and they move"
    );
}

#[test]
fn a_placeholder_whose_content_arrived_asks_for_no_frames() {
    let loading = signal(true);
    let shown = placeholder(LoadingMotion::Pulse, move || loading.get());
    let _ = across(PERIOD / 4, || shown.fill());
    assert!(motion_core::has_active(), "a pulse moving asks for frames");
    loading.set(false);
    let _ = across(FRAME * 2, || shown.fill());
    assert!(!motion_core::has_active());
}

#[test]
fn under_a_pulsing_theme_a_shimmering_text_pulses_its_ink_lighter_and_back() {
    let shown = shimmering_in(LoadingMotion::Pulse, || true);
    let seen = across(PERIOD, || shown.ink().solid_color());
    let faintest = seen.iter().map(|ink| ink.a).fold(1.0, f32::min);
    assert_eq!(seen[0], Color::BLACK, "it starts in its ink");
    assert!(faintest < 0.5, "it lightens: {faintest}");
    assert!(
        seen.last().unwrap().a > 0.9,
        "and comes back to its ink a period later: {:?}",
        seen.last()
    );
    assert!(
        seen.iter()
            .all(|ink| (ink.r, ink.g, ink.b) == (0.0, 0.0, 0.0)),
        "in its own hue"
    );
}

#[test]
fn under_a_shimmering_theme_a_text_is_crossed_by_a_band_that_lightens_its_own_ink() {
    let shown = shimmering_in(LoadingMotion::Shimmer, || true);
    let middles = across(PERIOD - FRAME * 2, || band_middle(shown.ink()));
    assert!(
        middles.windows(2).all(|pair| pair[1] > pair[0]),
        "{middles:?}"
    );
    let colors = band_colors(shown.ink());
    assert_eq!(
        (colors[0], colors[2]),
        (Color::BLACK, Color::BLACK),
        "outside the band the ink is the text's"
    );
    assert!(colors[1].a < 1.0, "the band lightens it: {:?}", colors[1]);
}

#[test]
fn a_text_that_stopped_shimmering_is_drawn_in_its_ink() {
    let running = signal(true);
    let shown = shimmering_in(LoadingMotion::Shimmer, move || running.get());
    running.set(false);
    assert_eq!(shown.ink(), Paint::Solid(Color::BLACK));
}

#[test]
fn less_motion_holds_a_pulsing_text_still_in_its_ink() {
    let seen = across_less_motion(
        || shimmering_in(LoadingMotion::Pulse, || true),
        PERIOD / 2,
        Shown::ink,
    );
    assert!(
        seen.iter()
            .all(|paint| *paint == Paint::Solid(Color::BLACK))
    );
}

#[test]
fn less_motion_holds_a_shimmering_text_still_in_its_ink() {
    let seen = across_less_motion(
        || shimmering_in(LoadingMotion::Shimmer, || true),
        PERIOD / 2,
        Shown::ink,
    );
    assert!(
        seen.iter()
            .all(|paint| *paint == Paint::Solid(Color::BLACK))
    );
}

#[test]
fn a_still_theme_holds_a_shimmering_text_still_in_its_ink() {
    let shown = shimmering_in(LoadingMotion::Still, || true);
    let seen = across(PERIOD / 2, || shown.ink());
    assert!(
        seen.iter()
            .all(|paint| *paint == Paint::Solid(Color::BLACK))
    );
    assert!(!motion_core::has_active());
}

#[test]
fn a_shimmering_text_is_read_as_ever() {
    let shown = shimmering_in(LoadingMotion::Shimmer, || true);
    assert!(
        shown.names().contains(&"Thinking".to_string()),
        "{:?}",
        shown.names()
    );
}

#[test]
fn what_a_loading_box_holds_cannot_be_focused_until_its_content_arrives() {
    let loading = signal(true);
    let id = crate::focus::next_id();
    let _shown = shown(LoadingMotion::Pulse, move || {
        let field = own_box(vec![]);
        crate::focus::register_at(id, crate::focus::FocusKind::Widget, field.layout_node());
        own_box(vec![box_item(field)]).skeleton(move || loading.get())
    });
    crate::focus::request(id);
    assert!(!crate::focus::is_focused(id));
    loading.set(false);
    crate::focus::request(id);
    assert!(crate::focus::is_focused(id));
}
