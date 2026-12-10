[logic]
let letters: Vec<String> = "Telar".chars().map(String::from).collect();

[view]
row gap:4 a11y_label:"Telar" role:h2
    for letter in letters.clone()
        text "{letter}" a11y:hidden text_case:upper font_size:32 font_weight:bold color:$theme.primary
