use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use telar::remote::LocalFuture;
use telar::{
    AnswerSender, AssetDecoder, AssetError, AssetKey, AssetLoader, AssetTransport, Delivery,
    ImageData, ImageSource, LayoutScrollArea, LayoutStyle, Reactive, ScrollDelta, answer, box_item,
};

use super::*;
use crate::document::Picture;

const MAP: &str = "https://img.example/map.png";
const POSTER: &str = "https://img.example/poster.png";

type Answer = Result<Vec<u8>, AssetError>;

/// What a host is asked for, answered when the test says.
#[derive(Default)]
struct Host {
    asked: RefCell<Vec<String>>,
    open: RefCell<HashMap<String, AnswerSender<Answer>>>,
}

/// Asks a [`Host`].
struct Asking(Rc<Host>);

impl AssetTransport for Asking {
    fn load(&self, key: AssetKey) -> LocalFuture<Answer> {
        let (reply, replied) = answer();
        self.0.asked.borrow_mut().push(key.id.clone());
        self.0.open.borrow_mut().insert(key.id, reply);
        Box::pin(async move { replied.await.expect("the host answers what it was asked") })
    }

    fn needs_network(&self) -> bool {
        false
    }
}

/// A picture of one color, as its width and its height.
struct Flat;

impl AssetDecoder for Flat {
    fn kind(&self) -> &'static str {
        "flat"
    }

    type Output = Arc<ImageData>;

    fn decode(&self, bytes: &[u8]) -> Result<Self::Output, AssetError> {
        let &[width, height] = bytes else {
            return Err(AssetError::permanent("no such picture"));
        };
        Ok(Arc::new(flat(
            u32::from(width) * 10,
            u32::from(height) * 10,
        )))
    }
}

fn flat(width: u32, height: u32) -> ImageData {
    let pixels = vec![200; (width * height * 4) as usize];
    ImageData::new(pixels, width, height).expect("the pixels fill the picture")
}

/// Turns the loop until `is_done`.
fn turn_until(shown: &Shown, is_done: impl Fn() -> bool) {
    let started = Instant::now();
    loop {
        telar::backend::drain_tasks();
        shown.settle();
        if is_done() {
            return;
        }
        assert!(started.elapsed() < Duration::from_secs(10), "it never came");
        std::thread::sleep(Duration::from_millis(1));
    }
}

impl Host {
    /// An image source over this host, asked by address.
    fn source(self: &Rc<Self>) -> impl Fn(Picture) -> ImageSource + use<> {
        let loader = AssetLoader::new(Rc::new(Asking(Rc::clone(self))), None, Arc::new(Flat))
            .with_max_in_flight(8);
        move |picture| loader.get(&picture.address).into()
    }

    fn asked(&self) -> Vec<String> {
        self.asked.borrow().clone()
    }

    fn sends(&self, shown: &Shown, address: &str, answer: Answer) {
        turn_until(shown, || self.open.borrow().contains_key(address));
        let reply = self.open.borrow_mut().remove(address);
        reply.expect("it was asked for").send(answer);
    }

    /// Answers `address` with a picture of ten times `width` by ten times `height`, and waits until `shown` draws one more.
    fn sends_picture(&self, shown: &Shown, address: &str, (width, height): (u8, u8)) {
        let before = drawn_pictures(shown).len();
        self.sends(shown, address, Ok(vec![width, height]));
        turn_until(shown, || drawn_pictures(shown).len() > before);
    }
}

/// How large each picture drawn is.
fn drawn_pictures(shown: &Shown) -> Vec<(f32, f32)> {
    let commands = shown.0.frame_commands();
    let pictures = commands.iter().filter_map(|command| match command {
        DrawCommand::Image { rect, .. } => Some((rect.width, rect.height)),
        _ => None,
    });
    pictures.collect()
}

fn pictured(source: &str, image_source: impl Fn(Picture) -> ImageSource + 'static) -> Shown {
    let props = MarkdownProps::props()
        .source(source.to_owned())
        .image_source(image_source);
    Shown::new(props.build())
}

fn says(shown: &Shown, words: &str) -> bool {
    shown.heard().iter().any(|node| node.name == words)
}

#[test]
fn a_picture_still_arriving_is_asked_for_only_once_its_address_is_whole() {
    for source in [
        "![A map](https://img.example/map.png)\n",
        "See ![a map](https://img.example/map.png \"The north\") here.\n",
        "[![A map](https://img.example/map.png)](https://example.com/north)\n",
        "- One\n- ![A map](<https://img.example/map.png>)\n",
        "| Name | Map |\n| --- | --- |\n| North | ![A map](https://img.example/map.png) |\n",
        "![A map][north]\n\n[north]: https://img.example/map.png\n\nMore.\n",
    ] {
        let asked: Rc<RefCell<Vec<String>>> = Rc::default();
        let noted = Rc::clone(&asked);
        let (written, arriving) = (signal(String::new()), signal(true));
        let props = MarkdownProps::props()
            .source(written.read_only())
            .streaming(arriving.read_only())
            .image_source(move |picture: Picture| {
                noted.borrow_mut().push(picture.address.to_string());
                ImageSource::Loading
            });
        let shown = Shown::new(props.build());
        for letter in source.chars() {
            written.update(|written| written.push(letter));
            shown.settle();
        }
        arriving.set(false);
        shown.settle();
        let asked = asked.borrow();
        assert!(!asked.is_empty(), "{source}");
        assert!(asked.iter().all(|address| address == MAP), "{asked:?}");
    }
}

