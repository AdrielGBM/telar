[logic]
use std::time::Duration;

fn walk_project(out: Emitter<String>) {
    let names = [
        "reactive-core",
        "layout-core",
        "ui-core",
        "ui-tree",
        "telar-components",
        "renderer-core",
        "renderer-software",
        "renderer-hardware",
        "renderer-text",
        "platform-core",
        "platform-winit",
        "platform-desktop",
        "motion-core",
        "theme-core",
        "i18n-core",
        "telar-navigate",
        "services-core",
        "geometry-core",
    ];
    for name in names {
        // Canceling only drops the callback, so a long worker has to notice for itself or it runs to the end unseen.
        if out.is_canceled() {
            return;
        }
        std::thread::sleep(Duration::from_millis(140));
        out.emit(name.to_string());
    }
}

let found = signal(Vec::<String>::new());
let scanning = signal(None::<Task>);
let cancel = move || {
    if let Some(scan) = scanning.peek() {
        scan.cancel();
    }
    scanning.set(None);
};
let scan = move |_: Press| {
    // Still running, the scan before would add what it finds to this one's.
    cancel();
    found.set(Vec::new());
    scanning.set(Some(spawn_stream(
        walk_project,
        move |name| found.update(|names| names.push(name)),
        move || scanning.set(None),
    )));
};

[view]
col gap:12
    row gap:10 align:center
        button label:"Scan" on_press:scan
        button label:"Cancel" variant:outline tone:$theme.danger on_press:(move |_| cancel())
        if $scanning.is_some()
            spinner label:"Scanning"
    text "{$found.len()} crates" font_size:14 color:$theme.muted
    for name in $found key name.clone()
        row gap:8 align:center pad_y:2
            box fill:$theme.success radius:4 width:6 height:6
            text "{$name}" font_size:13 color:$theme.ink
