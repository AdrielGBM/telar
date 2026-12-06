//! RGBA color, and the conversions a theme needs to derive one color from another.

/// The WCAG AA contrast ratio body text needs against what is behind it.
pub const BODY_TEXT_CONTRAST: f32 = 4.5;

/// The WCAG AAA (1.4.6) contrast ratio body text needs: what a person who asked for more contrast is owed.
pub const ENHANCED_TEXT_CONTRAST: f32 = 7.0;

/// The WCAG AA contrast ratio large text needs: 24 px, or 18.66 px at a weight of 700 and up.
pub const LARGE_TEXT_CONTRAST: f32 = 3.0;

/// The WCAG 1.4.11 contrast ratio a part of a control needs against what it sits on to be told apart from it.
pub const NON_TEXT_CONTRAST: f32 = 3.0;

/// A straight-alpha RGBA color with components in `0.0..=1.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    /// The red channel.
    pub r: f32,
    /// The green channel.
    pub g: f32,
    /// The blue channel.
    pub b: f32,
    /// The opacity, `0.0` transparent to `1.0` opaque.
    pub a: f32,
}

impl Color {
    /// A color from straight-alpha channels in `0.0..=1.0`.
    pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    /// An opaque color from channels in `0.0..=1.0`.
    pub const fn rgb(r: f32, g: f32, b: f32) -> Self {
        Self::rgba(r, g, b, 1.0)
    }

    /// An opaque color from channels of `0..=255`.
    pub fn from_rgb_u8(r: u8, g: u8, b: u8) -> Self {
        Self::rgba(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0)
    }

    /// An opaque color from Oklch lightness `l` in `0.0..=1.0`, chroma `c` and hue `h` in degrees.
    pub fn from_oklch(l: f32, c: f32, h: f32) -> Self {
        Self::from_oklcha(l, c, h, 1.0)
    }

    /// A color from Oklch lightness `l`, chroma `c`, hue `h` in degrees and alpha `a`, clamping `l` and `a` to `0.0..=1.0` and `c` to non-negative; a color outside the sRGB gamut is clamped per channel.
    pub fn from_oklcha(l: f32, c: f32, h: f32, a: f32) -> Self {
        let l = l.clamp(0.0, 1.0);
        let c = c.max(0.0);
        let alpha = a.clamp(0.0, 1.0);
        let h_rad = h.to_radians();
        let lab_a = c * h_rad.cos();
        let lab_b = c * h_rad.sin();
        // Ottosson's OKLab -> linear sRGB constants (bottomless.com/oklab).
        let l_ = l + 0.39633778 * lab_a + 0.21580376 * lab_b;
        let m_ = l - 0.105561346 * lab_a - 0.06385417 * lab_b;
        let s_ = l - 0.08948418 * lab_a - 1.2914855 * lab_b;
        let l3 = l_ * l_ * l_;
        let m3 = m_ * m_ * m_;
        let s3 = s_ * s_ * s_;
        let r = 4.0767417 * l3 - 3.3077116 * m3 + 0.23096994 * s3;
        let g = -1.268438 * l3 + 2.6097574 * m3 - 0.34131938 * s3;
        let b = -0.0041960863 * l3 - 0.7034186 * m3 + 1.7076147 * s3;
        Self::rgba(
            Self::linear_to_srgb(r),
            Self::linear_to_srgb(g),
            Self::linear_to_srgb(b),
            alpha,
        )
    }

    /// Exact inverse of [`Color::from_oklcha`]: sRGB -> linear -> OKLab -> LCh. Returns `(l, c, h, a)` with `h` in degrees `[0, 360)`.
    pub fn to_oklcha(self) -> (f32, f32, f32, f32) {
        let r = Self::srgb_to_linear(self.r);
        let g = Self::srgb_to_linear(self.g);
        let b = Self::srgb_to_linear(self.b);
        // Ottosson's linear sRGB -> OKLab constants; the exact inverse of the matrices in from_oklcha.
        let l = 0.41222146 * r + 0.53633255 * g + 0.051445995 * b;
        let m = 0.2119035 * r + 0.6806995 * g + 0.10739696 * b;
        let s = 0.08830246 * r + 0.28171885 * g + 0.6299787 * b;
        let l_ = l.cbrt();
        let m_ = m.cbrt();
        let s_ = s.cbrt();
        let lightness = 0.21045426 * l_ + 0.7936178 * m_ - 0.004072047 * s_;
        let lab_a = 1.9779985 * l_ - 2.4285922 * m_ + 0.4505937 * s_;
        let lab_b = 0.025904037 * l_ + 0.78277177 * m_ - 0.80867577 * s_;
        let c = (lab_a * lab_a + lab_b * lab_b).sqrt();
        let h = lab_b.atan2(lab_a).to_degrees().rem_euclid(360.0);
        (lightness, c, h, self.a)
    }

