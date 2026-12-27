[logic]
const PLACES: [(&str, f32, f32); 4] = [
    ("In the middle", 80.0, 72.0),
    ("At the bottom", 80.0, 148.0),
    ("At the top", 80.0, 0.0),
    ("At the end", 324.0, 72.0),
];

fn side_name(side: Option<Side>) -> &'static str {
    match side {
        Some(Side::Above) => "Above it",
        Some(Side::Below) => "Below it",
        Some(Side::Start) => "Before it",
        Some(Side::End) => "After it",
        None => "Beside nothing yet",
    }
}

let place = signal(0usize);
let area: RwSignal<Option<NodeId>> = signal(None);
let chip: RwSignal<Option<NodeId>> = signal(None);
let side: RwSignal<Option<Side>> = signal(None);

[view]
col gap:12
    box track_node_id:area width:360 height:180 fill:$theme.surface stroke:$theme.border radius:12
        box track_node_id:chip absolute inset_start:(PLACES[$place].1) inset_top:(PLACES[$place].2) width:36 height:32 fill:$theme.primary radius:8
    row gap:8 wrap
        for (at, (name, _, _)) in PLACES.into_iter().enumerate()
            button label:name variant:outline size:small on_press:(move |_| place.set(at))
    overlay click_through
        col anchored:(Anchored::new(chip, Side::Above).or(Side::End).gap(8.0).edge_margin(12.0).within(area)) track_side:side
                width:150 height:84 justify:center align:center gap:4 fill:$theme.surface_alt stroke:$theme.primary color:$theme.ink radius:8
            text "{side_name($side)}" font_size:14
