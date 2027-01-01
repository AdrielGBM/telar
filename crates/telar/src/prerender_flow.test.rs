//! A page written ahead of time is the page the runner builds: the same inputs give the same tree, the same layout nodes and so the same element ids, whichever of the two built it.

#![cfg(not(target_arch = "wasm32"))]

use std::convert::Infallible;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use platform_headless::HeadlessPlatform;
use renderer_record::{Recording, RecordingFactory};
use telar::backend::run_with_platform_and_renderer;
use telar::remote::{Failure, Keep, Policy, Retry};
use telar::{
    Adoption, App, AppConfig, AppPathsProvider, Color, Container, Declared, Destination, Fetch,
    HistoryFollower, LayoutItem, LayoutStyle, Location, LocationFormat, NoPaths, PageAnchor,
    RectStyle, Role, SizeDimension, Span, StyledContainer, SystemPreferences, Text, TextStyle,
    follow_location_history, follow_location_locale, hot_signal, location_history, prerender_page,
    remote, replace_location, reset_layout_runtime, run_on_worker,
};
use telar_protocol::{
    PageLocation, PageRequest, Preferences, PrerenderRequest, PrerenderedPage, Surface,
};

const WIDTH: u32 = 640;
const HEIGHT: u32 = 480;

// Every test here writes under the same base: the location format a page is written in is one for the whole process.
const BASE: &str = "/site/";

struct Site;

impl App for Site {
    fn root(&self) -> Box<dyn LayoutItem> {
        reset_layout_runtime();
        if location_history().last() == Some(&Location::root().segment("members")) {
            replace_location(
                Location::root()
                    .segment("sign-in")
                    .with_param("to", "/members"),
            );
        }
        let page = location_history().last().cloned().unwrap_or_default();
        let visits = hot_signal("site::visits", 3u32);
        let heading = Text::new(
            move || format!("Page /{}", page.segments().join("/")),
            LayoutStyle::new(),
            || TextStyle::new(24.0, Color::BLACK),
        )
        .unwrap();
        let body = Text::new(
            move || format!("Welcome & <hello>, visit {}", visits.get()),
            LayoutStyle::new(),
            || TextStyle::new(16.0, Color::BLACK),
        )
        .unwrap();
        let section = Container::new(LayoutStyle::new().flex_column(), vec![Box::new(body)])
            .unwrap()
            .role(Role::Section);
        let home = Text::new(
            || "Home".to_string(),
            LayoutStyle::new(),
            || TextStyle::new(16.0, Color::BLACK),
        )
        .unwrap();
        let link = StyledContainer::new(
            LayoutStyle::new(),
            |_| RectStyle::default(),
            vec![Box::new(home)],
        )
        .unwrap()
        .to(|| Location::root().segment("docs"));
        let main = Container::new(
            LayoutStyle::new()
                .flex_column()
                .width(SizeDimension::Percent(1.0))
                .height(SizeDimension::Percent(1.0)),
            vec![Box::new(heading), Box::new(section), Box::new(link)],
        )
        .unwrap()
        .role(Role::Main);
        Box::new(main)
    }

    fn clear_color(&self) -> Option<Color> {
        Some(Color::WHITE)
    }
}

fn request(page: PageRequest) -> PrerenderRequest {
    PrerenderRequest {
        out: std::env::temp_dir().join("telar-prerender-flow.json"),
        page,
        surface: Surface {
            width: WIDTH,
            height: HEIGHT,
        },
        preferences: Preferences {
            color_scheme: Some(telar::ColorScheme::Light),
            ..Preferences::default()
        },
        base: BASE.to_string(),
        wait: 10,
        views: None,
    }
}

fn docs() -> PageRequest {
    PageRequest::At {
        location: PageLocation {
            segments: vec!["docs".to_string()],
            locale: None,
        },
    }
}

fn identity() -> telar::AppIdentity {
    telar::AppIdentity::new(
        "telar-prerender-test",
        telar::AppId::for_package("telar-prerender-test"),
    )
}

fn written(page: PageRequest) -> PrerenderedPage {
    prerender_page(AppConfig::default(), Site, identity(), &request(page))
}

