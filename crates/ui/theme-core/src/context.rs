//! The installed theme: setting one, and reading it back as the app's own type, the token trait, or a plugin's own tokens.

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::marker::PhantomData;
use std::rc::Rc;
use std::time::Duration;

use geometry_core::{Color, NON_TEXT_CONTRAST};
use reactive_core::{RwSignal, detached, signal};
use renderer_core::{Declared, FontFamily};

use crate::LoadingMotion;
use crate::high_contrast::HighContrast;

/// Opt-in semantic-token contract the built-in component catalog reads through, so a component can resolve a token without knowing the concrete theme type.
///
/// **Every method carries a default**, which makes `impl ThemeTokens for MyTheme {}` valid and each token an independent opt-in: a theme answers the questions it cares about and lets the catalog keep its own answer for the rest. This trait is deliberately not where a theme's vocabulary lives — that belongs to the theme's own type, reachable in full through [`use_theme`]. What is here is only the subset a component written without knowledge of that type has to be able to ask for.
///
/// The metric tokens come in two layers. The *primitives* (`radius` and its `radius_sm/md/lg` steps, `spacing` and its steps) are the numbers a theme moves to restyle everything. The *roles* (`radius_control`, `radius_surface`, `radius_dialog`, `radius_item`, `border_width`, the focus ring, …) say what a shape is for, and each defaults to a primitive or a convention, so a theme that names none of them still moves them through the base. A component reads the role for the thing it draws and never scales a primitive by a factor of its own, so two components drawing the same kind of thing cannot disagree.
///
/// Nothing here answers what size the text is, and that is the point. Text size inherits, so it is not a question a component asks a theme — it is one it asks the region it is standing in. A theme that wants to move it declares it once, at [`root`](Self::root).
pub trait ThemeTokens: 'static {
    /// The accent a filled control, a link and the focus ring are drawn in. Mode-following, because one blue cannot carry white text at 4.5:1 and also read as text on a dark surface.
    fn primary(&self) -> Color {
        if crate::mode::use_dark() {
            Color::rgba(0.42, 0.62, 1.0, 1.0)
        } else {
            Color::rgba(0.15, 0.39, 0.92, 1.0)
        }
    }
    /// Readable ink on [`primary`](Self::primary), at 4.5:1 or more in either mode.
    fn on_primary(&self) -> Color {
        if crate::mode::use_dark() {
            Color::rgba(0.04, 0.06, 0.14, 1.0)
        } else {
            Color::rgba(1.0, 1.0, 1.0, 1.0)
        }
    }

    /// Base corner radius in px. A component rounds by this, or by a step of the scale below where its shape asks for one (a pill is not a card).
    fn radius(&self) -> f32 {
        4.0
    }

    /// The steps either side of [`radius`](Self::radius), so a theme owns **how round everything is** instead of each component keeping its own literal.
    ///
    /// This is the axis an application actually restyles, and a scale of three steps derived from one base is what a design system needs to be reachable from outside. A component that hardcodes `BorderRadius::all(8.0)` is not themeable at all — the caller can change the base radius and watch nothing move — and the fix is not a prop per component but a token they all read.
    ///
    /// A theme that wants a flat scale returns the same number from all three; one that wants a rounder language moves the base and the steps follow.
    fn radius_sm(&self) -> f32 {
        self.radius() * 0.6
    }
    /// The middle step of the radius scale, 0.8 of the base unless a theme overrides it.
    fn radius_md(&self) -> f32 {
        self.radius() * 0.8
    }
    /// The largest step of the radius scale, equal to the base [`radius`](Self::radius) unless a theme overrides it.
    fn radius_lg(&self) -> f32 {
        self.radius()
    }
    /// Corner of a control a pointer presses or types into: a button, a field, a select or menu trigger, a tab, an icon button, a number input.
    fn radius_control(&self) -> f32 {
        self.radius()
    }
    /// Corner of a panel floating over the page: a popup or menu list, a tooltip, a toast, a context menu, a code block.
    fn radius_surface(&self) -> f32 {
        self.radius() * 1.5
    }
    /// Corner of a container that takes the screen's attention: a dialog, the command menu, a drawer.
    fn radius_dialog(&self) -> f32 {
        self.radius() * 3.0
    }
    /// Corner of a row, option or item inside a surface, smaller than the surface's own so it nests inside it.
    fn radius_item(&self) -> f32 {
        self.radius_sm()
    }
    /// Width of a hairline: a field's frame, a divider, a panel's edge.
    fn border_width(&self) -> f32 {
        1.0
    }
    /// Width of a frame that has to read as the control's shape rather than as a hairline: an outline button, a checkbox's box.
    fn border_width_strong(&self) -> f32 {
        1.5
    }
    /// Color of the outer band of the ring a control wears while the keyboard is on it, and of the cursor a list or a toolbar draws on the item the arrows reached.
    ///
    /// The text color rather than the accent: it stands out from every surface text sits on, and it has no hue to clash with a control filled in the accent, a status color or a color of the app's own.
    fn focus_ring(&self) -> Color {
        self.ink()
    }
    /// Color of the ring's outer band on a control whose value is wrong, in place of [`focus_ring`](Self::focus_ring): the ring covers the control's own frame, so without it the frame would stop saying so just while the person puts it right.
    ///
    /// A theme whose ring is the same on every control answers its `focus_ring`.
    fn focus_ring_invalid(&self) -> Color {
        self.error()
    }
    /// Color of the hairline the ring draws just inside its outer band, between the band and the box's fill.
    ///
    /// Two bands because no one color stands out from every fill and every surface: a band in [`ink`](Self::ink) fades into a dark fill, a hairline in [`surface`](Self::surface) does not, and on the surface around the control the band is what shows. A theme that moves either color keeps the pair apart.
    fn focus_ring_inner(&self) -> Color {
        self.surface()
    }
    /// Width of the ring's outer band. The hairline inside it is half as wide, so the two grow together.
    fn focus_ring_width(&self) -> f32 {
        2.0
    }
    /// How far inside the box's edge the ring stands. `0` draws it on the edge in place of the box's own border; more keeps that border and leaves a gap between it and the ring. Inward because a ring outside the box would be cut by every scroll area and covered by every neighbor.
    fn focus_ring_offset(&self) -> f32 {
        0.0
    }
    /// Weight of text that has to stand out from the body around it: a title, a toast's heading, a matched run.
    fn font_weight_strong(&self) -> u16 {
        600
    }
    /// The family code is set in, a code block's lines and their numbers: the generic monospace family unless the theme names a face it ships, first in a stack that falls back to the generic.
    fn font_family_mono(&self) -> FontFamily {
        FontFamily::Monospace
    }
    /// How long a panel set beside what opened it takes to arrive or leave: a popover, a menu, a select's list, a tooltip.
    fn motion_short(&self) -> Duration {
        Duration::from_millis(150)
    }
    /// How long a dialog, a notice or a disclosure's body takes to arrive or leave, and a fade nothing else names.
    fn motion_medium(&self) -> Duration {
        Duration::from_millis(200)
    }
    /// How long a panel crossing in from the window's edge takes to arrive or leave, or to settle where a swipe or its handle sends it: a drawer.
    fn motion_long(&self) -> Duration {
        Duration::from_millis(250)
    }
    /// How far in px a panel set beside what opened it travels out of it as it arrives, and back as it leaves.
    fn motion_shift(&self) -> f32 {
        4.0
    }
    /// The scale a dialog grows from as it arrives and shrinks back to as it leaves.
    fn motion_zoom(&self) -> f32 {
        0.96
    }
    /// How far past the place it rests a panel swiped toward its edge has to be pulled for letting go to put it away, as a share of how much of it was shown there; short of it the panel springs back: a drawer.
    fn motion_swipe_share(&self) -> f32 {
        0.4
    }
    /// How fast in px a second a swipe has to be going as it is let go of to carry what it moves on to its next place however far it was pulled: a drawer to its next snap point or away over its edge, and a scroll that snaps to its next snap point.
    fn motion_swipe_speed(&self) -> f32 {
        500.0
    }
    /// How long a finger or a pen has to rest where it pressed, never moving past the tap slop, for the press to be a long press: what asks for a context menu by touch. Timed on the clock, not by motion's time scale, so reduced motion leaves it as it is.
    fn motion_long_press(&self) -> Duration {
        Duration::from_millis(500)
    }
    /// How a placeholder standing where content is still coming moves: a picture while it loads, a box or a text drawn loading. One answer for all of them, so a page that is loading moves as one.
    fn loading_motion(&self) -> LoadingMotion {
        LoadingMotion::Pulse
    }
    /// How long one round of [`loading_motion`](Self::loading_motion) takes: one swell and fall of a pulse, one crossing of a shimmer. Six times [`motion_long`](Self::motion_long), so a theme that moves slower or faster loads at its own pace.
    fn loading_period(&self) -> Duration {
        self.motion_long() * 6
    }
    /// The width in px a surface narrower than is narrow: there a popover, a menu, a select's list and a color input's picker open as a sheet from the bottom edge rather than beside what opened them.
    fn breakpoint_narrow(&self) -> f32 {
        640.0
    }
    /// Base gap between adjacent things in px, and the unit a component derives its own padding from.
    fn spacing(&self) -> f32 {
        8.0
    }
    /// What this theme puts at the root of the document, over [`ink`](Self::ink) and the document's own size.
    ///
    /// Every property of a [`Declared`] is an *inheriting* one, which makes this the only honest place for a theme to set one: said here it is a property of the document that anything below can override, rather than an answer each component has to remember to ask for. Said as a token it would be a second channel for a value the cascade already carries, and the two disagree the moment a region declares its own — which is how a hint ends up in the theme's near-black inside a panel written in white.
    ///
    /// This is also the whole of a theme's typography. Eight of the ten inherited properties never had a token at all, so a theme with a face or a leading of its own had to write it at every call site.
    fn root(&self) -> Declared {
        Declared::default()
    }
    /// Default size of a standalone icon in px.
    fn icon_size(&self) -> f32 {
        16.0
    }

    /// The steps either side of [`spacing`](Self::spacing), so a theme owns **how much air everything has** instead of each component keeping its own literal.
    ///
    /// Note the base sits in the *middle* here, where the radius base is the largest step: "how round is the biggest thing" and "what is the default gap" are different questions, and a scale that pretended otherwise would make every component either cramped or airy the moment a theme moved one number.
    ///
    /// A theme that wants a flat rhythm returns the same number from all four; one that wants a roomier language moves the base and the steps follow.
    fn spacing_sm(&self) -> f32 {
        self.spacing() * 0.5
    }
    /// The base spacing step in px, equal to [`spacing`](Self::spacing) unless a theme overrides it.
    fn spacing_md(&self) -> f32 {
        self.spacing()
    }
    /// The step above the base in px, 1.5 times [`spacing`](Self::spacing) unless a theme overrides it.
    fn spacing_lg(&self) -> f32 {
        self.spacing() * 1.5
    }
    /// The largest spacing step in px, twice [`spacing`](Self::spacing) unless a theme overrides it.
    fn spacing_xl(&self) -> f32 {
        self.spacing() * 2.0
    }

    /// Secondary text: captions and hints. Opaque and mode-following so it still reads at 4.5:1 on [`surface`](Self::surface) and on [`surface_alt`](Self::surface_alt) over it.
    fn muted(&self) -> Color {
        if crate::mode::use_dark() {
            Color::rgba(0.68, 0.68, 0.74, 1.0)
        } else {
            Color::rgba(0.36, 0.36, 0.42, 1.0)
        }
    }
    /// Color of a scroll area's bar. Carries its own alpha so it reads over any surface.
    fn scrollbar(&self) -> Color {
        Color::rgba(0.5, 0.5, 0.6, 0.6)
    }
    /// Thickness of the lane a scroll area's bar runs in.
    fn scrollbar_width(&self) -> f32 {
        8.0
    }
    /// How much narrower the thumb is than its lane, which leaves it clear of the edge.
    fn scrollbar_inset(&self) -> f32 {
        2.0
    }
    /// Corner of a scroll area's thumb. By default the thumb is fully rounded.
    fn scrollbar_radius(&self) -> f32 {
        (self.scrollbar_width() - self.scrollbar_inset()) / 2.0
    }
    /// How far in from its edge a scroll that fades its edges fades its content where there is more past that edge, in px: three steps of [`spacing`](Self::spacing) unless a theme says otherwise.
    fn scroll_fade(&self) -> f32 {
        self.spacing() * 3.0
    }

    /// Primary text ink for component labels/titles/values. A theme should override it, but the default follows the active light/dark mode rather than assuming light, so a dark-mode theme that overrides `surface` and forgets `ink` does not paint near-black text on its own panel.
    fn ink(&self) -> Color {
        if crate::mode::use_dark() {
            Color::rgba(0.98, 0.98, 1.0, 1.0)
        } else {
            Color::rgba(0.15, 0.15, 0.2, 1.0)
        }
    }
    /// The background a floating panel sits on — a menu, a dropdown, a dialog. Opaque by default, because the thing it covers must not read through it, and mode-following for the same reason as [`ink`](Self::ink).
    fn surface(&self) -> Color {
        if crate::mode::use_dark() {
            Color::rgba(0.09, 0.09, 0.11, 1.0)
        } else {
            Color::rgba(1.0, 1.0, 1.0, 1.0)
        }
    }
    /// A quiet, low-contrast surface tone for chip/tag backgrounds. Defaults to a faint neutral wash.
    fn surface_alt(&self) -> Color {
        Color::rgba(0.5, 0.5, 0.55, 0.1)
    }
    /// The decorative hairline: a divider, the edge of a panel or a popup, a code block's frame. Nothing has to be seen through it to be used, so it may stay faint; what tells a control from the page is [`control_border`](Self::control_border).
    fn border(&self) -> Color {
        Color::rgba(0.5, 0.5, 0.55, 0.35)
    }
    /// The boundary that tells an interactive control from what it sits on: a field's frame, an unchecked checkbox's box, an unselected radio's ring, an off switch's track, a select's trigger, an unchosen swatch or filter.
    ///
    /// WCAG 1.4.11 holds it to 3:1 against every ground a control stands on: [`surface`](Self::surface), and laid over it [`surface_alt`](Self::surface_alt), the row under the pointer's [`highlight_low`](Self::highlight_low) and the selected row's [`highlight_med`](Self::highlight_med), where a field in a row's action sits; [`border`](Self::border) answers to nothing. By default it is the first step from `surface` toward [`muted`](Self::muted) that stands 3:1 from all of them, so it follows the theme's palette and takes its contrast from `muted`'s own.
    fn control_border(&self) -> Color {
        let surface = self.surface();
        let grounds = control_grounds(self, surface);
        let muted = self.muted();
        (1..=CONTROL_BORDER_STEPS)
            .map(|step| surface.mix(muted, f32::from(step) / f32::from(CONTROL_BORDER_STEPS)))
            .find(|candidate| {
                grounds
                    .iter()
                    .all(|ground| candidate.contrast_ratio(*ground) >= NON_TEXT_CONTRAST)
            })
            .unwrap_or(muted)
    }

    /// Semantic status colors, each read as text as well as a fill: a code token, a counter over its limit, a step's verdict. The defaults follow the mode and reach 4.5:1 on [`surface`](Self::surface) and on [`surface_alt`](Self::surface_alt) laid over it; a theme should override them to match its palette.
    fn success(&self) -> Color {
        if crate::mode::use_dark() {
            Color::rgba(0.40, 0.78, 0.50, 1.0)
        } else {
            Color::rgba(0.10, 0.45, 0.22, 1.0)
        }
    }
    /// Warning status color, read as text and as a fill. Follows the light/dark mode.
    fn warning(&self) -> Color {
        if crate::mode::use_dark() {
            Color::rgba(0.95, 0.75, 0.35, 1.0)
        } else {
            Color::rgba(0.58, 0.34, 0.0, 1.0)
        }
    }
    /// Readable ink on [`error`](Self::error): what a control filled with it draws its glyph or label in.
    fn on_error(&self) -> Color {
        if crate::mode::use_dark() {
            Color::rgba(0.04, 0.06, 0.14, 1.0)
        } else {
            Color::rgba(1.0, 1.0, 1.0, 1.0)
        }
    }
    /// Error status color, read as text and as a fill. Follows the light/dark mode.
    fn error(&self) -> Color {
        if crate::mode::use_dark() {
            Color::rgba(0.95, 0.48, 0.50, 1.0)
        } else {
            Color::rgba(0.75, 0.2, 0.25, 1.0)
        }
    }
    /// Informational status color, read as text and as a fill. Follows the light/dark mode.
    fn info(&self) -> Color {
        if crate::mode::use_dark() {
            Color::rgba(0.45, 0.70, 0.95, 1.0)
        } else {
            Color::rgba(0.10, 0.40, 0.70, 1.0)
        }
    }

    /// Three progressively stronger washes laid over whatever is under them: `highlight_low` while a pointer rests on a control or a row, `highlight_med` on the selected or held-open one, `highlight_high` while it is pressed. Every catalog component takes its washes from here, so a theme decides once how an interaction looks. Where a component washes its tone in place of these, it takes their alpha, never more than 0.10, 0.18 and 0.28, so a theme whose washes are solid colors still tints.
    fn highlight_low(&self) -> Color {
        Color::rgba(0.5, 0.5, 0.55, 0.06)
    }
    /// The wash for the selected or held-open control or row.
    fn highlight_med(&self) -> Color {
        Color::rgba(0.5, 0.5, 0.55, 0.12)
    }
    /// The wash for a control or row while it is pressed.
    fn highlight_high(&self) -> Color {
        Color::rgba(0.5, 0.5, 0.55, 0.20)
    }

    /// The band drawn behind text a person selected, in a block marked selectable and in a field no tone marks: [`ink`](Self::ink) at a quarter of its strength.
    fn selection(&self) -> Color {
        let ink = self.ink();
        ink.with_alpha(ink.a * 0.25)
    }

    /// The color a placeholder standing where content is still coming is filled with, and where its motion rests: by default [`ink`](Self::ink) at a tenth of its strength, a wash laid over whatever is beneath, so a placeholder reads on a quiet surface as on the page, in either mode.
    fn loading_fill(&self) -> Color {
        let ink = self.ink();
        ink.with_alpha(ink.a * 0.1)
    }
    /// The color a placeholder's motion reaches: the top of a pulse, the middle of a shimmer's band. [`highlight_high`](Self::highlight_high) by default, a wash that reads over [`loading_fill`](Self::loading_fill) in either mode.
    fn loading_highlight(&self) -> Color {
        self.highlight_high()
    }

    /// A surface that stands out against [`surface`](Self::surface) the opposite way, for a transient label laid over anything: a tooltip's bubble.
    fn inverse_surface(&self) -> Color {
        self.ink()
    }
    /// Readable ink on [`inverse_surface`](Self::inverse_surface).
    fn inverse_ink(&self) -> Color {
        self.surface()
    }
    /// The scrim laid over the page behind a dialog or a drawer.
    fn overlay(&self) -> Color {
        Color::rgba(0.0, 0.0, 0.0, 0.5)
    }
    /// The knob a toggle or a slider drags: the light end of the palette in either mode, so it reads on [`primary`](Self::primary) and on the [`highlight_high`](Self::highlight_high) track beside it.
    fn thumb(&self) -> Color {
        if crate::mode::use_dark() {
            self.ink()
        } else {
            self.surface()
        }
    }

    /// Not a token: where a theme hands over the values of tokens a plugin declares for itself, each keyed by its type and read back with [`use_theme_extension`]. The derive fills it from the fields marked `#[theme(extension)]`; a theme that inserts nothing leaves every plugin on its own defaults.
    fn register_extensions(&self, _extensions: &mut ThemeExtensions) {}
}

