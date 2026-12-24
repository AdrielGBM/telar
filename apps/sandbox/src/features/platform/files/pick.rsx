[logic]
use telar::files::{self, PickedFile};

let picked = signal(Vec::<PickedFile>::new());
let read = signal(String::new());
let reading = signal(Vec::<Task>::new());
let read_all = move |chosen: Vec<PickedFile>| {
    for task in reading.peek() {
        task.cancel();
    }
    read.set(String::new());
    let tasks = chosen.into_iter().map(|file| {
        let name = file.name().to_string();
        files::read_file(&file, move |bytes| {
            let line = match bytes {
                Ok(bytes) => format!("{name}: {} bytes read", bytes.len()),
                Err(error) => format!("{name}: {error}"),
            };
            read.update(|shown| {
                if !shown.is_empty() {
                    shown.push('\n');
                }
                shown.push_str(&line);
            });
        })
    });
    reading.set(tasks.collect());
};

[view]
col gap:10
    file_input label:"Attachments" value:picked multiple width:320 on_change:read_all
    text "{$read}" font_size:13 color:$theme.ink