    /// Parses `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa`, with or without the `#`; see [`parse_hex`].
    pub fn from_hex(hex: &str) -> Option<Self> {
        let [r, g, b, a] = parse_hex(hex)?;
        Some(Self::from_rgba_u8(r, g, b, a))
    }

    /// A color from channels of `0..=255`.
    pub fn from_rgba_u8(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self::rgba(
            r as f32 / 255.0,
            g as f32 / 255.0,
            b as f32 / 255.0,
            a as f32 / 255.0,
        )
    }

    /// The same color with alpha `a`.
    pub fn with_alpha(self, a: f32) -> Self {
        Self { a, ..self }
    }

    /// The color `t` of the way from `self` (at `0`) to `other` (at `1`), interpolated in Oklch so the middle keeps its lightness and saturation rather than graying out as an sRGB blend does.
    ///
    /// Hue takes the shorter way round the circle, and an achromatic end carries the other end's hue, since a gray has no hue of its own to travel from. The ends come back exactly, without the round trip through Oklch.
    pub fn mix(self, other: Color, t: f32) -> Self {
        if t <= 0.0 {
            return self;
        }
        if t >= 1.0 {
            return other;
        }
        let (l1, c1, h1, a1) = self.to_oklcha();
        let (l2, c2, h2, a2) = other.to_oklcha();
        let lerp = |from: f32, to: f32| from + (to - from) * t;
        Self::from_oklcha(
            lerp(l1, l2),
            lerp(c1, c2),
            mix_hue(h1, c1, h2, c2, t),
            lerp(a1, a2),
        )
    }

    /// `self` laid over `under` the way a painter composites a translucent fill on what is behind it (source-over, in sRGB): what a wash, a translucent surface or a faded label looks like where it is drawn, and so what contrast is judged against.
    pub fn over(self, under: Color) -> Self {
        let top = self.a.clamp(0.0, 1.0);
        let below = under.a.clamp(0.0, 1.0) * (1.0 - top);
        let a = top + below;
        if a <= 0.0 {
            return Self::TRANSPARENT;
        }
        let blend = |t: f32, u: f32| (t * top + u * below) / a;
        Self::rgba(
            blend(self.r, under.r),
            blend(self.g, under.g),
            blend(self.b, under.b),
            a,
        )
    }

    /// Scales the red, green and blue channels by `1 - factor`, keeping alpha; `factor` `0.0` changes nothing and `1.0` gives black.
    pub fn darken(self, factor: f32) -> Self {
        Self {
            r: (self.r * (1.0 - factor)).max(0.0),
            g: (self.g * (1.0 - factor)).max(0.0),
            b: (self.b * (1.0 - factor)).max(0.0),
            a: self.a,
        }
    }

