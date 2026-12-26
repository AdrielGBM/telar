//! How a run of a terminal's output is drawn: its colors out of [`CodeViewTokens`] or as given in full, each taken toward the ink until it reads on what is behind it.

use std::ops::Range;

use telar::{Color, Declared, FontStyle, Span, use_theme_tokens};

use crate::display::code_view::code_view::CodeViewTokens;
use crate::display::code_view::listing::Look;
use crate::display::code_view::terminal::{TerminalColor, TerminalStyle};
use crate::shared;

/// How far a faint run's ink goes toward its ground, before it is made to read.
const FAINTNESS: f32 = 0.4;

impl Look for TerminalStyle {
    fn span(&self, range: Range<u32>, ground: Color) -> Span {
        span(range, self, ground)
    }
}

fn span(range: Range<u32>, style: &TerminalStyle, ground: Color) -> Span {
    let theme_ink = || match style.link {
        Some(_) => CodeViewTokens::current().link(),
        None => use_theme_tokens().ink(),
    };
    let ink = style.ink.map_or_else(theme_ink, color);
    let fill = style.ground.map(color);
    let (ink, fill) = match style.inverse {
        true => (fill.unwrap_or(ground), Some(ink)),
        false => (ink, fill),
    };
    let behind = fill.unwrap_or(ground);
    let ink = match style.faint {
        true => ink.mix(behind, FAINTNESS),
        false => ink,
    };
    let mut over =
        Declared::default().with_color(shared::readable_at(ink, behind, shared::text_contrast()));
    if style.bold {
        over = over.with_font_weight(shared::strong_weight());
    }
    if style.italic {
        over = over.with_font_style(FontStyle::Italic);
    }
    if style.underline || style.link.is_some() {
        over = over.with_underline(true);
    }
    if style.strikethrough {
        over = over.with_strikethrough(true);
    }
    let span = Span::new(range, over).with_fill(fill);
    match &style.link {
        Some(link) => span.linking_to((**link).clone()),
        None => span,
    }
}

fn color(named: TerminalColor) -> Color {
    let tokens = CodeViewTokens::current();
    match named {
        TerminalColor::Full([r, g, b]) => Color::from_rgb_u8(r, g, b),
        TerminalColor::Named(index) => match index {
            0 => tokens.terminal_black(),
            1 => tokens.terminal_red(),
            2 => tokens.terminal_green(),
            3 => tokens.terminal_yellow(),
            4 => tokens.terminal_blue(),
            5 => tokens.terminal_magenta(),
            6 => tokens.terminal_cyan(),
            7 => tokens.terminal_white(),
            8 => tokens.terminal_bright_black(),
            9 => tokens.terminal_bright_red(),
            10 => tokens.terminal_bright_green(),
            11 => tokens.terminal_bright_yellow(),
            12 => tokens.terminal_bright_blue(),
            13 => tokens.terminal_bright_magenta(),
            14 => tokens.terminal_bright_cyan(),
            _ => tokens.terminal_bright_white(),
        },
    }
}

/// The color of a terminal's sixteen at `index` when the theme names none, for the mode in force: every one reads at 4.5:1 on the block's quiet ground in its mode, so the black of a dark terminal is a gray and so is the white of a light one.
pub(crate) fn default_color(index: usize) -> Color {
    const LIGHT: [[f32; 3]; 16] = [
        [0.15, 0.16, 0.18],
        [0.72, 0.10, 0.12],
        [0.05, 0.42, 0.15],
        [0.50, 0.36, 0.0],
        [0.10, 0.35, 0.75],
        [0.60, 0.13, 0.60],
        [0.0, 0.42, 0.50],
        [0.40, 0.42, 0.45],
        [0.34, 0.36, 0.40],
        [0.80, 0.12, 0.08],
        [0.12, 0.44, 0.02],
        [0.55, 0.36, 0.0],
        [0.18, 0.28, 0.90],
        [0.70, 0.12, 0.62],
        [0.0, 0.43, 0.44],
        [0.28, 0.29, 0.32],
    ];
    const DARK: [[f32; 3]; 16] = [
        [0.58, 0.60, 0.64],
        [1.0, 0.52, 0.50],
        [0.50, 0.85, 0.50],
        [0.88, 0.78, 0.40],
        [0.48, 0.68, 1.0],
        [0.85, 0.58, 0.95],
        [0.40, 0.82, 0.85],
        [0.85, 0.86, 0.88],
        [0.66, 0.68, 0.72],
        [1.0, 0.66, 0.63],
        [0.65, 0.95, 0.62],
        [1.0, 0.90, 0.55],
        [0.65, 0.80, 1.0],
        [0.95, 0.72, 1.0],
        [0.58, 0.93, 0.95],
        [1.0, 1.0, 1.0],
    ];
    let [r, g, b] = match telar::use_dark() {
        true => DARK[index],
        false => LIGHT[index],
    };
    Color::rgba(r, g, b, 1.0)
}
