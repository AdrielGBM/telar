[logic]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Slot {
    Empty,
    Filled(u8),
}

let slot = signal(Slot::Empty);

[view]
col gap:12
    match $slot as s key *s
        Slot::Empty
            box fill:$theme.surface_alt stroke:$theme.border radius:8 width:150 height:44 align:center justify:center
                text "empty" font_size:12 color:$theme.muted
        Slot::Filled(n)
            box fill:$theme.success radius:8 width:150 height:44 align:center justify:center
                text "tile {n}" font_size:12 color:$theme.on_primary
    row gap:10
        button label:"Fill" on_press:(|_| slot.set(Slot::Filled(7)))
        button label:"Clear" variant:ghost on_press:(|_| slot.set(Slot::Empty))