    /// WCAG 2.x relative luminance in `[0, 1]` (0 = black, 1 = white): the linearized sRGB channels weighted by human luminance sensitivity. Alpha is ignored — compose over a background first if it matters.
    pub fn relative_luminance(self) -> f32 {
        let r = Self::srgb_to_linear(self.r);
        let g = Self::srgb_to_linear(self.g);
        let b = Self::srgb_to_linear(self.b);
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    /// WCAG 2.x contrast ratio between two colors, from `1.0` (identical) to `21.0` (black vs white). Order-independent. Use it to pick a legible foreground: at least [`BODY_TEXT_CONTRAST`] passes AA for body text, at least [`LARGE_TEXT_CONTRAST`] for large text.
    pub fn contrast_ratio(self, other: Color) -> f32 {
        let a = self.relative_luminance();
        let b = other.relative_luminance();
        let (hi, lo) = if a >= b { (a, b) } else { (b, a) };
        (hi + 0.05) / (lo + 0.05)
    }

    /// Picks the most legible foreground for this color (treated as a background): the candidate with the highest [`contrast_ratio`](Self::contrast_ratio) against `self`. Returns `self` if `candidates` is empty. This is the "auto-contrast" pick — e.g. a filled chip choosing text vs base over its accent.
    pub fn most_readable(self, candidates: &[Color]) -> Color {
        candidates
            .iter()
            .copied()
            .max_by(|a, b| self.contrast_ratio(*a).total_cmp(&self.contrast_ratio(*b)))
            .unwrap_or(self)
    }

    #[inline]
    /// The channels as `[r, g, b, a]`.
    pub fn to_array(self) -> [f32; 4] {
        [self.r, self.g, self.b, self.a]
    }

    fn linear_to_srgb(c: f32) -> f32 {
        let c = c.clamp(0.0, 1.0);
        if c <= 0.0031308 {
            12.92 * c
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        }
    }

    fn srgb_to_linear(c: f32) -> f32 {
        let c = c.clamp(0.0, 1.0);
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }

    /// The color as eight bits a channel, rounded to the nearest.
    ///
    /// Rounded, not truncated, and the difference is a whole channel step: `as u8` throws the fraction away, so `0.5` came out 127 where every other path in the codebase produces 128 — tiny-skia and the GPU both round when they write their own final byte. Only the backends that name a color in *text* go through here, so the truncation showed up as a document drawing every theme one step darker than the same theme rasterized.
    #[inline]
    pub fn to_rgba8(self) -> [u8; 4] {
        let byte = |channel: f32| (channel * 255.0).round().clamp(0.0, 255.0) as u8;
        [byte(self.r), byte(self.g), byte(self.b), byte(self.a)]
    }

    /// Opaque black.
    pub const BLACK: Self = Self::rgb(0.0, 0.0, 0.0);
    /// Opaque white.
    pub const WHITE: Self = Self::rgb(1.0, 1.0, 1.0);
    /// Opaque pure red.
    pub const RED: Self = Self::rgb(1.0, 0.0, 0.0);
    /// Opaque pure green.
    pub const GREEN: Self = Self::rgb(0.0, 1.0, 0.0);
    /// Opaque pure blue.
    pub const BLUE: Self = Self::rgb(0.0, 0.0, 1.0);
    /// Fully transparent black.
    pub const TRANSPARENT: Self = Self::rgba(0.0, 0.0, 0.0, 0.0);
}

const ACHROMATIC_CHROMA: f32 = 1e-4;

fn mix_hue(h1: f32, c1: f32, h2: f32, c2: f32, t: f32) -> f32 {
    match (c1 < ACHROMATIC_CHROMA, c2 < ACHROMATIC_CHROMA) {
        (true, true) | (false, true) => h1,
        (true, false) => h2,
        (false, false) => {
            let mut delta = (h2 - h1).rem_euclid(360.0);
            if delta > 180.0 {
                delta -= 360.0;
            }
            (h1 + delta * t).rem_euclid(360.0)
        }
    }
}

/// Parses a hex color body, with or without its `#`, into RGBA bytes.
///
/// Every byte must be a hex digit and the length must be 3, 4, 6 or 8 (`#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`); a short digit expands by `* 17`, so `#f` reads as `0xff`. This is the single statement of what a hex color is, shared by the `.rsx` toolchain and [`Color::from_hex`].
pub fn parse_hex(hex: &str) -> Option<[u8; 4]> {
    let digits = hex.strip_prefix('#').unwrap_or(hex).as_bytes();
    let values = digits
        .iter()
        .map(|&b| (b as char).to_digit(16).map(|d| d as u8))
        .collect::<Option<Vec<u8>>>()?;
    match values[..] {
        [r, g, b] => Some([r * 17, g * 17, b * 17, 255]),
        [r, g, b, a] => Some([r * 17, g * 17, b * 17, a * 17]),
        [r1, r0, g1, g0, b1, b0] => Some([r1 << 4 | r0, g1 << 4 | g0, b1 << 4 | b0, 255]),
        [r1, r0, g1, g0, b1, b0, a1, a0] => {
            Some([r1 << 4 | r0, g1 << 4 | g0, b1 << 4 | b0, a1 << 4 | a0])
        }
        _ => None,
    }
}

#[cfg(test)]
#[path = "color.test.rs"]
mod tests;
