//! [`BlendMode`]: how a finished layer combines with what is already drawn beneath it.

/// Only modes that leave the backdrop untouched where the layer is transparent: a Porter-Duff operator such as `clear` or `xor` would reach the edge of whatever buffer a backend composites through, so backends would disagree about where the effect stops.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BlendMode {
    /// Source over: the layer covers what is beneath it by its alpha.
    #[default]
    Normal,
    /// Multiplies the layer's color with the backdrop's, which can only darken.
    Multiply,
    /// Inverts, multiplies and inverts again, which can only lighten.
    Screen,
    /// Multiplies or screens depending on the backdrop, keeping its highlights and shadows.
    Overlay,
    /// Keeps the darker of the layer and backdrop per channel.
    Darken,
    /// Keeps the lighter of the layer and backdrop per channel.
    Lighten,
    /// Brightens the backdrop to reflect the layer's color.
    ColorDodge,
    /// Darkens the backdrop to reflect the layer's color.
    ColorBurn,
    /// Multiplies or screens depending on the layer's color, as [`Overlay`](Self::Overlay) does on the backdrop's.
    HardLight,
    /// A gentler [`HardLight`](Self::HardLight) that darkens or lightens the backdrop without clipping.
    SoftLight,
    /// The absolute difference of the layer and backdrop per channel.
    Difference,
    /// Like [`Difference`](Self::Difference) with lower contrast.
    Exclusion,
    /// The layer's hue with the backdrop's saturation and luminosity.
    Hue,
    /// The layer's saturation with the backdrop's hue and luminosity.
    Saturation,
    /// The layer's hue and saturation with the backdrop's luminosity.
    Color,
    /// The layer's luminosity with the backdrop's hue and saturation.
    Luminosity,
    /// Adds the two and clamps: CSS `plus-lighter`.
    Plus,
}

impl BlendMode {
    /// Every mode, in declaration order.
    pub const ALL: [BlendMode; 17] = [
        BlendMode::Normal,
        BlendMode::Multiply,
        BlendMode::Screen,
        BlendMode::Overlay,
        BlendMode::Darken,
        BlendMode::Lighten,
        BlendMode::ColorDodge,
        BlendMode::ColorBurn,
        BlendMode::HardLight,
        BlendMode::SoftLight,
        BlendMode::Difference,
        BlendMode::Exclusion,
        BlendMode::Hue,
        BlendMode::Saturation,
        BlendMode::Color,
        BlendMode::Luminosity,
        BlendMode::Plus,
    ];

    /// The CSS `mix-blend-mode` keyword.
    pub fn css_name(self) -> &'static str {
        match self {
            BlendMode::Normal => "normal",
            BlendMode::Multiply => "multiply",
            BlendMode::Screen => "screen",
            BlendMode::Overlay => "overlay",
            BlendMode::Darken => "darken",
            BlendMode::Lighten => "lighten",
            BlendMode::ColorDodge => "color-dodge",
            BlendMode::ColorBurn => "color-burn",
            BlendMode::HardLight => "hard-light",
            BlendMode::SoftLight => "soft-light",
            BlendMode::Difference => "difference",
            BlendMode::Exclusion => "exclusion",
            BlendMode::Hue => "hue",
            BlendMode::Saturation => "saturation",
            BlendMode::Color => "color",
            BlendMode::Luminosity => "luminosity",
            BlendMode::Plus => "plus-lighter",
        }
    }
}