const CONTROL_BORDER_STEPS: u8 = 10;

/// What a control's frame is seen on with `tokens` over `surface`: the surface itself, and `surface_alt`, a hovered row's wash and a selected row's laid over it.
pub(crate) fn control_grounds<T: ThemeTokens + ?Sized>(tokens: &T, surface: Color) -> [Color; 4] {
    [
        surface,
        tokens.surface_alt().over(surface),
        tokens.highlight_low().over(surface),
        tokens.highlight_med().over(surface),
    ]
}

/// The values a theme supplies for vocabularies it does not define, one per type: a plugin declares its own token struct and the application's theme carries an instance of it, so neither has to name the other's type.
#[derive(Default)]
pub struct ThemeExtensions(HashMap<TypeId, Rc<dyn Any>>);

impl ThemeExtensions {
    /// Supplies `value` to every [`use_theme_extension::<K>`](use_theme_extension) under this theme, replacing an earlier value of the same type.
    pub fn insert<K: Default + Clone + 'static>(&mut self, value: K) {
        self.0.insert(TypeId::of::<K>(), Rc::new(value));
    }

    fn get<K: Clone + 'static>(&self) -> Option<K> {
        self.0.get(&TypeId::of::<K>())?.downcast_ref::<K>().cloned()
    }
}

