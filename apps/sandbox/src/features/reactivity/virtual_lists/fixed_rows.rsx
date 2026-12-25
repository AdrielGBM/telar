[logic]
#[derive(Clone, PartialEq)]
struct Note {
    title: String,
}

let notes = signal(
    (0..400u32)
        .map(|id| Note {
            title: format!("Note {id}"),
        })
        .collect::<Vec<_>>(),
);

[view]
col gap:10 width:100%
    button label:"Reverse" variant:outline on_press:(|_| notes.update(|v| v.reverse()))
    scroll height:200 width:100% a11y_label:"Notes by place" selectable
        for note in $notes virtual row_height:32 copies:"{note.title}"
            row height:32 align:center pad_x:12
                text "{$note.title}" font_size:14 color:$theme.ink
