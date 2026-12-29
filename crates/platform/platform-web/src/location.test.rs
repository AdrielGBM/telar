//! The session history as the app's address, against a real browser. Needs one, so it runs under `wasm-bindgen-test` rather than `cargo test`.

#![cfg(target_arch = "wasm32")]

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use platform_core::primary_scroll::DOCUMENT_SCROLL_ATTRIBUTE;
use platform_core::{Event, Location, LocationFormat, LocationSource, PrimaryScroll};
use telar_platform_web::WebLocation;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;
use wasm_bindgen_futures::JsFuture;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

fn window() -> web_sys::Window {
    web_sys::window().unwrap()
}

fn path_now() -> String {
    let location = window().location();
    format!(
        "{}{}{}",
        location.pathname().unwrap(),
        location.search().unwrap(),
        location.hash().unwrap()
    )
}

async fn settle() {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        let _ = window().set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, 100);
    });
    let _ = JsFuture::from(promise).await;
}

thread_local! {
    static MOVES: RefCell<Vec<Vec<Location>>> = const { RefCell::new(Vec::new()) };
}

fn record_moves() {
    platform_core::set_event_sink(Arc::new(|event| {
        if let Event::LocationChanged { history } = event {
            MOVES.with(|moves| moves.borrow_mut().push(history));
        }
    }));
}

fn at(path: &str) -> Location {
    LocationFormat::root().parse(path).unwrap()
}

#[wasm_bindgen_test]
async fn pushes_write_the_address_and_back_restores_the_stack_it_left() {
    record_moves();
    let elsewhere = wasm_bindgen::JsValue::NULL;
    let history = window().history().unwrap();
    history
        .replace_state_with_url(&elsewhere, "", Some("/elsewhere"))
        .unwrap();
    let mut source = WebLocation::new(Some(LocationFormat::new("/telar-test")));
    assert!(source.initial().is_empty(), "a page outside the base");

    let first = vec![at("/"), at("/es")];
    source.replace(&first);
    assert_eq!(path_now(), "/telar-test/es");
    let second = vec![at("/"), at("/es"), at("/es/projects?tag=rust#telar")];
    source.push(&second);
    assert_eq!(path_now(), "/telar-test/es/projects?tag=rust#telar");

    window().history().unwrap().back().unwrap();
    settle().await;
    assert_eq!(path_now(), "/telar-test/es");
    let moves = MOVES.with(|moves| moves.take());
    assert_eq!(
        moves,
        [first],
        "the entry carries the history it was made from"
    );

    window().history().unwrap().forward().unwrap();
    settle().await;
    assert_eq!(MOVES.with(|moves| moves.take()), [second]);
}

#[wasm_bindgen_test]
async fn the_app_stepping_back_is_not_reported_back_to_it() {
    record_moves();
    let mut source = WebLocation::new(Some(LocationFormat::new("/telar-test")));
    source.initial();
    source.replace(&[at("/")]);
    source.push(&[at("/"), at("/a")]);
    source.back(1, &[at("/")]);
    settle().await;
    assert_eq!(path_now(), "/telar-test/");
    assert!(MOVES.with(|moves| moves.take()).is_empty());
}

#[wasm_bindgen_test]
async fn a_fragment_the_browser_opens_by_itself_is_a_new_entry_on_top() {
    record_moves();
    let mut source = WebLocation::new(Some(LocationFormat::new("/telar-test")));
    source.initial();
    source.replace(&[at("/"), at("/doc")]);
    window().location().set_hash("section").unwrap();
    settle().await;
    let moves = MOVES.with(|moves| moves.take());
    assert_eq!(
        moves,
        [vec![at("/"), at("/doc"), at("/doc#section")]],
        "reported once, though both popstate and hashchange fire"
    );
}

#[wasm_bindgen_test]
async fn an_address_closed_with_a_slash_by_a_static_host_opens_the_same_page_and_is_replaced_without_it()
 {
    window()
        .history()
        .unwrap()
        .replace_state_with_url(
            &wasm_bindgen::JsValue::NULL,
            "",
            Some("/telar-test/preview/card/?chrome=0"),
        )
        .unwrap();
    let mut source = WebLocation::new(Some(LocationFormat::new("/telar-test/")));
    let opened = source.initial();
    assert_eq!(opened, [at("/preview/card?chrome=0")]);
    source.replace(&opened);
    assert_eq!(path_now(), "/telar-test/preview/card?chrome=0");
}

