[logic]
use crate::core::concept_frame::{ConceptFrameProps, concept_frame};
use crate::core::contents::Section;

/// A section as a page in a scroll of its own, so it keeps its place while another is read: its area and title over the sentence that frames it, then a frame for each concept.
pub struct Props {
    pub section: Section,
}

let section = props.section;
let page = section.page();

[view]
scroll width:100% height:100%
    col width:100% align:center
        col role:main width:100% max_width:960 pad:32 gap:32
            col gap:8
                text "{section.area().title()}" font_size:12 font_weight:600 letter_spacing:0.08em text_case:upper color:$theme.primary
                heading text:(Reactive::of(move || section.title())) level:HeadingLevel::One
                text "{page.intro}" font_size:15 color:$theme.muted max_width:720
            for concept in page.concepts.iter()
                concept_frame concept:concept

[previews "Sandbox/Section page" layout:fullscreen viewport:900x1400]
A section of the guide as a page: its area and title, the sentence that frames it, and its concepts.

[preview "Section page" matrix:(mode:[modern midnight])]
section_page section:Section::Gradients
