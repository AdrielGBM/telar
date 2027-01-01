//! What every catalog component is drawn from: the theme's roles read for the thing being drawn, scaled by the [`ControlSize`] the component is drawn at, plus the scaffolds several components share.
//!
//! **The rule.** A component takes every length, corner, border, wash and weight from a function here (or from its own `XTokens`, which default to one of these), never from a literal or from a primitive token scaled by a factor of its own. Two components that draw the same kind of thing then cannot disagree, and a theme or a size moves them together. The subset an application needs to draw controls of its own that sit beside the catalog's is public as [`crate::metrics`].

telar::rsx_modules!();

pub(crate) mod activation;
pub(crate) mod claims;
pub(crate) mod collection;
pub(crate) mod command_groups;
pub(crate) mod copy;
pub(crate) mod declared_rows;
pub(crate) mod declaring;
pub(crate) mod disclosure_chevron;
pub(crate) mod dropdown;
pub(crate) mod edit;
pub(crate) mod field_member;
pub(crate) mod files;
pub(crate) mod fuzzy;
pub(crate) mod hover;
mod intent;
pub(crate) mod letters;
pub(crate) mod limits;
mod marks;
pub(crate) mod motion;
pub(crate) mod openings;
pub(crate) mod popup;
pub(crate) mod resize;
pub(crate) mod row_cells;
pub(crate) mod rows;
pub(crate) mod scrim;
pub(crate) mod search;
pub(crate) mod selection;
pub(crate) mod sheet;
pub(crate) mod trigger;
pub(crate) mod type_ahead;
pub(crate) mod work_status;

use std::rc::Rc;
use telar::focus::{self, FocusId};
use telar::{
    AlignItems, AnyCommand, BODY_TEXT_CONTRAST, Binding, BorderRadius, BoxText, Color, Container,
    Handler, IconName, KeySequence, LayoutError, LayoutItem, LayoutStyle, NON_TEXT_CONTRAST,
    NodeId, Reactive, Rect, RwSignal, TextStyle, Tone, box_item, effect, layout_grid, memo,
    on_cleanup, use_surface_width, use_theme_tokens,
};

pub(crate) use intent::Intent;
pub use marks::{Mark, MarkBeside, MarkTokens, drawn_mark};
pub use telar::MIN_TARGET;

use telar::ControlSize;

/// Alt held alone: what a combobox opens its list with on Down and shuts it with on Up.
pub(crate) const ALT: telar::ModifiersState = telar::ModifiersState {
    is_shift: false,
    is_ctrl: false,
    is_alt: true,
    is_meta: false,
};

/// Whether `key` held with `modifiers` is a key a list or a menu walks with (an arrow, Home, End, Page Up or Page Down) made a chord by Ctrl, Alt or Meta, which the list leaves to the host and the app's shortcuts rather than walk on as the bare key: Alt with an arrow goes back through a browser's history.
pub(crate) fn walk_chord(key: &telar::Key, modifiers: telar::ModifiersState) -> bool {
    use telar::NamedKey as N;
    !modifiers.is_plain()
        && matches!(
            key,
            telar::Key::Named(
                N::ArrowUp
                    | N::ArrowDown
                    | N::ArrowLeft
                    | N::ArrowRight
                    | N::Home
                    | N::End
                    | N::PageUp
                    | N::PageDown
            )
        )
}

/// `bound`, running `heard`, where there is one, with the whole value after each write made through it: what the component writes as the person changes it, and not what the application writes to what it bound.
pub(crate) fn heard<T: Clone + 'static>(
    bound: Binding<T>,
    heard: Option<Handler<fn(T)>>,
) -> Binding<T> {
    match heard {
        Some(heard) => bound.on_set(move |value| heard.run(value)),
        None => bound,
    }
}

/// Whether `said` can ever hold something to say: anything but a constant `None`, so a part drawn only for it is built while a reading of it may say something later.
pub(crate) fn may_say<T: Clone + 'static>(said: &Reactive<Option<T>>) -> bool {
    !matches!(said.constant_value(), Some(None))
}

/// The keys a control that runs `command` shows, followed as a person gives it others; never any for a control that runs none.
pub(crate) fn shown_keys(command: Option<&AnyCommand>) -> Reactive<Option<KeySequence>> {
    command.cloned().map_or_else(Reactive::default, |command| {
        Reactive::of(move || command.shown_keys())
    })
}

