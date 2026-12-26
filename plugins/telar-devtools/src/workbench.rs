//! The workbench theme: the one look the workshop and the overlay share, light and dark, applied to a subtree without touching the application's own theme.

use telar::{
    Border, BorderRadius, Color, ColorScheme, Declared, FontFamily, LayoutError, LayoutItem,
    LayoutStyle, RectStyle, ScopeProvider, ScopedTheme, TextStyle, ThemeTokens, follow_theme,
    provide_theme, use_resolved_scheme, use_theme_extension, use_theme_tokens,
};
use telar_components::{ResizableTokens, SidebarTokens};

/// The font size of the workbench's text, in logical pixels.
pub const WORKBENCH_TEXT_SIZE: f32 = 13.0;
/// The base corner radius of the workbench theme, in logical pixels.
pub const WORKBENCH_RADIUS: f32 = 6.0;
/// The base spacing step of the workbench theme, in logical pixels, which the workshop's gaps and paddings are multiples of.
pub const WORKBENCH_GRID: f32 = 8.0;

/// How wide the workbench's sidebar stands until something resizes it, in logical pixels.
pub const WORKBENCH_SIDEBAR_WIDTH: f32 = 240.0;

const fn hex(rgb: u32) -> Color {
    Color::rgba(
        ((rgb >> 16) & 0xff) as f32 / 255.0,
        ((rgb >> 8) & 0xff) as f32 / 255.0,
        (rgb & 0xff) as f32 / 255.0,
        1.0,
    )
}

const fn neutral(alpha: f32) -> Color {
    Color::rgba(0.5, 0.52, 0.56, alpha)
}

/// Values only the workbench's own chrome reads, through [`use_workbench_tokens`].
#[derive(Clone, Debug, PartialEq)]
pub struct WorkbenchTokens {
    /// The fill of a panel, which is also the theme's surface.
    pub panel_background: Color,
    /// The fill of the sidebar, apart from the panels beside it.
    pub sidebar_background: Color,
    /// The hairline around cards, fields and frames: see [`workbench_card`].
    pub border_subtle: Color,
    /// What shows behind the canvas a preview is drawn on.
    pub canvas_backdrop: Color,
    /// What shows between the window's areas, each a framed surface over it.
    pub backdrop: Color,
    /// One of the two alternating squares of the checkerboard a transparent canvas background shows through to.
    pub checker_a: Color,
    /// The other of the two alternating squares of that checkerboard.
    pub checker_b: Color,
    /// The translucent wash that marks what is selected.
    pub selection: Color,
    /// The color of text that steps back, which [`workbench_muted`] applies and the theme's `muted` follows.
    pub text_muted: Color,
    /// The font size of code, values and measurements, in logical pixels: see [`workbench_mono`].
    pub mono_size: f32,
    /// The font family of code, values and measurements: see [`workbench_mono`].
    pub mono_family: FontFamily,
}

impl WorkbenchTokens {
    /// The light tokens, which are also the default.
    pub fn light() -> Self {
        Self {
            panel_background: hex(0xFFFFFF),
            sidebar_background: hex(0xF4F5F7),
            border_subtle: hex(0xE3E6EA),
            canvas_backdrop: hex(0xECEEF1),
            backdrop: hex(0xE6E9ED),
            checker_a: hex(0xFFFFFF),
            checker_b: hex(0xE4E6EA),
            selection: Color::rgba(0.133, 0.345, 0.784, 0.14),
            text_muted: hex(0x586170),
            mono_size: 12.0,
            mono_family: FontFamily::Monospace,
        }
    }

    /// The dark tokens.
    pub fn dark() -> Self {
        Self {
            panel_background: hex(0x1A1C20),
            sidebar_background: hex(0x141619),
            border_subtle: hex(0x2A2D33),
            canvas_backdrop: hex(0x0F1113),
            backdrop: hex(0x0A0B0D),
            checker_a: hex(0x33363B),
            checker_b: hex(0x2A2D31),
            selection: Color::rgba(0.478, 0.635, 1.0, 0.18),
            text_muted: hex(0x9BA3AF),
            mono_size: 12.0,
            mono_family: FontFamily::Monospace,
        }
    }
}

impl Default for WorkbenchTokens {
    fn default() -> Self {
        Self::light()
    }
}

/// The workbench palette as a theme: every shared token the catalog reads, plus [`WorkbenchTokens`].
#[derive(Clone, ThemeTokens)]
#[theme(root = Declared::default().with_font_size(WORKBENCH_TEXT_SIZE).with_color(self.ink))]
#[theme(radius_surface = 8.0, radius_dialog = 12.0, radius_item = 4.0)]
pub struct WorkbenchTheme {
    /// The accent a filled control, a link and the focus ring are drawn in.
    pub primary: Color,
    /// Readable ink on `primary`.
    pub on_primary: Color,
    /// The base corner radius, in logical pixels.
    pub radius: f32,
    /// The base gap between adjacent things, in logical pixels.
    pub spacing: f32,
    /// The default size of a standalone icon, in logical pixels.
    pub icon_size: f32,
    /// Secondary text: captions and hints.
    pub muted: Color,
    /// The color of a scroll area's bar.
    pub scrollbar: Color,
    /// Primary text.
    pub ink: Color,
    /// The background of a panel, a menu or a dialog.
    pub surface: Color,
    /// A quiet surface tone for chips and tags, laid over `surface`.
    pub surface_alt: Color,
    /// The decorative hairline: a divider, the edge of a panel.
    pub border: Color,
    /// The status color for success.
    pub success: Color,
    /// The status color for a warning.
    pub warning: Color,
    /// The status color for an error.
    pub error: Color,
    /// Readable ink on `error`.
    pub on_error: Color,
    /// The status color for information.
    pub info: Color,
    /// The faintest wash over what is under it: a pointer resting on a control or a row.
    pub highlight_low: Color,
    /// The middle wash: a selected or held-open control or row.
    pub highlight_med: Color,
    /// The strongest wash: a control while it is pressed.
    pub highlight_high: Color,
    /// The values only the workbench's own chrome reads: see [`use_workbench_tokens`].
    #[theme(extension)]
    pub workbench: WorkbenchTokens,
    /// The tokens of a resizable's splitter, its rule drawn in the workbench's subtle border.
    #[theme(extension)]
    pub resizable: ResizableTokens,
    /// The tokens of a sidebar, narrow enough to leave the canvas its room.
    #[theme(extension)]
    pub sidebar: SidebarTokens,
}

