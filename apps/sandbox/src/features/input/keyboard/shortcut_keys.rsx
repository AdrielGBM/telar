[logic]
let presses = signal(0i32);

[view]
col on_any_key:(|key: &Key| -> bool { let shortcut = *key == Key::Char('k'); if shortcut { presses.update(|count| *count += 1); } shortcut }) shortcut_keys:k
    text "K pressed anywhere: {$presses}" font_size:14 color:$theme.ink
