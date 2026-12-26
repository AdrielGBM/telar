[logic]
use crate::core::contents::Section;

let sections: Vec<Section> = Section::all().collect();
let count = sections.len();
let at = signal(0usize);
let section = memo(move || sections[at.get()]);

[style]
@link_box
    fill: $theme.surface_alt
    radius: 8
    pad_x: 14
    pad_y: 6
    font_size: 14

[view]
row gap:10 align:center wrap
    box @link_box to:$section hover_style(fill:$theme.border)
        text "Open {$section.title()}" color:$theme.primary
    button label:"Next section" variant:ghost on_press:(|_| at.set((at.get() + 1) % count))