/// What a reader hears a link named: its `label`, followed by a note that it leaves the application when `leaves`.
pub fn link_name(label: String, leaves: bool) -> String {
    match leaves {
        true => crate::strings::text_with(crate::strings::EXTERNAL_LINK, &[("label", &label)]),
        false => label,
    }
}

/// The words [`link_name`] adds to a link's name where it leaves the application, alone, for a link named by the words it holds rather than by a `label`, after which they are read.
pub(crate) fn external_link_mark() -> String {
    link_name(String::new(), true).trim().to_owned()
}

/// The ink the document starts in — the root of the cascade, not the text at any particular node.
///
/// Only for choosing *between* candidate inks, where what is wanted is one of the theme's two extremes rather than the color in force somewhere. To paint text, take what was inherited: this reads past the cascade, and a component that writes it puts the theme's ink into a region that had declared its own.
fn base_ink() -> Color {
    telar::Inherited::initial().text.color.solid_color()
}
/// Readable ink for a label sitting on `fill`: the theme's `on_primary` wherever it reads on `fill` at 4.5:1, since that is the ink the theme chose for its filled controls, else the document's own ink where that reads better. A mid-tone fill neither of them reads on at 4.5:1 takes black or white instead, whichever reads better.
///
/// A hard-coded white was right only while a filled control was assumed to carry a saturated accent. A neutral palette — a theme built on grays, say — makes `primary` a near-white in dark mode, and the label disappeared into its own button. Reading both ends of the theme and picking by contrast ratio keeps a caller free to pass any color at all.
pub fn ink_on(fill: Color) -> Color {
    let on_primary = use_theme_tokens().on_primary();
    if fill.contrast_ratio(on_primary) >= BODY_TEXT_CONTRAST {
        return on_primary;
    }
    let ink = fill.most_readable(&[on_primary, base_ink()]);
    if fill.contrast_ratio(ink) >= BODY_TEXT_CONTRAST {
        ink
    } else {
        fill.most_readable(&[ink, Color::BLACK, Color::WHITE])
    }
}

/// `color` taken toward the ink that reads on `background` just far enough to read on it at 4.5:1, so a label keeps its hue where it can: the text of a soft button, a soft or outline tag.
pub fn readable_on(color: Color, background: Color) -> Color {
    readable_at(color, background, BODY_TEXT_CONTRAST)
}

/// `color` taken toward the ink that reads best on `background` just far enough to stand `ratio` from it.
pub(crate) fn readable_at(color: Color, background: Color, ratio: f32) -> Color {
    let ink = ink_on(background);
    let ink = match background.contrast_ratio(ink) >= ratio {
        true => ink,
        false => background.most_readable(&[ink, Color::BLACK, Color::WHITE]),
    };
    (0..=READABLE_STEPS)
        .map(|step| color.mix(ink, step as f32 / READABLE_STEPS as f32))
        .find(|candidate| background.contrast_ratio(*candidate) >= ratio)
        .unwrap_or(ink)
}

/// What text owes its ground: 4.5:1, or 7:1 where the person asked for more contrast.
pub(crate) fn text_contrast() -> f32 {
    match telar::use_high_contrast() {
        Some(true) => telar::ENHANCED_TEXT_CONTRAST,
        _ => BODY_TEXT_CONTRAST,
    }
}
pub(crate) const READABLE_STEPS: u8 = 10;

/// What a knob, a thumb or the ring round one is drawn in over `fill`: the theme's `thumb` wherever it stands out from `fill`, else the ink that reads on `fill`, so a light primary or a light track never swallows the knob. A toggle's knob, a slider's thumb, a handle and a color picker's thumbs all take it.
pub fn thumb_on(fill: Color) -> Color {
    let thumb = use_theme_tokens().thumb();
    if fill.contrast_ratio(thumb) >= NON_TEXT_CONTRAST {
        thumb
    } else {
        ink_on(fill)
    }
}