async fn wait(ms: i32) {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        let _ = window().set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms);
    });
    let _ = JsFuture::from(promise).await;
}

/// A slider dragged across an arg the address carries replaces it on every frame, and a browser refuses a page that calls `replaceState` that often.
#[wasm_bindgen_test]
async fn a_burst_of_replaces_writes_the_first_at_once_and_the_last_once_it_rests() {
    let mut source = WebLocation::new(Some(LocationFormat::new("/telar-test")));
    source.initial();
    for n in 0..50 {
        source.replace(&[at(&format!("/drag/{n}"))]);
    }
    assert_eq!(path_now(), "/telar-test/drag/0");
    wait(400).await;
    assert_eq!(path_now(), "/telar-test/drag/49");
}

#[wasm_bindgen_test]
async fn a_replace_still_waiting_lands_on_its_entry_before_a_push() {
    record_moves();
    let mut source = WebLocation::new(Some(LocationFormat::new("/telar-test")));
    source.initial();
    source.replace(&[at("/a")]);
    source.replace(&[at("/b")]);
    source.push(&[at("/b"), at("/c")]);
    assert_eq!(path_now(), "/telar-test/c");
    window().history().unwrap().back().unwrap();
    settle().await;
    assert_eq!(path_now(), "/telar-test/b");
    assert_eq!(MOVES.with(|moves| moves.take()), [vec![at("/b")]]);
}

#[wasm_bindgen_test]
async fn a_replace_still_waiting_is_written_when_the_source_goes() {
    let mut source = WebLocation::new(Some(LocationFormat::new("/telar-test")));
    source.initial();
    source.replace(&[at("/first")]);
    source.replace(&[at("/last")]);
    drop(source);
    assert_eq!(path_now(), "/telar-test/last");
    wait(400).await;
    assert_eq!(path_now(), "/telar-test/last");
}

#[wasm_bindgen_test]
async fn a_replace_right_after_a_push_waits_out_the_interval_the_push_started() {
    let mut source = WebLocation::new(Some(LocationFormat::new("/telar-test")));
    source.initial();
    source.push(&[at("/"), at("/p")]);
    source.replace(&[at("/"), at("/p2")]);
    assert_eq!(path_now(), "/telar-test/p");
    wait(400).await;
    assert_eq!(path_now(), "/telar-test/p2");
}

#[wasm_bindgen_test]
fn a_place_in_the_app_has_the_address_of_the_page_s_own_origin() {
    let served = |format: LocationFormat| {
        let source = WebLocation::new(Some(format));
        let absolute = source.format().absolute(&at("/guide"));
        absolute.expect("an address").to_string()
    };
    let origin = web_sys::window().unwrap().location().origin().unwrap();
    assert_eq!(
        served(LocationFormat::new("/telar-test")),
        format!("{origin}/telar-test/guide")
    );
    let public = LocationFormat::root().with_origin("https://example.com");
    assert_eq!(served(public), "https://example.com/guide");
}

#[wasm_bindgen_test]
async fn a_parameter_changed_beneath_the_page_on_top_is_the_one_come_back_to() {
    record_moves();
    let mut source = open_settled().await;
    let [root, item] = [at("/"), at("/products/7")];
    let listing = |page: u32| at(&format!("/products?page={page}"));
    source.replace(&[root.clone(), listing(1)]);
    source.push(&[root.clone(), listing(1), item.clone()]);
    source.replace(&[root.clone(), listing(2), item.clone()]);

    window().history().unwrap().back().unwrap();
    settle().await;
    assert_eq!(
        MOVES.with(|moves| moves.take()),
        [vec![root.clone(), listing(2)]]
    );
    assert_eq!(path_now(), "/telar-test/products?page=2");

    window().history().unwrap().forward().unwrap();
    settle().await;
    let forward = vec![root.clone(), listing(2), item.clone()];
    assert_eq!(MOVES.with(|moves| moves.take()), [forward]);

    drop(source);
    let mut reloaded = open_settled().await;
    reloaded.replace(&[root.clone(), listing(3), item]);
    drop(reloaded);
    let _reloaded = open_settled().await;
    window().history().unwrap().back().unwrap();
    settle().await;
    assert_eq!(
        MOVES.with(|moves| moves.take()),
        [vec![root, listing(3)]],
        "a reload on top of it forgets nothing"
    );
}

