use telar::{ThemeTokens, set_theme};

use super::*;

#[derive(Clone, Copy, Debug)]
struct Palette {
    surface: Color,
    ink: Color,
    primary: Color,
    on_primary: Color,
    muted: Color,
    highlights: [Color; 3],
}

impl ThemeTokens for Palette {
    fn surface(&self) -> Color {
        self.surface
    }
    fn ink(&self) -> Color {
        self.ink
    }
    fn primary(&self) -> Color {
        self.primary
    }
    fn on_primary(&self) -> Color {
        self.on_primary
    }
    fn muted(&self) -> Color {
        self.muted
    }
    fn highlight_low(&self) -> Color {
        self.highlights[0]
    }
    fn highlight_med(&self) -> Color {
        self.highlights[1]
    }
    fn highlight_high(&self) -> Color {
        self.highlights[2]
    }
}

fn rgb(r: f32, g: f32, b: f32) -> Color {
    Color::rgba(r, g, b, 1.0)
}

fn washes(of: f32, alphas: [f32; 3]) -> [Color; 3] {
    alphas.map(|a| Color::rgba(of, of, of, a))
}

/// The catalogue application's two themes.
fn palettes() -> [Palette; 2] {
    [
        Palette {
            surface: Color::WHITE,
            ink: rgb(0.09, 0.10, 0.18),
            primary: rgb(0.26, 0.38, 0.93),
            on_primary: Color::WHITE,
            muted: rgb(0.38, 0.40, 0.50),
            highlights: washes(0.0, [0.04, 0.08, 0.14]),
        },
        Palette {
            surface: rgb(0.11, 0.12, 0.16),
            ink: rgb(0.92, 0.93, 0.96),
            primary: rgb(0.45, 0.58, 1.0),
            on_primary: rgb(0.05, 0.06, 0.12),
            muted: rgb(0.60, 0.63, 0.72),
            highlights: washes(1.0, [0.05, 0.10, 0.16]),
        },
    ]
}

/// The surfaces of each theme, and grays through the middle, where a wash moves a page across the point at which dark ink gives way to light.
fn surfaces(palette: Palette) -> Vec<Color> {
    let mut surfaces = vec![
        palette.surface,
        rgb(0.96, 0.97, 0.99),
        rgb(0.07, 0.08, 0.11),
        Color::BLACK,
    ];
    surfaces.extend((6..=14).map(|step| {
        let level = step as f32 * 0.05;
        rgb(level, level, level)
    }));
    surfaces
}

fn pages(look: &ToneLook, around: Color) -> [Color; 3] {
    let surface = shared::surface();
    let rest = look.fill(around).over(surface);
    match look.interactive {
        true => [
            rest,
            look.state(around, false).over(rest),
            look.state(around, true).over(rest),
        ],
        false => [rest; 3],
    }
}

fn worst(ink: Color, pages: &[Color]) -> f32 {
    pages
        .iter()
        .map(|page| page.contrast_ratio(ink.over(*page)))
        .fold(f32::MAX, f32::min)
}

#[test]
fn a_label_reads_at_rest_under_the_pointer_and_pressed_wherever_one_ink_can() {
    let mut failures = Vec::new();
    for mut palette in palettes() {
        for surface in surfaces(palette) {
            palette.surface = surface;
            set_theme(palette);
            let tones = [
                Tone::Accent,
                Tone::Neutral,
                Tone::Info,
                Tone::Success,
                Tone::Warning,
                Tone::Danger,
                Tone::Color(palette.muted),
                Tone::Color(rgb(0.5, 0.5, 0.5)),
                Tone::Color(rgb(0.95, 0.85, 0.1)),
                Tone::Color(rgb(0.15, 0.05, 0.3)),
            ];
            for tone in tones {
                for variant in [
                    Variant::Solid,
                    Variant::Soft,
                    Variant::Outline,
                    Variant::Ghost,
                ] {
                    let look = ToneLook {
                        interactive: true,
                        ..ToneLook::shown(Reactive::constant(tone), variant)
                    };
                    let pages = pages(&look, palette.ink);
                    let possible = [Color::BLACK, Color::WHITE]
                        .into_iter()
                        .any(|ink| worst(ink, &pages) >= 4.5);
                    let read = worst(look.ink(palette.ink), &pages);
                    if possible && read < 4.5 {
                        failures.push(format!("{tone:?} {variant:?} on {surface:?}: {read:.2}"));
                    }
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} unreadable, the first: {:#?}",
        failures.len(),
        &failures[..failures.len().min(12)]
    );
}

/// A theme whose washes are solid colors of its own palette rather than translucent ones.
fn solid_washes() -> Palette {
    let level = |r: u8, g: u8, b: u8| Color::from_rgb_u8(r, g, b);
    Palette {
        surface: level(25, 23, 36),
        ink: level(224, 222, 244),
        primary: level(156, 207, 216),
        on_primary: level(25, 23, 36),
        muted: level(141, 137, 166),
        highlights: [level(33, 32, 46), level(64, 61, 82), level(82, 79, 103)],
    }
}

#[test]
fn a_soft_or_outline_label_reads_in_every_state_of_a_theme_with_solid_washes() {
    let palette = solid_washes();
    set_theme(palette);
    for tone in [Tone::Neutral, Tone::Accent] {
        for variant in [Variant::Soft, Variant::Outline] {
            let look = ToneLook {
                interactive: true,
                ..ToneLook::shown(Reactive::constant(tone), variant)
            };
            let pages = pages(&look, palette.ink);
            let read = worst(look.ink(palette.ink), &pages);
            assert!(read >= 4.5, "{tone:?} {variant:?}: {read:.2}");
        }
    }
}

#[test]
fn a_label_reads_at_rest_where_no_ink_reads_under_the_pointer_too() {
    let mut palette = palettes()[0];
    palette.surface = rgb(0.2, 0.2, 0.2);
    palette.highlights = washes(1.0, [0.9, 0.9, 0.9]);
    set_theme(palette);
    let look = ToneLook {
        interactive: true,
        ..ToneLook::shown(Reactive::constant(Tone::Neutral), Variant::Ghost)
    };
    let pages = pages(&look, palette.ink);
    assert!(
        [Color::BLACK, Color::WHITE]
            .into_iter()
            .all(|ink| worst(ink, &pages) < 4.5),
        "the case holds only where no ink reads in every state"
    );
    let ink = look.ink(palette.ink);
    assert!(worst(ink, &pages[..1]) >= 4.5);
}
