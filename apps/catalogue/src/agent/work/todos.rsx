[logic]
#[derive(Clone, Copy, Debug, PartialEq)]
struct Todo {
    id: usize,
    is_done: bool,
}

pub struct Props {}

const TODOS: [Todo; 3] = [
    Todo {
        id: 0,
        is_done: false,
    },
    Todo {
        id: 1,
        is_done: false,
    },
    Todo {
        id: 2,
        is_done: true,
    },
];

let todos = signal(TODOS.to_vec());
let of = move |is_done: bool| {
    todos.with(|todos| {
        let of = todos.iter().filter(|todo| todo.is_done == is_done);
        of.copied().collect::<Vec<_>>()
    })
};
let words = |id: usize| match id {
    0 => (t!("todos.guide"), t!("todos.guide_detail")),
    1 => (t!("todos.release"), t!("todos.release_detail")),
    _ => (t!("todos.report"), t!("todos.report_detail")),
};
let title = move |is_done: bool| {
    let count = of(is_done).len();
    if is_done {
        t!("todos.completed", count = count)
    } else {
        t!("todos.left", count = count)
    }
};
let done = move |id: usize| {
    todos.bind(
        move |todos: &Vec<Todo>| todos.iter().any(|todo| todo.id == id && todo.is_done),
        move |todos: &mut Vec<Todo>, on| {
            for todo in todos {
                if todo.id == id {
                    todo.is_done = on;
                }
            }
        },
    )
};

[view]
activity
    for is_done in [false, true] key *is_done
        let is_done = is_done.peek()
        collapsible open:(signal(!is_done))
            activity_item slot:"trigger" label:(title(is_done))
            col gap:4 pad_start:32 pad_y:4
                for todo in of(is_done) key todo.id
                    let id = todo.peek().id
                    box presence:fade
                        checkbox label:(words(id).0) description:(words(id).1) selected:(done(id)) size:small