fn sidebar() -> SidebarTokens {
    SidebarTokens {
        width: Some(WORKBENCH_SIDEBAR_WIDTH),
        min_width: Some(180.0),
        max_width: Some(400.0),
        drawer_width: Some(WORKBENCH_SIDEBAR_WIDTH),
        pad: Some(WORKBENCH_GRID),
        breakpoint: Some(900.0),
        ..SidebarTokens::default()
    }
}

fn resizable(workbench: &WorkbenchTokens) -> ResizableTokens {
    ResizableTokens {
        rule: Some(workbench.border_subtle),
        ..ResizableTokens::default()
    }
}

impl WorkbenchTheme {
    /// The light workbench theme, with the light [`WorkbenchTokens`].
    pub fn light() -> Self {
        let workbench = WorkbenchTokens::light();
        Self {
            primary: hex(0x2257C8),
            on_primary: hex(0xFFFFFF),
            radius: WORKBENCH_RADIUS,
            spacing: WORKBENCH_GRID,
            icon_size: 16.0,
            muted: workbench.text_muted,
            scrollbar: neutral(0.45),
            ink: hex(0x1B1F24),
            surface: workbench.panel_background,
            surface_alt: hex(0xEEF0F3),
            border: hex(0xD8DCE1),
            success: hex(0x1A7F37),
            warning: hex(0x8A5A00),
            error: hex(0xC0262D),
            on_error: hex(0xFFFFFF),
            info: hex(0x1F62A8),
            highlight_low: neutral(0.07),
            highlight_med: neutral(0.13),
            highlight_high: neutral(0.22),
            resizable: resizable(&workbench),
            sidebar: sidebar(),
            workbench,
        }
    }

    /// The dark workbench theme, with the dark [`WorkbenchTokens`].
    pub fn dark() -> Self {
        let workbench = WorkbenchTokens::dark();
        Self {
            primary: hex(0x7AA2FF),
            on_primary: hex(0x0B1220),
            radius: WORKBENCH_RADIUS,
            spacing: WORKBENCH_GRID,
            icon_size: 16.0,
            muted: workbench.text_muted,
            scrollbar: neutral(0.45),
            ink: hex(0xE6E8EB),
            surface: workbench.panel_background,
            surface_alt: hex(0x24272C),
            border: hex(0x33373D),
            success: hex(0x4CC38A),
            warning: hex(0xE3B341),
            error: hex(0xF47067),
            on_error: hex(0x0B1220),
            info: hex(0x6CB6FF),
            highlight_low: neutral(0.10),
            highlight_med: neutral(0.18),
            highlight_high: neutral(0.28),
            resizable: resizable(&workbench),
            sidebar: sidebar(),
            workbench,
        }
    }

    /// The dark theme for a dark scheme, the light one for any other.
    pub fn for_scheme(scheme: ColorScheme) -> Self {
        match scheme {
            ColorScheme::Dark => Self::dark(),
            _ => Self::light(),
        }
    }
}

/// The workbench tokens in force here, or the light ones outside a workbench scope.
pub fn use_workbench_tokens() -> WorkbenchTokens {
    use_theme_extension::<WorkbenchTokens>()
}

/// A scoped theme that re-resolves to the light or dark workbench whenever the resolved system scheme changes.
pub fn workbench_theme() -> ScopedTheme {
    follow_theme(|| WorkbenchTheme::for_scheme(use_resolved_scheme()))
}

/// Builds `child` under the workbench theme, leaving the application's global theme alone.
pub fn workbench_scope(
    child: impl FnOnce() -> Result<Box<dyn LayoutItem>, LayoutError>,
) -> Result<ScopeProvider, LayoutError> {
    provide_theme(workbench_theme(), child)
}

/// The outline every workbench card, field and frame shares: a subtle border of the theme's border width, on its control radius. The caller adds the fill, if any.
pub fn workbench_card() -> RectStyle {
    RectStyle::default()
        .with_border(Border::uniform(
            use_workbench_tokens().border_subtle,
            use_theme_tokens().border_width(),
        ))
        .with_radius(BorderRadius::all(use_theme_tokens().radius_control()))
}

/// Text that steps back: hints, empty states and secondary details.
pub fn workbench_muted(text: TextStyle) -> TextStyle {
    text.with_color(use_workbench_tokens().text_muted)
}

/// Code, values and measurements, in the workbench's monospace face and size.
pub fn workbench_mono(text: TextStyle) -> TextStyle {
    let tokens = use_workbench_tokens();
    text.with_font_family(tokens.mono_family)
        .with_font_size(tokens.mono_size)
}

/// A column that takes the space its parent leaves and may shrink below its content either way, so a scroll area or a list inside it bounds its own overflow.
pub fn workbench_fill() -> LayoutStyle {
    LayoutStyle::column()
        .grow(1.0)
        .min_width(0.0)
        .min_height(0.0)
}

#[cfg(test)]
#[path = "workbench.test.rs"]
mod tests;
