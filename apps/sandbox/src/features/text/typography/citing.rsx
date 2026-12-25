[logic]
#[derive(Clone, PartialEq)]
struct Source {
    id: u32,
    title: String,
}

let sources = signal(vec![Source {
    id: 1,
    title: "Field notes".into(),
}]);
let next = signal(2u32);
let add = move |_| {
    let id = next.get();
    next.set(id + 1);
    sources.update(|sources| {
        sources.push(Source {
            id,
            title: format!("Report {id}"),
        })
    });
};
let turn = move |_| sources.update(|sources| sources.reverse());
let remove = move |_| {
    sources.update(|sources| {
        sources.pop();
    })
};

[view]
col gap:12 width:320 font_size:14 color:$theme.ink
    text
        span "The bridge opened in 1931"
        for source in $sources key source.id
            span " "
            box pad_x:4 radius:3 stroke:$theme.border fill:$theme.surface
                text "{$source.title}" font_size:12
        if $sources.is_empty()
            span ", though no source says so"
        span "."
    row gap:8 wrap
        button label:"Add a source" variant:outline on_press:add
        button label:"Turn them around" variant:outline on_press:turn
        button label:"Remove the last" variant:outline on_press:remove
