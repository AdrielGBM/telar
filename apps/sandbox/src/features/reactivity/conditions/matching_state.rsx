[logic]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Slot {
    Empty,
    Filled(u8),
}

let slot = signal(Slot::Empty);

[view]
col gap:12
    match $slot
        Slot::Empty
            box fill:$theme.surface_alt stroke:$theme.border radius:8 width:150 height:44 align:center justify:center
                text "empty" font_size:12 color:$theme.muted
        Slot::Filled(n) if n > 9
            box fill:$theme.warning radius:8 width:150 height:44 align:center justify:center
                text "full at {$n}" font_size:12 color:$theme.on_primary
        Slot::Filled(n)
            let pinned = signal(false)
            row gap:12 align:center
                box fill:$theme.success radius:8 width:150 height:44 align:center justify:center
                    text "tile {$n}" font_size:12 color:$theme.on_primary
                checkbox selected:pinned label:"Pinned"
    if let Slot::Filled(n) = $slot
        let counted = signal(false)
        checkbox selected:counted label:(format!("Counted {}", $n))
    row gap:10
        button label:"Fill" on_press:(|_| slot.set(Slot::Filled(7)))
        button label:"Count up" variant:outline on_press:(|_| slot.update(|slot| if let Slot::Filled(n) = slot { *n += 1; }))
        button label:"Clear" variant:ghost on_press:(|_| slot.set(Slot::Empty))