/// One theme behind the three views it is read through: the catalog asks it questions through `ThemeTokens`, `use_theme` hands the application its own type back, and a plugin reads its own tokens out of the extensions. `Rc<dyn Any>` is all the downcast needs, which is why a theme does not implement a trait to supply it.
///
/// The extensions are collected here, once per installed value, so they are replaced exactly when the theme is: a mode switch, a [`ScopedTheme::set`] and a hot reload's re-run of `setup` each install a new `Installed`, and no reader sees one theme's tokens beside another's extensions.
#[derive(Clone)]
pub(crate) struct Installed {
    theme: Rc<dyn Any>,
    tokens: TokenSets,
    extensions: Rc<ThemeExtensions>,
}

impl Installed {
    pub(crate) fn new<T: ThemeTokens + Clone + 'static>(theme: T) -> Self {
        let mut extensions = ThemeExtensions::default();
        theme.register_extensions(&mut extensions);
        let theme = Rc::new(theme);
        Self {
            theme: theme.clone(),
            tokens: TokenSets::new(theme),
            extensions: Rc::new(extensions),
        }
    }
}

/// A theme's tokens as it answers them, and the high-contrast set derived from them once, so a read under high contrast allocates nothing.
#[derive(Clone)]
struct TokenSets {
    standard: Rc<dyn ThemeTokens>,
    high: Rc<dyn ThemeTokens>,
}

