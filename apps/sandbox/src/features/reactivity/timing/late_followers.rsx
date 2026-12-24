[logic]
use std::time::Duration;

const FRUIT: [&str; 6] = ["Apple", "Apricot", "Banana", "Cherry", "Grape", "Lemon"];

fn matching(asked: &str) -> String {
    let found: Vec<&str> = FRUIT
        .into_iter()
        .filter(|name| name.to_lowercase().contains(&asked.to_lowercase()))
        .collect();
    if found.is_empty() {
        String::from("Nothing found")
    } else {
        found.join(", ")
    }
}

let query = signal(String::new());
let asked = delayed(
    query.peek(),
    |text| {
        if text.is_empty() {
            Duration::ZERO
        } else {
            Duration::from_millis(300)
        }
    },
    move || query.get(),
);

[view]
col gap:12
    text_input label:"Search" value:query placeholder:"Apple" width:260 on_clear:(|| query.set(String::new()))
    text "{matching(&$asked)}" font_size:13 color:$theme.muted
