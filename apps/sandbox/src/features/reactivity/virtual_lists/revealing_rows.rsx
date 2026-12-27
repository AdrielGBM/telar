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
let rows = signal(None::<VirtualRows<u32>>);

[view]
col gap:10 width:100%
    row gap:8 wrap
        button label:"Note 40" on_press:(|_| if let Some(rows) = rows.get() { rows.go_to(&40, RowAlign::Nearest, 8.0); })
        button label:"Note 250 in the middle" on_press:(|_| if let Some(rows) = rows.get() { rows.go_to(&250, RowAlign::Center, 0.0); })
        button label:"The last note" variant:outline on_press:(|_| if let Some(rows) = rows.get() { rows.go_to(&399, RowAlign::Start, 0.0); })
    scroll height:200 width:100% a11y_label:"Notes to bring into view"
        for note in $notes key note.id virtual estimated_height:64 overscan:96 rows:rows
            col width:100% pad_x:12 pad_y:10 gap:4 stroke:$theme.border
                text "{$note.title}" font_size:14 font_weight:600 color:$theme.ink
                text "{$note.body}" font_size:13 color:$theme.muted