impl TokenSets {
    fn new(standard: Rc<dyn ThemeTokens>) -> Self {
        Self {
            high: Rc::new(HighContrast(Rc::clone(&standard))),
            standard,
        }
    }

    /// The set the active surface is shown in, subscribing the caller to its high-contrast preference.
    fn current(&self) -> Rc<dyn ThemeTokens> {
        if preferences_core::use_high_contrast() == Some(true) {
            Rc::clone(&self.high)
        } else {
            Rc::clone(&self.standard)
        }
    }
}

reactive_core::dropless_thread_local! {
    // `reset_runtime` frees the signal's storage.
    static THEME: RwSignal<Option<Installed>> = detached(|| signal(None));
}

/// Installs `theme` as the global default, for both [`use_theme`] and the catalog's token reads, wherever no [`ScopedTheme`] is provided and the surface does not show a mode registered with a theme of its own.
pub fn set_theme<T: ThemeTokens + Clone + 'static>(theme: T) {
    install(Installed::new(theme));
}

pub(crate) fn install(installed: Installed) {
    THEME.with(|s| s.set(Some(installed)));
}

/// The theme that stands where no [`ScopedTheme`] is provided, subscribing the caller to it: the theme of the active surface's own mode where it has one registered with [`register_mode_theme`](crate::register_mode_theme), else the one [`set_theme`] installed.
fn global() -> Option<Installed> {
    crate::mode::surface_mode_theme().or_else(|| THEME.with(|s| s.get()))
}

