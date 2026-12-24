[logic]
let narrow = signal(false);
let share = memo(move || FitWidth::Containing(if narrow.get() { 0.4 } else { 0.9 }));

[view]
col gap:8 width:100%
    text "Reflow" font_size:fit($share) font_weight:600 color:$theme.primary
    button label:"Switch between 90% and 40%" variant:ghost on_press:(|_| narrow.toggle())
