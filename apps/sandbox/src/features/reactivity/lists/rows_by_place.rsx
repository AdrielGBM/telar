[logic]
#[derive(Clone, PartialEq)]
struct Todo {
    label: &'static str,
}

fn first_todos() -> Vec<Todo> {
    vec![
        Todo {
            label: "Slots and optional props",
        },
        Todo { label: "Rich text" },
        Todo {
            label: "Reactive lists",
        },
    ]
}

let todos = signal(first_todos());

[view]
col gap:10
    button label:"Reverse" variant:outline on_press:(|_| todos.update(|v| v.reverse()))
    for todo in $todos
        text "{$todo.label}" font_size:14 color:$theme.ink
