[logic]
use telar::DragSession;

let pairs = signal(vec![(1u8, "before"), (2, "second")]);
let group = ReorderGroup::new(&DragSession::new(), Some);

fn rename(pairs: RwSignal<Vec<(u8, &'static str)>>, to: &'static str) {
    pairs.update(|pairs| pairs[0].1 = to);
}

[view]
col gap:16 width:100%
    row gap:8 wrap
        button label:"Rename" on_press:(|_| rename(pairs, "after"))
        button label:"Name it back" variant:outline on_press:(|_| rename(pairs, "before"))
        menu on_activate:(|_: u8| {})
            button slot:"trigger" label:"In a menu" variant:outline
            for (id, name) in $pairs key *id
                item label:$name
    row gap:16 wrap align:start
        col gap:4 role:list a11y_label:"In a box"
            for (id, name) in $pairs key *id
                let done = signal(false)
                row gap:8 align:center role:listitem
                    checkbox selected:done label:$name
                    if $name == "after"
                        text "edited" font_size:12 color:$theme.muted
        scroll width:140 height:72 a11y_label:"In a virtual list"
            for (id, name) in $pairs key *id virtual row_height:36
                let done = signal(false)
                row height:36 align:center
                    checkbox selected:done label:$name
        reorder_zone group:(group.clone()) gap:8
            for (id, name) in $pairs key *id
                text "{$name}"
    row gap:16 wrap align:start
        list label:"In a list" width:180 height:96
            for (id, name) in $pairs key *id
                item label:$name
        table label:"In a table" width:180 height:96
            table_column key:"name" label:"Name"
            for (id, name) in $pairs key *id
                table_row
                    cell column:"name" text:$name