#[wasm_bindgen_test]
async fn staying_returns_to_the_entry_left_with_the_forward_ones_still_there() {
    let _page = TallPage::new();
    record_moves();
    let stack = [at("/"), at("/list"), at("/draft"), at("/after")];
    for gone_back in [1, 2] {
        let mut source = open_settled().await;
        source.replace(&stack[..1]);
        source.push(&stack[..2]);
        source.push(&stack[..3]);
        window().scroll_to_with_x_and_y(0.0, 400.0);
        source.push(&stack);
        source.back(1, &stack[..3]);
        settle().await;
        assert_eq!(scrolled(), 400.0);
        window().scroll_to_with_x_and_y(0.0, 250.0);
        show_page_of(&stack[..3]);
        source.frame_drawn();

        let history = window().history().unwrap();
        history.go_with_delta(-gone_back).unwrap();
        settle().await;
        let beneath = stack[..3 - gone_back as usize].to_vec();
        assert_eq!(MOVES.with(|moves| moves.take()), [beneath]);
        source.stay(&stack[..3]);
        settle().await;
        assert_eq!(path_now(), "/telar-test/draft");
        assert_eq!(scrolled(), 250.0, "where the reader had it");
        assert!(MOVES.with(|moves| moves.take()).is_empty());

        history.forward().unwrap();
        settle().await;
        assert_eq!(MOVES.with(|moves| moves.take()), [stack.to_vec()]);
    }
}

#[wasm_bindgen_test]
async fn a_second_back_before_the_first_is_answered_returns_to_the_same_entry() {
    record_moves();
    let mut source = open_settled().await;
    let stack = [at("/"), at("/list"), at("/draft")];
    source.replace(&stack[..1]);
    source.push(&stack[..2]);
    source.push(&stack);
    let history = window().history().unwrap();
    history.back().unwrap();
    settle().await;
    history.back().unwrap();
    settle().await;
    assert_eq!(MOVES.with(|moves| moves.take()).len(), 2);
    source.stay(&stack);
    source.stay(&stack);
    settle().await;
    assert_eq!(path_now(), "/telar-test/draft");

    history.back().unwrap();
    settle().await;
    assert_eq!(MOVES.with(|moves| moves.take()), [stack[..2].to_vec()]);
    source.stay(&stack);
    settle().await;
    assert_eq!(
        path_now(),
        "/telar-test/draft",
        "and as often as it is asked"
    );
    assert!(MOVES.with(|moves| moves.take()).is_empty());
}

#[wasm_bindgen_test]
async fn a_step_made_while_the_browser_returns_is_made_from_there() {
    record_moves();
    let mut source = open_settled().await;
    let stack = [at("/"), at("/list"), at("/draft"), at("/question")];
    source.replace(&stack[..1]);
    source.push(&stack[..2]);
    source.push(&stack[..3]);
    let history = window().history().unwrap();

    history.back().unwrap();
    settle().await;
    MOVES.with(|moves| moves.take());
    source.stay(&stack[..3]);
    source.push(&stack);
    settle().await;
    assert_eq!(path_now(), "/telar-test/question");
    source.back(1, &stack[..3]);
    settle().await;
    assert_eq!(path_now(), "/telar-test/draft");

    history.back().unwrap();
    settle().await;
    MOVES.with(|moves| moves.take());
    source.stay(&stack[..3]);
    source.back(1, &stack[..2]);
    settle().await;
    assert_eq!(path_now(), "/telar-test/list", "gone at once");
    source.replace(&[at("/"), at("/list?page=2")]);
    wait(400).await;
    assert_eq!(path_now(), "/telar-test/list?page=2");
    assert!(MOVES.with(|moves| moves.take()).is_empty());
}

fn scrolled() -> f64 {
    window().scroll_y().unwrap()
}