/// The panel surface a floating thing sits on.
pub(crate) fn surface() -> Color {
    use_theme_tokens().surface()
}
/// The quiet surface behind a key cap, a code block or a field.
pub(crate) fn surface_alt() -> Color {
    use_theme_tokens().surface_alt()
}
/// The decorative hairline: a divider, a panel's or a popup's edge.
pub(crate) fn border() -> Color {
    use_theme_tokens().border()
}
/// The boundary that tells a control from what it sits on: a field's frame, an unchecked box, an off switch.
pub(crate) fn control_border() -> Color {
    use_theme_tokens().control_border()
}
pub(crate) fn accent() -> Color {
    use_theme_tokens().primary()
}
/// Secondary text: captions, placeholders, and the rail a slider runs along.
pub(crate) fn muted() -> Color {
    use_theme_tokens().muted()
}
/// The ink of text on the theme's surfaces, which stands out against any of them: what a handle being pulled is drawn in.
pub(crate) fn ink() -> Color {
    use_theme_tokens().ink()
}
/// The scrim laid over the page behind a dialog, a drawer or the command menu.
pub(crate) fn overlay() -> Color {
    use_theme_tokens().overlay()
}

/// Corner of a control a pointer presses or types into: a button, a field, a trigger, a tab, an icon button, a number input. Not scaled by a [`ControlSize`]: a smaller control is smaller, not flatter.
pub fn radius_control() -> f32 {
    use_theme_tokens().radius_control()
}
/// Corner of a panel floating over the page: a popup, a menu, a tooltip, a toast, a code block.
pub fn radius_surface() -> f32 {
    use_theme_tokens().radius_surface()
}
/// Corner of a dialog, the command menu, a drawer.
pub fn radius_dialog() -> f32 {
    use_theme_tokens().radius_dialog()
}
/// Corner of a row, option or item inside a surface.
pub fn radius_item() -> f32 {
    use_theme_tokens().radius_item()
}
/// Fully rounded ends for a box `short_side` across: a radio, a toggle's track, a slider's thumb.
pub fn pill_radius(short_side: f32) -> f32 {
    short_side / 2.0
}
/// [`pill_radius`] for the box a style closure is handed, so the shape follows the box whatever it is laid out at.
pub fn pill(rect: Rect) -> BorderRadius {
    BorderRadius::all(pill_radius(rect.width.min(rect.height)))
}
/// The corner a component's surface laid out in `rect` paints: `corner` as a caller's `style` amends it, a pill's included.
pub(crate) fn painted_corner(
    corner: f32,
    rect: Rect,
    style: &Option<telar::Handler<fn(telar::RectStyle, telar::Rect) -> telar::RectStyle>>,
) -> f32 {
    telar::amend_surface(
        telar::RectStyle::default().with_radius(BorderRadius::all(corner)),
        rect,
        style,
    )
    .radius
    .top_left
}

/// Width of a hairline: a field's frame, a divider, a panel's edge.
pub fn border_width() -> f32 {
    use_theme_tokens().border_width()
}
/// Width of a frame that is the control's shape rather than a hairline: an outline button, a checkbox's box.
pub fn border_width_strong() -> f32 {
    use_theme_tokens().border_width_strong()
}
/// The theme's focus ring, for the cursor a list or a tree draws with [`StyledContainer::keyboard_cursor`](telar::StyledContainer::keyboard_cursor) on the row the arrows reached. A focusable box, and a control a cursor rests on, wears the same ring by itself.
pub fn focus_ring() -> telar::FocusRing {
    telar::focus_ring()
}
/// The focus ring's thickness, for a cursor drawn as a line rather than a frame: where a dragged item will land.
pub(crate) fn focus_ring_width() -> f32 {
    use_theme_tokens().focus_ring_width()
}

/// The wash a pointer resting on a control or a row lays over it.
pub fn hover_wash() -> Color {
    use_theme_tokens().highlight_low()
}
/// The wash of the selected row, or of a control held open.
pub fn held_wash() -> Color {
    use_theme_tokens().highlight_med()
}
/// The wash of a control while it is pressed.
pub fn pressed_wash() -> Color {
    use_theme_tokens().highlight_high()
}

/// How strongly a part is washed: under a resting pointer, selected or held open, and while pressed.
#[derive(Clone, Copy)]
pub(crate) enum Wash {
    Hover,
    Held,
    Pressed,
}

impl Wash {
    /// The theme's own wash, which is neutral and may be a solid color of its palette.
    pub(crate) fn color(self) -> Color {
        match self {
            Self::Hover => hover_wash(),
            Self::Held => held_wash(),
            Self::Pressed => pressed_wash(),
        }
    }