/// A theme for one subtree, switchable in place: once [provided](Self::provide) to an owner, every read under that owner — including in effects, measures and handlers that re-enter it later — resolves this theme instead of the global one, and [`set`](Self::set) re-runs only the readers that resolved it.
///
/// A scope may also hold no theme of its own and resolve the global one, shadowing any provider above it: see [`follow_global`](Self::follow_global).
#[derive(Clone, Copy)]
pub struct ScopedTheme(RwSignal<Option<Installed>>);

impl ScopedTheme {
    /// A scoped theme belonging to the current owner, which is what frees it.
    pub fn new<T: ThemeTokens + Clone + 'static>(theme: T) -> Self {
        Self(signal(Some(Installed::new(theme))))
    }

    /// A scope that resolves whatever [`set_theme`] installs, as if no provider stood above it, until [`set`](Self::set) gives it a theme of its own. For a subtree that has to stay switchable between the application's theme and another one without being rebuilt. On a surface with a mode of its own, the global theme is that mode's, as it is with no provider at all.
    pub fn follow_global() -> Self {
        Self(signal(None))
    }

    /// A scoped theme holding the theme mode `id` was registered with through [`register_mode_theme`](crate::register_mode_theme), so a subtree shows that mode without it being installed for the application. `None` where `id` was registered without a theme.
    pub fn for_mode(id: &crate::ModeId) -> Option<Self> {
        crate::mode::mode_theme_now(id).map(|installed| Self(signal(Some(installed))))
    }

    /// Swaps the theme, re-running whatever resolved this one.
    pub fn set<T: ThemeTokens + Clone + 'static>(&self, theme: T) {
        self.0.set(Some(Installed::new(theme)));
    }

    /// Drops the scope's own theme, so it resolves the global one again, as [`follow_global`](Self::follow_global) made it.
    pub fn clear(&self) {
        if self.0.peek_with(Option::is_some) {
            self.0.set(None);
        }
    }

    /// Whether the scope resolves the global theme rather than one of its own. Reactive.
    pub fn follows_global(&self) -> bool {
        self.0.with(Option::is_none)
    }

    /// This theme's tokens, read reactively: the high-contrast set derived from them where the active surface is shown with more contrast, as [`use_theme_tokens`] answers.
    pub fn tokens(&self) -> Rc<dyn ThemeTokens> {
        match self.resolved() {
            Some(installed) => installed.tokens.current(),
            None => default_tokens(),
        }
    }

    /// The theme this scope stands for, subscribing the caller to it and, while it follows the global theme, to that.
    fn resolved(&self) -> Option<Installed> {
        match self.0.get() {
            Some(installed) => Some(installed),
            None => global(),
        }
    }

    /// Makes this the theme of everything built under the current owner, shadowing any provided above it.
    pub fn provide(self) {
        reactive_core::provide_context(Provided(self));
    }
}

