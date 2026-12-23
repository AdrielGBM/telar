//! [`ToneLook`]: what a component's `tone` and `variant` paint, in every state, worked out once for every component that has both.

use telar::{Binding, Color, Look, Reactive, Tone, Variant};

use crate::shared;

/// A tone in a variant, as a component carrying it paints: its fill, its frame, the wash a part the pointer operates lays over it, and the ink of what sits on it. A view paints a box with one through `look:`.
///
/// Every color is worked out from `around`, the ink of the place the component sits in, which [`Tone::Ink`] is.
#[derive(Clone)]
pub(crate) struct ToneLook {
    pub tone: Reactive<Tone>,
    pub variant: Variant,
    /// A toggle's state. Off draws a neutral frame instead of the tone, except for a ghost, which is then plain; a soft one that is on is framed in its tone as well as washed in it, and a ghost that is on is held in the theme's wash instead of the tone's. `None` is always on, with no toggle to hold.
    pub selected: Option<Binding<bool>>,
    /// Whether it is drawn held whatever `selected` says, as a menu bar's item while its menu shows: a ghost one in the theme's wash, as a ghost toggle that is on; any other variant as it is.
    pub held: Reactive<bool>,
    /// Whether a part answers the pointer: only then does the pointer change its paint, and the ink has to read on its hover and press washes too.
    pub interactive: bool,
}

impl ToneLook {
    /// A component that only shows its tone: no toggle, nothing the pointer operates.
    pub fn shown(tone: Reactive<Tone>, variant: Variant) -> Self {
        Self {
            tone,
            variant,
            selected: None,
            held: Reactive::default(),
            interactive: false,
        }
    }

    fn hue(&self, around: Color) -> Color {
        self.tone.get().color(around)
    }

    fn lit(&self) -> bool {
        self.selected.as_ref().is_none_or(|on| on.get())
    }

    fn washed(&self) -> bool {
        self.variant == Variant::Ghost
            && ((self.selected.is_some() && self.lit()) || self.held.get())
    }

    /// What a part the pointer operates lays over the component while the pointer rests on it, or while it is pressed: a filled one's fill stepped away from its ink, a wash of the color over a soft or outline one, and the theme's own wash where it has no surface of its own, which is how a ghost's surface appears, laid over its held wash where a ghost toggle is on.
    fn state(&self, around: Color, pressed: bool) -> Color {
        let hue = self.hue(around);
        let wash = match pressed {
            true => shared::pressed_wash(),
            false => shared::hover_wash(),
        };
        match (self.lit(), self.variant) {
            (true, Variant::Solid) => {
                let ink = self.ink(around);
                match pressed {
                    true => shared::pressed_fill_under(hue, ink),
                    false => shared::hovered_fill_under(hue, ink),
                }
            }
            (true, Variant::Soft | Variant::Outline) => hue.with_alpha(hue.a * wash.a),
            (_, Variant::Ghost) if self.washed() => wash.over(shared::held_wash()),
            _ => wash,
        }
    }

    /// What a disabled component fills itself with in place of its tone: the theme's `muted` as a wash where its variant is filled, so it reads as present but out of reach, and `None` where the variant fills nothing and keeps the fill it has at rest.
    pub fn disabled_fill(&self) -> Option<Color> {
        match self.variant {
            Variant::Solid | Variant::Soft => {
                Some(shared::muted().with_alpha(shared::held_wash().a))
            }
            Variant::Outline | Variant::Ghost => None,
        }
    }

    /// What a disabled component frames itself with in place of its tone: the theme's `muted` where its variant is outlined, and `None` where it keeps the frame it has at rest.
    pub fn disabled_frame(&self) -> Option<Color> {
        match self.variant {
            Variant::Outline => Some(shared::muted()),
            Variant::Solid | Variant::Soft | Variant::Ghost => None,
        }
    }

    fn under_pointer(&self, around: Color, pressed: bool) -> Color {
        match self.interactive {
            true => self.state(around, pressed),
            false => self.fill(around),
        }
    }
}

impl Look for ToneLook {
    fn fill(&self, around: Color) -> Color {
        let hue = self.hue(around);
        match (self.lit(), self.variant) {
            (true, Variant::Solid) => hue,
            // Scaled by the color's own alpha, so a transparent color washes nothing in.
            (true, Variant::Soft) => hue.with_alpha(hue.a * shared::held_wash().a),
            _ if self.washed() => shared::held_wash(),
            _ => Color::TRANSPARENT,
        }
    }

    fn frame(&self, around: Color) -> Color {
        match (self.lit(), self.variant) {
            (false, Variant::Ghost) => Color::TRANSPARENT,
            (false, _) => shared::control_border(),
            (true, Variant::Outline) => self.hue(around),
            // A soft wash alone reads too faintly as on, so a soft toggle that is on is framed in its tone too.
            (true, Variant::Soft) if self.selected.is_some() => self.hue(around),
            (true, _) => Color::TRANSPARENT,
        }
    }

    /// The ink of what sits on the component.
    ///
    /// A solid fill's ink is picked for the fill alone, since its states step away from that ink. Any other ink is held to every state the component can show, because a wash only deepens the color the label is drawn in, against the theme's surface it is assumed to sit on, except the ink of the place itself: that one already reads on whatever the place is, which may be no theme surface at all.
    fn ink(&self, around: Color) -> Color {
        let surface = shared::surface();
        let rest = self.fill(around).over(surface);
        let wanted = match (self.lit(), self.variant, self.tone.get()) {
            (true, Variant::Solid, _) => {
                return shared::readable_on(shared::ink_on(rest), rest);
            }
            (true, _, Tone::Ink) => return around,
            (true, _, _) => self.hue(around),
            (false, _, _) => shared::ink_on(surface),
        };
        let mut under = vec![rest];
        if self.interactive {
            under.extend([
                self.state(around, false).over(rest),
                self.state(around, true).over(rest),
            ]);
        }
        under.into_iter().fold(wanted.over(surface), |ink, page| {
            shared::readable_on(ink, page)
        })
    }

    fn hovered(&self, around: Color) -> Color {
        self.under_pointer(around, false)
    }

    fn pressed(&self, around: Color) -> Color {
        self.under_pointer(around, true)
    }
}
