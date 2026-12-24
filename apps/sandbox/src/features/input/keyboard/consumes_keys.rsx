[logic]
let level = signal(5i32);
let pressed = signal(0i32);

[view]
col gap:12
    row gap:12 wrap align:center
        button label:"Before" on_press:(|_| $pressed += 1)
        box role:slider a11y_label:"Level" fill:$theme.surface_alt stroke:$theme.muted radius:8 pad_x:16 pad_y:10 focus_style(stroke:$theme.primary) on_press:(|_| ()) consumes_keys:arrows on_key:(|key: &Key| -> bool { if !telar::modifiers().is_plain() { return false; } match key { Key::Named(NamedKey::ArrowRight | NamedKey::ArrowUp) => { level.set((level.get() + 1).min(10)); true } Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowDown) => { level.set((level.get() - 1).max(0)); true } _ => false } })
            text "level {$level} / 10" font_size:13 color:$theme.ink
        button label:"After" variant:outline on_press:(|_| $pressed += 1)
    text "Buttons pressed · {$pressed}" font_size:12 color:$theme.muted
