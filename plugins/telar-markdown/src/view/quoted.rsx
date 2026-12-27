[logic]
use crate::document::{Alert, Blocks};
use crate::strings;
use crate::view::blocks::{BlocksProps, blocks};
use crate::view::drawing::{Drawing, MarkdownTokens};
use telar::{ControlSize, Tone, use_theme_tokens};
use telar_components::{Mark, MarkProps, mark, metrics};

/// What somebody else said, beside a bar that tells it from the words around it; or for an alert, what a reader is warned of, under the name and the mark of its kind.
pub(crate) struct Props {
    #[props(into)]
    pub alert: Reactive<Option<Alert>>,
    #[props(into)]
    pub blocks: Reactive<Blocks>,
    pub depth: usize,
    pub drawing: Drawing,
}

fn tone(alert: Option<Alert>) -> Tone {
    match alert {
        None => Tone::Neutral,
        Some(Alert::Note) => Tone::Info,
        Some(Alert::Tip) => Tone::Success,
        Some(Alert::Important) => Tone::Accent,
        Some(Alert::Warning) => Tone::Warning,
        Some(Alert::Caution) => Tone::Danger,
    }
}

fn mark_of(alert: Alert) -> Mark {
    match alert {
        Alert::Note | Alert::Important => Mark::Info,
        Alert::Tip => Mark::Success,
        Alert::Warning => Mark::Warning,
        Alert::Caution => Mark::Danger,
    }
}

/// What a quote is called, by the alert it is.
pub(crate) fn name(alert: Option<Alert>) -> String {
    strings::text(match alert {
        None => strings::QUOTE,
        Some(Alert::Note) => strings::NOTE,
        Some(Alert::Tip) => strings::TIP,
        Some(Alert::Important) => strings::IMPORTANT,
        Some(Alert::Warning) => strings::WARNING,
        Some(Alert::Caution) => strings::CAUTION,
    })
}

let tokens = memo(MarkdownTokens::current);
let alert = props.alert.clone();
let drawing = props.drawing.clone();
let depth = props.depth;
let inner = props.blocks.clone();

[view]
row role:namedgroup a11y_label:(name($alert)) copied_as:(CopiedAs::Quote) align:stretch min_width:0 gap:$tokens.quote_pad()
    box width:$tokens.quote_bar() shrink:0 radius:full
            fill:(match $alert { None => $theme.border, alert => tone(alert).color($theme.ink) })
    col grow:1 shrink:1 min_width:0 align:stretch gap:$tokens.item_gap()
        if let Some(kind) = $alert
            row align:center gap:(metrics::gap_sm(ControlSize::Regular)) a11y:hidden selectable:false
                    color:(metrics::readable_on(tone(Some($kind)).color($theme.ink), $theme.surface))
                mark name:(mark_of($kind))
                text "{name(Some($kind))}" font_weight:$theme.font_weight_strong
        blocks blocks:$inner depth:depth drawing:(drawing.clone())
