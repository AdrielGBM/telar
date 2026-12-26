[logic]
use crate::core::contents::Concept;

/// Sources longer than this many lines open capped, with the rest a press away.
const CAPPED_LINES: usize = 16;
const CAPPED_HEIGHT: f32 = 320.0;

/// One concept: its title and explanation, its live example, and the `.rsx` file that makes it.
pub struct Props {
    pub concept: &'static Concept,
}

let concept = props.concept;
let example = Children::one(concept.build);
let long = concept.source.text.lines().count() > CAPPED_LINES;
let expanded = signal(false);

[view]
card title:(concept.title) heading_level:HeadingLevel::Two description:(concept.about)
    col fill:$theme.background stroke:$theme.border radius:10 pad:20 gap:12
        children example
    if long
        code_view code:(concept.source.text) language:(CodeLanguage::Rsx) spans:(CodeSpan::handles(concept.source.handles)) label:(concept.file) title:(concept.file) max_height:(if $expanded { SizeDimension::Auto } else { SizeDimension::Px(CAPPED_HEIGHT) })
            button slot:"footer" label:(if $expanded { t!("shell.show_less") } else { t!("shell.show_all") }) variant:ghost tone:ink size:small on_press:(move |_| expanded.toggle())
    else
        code_view code:(concept.source.text) language:(CodeLanguage::Rsx) spans:(CodeSpan::handles(concept.source.handles)) label:(concept.file) title:(concept.file)

[previews "Sandbox/Concept frame" layout:padded]
A concept of the guide: its explanation over its live example, then the `.rsx` file that makes it.

[preview "Concept frame" matrix:(mode:[modern midnight])]
concept_frame concept:(&crate::features::layout::pages::FLEX.concepts[0])