/// The ids a document's elements carry, in document order.
fn ids_in(markup: &str) -> Vec<u64> {
    markup
        .split("data-telar-id=\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next()?.parse().ok())
        .collect()
}

/// The ids of the boxes a frame opens, in the order it opens them, which is document order.
fn ids_of(commands: &[telar::DrawCommand]) -> Vec<u64> {
    commands
        .iter()
        .filter_map(|command| match command {
            telar::DrawCommand::PushElement { element } => Some(element.id.0),
            _ => None,
        })
        .collect()
}

#[test]
fn the_runner_builds_the_tree_the_page_was_written_from() {
    let page = written(docs());
    assert!(page.settled);
    let prerendered = ids_in(&page.document.markup);
    assert!(prerendered.len() >= 4, "{}", page.document.markup);

    let recording = Recording::new();
    let at = LocationFormat::root().parse("/docs").unwrap();
    run_with_platform_and_renderer::<_, _, _, ()>(
        HeadlessPlatform::new(WIDTH, HEIGHT)
            .as_document()
            .with_location([at])
            .with_system_preferences(SystemPreferences {
                color_scheme: Some(telar::ColorScheme::Light),
                ..SystemPreferences::default()
            })
            .with_frames(3),
        RecordingFactory::new(recording.clone(), Arc::new(renderer_text::ShaperMetrics)),
        AppConfig::default(),
        Arc::new(NoPaths) as Arc<dyn AppPathsProvider>,
        Site,
        identity(),
    )
    .expect("headless run failed");

    let frame = recording.last_frame().expect("the runner drew a frame");
    assert_eq!(ids_of(&frame.commands), prerendered);
}

#[test]
fn the_same_inputs_write_the_same_page() {
    let first = written(docs());
    let second = written(docs());
    assert_eq!(first, second);
}

#[test]
fn a_page_carries_what_it_was_built_from() {
    let page = written(docs());
    assert_eq!(page.state.location.as_deref(), Some("/docs"));
    assert_eq!(page.state.surface.width, WIDTH);
    assert_eq!(
        page.state.preferences.color_scheme,
        Some(telar::ColorScheme::Light)
    );
    assert_eq!(
        page.state.signals.get("site::visits").map(String::as_str),
        Some("3")
    );
    assert!(
        page.document.markup.contains("Page /docs"),
        "{}",
        page.document.markup
    );
    assert!(
        page.document.markup.contains("Welcome &amp; &lt;hello&gt;"),
        "{}",
        page.document.markup
    );
    assert!(
        page.document.markup.starts_with("<main data-telar-id="),
        "{}",
        page.document.markup
    );
    assert!(page.document.head.starts_with("<style id=\"telar-reset\">"));
    assert!(
        page.document.host_attributes_html.contains(
            " style=\"position:relative;anchor-name:--telar-host;background-color:#ffffff;"
        ),
        "{}",
        page.document.host_attributes_html
    );
}

#[test]
fn the_page_for_an_address_with_none_names_no_location() {
    let page = written(PageRequest::NotFound);
    assert_eq!(page.state.location, None);
    assert!(!page.document.markup.is_empty());
}

#[test]
fn a_page_whose_address_the_app_leaves_says_which_it_went_to() {
    let asked = PageLocation {
        segments: vec!["members".to_string()],
        locale: None,
    };
    let page = written(PageRequest::At {
        location: asked.clone(),
    });
    assert!(page.is_elsewhere(&asked));
    assert_eq!(page.state.location.as_deref(), Some("/sign-in?to=/members"));
    let PageRequest::At {
        location: docs_page,
    } = docs()
    else {
        unreachable!()
    };
    assert!(!written(docs()).is_elsewhere(&docs_page));
}

#[test]
fn a_page_links_under_the_base_it_is_served_at() {
    let page = written(docs());
    assert!(
        page.document.markup.contains("href=\"/site/docs\""),
        "{}",
        page.document.markup
    );
    assert_eq!(page.state.location.as_deref(), Some("/docs"));
    assert_eq!(page.base_locale, None);
}

#[test]
fn a_page_says_which_locale_its_address_falls_back_to() {
    follow_location_locale(
        [telar::locale_tag!("en"), telar::locale_tag!("es")],
        telar::locale_tag!("es"),
    );
    let page = written(docs());
    assert_eq!(
        page.locales,
        [telar::locale_tag!("en"), telar::locale_tag!("es")]
    );
    assert_eq!(page.base_locale, Some(telar::locale_tag!("es")));
    assert_eq!(page.state.location.as_deref(), Some("/es/docs"));
    assert!(
        page.document.markup.contains("href=\"/site/es/docs\""),
        "{}",
        page.document.markup
    );
}

/// Why an edition may not arrive.
#[derive(Clone, Debug, PartialEq)]
enum PressError {
    Late,
    Withdrawn,
}

impl Failure for PressError {
    fn retry(&self) -> Retry {
        match self {
            Self::Late => Retry::After(Duration::from_millis(80)),
            Self::Withdrawn => Retry::Never,
        }
    }
}

/// An edition of a paper: the first arrives after a while, the second late, the third was withdrawn and the fourth never comes.
#[derive(Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
struct Edition(u32);

impl Fetch for Edition {
    type Data = String;
    type Error = PressError;

    async fn fetch(self) -> Result<String, PressError> {
        static IS_PRINTED: AtomicBool = AtomicBool::new(false);
        let printing = |_: &telar::Canceled| std::thread::sleep(Duration::from_millis(40));
        run_on_worker(printing).await;
        match self.0 {
            1 => Ok("Storm in town".to_owned()),
            2 if IS_PRINTED.swap(true, Ordering::Relaxed) => Ok("Calm again".to_owned()),
            2 => Err(PressError::Late),
            3 => Err(PressError::Withdrawn),
            _ => std::future::pending().await,
        }
    }

    fn policy() -> Policy<Self> {
        Policy::new().keep(Keep::named("edition", 1).in_pages())
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Weather;

impl Fetch for Weather {
    type Data = String;
    type Error = Infallible;

    async fn fetch(self) -> Result<String, Infallible> {
        panic!("a build asks nobody but for what its pages are to have")
    }
}

struct Paper(u32);

impl App for Paper {
    fn root(&self) -> Box<dyn LayoutItem> {
        reset_layout_runtime();
        let number = self.0;
        let (edition, weather) = (remote(move || Edition(number)), remote(|| Weather));
        let line = move || {
            let news = edition
                .data()
                .map_or("No news".to_owned(), |news| (*news).clone());
            let sky = weather
                .data()
                .map_or("Asking for the weather".to_owned(), |sky| (*sky).clone());
            format!("{news}. {sky}")
        };
        let style = || TextStyle::new(16.0, Color::BLACK);
        Box::new(Text::new(line, LayoutStyle::new(), style).unwrap())
    }
}

fn paper(number: u32, wait: u64) -> PrerenderedPage {
    let request = PrerenderRequest {
        wait,
        ..request(docs())
    };
    prerender_page(AppConfig::default(), Paper(number), identity(), &request)
}

#[test]
fn a_page_is_written_with_the_data_it_is_to_have_and_shows_the_rest_loading() {
    let page = paper(1, 10);
    assert_eq!(page.unanswered, [""; 0]);
    assert!(
        page.document
            .markup
            .contains("Storm in town. Asking for the weather"),
        "{}",
        page.document.markup
    );
    let held = &page.state.signals["@telar/remote"];
    assert!(held.contains("Storm in town"), "{held}");
}

#[test]
fn a_page_waits_for_what_is_asked_for_again() {
    let page = paper(2, 10);
    assert_eq!(page.unanswered, [""; 0]);
    assert!(
        page.document.markup.contains("Calm again"),
        "{}",
        page.document.markup
    );
}

#[test]
fn a_page_says_what_it_could_not_have_and_why() {
    assert_eq!(paper(3, 10).unanswered, ["`edition` 3: Withdrawn"]);
}

#[test]
fn a_page_waits_no_longer_than_it_is_told_to() {
    assert_eq!(paper(4, 1).unanswered, ["`edition` 4: no answer in 1 s"]);
}

/// Follows the address with two pages, `/` and `/docs`.
struct TwoPages;

impl HistoryFollower for TwoPages {
    fn adopt(&self, _history: &[Location]) -> Adoption {
        Adoption::Shown
    }

    fn push(&self, _location: &Location) -> bool {
        false
    }

    fn replace(&self, _location: &Location) -> bool {
        false
    }

    fn back(&self) -> bool {
        false
    }

    fn can_back(&self) -> bool {
        false
    }

    fn has_page(&self, location: &Location) -> bool {
        location.segments().is_empty() || location.segments() == ["docs"]
    }
}

/// A page of links: to pages the app has and has not, to places, out of the app, and among the words of a text.
struct Linked;

impl App for Linked {
    fn root(&self) -> Box<dyn LayoutItem> {
        reset_layout_runtime();
        follow_location_history(Rc::new(TwoPages));
        let words = |text: &'static str| {
            let style = || TextStyle::new(16.0, Color::BLACK);
            Text::new(move || text.to_string(), LayoutStyle::new(), style).unwrap()
        };
        let link = |text: &'static str, to: Destination| {
            let content: Vec<Box<dyn LayoutItem>> = vec![Box::new(words(text))];
            StyledContainer::new(LayoutStyle::new(), |_| RectStyle::default(), content)
                .unwrap()
                .to(move || to.clone())
        };
        let page = |name: &str| Location::root().segment(name);
        let sentence = Text::spanned(
            || "Read the old guide first".to_string(),
            || {
                let guide = Destination::Route(Location::root().segment("guide"));
                vec![Span::new(5..18, Declared::default()).linking_to(guide)]
            },
            LayoutStyle::new(),
            || TextStyle::new(16.0, Color::BLACK),
        )
        .unwrap();
        let children: Vec<Box<dyn LayoutItem>> = vec![
            Box::new(link("Docs", Destination::Route(page("docs")))),
            Box::new(link("Blog", Destination::Route(page("blog")))),
            Box::new(link(
                "Install",
                Destination::Route(page("docs").with_fragment("install")),
            )),
            Box::new(link("Top", telar::page_anchor("top"))),
            Box::new(link(
                "Elsewhere",
                telar::external("https://example.com").unwrap(),
            )),
            Box::new(sentence),
            Box::new(words("The top").page_anchor(|| "top")),
        ];
        Box::new(Container::new(LayoutStyle::new().flex_column(), children).unwrap())
    }
}

#[test]
fn a_page_says_which_of_its_links_lead_to_no_page_and_which_to_a_place() {
    let config = AppConfig::default();
    let page = prerender_page(config, Linked, identity(), &request(docs()));
    let dead: Vec<(&str, &str)> = page
        .dead_links
        .iter()
        .map(|link| (link.words.as_str(), link.address.as_str()))
        .collect();
    assert_eq!(
        dead,
        [("Blog", "/site/blog"), ("the old guide", "/site/guide")]
    );
    let places: Vec<(Option<&[String]>, &str)> = page
        .anchor_links
        .iter()
        .map(|link| {
            let page = link.page.as_ref().map(|page| page.segments.as_slice());
            (page, link.anchor.as_str())
        })
        .collect();
    let docs = ["docs".to_string()];
    assert_eq!(places, [(Some(&docs[..]), "install"), (None, "top")]);
    assert_eq!(page.anchor_links[1].link.address, "#top");
    assert_eq!(page.anchors, ["top"]);
}

/// Shows the time of day it is built at.
struct Dated;

impl App for Dated {
    fn root(&self) -> Box<dyn LayoutItem> {
        reset_layout_runtime();
        let built = format!("Built at {:?}", telar::wall_now());
        let shown = Text::new(
            move || built.clone(),
            LayoutStyle::new(),
            || TextStyle::new(16.0, Color::BLACK),
        );
        Box::new(shown.unwrap())
    }
}

#[test]
fn a_page_is_written_at_the_same_date_whenever_it_is_built() {
    let write = || {
        let config = AppConfig::default();
        prerender_page(config, Dated, identity(), &request(docs()))
    };
    let first = write();
    telar::testing::advance_clock(std::time::Duration::from_secs(60 * 60 * 24));
    assert_eq!(write().document.markup, first.document.markup);
    assert!(
        first.document.markup.contains("Built at"),
        "{}",
        first.document.markup
    );
}
