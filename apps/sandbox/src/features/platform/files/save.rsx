[logic]
use telar::files::{self, FileDialog};

let answer = signal(String::from("Nothing saved yet"));
let save = move |_: Press| {
    let request = FileDialog::new()
        .title("Save a note")
        .file_name("note.txt")
        .filter("Text", &["txt"]);
    let contents = b"Written by the Telar sandbox.\n".to_vec();
    let _task = files::save_file(request, contents, move |saved| {
        answer.set(String::from(if saved { "Saved" } else { "Not saved" }));
    });
};

[view]
col gap:10
    row gap:8
        button label:"Save a note" on_press:save
    text "{$answer}" font_size:13 color:$theme.ink
