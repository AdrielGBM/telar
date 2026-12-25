[logic]
#[derive(Clone, PartialEq)]
struct Todo {
    id: u32,
    label: &'static str,
}

fn first_todos() -> Vec<Todo> {
    vec![
        Todo {
            id: 1,
            label: "Slots and optional props",
        },
        Todo {
            id: 2,
            label: "Rich text",
        },
        Todo {
            id: 3,
            label: "Reactive lists",
        },
    ]
}

let todos = signal(first_todos());

[view]
col gap:10
    row gap:8 wrap
        button label:"Add" on_press:(|_| todos.update(|v| { let id = v.iter().map(|t| t.id).max().unwrap_or(0) + 1; v.push(Todo { id, label: "New task" }); }))
        button label:"Rename the first" variant:outline on_press:(|_| todos.update(|v| if let Some(todo) = v.first_mut() { todo.label = "Renamed in its row"; }))
        button label:"Reverse" variant:outline on_press:(|_| todos.update(|v| v.reverse()))
        button label:"Remove the first" variant:ghost on_press:(|_| todos.update(|v| { if !v.is_empty() { v.remove(0); } }))
    for todo in $todos key todo.id
        row gap:8 align:center pad_y:4
            box fill:$theme.primary radius:4 width:8 height:8
            text "{$todo.label}" font_size:14 color:$theme.ink