/// A source past the scroll it restores to the entry the page already stood on.
async fn open_settled() -> WebLocation {
    let mut source = WebLocation::new(Some(LocationFormat::new("/telar-test")));
    source.initial();
    settle().await;
    source
}

/// Makes the document tall enough to scroll until it drops.
struct TallPage(web_sys::Element);

impl TallPage {
    fn new() -> Self {
        let document = window().document().unwrap();
        let page = document.create_element("div").unwrap();
        page.set_attribute("style", "height: 5000px").unwrap();
        document.body().unwrap().append_child(&page).unwrap();
        Self(page)
    }
}

impl Drop for TallPage {
    fn drop(&mut self) {
        self.0.remove();
    }
}

#[wasm_bindgen_test]
async fn a_changed_parameter_leaves_the_page_scrolled_where_it_is() {
    let _page = TallPage::new();
    let mut source = open_settled().await;
    let first = [at("/"), at("/products?page=1")];
    source.replace(&first);
    window().scroll_to_with_x_and_y(0.0, 300.0);

    source.push(&[first[0].clone(), first[1].clone(), at("/products?page=2")]);
    assert_eq!(scrolled(), 300.0, "pushed");

    window().scroll_to_with_x_and_y(0.0, 700.0);
    window().history().unwrap().back().unwrap();
    settle().await;
    assert_eq!(path_now(), "/telar-test/products?page=1");
    assert_eq!(scrolled(), 700.0, "stepped back from");

    source.push(&[first[0].clone(), first[1].clone(), at("/products/7")]);
    assert_eq!(scrolled(), 0.0, "another page opens at its top");
    window().history().unwrap().back().unwrap();
    settle().await;
    assert_eq!(
        scrolled(),
        700.0,
        "and is left for the place it was opened from"
    );
}

#[wasm_bindgen_test]
async fn the_same_page_two_visits_apart_returns_to_where_each_was_left() {
    let _page = TallPage::new();
    let mut source = open_settled().await;
    let visits = [
        at("/products?page=1"),
        at("/products/7"),
        at("/products?page=2"),
    ];
    source.replace(&visits[..1]);
    window().scroll_to_with_x_and_y(0.0, 300.0);
    source.push(&visits[..2]);
    source.push(&visits);
    window().scroll_to_with_x_and_y(0.0, 900.0);
    source.back(2, &visits[..1]);
    settle().await;
    assert_eq!(path_now(), "/telar-test/products?page=1");
    assert_eq!(scrolled(), 300.0);
}

fn entries_of_the_browser() -> u32 {
    window().history().unwrap().length().unwrap()
}

#[wasm_bindgen_test]
async fn a_visited_history_is_entered_page_by_page_and_gone_back_from_whole() {
    let page = TallPage::new();
    page.0.set_attribute(DOCUMENT_SCROLL_ATTRIBUTE, "").unwrap();
    record_moves();
    let mut source = open_settled().await;
    let home = [at("/"), at("/news")];
    let reading = [at("/reading"), at("/reading/7")];
    source.replace(&home[..1]);
    source.push(&home);
    window().scroll_to_with_x_and_y(0.0, 300.0);

    let before = entries_of_the_browser();
    source.visit(2, &reading);
    assert_eq!(entries_of_the_browser(), before + 2);
    assert_eq!(path_now(), "/telar-test/reading/7");
    window().scroll_to_with_x_and_y(0.0, 500.0);

    source.visit(2, &home);
    settle().await;
    assert_eq!(path_now(), "/telar-test/news");
    assert_eq!(scrolled(), 300.0, "where it was left");

    source.back(2, &reading);
    settle().await;
    assert_eq!(path_now(), "/telar-test/reading/7");
    assert_eq!(scrolled(), 500.0);
    source.back(1, &reading[..1]);
    settle().await;
    assert_eq!(path_now(), "/telar-test/reading");
    source.back(1, &home);
    settle().await;
    assert_eq!(path_now(), "/telar-test/news");
    assert_eq!(scrolled(), 300.0);
    source.back(1, &home[..1]);
    settle().await;
    assert_eq!(path_now(), "/telar-test/", "and on from there");
    assert!(
        MOVES.with(|moves| moves.take()).is_empty(),
        "every step was the app's own"
    );
}

