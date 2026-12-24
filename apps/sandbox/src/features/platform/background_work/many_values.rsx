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

fn on_found(found: RwSignal<Vec<String>>) -> impl FnMut(String) {
    move |name| found.update(|v| v.push(name))
}

fn on_scan_end(scanning: RwSignal<bool>) -> impl FnOnce() {
    move || scanning.set(false)
}

let scanning = signal(false);
let found = signal(Vec::<String>::new());
let scan = signal(None::<Task>);

[view]
col gap:12
    row gap:10 align:center
        button label:"Scan" on_press:(|_| { found.set(Vec::new()); scanning.set(true); scan.set(Some(spawn_stream(walk_project, on_found(found), on_scan_end(scanning)))); })
        button label:"Cancel" variant:outline tone:$theme.danger on_press:(|_| { if let Some(task) = scan.peek() { task.cancel(); } scanning.set(false); })
        if $scanning
            spinner label:"Scanning"
    text "{$found.len()} crates" font_size:14 color:$theme.muted
    for name in $found key name.clone()
        row gap:8 align:center pad_y:2
            box fill:$theme.success radius:4 width:6 height:6
            text "{name}" font_size:13 color:$theme.ink
