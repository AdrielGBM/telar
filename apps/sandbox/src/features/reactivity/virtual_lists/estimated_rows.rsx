[logic]
#[derive(Clone, PartialEq)]
struct Note {
    id: u32,
    title: String,
    body: String,
}

let notes = signal(
    (0..400u32)
        .map(|id| Note {
            id,
            title: format!("Note {id}"),
            body: "A line of text that wraps. ".repeat(1 + (id as usize * 7) % 5),
        })
        .collect::<Vec<_>>(),
);

[view]
scroll height:260 width:100% a11y_label:"Notes of different heights"
    for note in $notes key note.id virtual estimated_height:64
        col width:100% pad_x:12 pad_y:10 gap:4 stroke:$theme.border
            text "{$note.title}" font_size:14 font_weight:600 color:$theme.ink
            text "{$note.body}" font_size:13 color:$theme.muted
