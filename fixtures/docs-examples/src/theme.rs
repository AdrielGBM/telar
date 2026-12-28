use telar::{Color, ColorScheme, ThemeTokens};

/// A part of the page with a look of its own.
#[derive(Clone, Copy, PartialEq)]
pub enum Act {
    Desktop,
    Web,
}

#[derive(Clone, ThemeTokens)]
pub struct AppTheme {
    pub primary: Color,
    pub accent: Color,
    pub background: Color,
    pub dark: Color,
    pub ink_display: Color,
    pub on_primary: Color,
    pub surface: Color,
    pub surface_alt: Color,
    pub border: Color,
    pub ink: Color,
    pub muted: Color,
    pub scrollbar: Color,
    pub success: Color,
    pub warning: Color,
    pub error: Color,
    pub on_error: Color,
    pub info: Color,
    pub highlight_low: Color,
    pub highlight_med: Color,
    pub highlight_high: Color,
    pub radius: f32,
    pub spacing: f32,
    pub icon_size: f32,
}

impl AppTheme {
    pub const PRIMARY: Color = Color::rgba(0.8, 0.1, 0.5, 1.0);

    pub fn for_act(_act: Act, _scheme: ColorScheme) -> Self {
        Self::new()
    }

    pub fn new() -> Self {
        let gray = Color::rgba(0.5, 0.5, 0.5, 1.0);
        Self {
            primary: Self::PRIMARY,
            accent: Self::PRIMARY,
            background: Color::WHITE,
            dark: Color::BLACK,
            ink_display: Color::BLACK,
            on_primary: Color::WHITE,
            surface: Color::WHITE,
            surface_alt: gray,
            border: gray,
            ink: Color::BLACK,
            muted: gray,
            scrollbar: gray,
            success: gray,
            warning: gray,
            error: gray,
            on_error: Color::WHITE,
            info: gray,
            highlight_low: gray,
            highlight_med: gray,
            highlight_high: gray,
            radius: 6.0,
            spacing: 8.0,
            icon_size: 16.0,
        }
    }
}
