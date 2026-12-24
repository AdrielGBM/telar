[logic]
let corner = signal(0i32);
let top = memo(move || if corner.get() < 2 { 12.0 } else { 76.0 });
let start = memo(move || if corner.get() % 2 == 0 { 12.0 } else { 140.0 });

[view]
col gap:12
    box fill:$theme.surface_alt radius:10 height:120 width:220
        box fill:$theme.primary radius:6 width:60 height:24 absolute inset_top:$top inset_start:$start
    button label:"Move the badge" variant:ghost on_press:(|_| corner.set((corner.get() + 1) % 4))
