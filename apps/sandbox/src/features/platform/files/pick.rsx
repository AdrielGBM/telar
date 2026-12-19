[logic]
use telar::files::{self, PickedFile};

let picked = signal(Vec::<PickedFile>::new());
let read = signal(String::new());
let read_all = move |chosen: Vec<PickedFile>| {
    read.set(String::new());
    for file in chosen {
        let name = file.name().to_string();
        let _task = files::read_file(&file, move |bytes| {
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
        });
    }
};

[view]
col gap:10
    file_input label:"Attachments" value:picked multiple width:320 on_change:read_all
    text "{$read}" font_size:13 color:$theme.ink