#[test]
fn a_picture_drawn_in_several_places_is_asked_for_once() {
    let host = Rc::new(Host::default());
    let source = format!(
        "![A map]({MAP})\n\nThe ![same]({MAP}) map.\n\n| Map |\n| --- |\n| ![again]({MAP}) |\n"
    );
    let shown = pictured(&source, host.source());
    host.sends(&shown, MAP, Ok(vec![4, 2]));
    turn_until(&shown, || drawn_pictures(&shown).len() == 3);
    assert_eq!(host.asked(), [MAP]);
}

#[test]
fn a_picture_on_its_way_is_a_picture_by_its_words_and_then_itself() {
    let host = Rc::new(Host::default());
    let shown = pictured(&format!("![A map]({MAP})\n"), host.source());
    shown.node(Role::Drawing, "A map");
    let commands = shown.0.frame_commands();
    let reads_words = commands
        .iter()
        .any(|command| matches!(command, DrawCommand::Text { text, .. } if &**text == "A map"));
    drop(commands);
    assert!(reads_words, "the place it will take shows them");
    assert!(drawn_pictures(&shown).is_empty() && shown.links().is_empty());
    host.sends_picture(&shown, MAP, (4, 2));
    assert_eq!(drawn_pictures(&shown), [(40.0, 20.0)]);
    shown.node(Role::Drawing, "A map");
    assert!(shown.links().is_empty());
}

#[test]
fn a_picture_wider_than_the_text_is_as_wide_as_it_and_keeps_its_shape() {
    let large = |picture: Picture| {
        let (width, height) = match &*picture.address {
            "wide" => (1_200, 300),
            _ => (40, 20),
        };
        flat(width, height).into()
    };
    let shown = pictured(
        "![Wide](wide)\n\nWith ![wide](wide) words, ![small](s).\n",
        large,
    );
    assert_eq!(
        drawn_pictures(&shown),
        [(600.0, 150.0), (600.0, 150.0), (40.0, 20.0)]
    );
}

#[test]
fn a_picture_that_cannot_be_had_is_its_words_and_a_link_to_it() {
    let host = Rc::new(Host::default());
    let source = format!("![A map]({MAP})\n\nAnd ![a poster]({POSTER}) too.\n");
    let shown = pictured(&source, host.source());
    for address in [MAP, POSTER] {
        host.sends(&shown, address, Err(AssetError::permanent("gone")));
    }
    turn_until(&shown, || shown.links().len() == 2);
    let links = shown.links();
    assert_eq!(links["A map"], Destination::external(MAP).ok());
    assert_eq!(links["a poster"], Destination::external(POSTER).ok());
    assert!(
        shown
            .all(Role::Drawing)
            .iter()
            .all(|node| node.name.contains("external"))
    );
}

#[test]
fn a_picture_nobody_described_says_that_it_is_one_and_its_address_where_it_cannot_be_had() {
    let state = signal(ImageSource::Loading);
    let shown = pictured(&format!("![]({MAP})\n"), move |_| state.get());
    shown.node(Role::Drawing, "Picture");
    state.set(flat(10, 10).into());
    shown.settle();
    shown.node(Role::Drawing, "Picture");
    state.set(ImageSource::Failed);
    shown.settle();
    assert!(shown.links().contains_key(MAP));
}

#[test]
fn a_picture_that_is_a_link_goes_where_it_says_in_every_state() {
    let state = signal(ImageSource::Loading);
    let source = format!("[![bank.com]({MAP})](https://evil.example)\n");
    let shown = pictured(&source, move |_| state.get());
    for now in [
        ImageSource::Loading,
        flat(10, 10).into(),
        ImageSource::Failed,
    ] {
        state.set(now.clone());
        shown.settle();
        let links = shown.links();
        assert_eq!(links.len(), 1, "{now:?}: {links:?}");
        let to = Destination::external("https://evil.example").ok();
        assert_eq!(links["bank.com"], to, "{now:?}");
        assert!(says(&shown, "(evil.example)"), "{now:?}");
    }
}

