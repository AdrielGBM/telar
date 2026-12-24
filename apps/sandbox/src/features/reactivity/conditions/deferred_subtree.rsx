[logic]
let open = signal(false);
let note = signal(String::new());
let builds = signal(0i32);

[view]
col gap:10
    button label:"Toggle the panel" on_press:(|_| open.toggle())
    lazy when:$open
        let _ = builds.update(|n| *n += 1)
        col gap:8
            text "built {$builds} time(s): opening it again never adds one" font_size:13 color:$theme.primary
            box fill:$theme.surface_alt stroke:$theme.muted radius:8 pad_x:$theme.gutter pad_y:12 width:300
                input value:note font_size:15 color:$theme.ink a11y_label:"Note"