impl<T: ThemeTokens + Clone + 'static> From<T> for ScopedTheme {
    fn from(theme: T) -> Self {
        Self::new(theme)
    }
}

/// What a scope can be made to show: a theme, or another scope, whose theme it then shows as that changes.
pub trait ThemeSource {
    #[doc(hidden)]
    fn shown(self) -> Shown;
}

/// What a [`ThemeSource`] shows, opaque outside this crate.
#[doc(hidden)]
pub struct Shown(Option<Installed>);

impl<T: ThemeTokens + Clone + 'static> ThemeSource for T {
    fn shown(self) -> Shown {
        Shown(Some(Installed::new(self)))
    }
}

impl ThemeSource for ScopedTheme {
    fn shown(self) -> Shown {
        Shown(self.0.get())
    }
}

/// A scoped theme that shows what `read` yields and follows what it read: the theme `theme:` with a worked-out value provides, re-read when that changes, so switching it re-runs only the readers under it. A scope it yields is followed as that scope changes.
pub fn follow_theme<S: ThemeSource>(read: impl Fn() -> S + 'static) -> ScopedTheme {
    let scoped = ScopedTheme(signal(None));
    reactive_core::effect(move || scoped.0.set(read().shown().0));
    scoped
}

/// A newtype so the key in an owner's context is this crate's alone.
struct Provided(ScopedTheme);

