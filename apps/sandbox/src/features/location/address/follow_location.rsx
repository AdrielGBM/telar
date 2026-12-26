[logic]
use crate::core::contents::{Guide, Section};

// The guide's root makes this stack and hands it down; the example shown alone makes its own.
let sections = use_context::<Guide>().map_or_else(
    || Navigator::new(Section::Address).follow_location(),
    |guide| guide.0,
);
let address = memo(move || location_format().format(&sections.location()));
let depth = memo(move || sections.depth());

[view]
col gap:10
    row gap:8 wrap
        button label:(Reactive::of(|| Section::Links.title())) on_press:(|_| { sections.push(Section::Links) })
        button label:(Reactive::of(|| Section::CurrentPlace.title())) on_press:(|_| { sections.push(Section::CurrentPlace) })
        button label:"Back" variant:ghost on_press:(|_| { navigate_back(); })
    text "{$address} · {$depth} deep" font_size:14 color:$theme.ink
    text "Open it again with --location {$address} on a desktop or in a terminal, or reload the page on the web." font_size:13 color:$theme.muted