    /// `color` washed this strongly: as translucent as the theme's wash, and never stronger than a tint is, so what is written over it still reads where the theme's washes are solid.
    pub(crate) fn tint(self, color: Color) -> Color {
        let most = match self {
            Self::Hover => 0.10,
            Self::Held => 0.18,
            Self::Pressed => 0.28,
        };
        color.with_alpha(color.a * self.color().a.min(most))
    }
}
/// How much a filled surface darkens while a pointer rests on it, and while it is pressed. A fill cannot take a wash over itself, since a box has one fill, so the step is a darkening shared by every filled control.
const FILL_HOVER_STEP: f32 = 0.15;
const FILL_PRESS_STEP: f32 = 0.25;
/// `fill` as a filled control shows it while a pointer rests on it.
pub fn hovered_fill(fill: Color) -> Color {
    fill.darken(FILL_HOVER_STEP)
}
/// `fill` as a filled control shows it while it is pressed.
pub fn pressed_fill(fill: Color) -> Color {
    fill.darken(FILL_PRESS_STEP)
}

/// [`hovered_fill`] for a fill whose label ink was chosen to read on it at rest: stepped away from the ink rather than always darker, so a dark label on a light fill keeps its contrast under the pointer.
pub(crate) fn hovered_fill_under(fill: Color, ink: Color) -> Color {
    away_from(fill, ink, FILL_HOVER_STEP)
}
/// [`pressed_fill`] for a fill whose label ink was chosen to read on it at rest, as [`hovered_fill_under`] is.
pub(crate) fn pressed_fill_under(fill: Color, ink: Color) -> Color {
    away_from(fill, ink, FILL_PRESS_STEP)
}
fn away_from(fill: Color, ink: Color, step: f32) -> Color {
    match ink.relative_luminance() < fill.relative_luminance() {
        true => fill.mix(Color::WHITE, step),
        false => fill.darken(step),
    }
}

/// Weight of text that stands out from the body around it: a title, a heading, a matched run.
pub fn strong_weight() -> u16 {
    use_theme_tokens().font_weight_strong()
}

/// Whether the surface is narrower than the theme's `breakpoint_narrow`, read reactively: what every component that stands another way on a phone asks.
pub(crate) fn surface_is_narrow() -> bool {
    use_surface_width() < use_theme_tokens().breakpoint_narrow()
}

/// Base spacing unit from the theme at `size`, which is the whole of how a component gets smaller or larger: the unit underneath its proportions moves.
pub fn spacing(size: ControlSize) -> f32 {
    use_theme_tokens().spacing() * size.scale()
}
/// The smallest step: between a glyph and the mark beside it.
pub fn gap_xs(size: ControlSize) -> f32 {
    gap_sm(size) / 2.0
}
/// The small step: between the parts of one control, from the theme at `size`.
pub fn gap_sm(size: ControlSize) -> f32 {
    use_theme_tokens().spacing_sm() * size.scale()
}
/// The medium step: between controls, from the theme at `size`.
pub fn gap_md(size: ControlSize) -> f32 {
    use_theme_tokens().spacing_md() * size.scale()
}
/// The large step: around a group, from the theme at `size`.
pub fn gap_lg(size: ControlSize) -> f32 {
    use_theme_tokens().spacing_lg() * size.scale()
}
/// The extra large step: between sections, from the theme at `size`.
pub fn gap_xl(size: ControlSize) -> f32 {
    use_theme_tokens().spacing_xl() * size.scale()
}

