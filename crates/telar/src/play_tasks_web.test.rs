//! A play's background work in a browser, where there are no worker threads: held on the canvas and run by `finish_tasks`, as on every other target. Needs a browser, so it runs under `wasm-bindgen-test` rather than `cargo test`.

#![cfg(all(target_arch = "wasm32", feature = "previews"))]

use telar::preview::{Layout, Play, PreviewContext, PreviewEntry, by_role};
use telar::{
    Accessible, Container, LayoutError, LayoutItem, LayoutStyle, RectStyle, Role, StyledContainer,
    box_item, signal, spawn_task,
};
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

/// A button named for where its fetch stands, drawing no text: the harness's page has no fonts to shape any with.
fn fetching(_: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let said = signal(String::from("Fetch"));
    let button = StyledContainer::new(
        LayoutStyle::new().width(80.0).height(32.0),
        |_| RectStyle::default(),
        vec![],
    )?
    .stop(Role::Button)
    .on_press(move |_| {
        said.set(String::from("Fetching"));
        spawn_task(|| 3, move |count: i32| said.set(format!("{count} fetched")));
    })
    .a11y_label(move || said.get());
    Ok(box_item(Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(button)],
    )?))
}

#[wasm_bindgen_test]
fn a_play_s_background_work_comes_back_where_the_play_finishes_it() {
    let entry = PreviewEntry::new("web--fetch--default", "fetch", "Default", fetching)
        .layout(Layout::Centered);
    let mut play = Play::mount(&entry).unwrap();
    play.click(by_role(Role::Button)).unwrap();
    play.settle().unwrap();
    play.expect(by_role(Role::Button).named("Fetching"))
        .unwrap();
    play.finish_tasks().unwrap();
    play.expect(by_role(Role::Button).named("3 fetched"))
        .unwrap();
}