#[wasm_bindgen_test]
async fn the_browser_s_back_from_a_visited_history_returns_to_the_one_before() {
    record_moves();
    let mut source = open_settled().await;
    let home = [at("/"), at("/news")];
    let reading = [at("/reading"), at("/reading/7")];
    source.replace(&home[..1]);
    source.push(&home);
    source.visit(2, &reading);

    let history = window().history().unwrap();
    for expected in [&reading[..1], &home[..], &home[..1]] {
        history.back().unwrap();
        settle().await;
        assert_eq!(MOVES.with(|moves| moves.take()), [expected.to_vec()]);
    }
    history.go_with_delta(3).unwrap();
    settle().await;
    assert_eq!(MOVES.with(|moves| moves.take()), [reading.to_vec()]);
}

#[wasm_bindgen_test]
async fn a_page_the_app_scrolls_is_visited_where_the_app_has_it() {
    let [first, second] = PAGES.with(Clone::clone);
    let _claims = [&first, &second].map(|page| platform_core::claim_primary_scroll(page.clone()));
    let mut source = open_settled().await;
    let (home, reading) = ([at("/")], [at("/reading"), at("/reading/7")]);
    source.replace(&home);
    show_page_of(&home);
    first.y.set(300.0);
    second.y.set(700.0);
    show_page_of(&reading);
    source.visit(2, &reading);
    settle().await;
    assert_eq!((first.y.get(), second.y.get()), (300.0, 700.0));
}

#[wasm_bindgen_test]
async fn a_history_changed_while_away_is_the_one_its_entry_shows_on_the_way_back() {
    record_moves();
    let mut source = open_settled().await;
    source.replace(&[at("/")]);
    source.visit(2, &[at("/reading"), at("/reading/7")]);
    source.visit(1, &[at("/settings")]);
    source.back(1, &[at("/reading")]);
    settle().await;
    assert_eq!(path_now(), "/telar-test/reading");
    source.back(1, &[at("/")]);
    settle().await;
    assert!(MOVES.with(|moves| moves.take()).is_empty());
}

/// A page an app draws at its own offset, as on a canvas.
#[derive(Default)]
struct DrawnPage {
    y: Cell<f32>,
    is_shown: Cell<bool>,
}

impl PrimaryScroll for DrawnPage {
    fn offset(&self) -> (f32, f32) {
        (0.0, self.y.get())
    }

    fn scroll_to(&self, _x: f32, y: f32) {
        self.y.set(y);
    }

    fn is_shown(&self) -> bool {
        self.is_shown.get()
    }
}

thread_local! {
    /// The pages of an app that shows the first or the second of them, as its history says.
    static PAGES: [Rc<DrawnPage>; 2] = Default::default();
}

fn show_page_of(history: &[Location]) {
    PAGES.with(|pages| {
        for (at, page) in pages.iter().enumerate() {
            page.is_shown.set(at + 1 == history.len());
        }
    });
    platform_core::receive_location_history(history.to_vec());
}

/// Follows a move of the browser in the next frame, as the loop of an app does.
fn follow_moves_a_frame_late() {
    platform_core::set_event_sink(Arc::new(|event| {
        if let Event::LocationChanged { history } = event {
            let frame = Closure::once_into_js(move || show_page_of(&history));
            window()
                .request_animation_frame(frame.unchecked_ref())
                .unwrap();
        }
    }));
}

#[wasm_bindgen_test]
async fn a_page_the_app_scrolls_is_left_and_come_back_to_where_its_entry_had_it() {
    follow_moves_a_frame_late();
    let [first, second] = PAGES.with(Clone::clone);
    let _claims = [&first, &second].map(|page| platform_core::claim_primary_scroll(page.clone()));
    let mut source = open_settled().await;
    let history = [at("/"), at("/next")];
    source.replace(&history[..1]);
    show_page_of(&history[..1]);
    first.y.set(120.0);
    source.frame_drawn();

    show_page_of(&history);
    source.push(&history);
    source.frame_drawn();
    second.y.set(40.0);
    source.frame_drawn();
    first.y.set(0.0);

    window().history().unwrap().back().unwrap();
    settle().await;
    assert_eq!(first.y.get(), 120.0, "the page of the entry is restored");
    assert_eq!(second.y.get(), 40.0, "and the one left is not moved");
}