pub use telar::{control_height, control_width};
/// The space between a single-line control's edge and its label or value.
pub fn control_pad_x(size: ControlSize) -> f32 {
    gap_lg(size)
}
/// How a single-line control lays out what it shows, from [`face`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Face {
    pub pad_x: f32,
    pub min_width: f32,
    pub font_scale: f32,
}
/// How a control of `size` lays out its face: an icon fills a square [`control_width`] across at the icon's own size, and words sit `words_pad_x` from its edges at the size's text scale, either centered in the control's height.
pub(crate) fn face(size: ControlSize, icon: bool, words_pad_x: f32) -> Face {
    match icon {
        true => Face {
            pad_x: icon_pad(size),
            min_width: control_width(size),
            font_scale: 1.0,
        },
        false => Face {
            pad_x: words_pad_x,
            min_width: 0.0,
            font_scale: size.text_scale(),
        },
    }
}
/// The padding around an icon that is the whole face of a control, so every such control of one size is the same square, [`control_width`] across.
pub fn icon_pad(size: ControlSize) -> f32 {
    spacing(size)
}
/// The theme's standalone icon size at `size`.
pub fn icon_size(size: ControlSize) -> f32 {
    use_theme_tokens().icon_size() * size.scale()
}
/// How far from its start a control that shows its words after an icon keeps the icon, so it stands where it would in a square control holding it alone.
pub(crate) fn beside_lone_icon(size: ControlSize) -> f32 {
    (control_width(size) - icon_size(size)) / 2.0
}
/// The side of a box that centers `content` with at least `margin` round it: the margin rounded up to whole pixels, since layout puts every edge on a whole pixel and a box an odd number of pixels wider than what it centers holds it half a pixel to one side.
pub(crate) fn side_around(content: f32, margin: f32) -> f32 {
    content + 2.0 * margin.ceil()
}
/// The least height of a control drawn smaller than the rest, a chip or a dot, in a set of `size`: [`MIN_TARGET`], or a control's own where the surface draws one shorter.
pub(crate) fn least_height(size: ControlSize) -> f32 {
    MIN_TARGET.min(control_height(size))
}
/// How tall a control of `size` draws a mark `side` tall at its end, a switch's track or a checkbox's box: as it is, but no taller than the control where a surface of whole cells would round it to more rows than that.
pub(crate) fn mark_height(side: f32, size: ControlSize) -> f32 {
    match layout_grid().is_unit() {
        true => side,
        false => side.min(control_height(size)),
    }
}
/// The height of a row in a list, a menu or a tree: a control's height and the step that separates one row's wash from the next, in whole pixels like [`control_height`] so every list's rows snap to the same edges. A surface of whole cells has no row to spare for that step, so rows stand against each other there, each a control's height.
pub fn row_height(size: ControlSize) -> f32 {
    (control_height(size) + layout_grid().snap_space_y(gap_sm(size))).round()
}
/// The padding between a floating panel's edge and the rows inside it.
pub fn panel_pad(size: ControlSize) -> f32 {
    gap_sm(size)
}
/// The space between a panel that drops from a control and the control: a menu's list under its button, a select's options under its field.
pub fn popup_offset(size: ControlSize) -> f32 {
    gap_md(size)
}

/// How large a heading of `level` is drawn, as a share of the text around it, as the theme's [`HeadingTokens`](crate::HeadingTokens) say: the outline's steps, which a `heading` takes and a title that is no heading, such as a group's legend, borrows. Reactive.
pub fn heading_scale(level: telar::HeadingLevel) -> f32 {
    let tokens = crate::HeadingTokens::current();
    match level {
        telar::HeadingLevel::One => tokens.one(),
        telar::HeadingLevel::Two => tokens.two(),
        telar::HeadingLevel::Three => tokens.three(),
        telar::HeadingLevel::Four => tokens.four(),
        telar::HeadingLevel::Five => tokens.five(),
        telar::HeadingLevel::Six => tokens.six(),
    }
}

/// Space a scroll as tall as what it holds keeps inside itself above and below it, over a margin that takes it back so nothing around it moves: the underline of a last line may be drawn past the line's box, where the scroll would cut it.
pub(crate) const LINE_ROOM: f32 = 2.0;

/// [`LINE_ROOM`] in a scroll on a panel padded by `pad`, never more than that, so what is scrolled stays inside the panel.
pub(crate) fn line_room(pad: f32) -> f32 {
    LINE_ROOM.min(pad)
}

/// A caption's share of the text it labels.
pub(crate) const CAPTION_RATIO: f32 = 0.85;
/// What is left of a line's ink once it is only supporting the line above it: the least that still reads at 4.5:1 on the tinted rows and key caps the catalog paints behind such a line.
pub(crate) const QUIET_ALPHA: f32 = 0.7;

/// The text a control of `size` draws: whatever the tree above it says, at this control's own ratio to the body size around it.
///
/// The ratio is how a component says "a caption" or "a close mark" — a proportion of the text beside it rather than a number of its own, so a field's label and a plain label next to it cannot be two sizes.
pub fn control_text(size: ControlSize, inherited: TextStyle, ratio: f32) -> TextStyle {
    let font_size = inherited.font_size * size.text_scale() * ratio;
    inherited.with_font_size(font_size)
}

/// `ems` of the document's text at `size`: the default width of every catalog box that is not sized by what it holds — a field, a slider, a trigger and its list, a tooltip, a dialog, a notice — so each keeps as many characters to a line whatever size its theme sets the text at. In whole pixels, the edge layout snaps it to.
pub fn measure(size: ControlSize, ems: f32) -> f32 {
    (telar::Inherited::initial().text.font_size * size.text_scale() * ems).round()
}