/// The nearest theme provided at or above the current owner, or `None` where only the global one applies.
pub fn nearest_theme() -> Option<ScopedTheme> {
    reactive_core::with_context::<Provided, _>(|provided| provided.0)
}

/// The theme in force here, subscribing the caller to exactly that one.
fn in_force() -> Option<Installed> {
    match nearest_theme() {
        Some(scoped) => scoped.resolved(),
        None => global(),
    }
}

/// A handle to the theme in force, read with `.get()` like any other reactive source.
///
/// `[view]` is where a theme is mostly read, and there a read has to happen inside whatever closure asks for it or it is the theme that was registered when the view was built, forever. A handle makes that the author's own spelling: `$theme.primary` is `theme.get().primary`, the same `$` that reads a signal, so the markup needs no rule of its own for what a theme read is — and the transpiler needs no branch for it.
///
/// Zero-sized and `Copy`, so it moves into any number of closures with nothing to clone.
pub struct Theme<T>(PhantomData<T>);

impl<T> Clone for Theme<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Theme<T> {}

impl<T> Default for Theme<T> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

impl<T: Clone + 'static> Theme<T> {
    /// The theme token set of type `T` in force where this is called, read through [`use_theme`].
    pub fn get(&self) -> T {
        use_theme::<T>()
    }
}

