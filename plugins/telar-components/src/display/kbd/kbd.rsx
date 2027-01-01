[logic]
use crate::layout::framed::framed::{FramedContext, corner_in};
use crate::look::ToneLook;
use crate::shared::{self, shown_chord};
use telar::{ControlSize, KeySequence, Tone, Variant, keyboard_convention, use_membership};

/// The key caps' own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the theme role named beside it, read when a cap paints, so a theme that moves the role still moves every cap it has not given a value of its own.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct KbdTokens {
    /// Corner radius of a cap. `None` is the theme's `radius_item`: a cap sits inside a row or a tooltip.
    #[token(or = shared::radius_item)]
    pub radius: Option<f32>,
    /// Width of a cap's frame. `None` is the theme's `border_width`.
    #[token(or = shared::border_width)]
    pub border_width: Option<f32>,
}

/// The keys of a shortcut, each on its own cap, for hints beside a command.
///
/// A reader hears the shortcut once, as the platform writes it (`Ctrl+K, then S`), as keyboard input: text, never a stop, the caps silent. A document writes it as `<kbd>`. It is the hint a person sees; the control that runs the command says it to a reader itself, through `keyboard_shortcut`, where it can be used.
///
/// Set at the edge of a framed box ([`FramedContext`]), as in a text input's `trailing`, its caps are rounded concentric with the frame.
#[props(former(chord = shortcut))]
pub struct Props {
    /// The keys, written portably as [`KeySequence`] reads it: `"Mod+K"`, `"Alt+Shift+P"`, `"Ctrl++"`, or a sequence of them step after step, `"Mod+K S"`. Its caps are the keys the platform names, `⌘` `K` on a Mac and `Ctrl` `K` elsewhere; the steps of a sequence stand further apart than the keys of one, and it is heard as `Ctrl+K, then S`. They run left to right on a right-to-left page too, `Ctrl` before `K`, as keys are written there.
    #[props(into)]
    pub shortcut: KeySequence,
    /// How large the caps are drawn: their padding, the gap between them and their text, as [`ControlSize`] works them out.
    #[props(default)]
    pub size: ControlSize,
    /// How the keys of a step are put on caps: each on its own, linked by the platform's separator, or joined on one.
    #[props(default)]
    pub caps: KbdCaps,
    /// What the caps' color says. `ink`, the default, is the ink of the place the shortcut sits in, so a cap reads in a menu row, on the page and in a dark tooltip alike; a named tone or a color of the caller's marks a shortcut as more than a hint.
    #[props(into)]
    pub tone: Reactive<Tone> = Reactive::default_to(|| Tone::Ink),
    /// How the caps carry their color.
    pub variant: Variant = Variant::Soft,
    /// Amends the paint of every cap — the shortcut's **principal surface**. See [`telar::amend_surface`] for when a theme token or [`KbdTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

/// How tall a cap stands for text `em` in size: one line of it, and the space above and below it.
fn cap_height(em: f32, size: ControlSize) -> f32 {
    telar::line_box(&telar::TextStyle::new(em, Color::TRANSPARENT)) + shared::gap_xs(size) * 2.0
}

/// How the keys of one step of a shortcut are put on caps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, telar::PreviewArg)]
pub enum KbdCaps {
    /// A cap per key: `[Ctrl] [Shift] [P]`.
    #[default]
    Each,
    /// A cap per key, with what the platform writes between keys standing between the caps: `[Ctrl] + [Shift] + [P]`. A Mac writes nothing there, so its caps stand as [`Each`](Self::Each) sets them.
    Linked,
    /// One cap per step, its keys as the platform writes them, spaced round the separator where it has one: `[Ctrl + Shift + P]`, `[⇧⌘P]`.
    Joined,
}

/// The caps of each step of `sequence`, the way the platform names its keys, each with the separator standing before it, if any.
fn shown_steps(
    sequence: &KeySequence,
    caps: KbdCaps,
) -> Vec<Vec<(Option<&'static str>, String)>> {
    let convention = keyboard_convention();
    let separator = Some(convention.separator()).filter(|separator| !separator.is_empty());
    let spaced = separator.map_or_else(String::new, |separator| format!(" {separator} "));
    sequence
        .steps()
        .map(|chord| match caps {
            KbdCaps::Joined => vec![(None, chord.keys(convention).join(&spaced))],
            KbdCaps::Each => chord
                .keys(convention)
                .into_iter()
                .map(|key| (None, key))
                .collect(),
            KbdCaps::Linked => chord
                .keys(convention)
                .into_iter()
                .enumerate()
                .map(|(at, key)| (separator.filter(|_| at > 0), key))
                .collect(),
        })
        .collect()
}

let size = props.size;
let shortcut = props.shortcut.clone();
let look = ToneLook::shown(props.tone, props.variant);
let caps = props.caps;
let steps = memo({
    let shortcut = shortcut.clone();
    move || {
        shown_steps(&shortcut, caps)
            .into_iter()
            .enumerate()
            .collect::<Vec<_>>()
    }
});

let tokens = memo(KbdTokens::current);
let framed = use_membership::<FramedContext>();
let laid = signal(telar::Rect::default());
if let Some(frame) = &framed {
    frame.stands(move || laid.get().height);
}

[style]
@caption
    font_size: (size.text_scale() * shared::CAPTION_RATIO)em
    text_wrap: nowrap

[view]
row role:keyboardinput a11y_label:(shown_chord(&shortcut)) track_rect:laid
    // The steps of a sequence stand as far apart as two controls do, well clear of the keys inside one.
    row dir:ltr align:center gap:(shared::gap_md(size))
        for (step, keys) in $steps key *step
            row align:center gap:(shared::gap_xs(size))
                for (separator, key) in keys.get()
                    if let Some(separator) = separator
                        text @caption "{separator}"
                    // Never narrower than it is tall, so a one-letter key is a square.
                    row @caption align:center justify:center look:look surface:props.style
                            min_width:(1lh + shared::gap_xs(size) * 2.0) min_height:1lh pad_x:(shared::gap_sm(size)) pad_y:(shared::gap_xs(size))
                            radius:(corner_in(framed.as_ref(), $tokens.radius(), cap_height($text.em, size))) stroke_width:($tokens.border_width())
                        text "{key}"