/// A width a component's tokens may name: `token` at the regular size, scaled with the text to `size` and in whole pixels, else [`measure`]`(size, ems)`.
pub(crate) fn width_or_measure(size: ControlSize, token: Option<f32>, ems: f32) -> f32 {
    token.map_or_else(
        || measure(size, ems),
        |width| (width * size.text_scale()).round(),
    )
}

/// `style` for the box of a control that is the item its call places: `width` wide where what holds it leaves the room, never wider than what holds it, and free to shrink below `width` in a row too narrow for it. A box inside it sets no width and takes the width of the box around it, so the call's own `width:` or `grow:` sizes the whole control.
pub(crate) fn preferred_width(style: LayoutStyle, width: f32) -> LayoutStyle {
    style
        .width(width)
        .max_width(telar::SizeDimension::Percent(1.0))
        .min_width(0.0)
}

/// [`control_text`] in a fainter shade of the ink around it: a hint, a group heading, an inactive tab.
///
/// Fades what the tree above declared instead of naming `ink()`, because `ink()` is the very value the cascade seeds itself with — writing it can only repeat the root or overrule a region that said otherwise. Fading also keeps a color that arrived already soft from being pushed back up to [`QUIET_ALPHA`].
pub(crate) fn quiet(size: ControlSize, inherited: TextStyle, ratio: f32) -> TextStyle {
    let text = control_text(size, inherited, ratio);
    let ink = text.color.faded(QUIET_ALPHA);
    text.with_color(ink)
}

/// `min` and `max`, or the error `component` is built with when the first lies past the second or either is not a number.
pub(crate) fn ordered(component: &str, min: f32, max: f32) -> Result<(f32, f32), LayoutError> {
    match min <= max {
        true => Ok((min, max)),
        false => Err(LayoutError::Engine(format!(
            "{component}: its `min` of {min} lies past its `max` of {max}"
        ))),
    }
}

/// `step`, or the error `component` is built with when it would not move a value forward.
pub(crate) fn positive_step(component: &str, step: f32) -> Result<f32, LayoutError> {
    match step > 0.0 {
        true => Ok(step),
        false => Err(LayoutError::Engine(format!(
            "{component}: a step of {step} moves nothing forward"
        ))),
    }
}

/// Whether a [`captioned`](crate::captioned) draws `label` above its control, decided once, when the control is built: the caption's column is then the item the control's call places.
pub(crate) fn is_captioned(label: &Reactive<String>) -> bool {
    !label.get().is_empty()
}

/// How many decimals `value` is written with, at most what an `f32` holds.
fn decimals(value: f32) -> i32 {
    let written = format!("{value}");
    written
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.len() as i32)
        .min(7)
}

/// `value` rounded to as many decimals as `base` and `step` are written with, so a step of 0.1 from 0.2 lands on 0.3 rather than a hair beside it.
pub(crate) fn landed(value: f32, base: f32, step: f32) -> f32 {
    let scale = 10f64.powi(decimals(base).max(decimals(step)));
    ((f64::from(value) * scale).round() / scale) as f32
}

/// `value` with up to three decimals, or as many as its `step` is written with where that is more, and no trailing zeros, its decimals after the language's separator: the catalog's `decimal_separator`, which an application's catalog sets for a language as `telar_components.decimal_separator`. How a number input and a slider write a number their caller gave no `format` for.
pub(crate) fn plain_number(value: f32, step: f32) -> String {
    let text = format!("{value:.*}", decimals(step).max(3) as usize);
    let text = text.trim_end_matches('0').trim_end_matches('.');
    match text {
        "-0" => "0".to_string(),
        other => other.replacen(
            '.',
            &crate::strings::text(crate::strings::DECIMAL_SEPARATOR),
            1,
        ),
    }
}

/// What follows the drawn name of a control that must be filled in, and the legend of a group in which a choice must be made.
pub(crate) const REQUIRED_MARK: &str = "*";

/// The theme's error color taken toward the ink only as far as it must go to read at 4.5:1 on the surface: what a message saying something is wrong, and the frame and mark around what it is about, are drawn in.
pub(crate) fn error_ink() -> Color {
    readable_on(use_theme_tokens().error(), surface())
}