/// The theme in force as the application's own type: the nearest [`ScopedTheme`] above the current owner that holds a `T`, else the theme of the surface's own mode, else the global theme, walking past any of them that holds another type. A provider that [follows the global theme](ScopedTheme::follow_global) holds whatever the global theme holds. Reads reactively, so a switch re-runs the caller; panics if no provider or the global theme holds a `T`.
///
/// The value is the one the application wrote, whatever the contrast preference: the high-contrast set is derived on the [`ThemeTokens`] view ([`use_theme_tokens`]), so an application that reads its own fields and should follow high contrast reads the tokens instead, or picks a variant of its own under `use_high_contrast`.
pub fn use_theme<T: Clone + 'static>() -> T {
    let scoped = reactive_core::find_context::<Provided, _>(|provided| {
        provided.0.resolved()?.theme.downcast_ref::<T>().cloned()
    });
    if let Some(theme) = scoped {
        return theme;
    }
    let held = |installed: &Installed| installed.theme.downcast_ref::<T>().cloned();
    crate::mode::surface_mode_theme()
        .and_then(|installed| held(&installed))
        .or_else(|| THEME.with(|s| s.with(|global| global.as_ref().and_then(held))))
        .unwrap_or_else(|| {
            panic!(
                "use_theme::<{}> found no theme of that type in force; install one with set_theme or a ScopedTheme",
                std::any::type_name::<T>()
            )
        })
}

/// The tokens of the theme in force, read reactively. Never `None`: with no theme registered the answer is the same table nobody overrode, because per-caller fallbacks drifted into a second palette that ignored light/dark mode.
///
/// Where the active surface is shown with more contrast ([`use_high_contrast`](preferences_core::use_high_contrast)), the answer is the high-contrast set derived from the theme: every color drawn as text pushed to 7:1 from `surface` and `surface_alt`, `control_border` to 4.5:1 from those and the row washes over `surface`, `focus_ring` to 4.5:1, `border` to 3:1, the surfaces opaque and the ring half as wide again. A theme answers its other tokens as it would anyway. [`contrast_shortfalls`](crate::contrast_shortfalls) checks both sets.
pub fn use_theme_tokens() -> Rc<dyn ThemeTokens> {
    match in_force() {
        Some(installed) => installed.tokens.current(),
        None => default_tokens(),
    }
}

/// A plugin's own tokens as the theme in force supplies them, else `K::default()`.
///
/// Resolved like [`use_theme_tokens`]: the nearest provided theme, else the global one, and that theme only. A nested theme that supplies no `K` gives `K::default()` rather than an outer theme's `K`, so everything a component reads comes from one theme. Reads reactively, so a mode switch or a provider's [`set`](ScopedTheme::set) re-runs the caller.
pub fn use_theme_extension<K: Default + Clone + 'static>() -> K {
    in_force()
        .and_then(|installed| installed.extensions.get::<K>())
        .unwrap_or_default()
}

struct DefaultTokens;
impl ThemeTokens for DefaultTokens {}

reactive_core::dropless_thread_local! {
    static DEFAULT_TOKENS: released Option<TokenSets> = const { None };
}

fn default_tokens() -> Rc<dyn ThemeTokens> {
    let sets = DEFAULT_TOKENS.with(|tokens| {
        tokens
            .borrow_mut()
            .get_or_insert_with(|| TokenSets::new(Rc::new(DefaultTokens)))
            .clone()
    });
    sets.current()
}

#[cfg(test)]
#[path = "context.test.rs"]
mod tests;