#[test]
fn a_picture_that_arrives_draws_again_nothing_but_itself() {
    let (map, poster) = (signal(ImageSource::Loading), signal(ImageSource::Loading));
    let readings = signal(0);
    let asked: Rc<RefCell<Vec<String>>> = Rc::default();
    let noted = Rc::clone(&asked);
    let source = format!("# Plan\n\nWords.\n\n![A map]({MAP})\n\n![A poster]({POSTER})\n");
    let props = MarkdownProps::props()
        .source(Reactive::of(move || {
            readings.update(|readings| *readings += 1);
            source.clone()
        }))
        .image_source(move |picture: Picture| {
            noted.borrow_mut().push(picture.address.to_string());
            match &*picture.address {
                MAP => map.get(),
                _ => poster.get(),
            }
        });
    let shown = Shown::new(props.build());
    let ids = || -> Vec<_> {
        let heard = shown.heard().into_iter();
        heard
            .filter(|node| node.name != "A map")
            .map(|node| (node.name, node.id))
            .collect()
    };
    let (read, others) = (readings.peek(), ids());
    asked.borrow_mut().clear();
    map.set(flat(40, 20).into());
    shown.settle();
    assert_eq!(drawn_pictures(&shown), [(40.0, 20.0)]);
    assert_eq!(readings.peek(), read, "the text is not read again");
    assert_eq!(ids(), others, "what stands beside it is kept");
    assert!(asked.borrow().iter().all(|address| address == MAP));
}

/// A text of many lines under a picture, in a scroll 300 px tall.
fn scrolled(source: String, is_virtualized: bool, host: &Rc<Host>) -> Shown {
    let props = MarkdownProps::props()
        .source(source)
        .virtualized(is_virtualized)
        .image_source(host.source())
        .build();
    Shown::built(Size::new(600.0, 300.0), UriSchemes::default(), move || {
        let style = LayoutStyle::new().width(600.0).height(300.0);
        Ok(box_item(LayoutScrollArea::new_with(style, move |_| {
            markdown(props)
        })?))
    })
}

fn lines(count: usize) -> String {
    (1..=count)
        .map(|line| format!("Line {line}.\n\n"))
        .collect()
}

#[test]
fn a_picture_that_arrives_above_the_view_leaves_the_reader_where_they_were() {
    for is_virtualized in [false, true] {
        let host = Rc::new(Host::default());
        let source = format!("![A map]({MAP})\n\n{}", lines(60));
        let shown = scrolled(source, is_virtualized, &host);
        turn_until(&shown, || !host.asked().is_empty());
        shown.send(&Event::Scrolled {
            delta: ScrollDelta::Pixels { x: 0.0, y: -260.0 },
            x: 100.0,
            y: 100.0,
            delivery: Delivery::Direct,
        });
        let in_view = || {
            let heard = shown.heard().into_iter();
            let mut lines = heard.filter(|node| node.name.starts_with("Line"));
            let first = lines
                .find(|node| node.rect.y >= 0.0)
                .expect("lines are in view");
            (first.name, first.rect.y)
        };
        let before = in_view();
        assert_ne!(before.0, "Line 1.", "the view was scrolled");
        host.sends_picture(&shown, MAP, (40, 50));
        assert_eq!(in_view(), before, "virtualized: {is_virtualized}");
    }
}

#[test]
fn a_picture_far_from_the_view_is_not_asked_for_and_neither_is_one_that_is_copied() {
    let host = Rc::new(Host::default());
    let source = format!("{}![A map]({MAP})\n", lines(200));
    let shown = scrolled(source, true, &host);
    let first = shown
        .heard()
        .into_iter()
        .find(|node| node.role == Role::ScrollArea);
    shown.click(&first.expect("the scroll is heard"));
    shown.press_with_primary('a');
    assert!(shown.copied().ends_with("Line 200.\nA map"));
    telar::backend::drain_tasks();
    shown.settle();
    assert_eq!(host.asked(), [""; 0]);
}

#[test]
fn a_picture_is_copied_as_its_words_linked_to_it_whether_it_is_drawn_or_not() {
    let source = format!("First.\n\n![A map]({MAP})\n\nThe ![same]({MAP}) map.\n");
    let copied = |shown: Shown| {
        shown.click(&shown.heard()[0]);
        shown.press_with_primary('a');
        shown.copied_content()
    };
    let linked = copied(Shown::of(&source));
    assert_eq!(linked.text, "First.\nA map\nThe same map.");
    for state in [
        ImageSource::Loading,
        flat(10, 10).into(),
        ImageSource::Failed,
    ] {
        let drawn = copied(pictured(&source, move |_| state.clone()));
        assert_eq!(drawn, linked);
    }
}

#[test]
fn what_decodes_to_no_picture_is_one_that_cannot_be_had() {
    let host = Rc::new(Host::default());
    let shown = pictured(&format!("![A map]({MAP})\n"), host.source());
    host.sends(&shown, MAP, Ok(b"<html>".to_vec()));
    turn_until(&shown, || shown.links().contains_key("A map"));
    let empty = pictured("![A map](a)\n", |_| flat(0, 0).into());
    empty.node(Role::Drawing, "A map");
}