/// What [`mark`] draws.
#[derive(telar::Props)]
pub struct MarkProps {
    /// Which of the catalog's marks it draws, redrawn in place when what it reads changes: maximize's square, two offset squares once the window is maximized.
    #[props(into)]
    pub name: Reactive<Mark>,
    /// How large it is drawn: an icon of this size, as [`ControlSize`] works it out.
    #[props(default)]
    pub size: ControlSize,
    /// Which words it stands beside: a control's own (the default), or a caption's, at whose smaller share of the icon size it is then drawn, as a tag's caret is.
    #[props(default)]
    pub beside: MarkBeside,
}

/// One of the catalog's marks as a component, at its `size`, in the ink of the text around it: the magnifying glass a text input for a query takes as its `leading`, a chevron, a check. Drawn as what the theme maps the mark to where [`MarkTokens`] says so.
pub fn mark(props: MarkProps) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let MarkProps { name, size, beside } = props;
    drawn_mark(size, beside, move || name.get(), |text| text.color)
}

/// What [`fitted_mark`] draws.
#[derive(telar::Props)]
pub(crate) struct FittedMarkProps {
    /// Which of the catalog's marks it draws, redrawn in place when what it reads changes, its box standing empty while it reads `None`.
    #[props(into)]
    pub name: Reactive<Option<Mark>>,
}

/// One of the catalog's marks filling the box the call lays it out in, in the ink of the text around it: a check inset in a checkbox by the control's own step rather than drawn as large as an icon, as [`mark`] is.
pub(crate) fn fitted_mark(props: FittedMarkProps) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let FittedMarkProps { name } = props;
    marks::filling_mark(move || name.get(), |text| text.color)
}

/// What a control shows in place of its words: an icon named `set:name`, one of the catalog's own marks, drawn as the theme maps it ([`MarkTokens`]), or content of the caller's. Converts from an [`IconName`] and from anything one is written as (`"lucide:search"`), and from a [`Mark`] (`Mark::Close`); content is [`IconContent::drawn`].
#[derive(Clone)]
pub enum IconContent {
    /// An icon from a set, drawn as the `icon` tag of `telar-icons` draws it.
    Icon(IconName),
    /// One of the catalog's marks, drawn as the theme maps it.
    Mark(Mark),
    /// One of the catalog's marks, whichever this reads, redrawn in place as it changes.
    Changing(Rc<dyn Fn() -> Mark>),
    /// What the caller builds, centered in the square an icon stands in with no padding of its own, so its size says how far it stands from the control's edge: a disc of a color a swatch offers, a preview of a style.
    Drawn(telar::Children),
}

impl IconContent {
    /// The mark `shape` reads, redrawn in place as it changes: play while something is paused and pause while it plays.
    pub fn changing(shape: impl Fn() -> Mark + 'static) -> Self {
        Self::Changing(Rc::new(shape))
    }

    /// `content`, built where the picture stands, centered there.
    pub fn drawn(content: telar::Children) -> Self {
        Self::Drawn(content)
    }
}

impl<T: Into<IconName>> From<T> for IconContent {
    fn from(icon: T) -> Self {
        Self::Icon(icon.into())
    }
}

impl From<Mark> for IconContent {
    fn from(mark: Mark) -> Self {
        Self::Mark(mark)
    }
}

/// How large an [`icon_content`] is drawn.
#[derive(Clone)]
pub(crate) enum IconContentSize {
    /// As a control of this size draws one, at the theme's icon size for it.
    Control(ControlSize),
    /// In a square this many px across, for a control drawn at a size no [`ControlSize`] names.
    Side(Reactive<f32>),
    /// As an icon set in running text, whose size in px this reads: the theme's icon size where the text is the body's, and as much larger or smaller as the text is.
    InText(Reactive<f32>),
}

impl IconContentSize {
    /// The side of the square the picture stands in.
    fn side(&self) -> f32 {
        match self {
            Self::Control(size) => icon_size(*size),
            Self::Side(side) => side.get(),
            Self::InText(em) => icon_size(ControlSize::Regular) * em.get() / BoxText::initial().em,
        }
    }
}

impl Default for IconContentSize {
    fn default() -> Self {
        Self::Control(ControlSize::default())
    }
}

impl From<ControlSize> for IconContentSize {
    fn from(size: ControlSize) -> Self {
        Self::Control(size)
    }
}

/// What [`icon_content`] draws.
#[derive(telar::Props)]
pub(crate) struct IconContentProps {
    #[props(into)]
    pub icon: IconContent,
    #[props(into, default)]
    pub size: IconContentSize,
}

/// A picture as a control of `size` draws one, at the theme's icon size, or as an icon in running text draws one, at the text's size, in the ink of the text around it: what a button or a tab shows in place of its words. Hidden from readers: the control it sits in has the name.
pub(crate) fn icon_content(props: IconContentProps) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let IconContentProps { icon, size } = props;
    match icon {
        IconContent::Icon(icon) => drawn(icon, size),
        IconContent::Mark(shape) => {
            marks::mark_at(move || size.side(), move || Some(shape), |text| text.color)
        }
        IconContent::Changing(shape) => marks::mark_at(
            move || size.side(),
            move || Some(shape()),
            |text| text.color,
        ),
        IconContent::Drawn(content) => centered(content),
    }
}

fn centered(content: telar::Children) -> Result<Box<dyn LayoutItem>, LayoutError> {
    use telar::{Accessible, JustifyContent};

    let place = Container::new(
        LayoutStyle::row()
            .align(AlignItems::CENTER)
            .justify(JustifyContent::CENTER)
            .shrink(0.0),
        content.build()?,
    )?
    .a11y_hidden();
    Ok(box_item(place))
}

fn drawn(icon: IconName, size: IconContentSize) -> Result<Box<dyn LayoutItem>, LayoutError> {
    use telar_icons::{IconProps, icon as draw};

    draw(
        IconProps::props()
            .name(icon)
            .icon_size(Reactive::of(move || size.side()))
            .build(),
    )
}

/// The state a control is bound to when `selected` or `on_toggle` makes it a toggle: the caller's `selected`, or a state of its own that starts off. `None` while neither is given, for a control that does not toggle.
pub(crate) fn toggle_state(
    selected: &Option<Binding<bool>>,
    on_toggle: &Option<Handler<fn(bool)>>,
) -> Option<Binding<bool>> {
    (selected.is_some() || on_toggle.is_some())
        .then(|| (*selected).unwrap_or_else(|| telar::signal(false).into()))
}

/// What a press on a toggle does: flips `selected` and hands the new state to `on_toggle`.
pub(crate) fn flip(selected: &Binding<bool>, on_toggle: Option<&Handler<fn(bool)>>) {
    let next = !selected.get();
    selected.set(next);
    if let Some(on_toggle) = on_toggle {
        on_toggle.run(next);
    }
}

/// Whether `command` can run now from the box `from`, read reactively: not while nothing that could answer it there binds it.
pub(crate) fn can_run(command: &AnyCommand, from: Option<NodeId>) -> bool {
    telar::use_command(command, from).is_some_and(|found| found.use_enabled())
}

/// Whether the command of the control `held` names cannot run now, which disables the control; never for one that runs none.
pub(crate) fn cannot_run(
    command: Option<&AnyCommand>,
    held: RwSignal<Option<FocusId>>,
) -> Reactive<bool> {
    let Some(command) = command.cloned() else {
        return Reactive::default();
    };
    let stuck = memo(move || !can_run(&command, held.get().and_then(focus::use_node_of)));
    Reactive::of(move || stuck.get())
}

/// Says that the controls in the box `bar` holds act on what held the keyboard before them, while it is built: a toolbar's, a bar of menus'.
pub(crate) fn acts_on_what_was_focused(bar: RwSignal<Option<NodeId>>) {
    effect(move || {
        if let Some(bar) = bar.get() {
            focus::mark_aside(bar, focus::Aside::Bar);
            on_cleanup(move || focus::unmark_aside(bar));
        }
    });
}

/// `sequence` the way the platform writes it, `⇧⌘Z` on a Mac and `Ctrl+Shift+Z` elsewhere, step after step (`Ctrl+K, then S`): what a hint shows and a reader hears.
pub(crate) fn shown_chord(sequence: &KeySequence) -> String {
    let convention = telar::keyboard_convention();
    sequence
        .steps()
        .map(|step| step.text(convention))
        .reduce(|first, next| {
            crate::strings::text_with(crate::strings::THEN, &[("first", &first), ("next", &next)])
        })
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "shared.test.rs"]
mod tests;

/// The color a field's caret and selection are drawn in for its `tone`, or `None` for one without, which takes the text's own caret and the theme's `selection` band.
pub(crate) fn toned(tone: Option<&Reactive<Tone>>) -> Option<Color> {
    tone.map(|tone| tone.get().color(use_theme_tokens().ink()))
}
