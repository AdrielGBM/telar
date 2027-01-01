use std::collections::BTreeMap;

use telar_protocol::{AnchorLink, PageLink, Preferences, PrerenderState, STATE_VERSION, Surface};

use super::super::page::{Bootstrap, DEFAULT_TEMPLATE};
use super::*;

fn at(segments: &[&str]) -> PageLocation {
    PageLocation {
        segments: segments.iter().map(|segment| segment.to_string()).collect(),
        locale: None,
    }
}

fn written(pages: Vec<PageLocation>, locales: &[&str]) -> PrerenderedPage {
    PrerenderedPage {
        lang: Some(i18n_core::locale_tag!("es")),
        title: "Proyectos — Portafolio".to_string(),
        document: PageDocument {
            host_attributes_html: " data-telar=\"\" style=\"position:relative;\"".to_string(),
            head: "<style id=\"telar-reset\"></style>".to_string(),
            markup: "<main data-telar-id=\"4\">Hola</main>".to_string(),
        },
        state: PrerenderState {
            version: STATE_VERSION,
            location: Some("/es/projects".to_string()),
            locale: Some(i18n_core::locale_tag!("es")),
            preferences: Preferences::default(),
            surface: Surface::default(),
            signals: BTreeMap::new(),
        },
        shown: Some(at(&["projects"])),
        pages,
        dead_links: Vec::new(),
        anchor_links: Vec::new(),
        anchors: Vec::new(),
        locales: locales
            .iter()
            .map(|locale| i18n_core::LocaleTag::parse(locale).unwrap())
            .collect(),
        base_locale: locales
            .first()
            .map(|locale| i18n_core::LocaleTag::parse(locale).unwrap()),
        settled: true,
        unanswered: Vec::new(),
    }
}

/// An app that shows every reader the same.
impl<F: Fn(&PageRequest) -> Result<PrerenderedPage, String> + Sync> PageSource for F {
    fn page(&self, request: &PageRequest) -> Result<PrerenderedPage, String> {
        self(request)
    }

    fn views(
        &self,
        request: &PageRequest,
        _state: &PrerenderState,
        readers: &[Reader],
    ) -> Result<Vec<PageDocument>, String> {
        let document = self(request)?.document;
        Ok(readers.iter().map(|_| document.clone()).collect())
    }
}

/// An app of `pages` whose `members` page sends whoever opens it to sign in.
fn app(
    pages: Vec<PageLocation>,
    locales: &'static [&str],
) -> impl Fn(&PageRequest) -> Result<PrerenderedPage, String> + Sync {
    move |request| {
        let mut page = written(pages.clone(), locales);
        let PageRequest::At { location } = request else {
            page.shown = None;
            page.state.location = None;
            return Ok(page);
        };
        let is_refused = location.segments == ["members"];
        let shown = match is_refused {
            true => at(&["sign-in"]),
            false => location.clone(),
        };
        page.title = format!("Page /{}", shown.segments.join("/"));
        page.state.location = Some(format!("/{}", shown.segments.join("/")));
        page.shown = Some(shown);
        Ok(page)
    }
}

/// The site `run` writes, with what it says it wrote and where.
fn write(
    site: &Site,
    run: impl Fn(&PageRequest) -> Result<PrerenderedPage, String> + Sync,
) -> (tempfile::TempDir, SitePages) {
    let out = tempfile::tempdir().unwrap();
    std::fs::write(out.path().join("index.html"), "plain").unwrap();
    let pages = write_site(
        out.path(),
        &base(),
        DEFAULT_TEMPLATE,
        site,
        &PrerenderSection::default(),
        NonZeroUsize::MIN,
        run,
    )
    .unwrap();
    (out, pages)
}

fn read(out: &tempfile::TempDir, file: &str) -> Option<String> {
    std::fs::read_to_string(out.path().join(file)).ok()
}

fn base() -> Page {
    let mut page = Page::new(
        "portfolio",
        Bootstrap {
            glue: "app-0123456789ab.js".to_string(),
            module: "app_bg-ba9876543210.wasm".to_string(),
        },
    );
    page.lang = i18n_core::locale_tag!("en");
    page
}

#[test]
fn a_page_without_the_data_it_is_to_have_fails_the_build_and_is_named() {
    let answered = app(vec![at(&["projects"]), at(&["members"])], &[]);
    let out = tempfile::tempdir().unwrap();
    let error = write_site(
        out.path(),
        &base(),
        DEFAULT_TEMPLATE,
        &site(""),
        &PrerenderSection::default(),
        NonZeroUsize::MIN,
        |request: &PageRequest| {
            let mut page = answered(request)?;
            let is_asked = |name: &str| *request == asking_for(&at(&[name]));
            if is_asked("projects") || is_asked("members") {
                page.unanswered = vec!["`posts` 1: Missing".to_string()];
            }
            Ok(page)
        },
    )
    .expect_err("the build fails");
    assert_eq!(
        error, "1 page(s) could not be written with the data they are to have",
        "one the app never shows is no loss"
    );
    assert!(!out.path().join("projects").exists());

    let mut projects = written(Vec::new(), &[]);
    projects.unanswered = vec!["`posts` 1: Missing".to_string()];
    let said = unanswered_of(&[(at(&["projects"]), projects)], &written(Vec::new(), &[]));
    assert_eq!(
        said,
        ["the page at /projects is to have `posts` 1: Missing"]
    );
}

#[test]
fn every_page_is_written_once_and_the_root_always() {
    let pages = plan(&written(vec![at(&["projects"]), at(&["projects"])], &[]));
    assert_eq!(pages, [PageLocation::root(), at(&["projects"])]);
}

#[test]
fn every_page_is_written_in_every_locale_the_address_carries() {
    let pages = plan(&written(vec![at(&["projects"])], &["en", "es"]));
    assert_eq!(
        pages,
        [
            PageLocation::root().in_locale(&i18n_core::locale_tag!("en")),
            at(&["projects"]).in_locale(&i18n_core::locale_tag!("en")),
            PageLocation::root().in_locale(&i18n_core::locale_tag!("es")),
            at(&["projects"]).in_locale(&i18n_core::locale_tag!("es")),
        ]
    );
}

fn site(toml: &str) -> Site {
    let web: telar_project::WebSection = toml::from_str(toml).unwrap();
    Site::new(&web, Path::new("/nonexistent"), "portfolio").unwrap()
}

#[test]
fn a_page_takes_its_language_title_markup_and_state_from_what_the_app_wrote() {
    let location = at(&["projects"]).in_locale(&i18n_core::locale_tag!("es"));
    let html = page_for(
        &base(),
        &written(Vec::new(), &[]),
        &site(""),
        Some(&location),
        &SitePages::root_only(),
    )
    .render(DEFAULT_TEMPLATE)
    .unwrap();
    assert!(html.contains(r#"<html lang="es" dir="ltr">"#), "{html}");
    assert!(
        html.contains("<title>Proyectos — Portafolio</title>"),
        "{html}"
    );
    assert!(
        html.contains(r#"data-telar-renderer="dom" data-telar="" style="position:relative;"><main data-telar-id="4">Hola</main></div>"#),
        "{html}"
    );
    assert!(
        html.contains("<style id=\"telar-reset\"></style>"),
        "{html}"
    );
    assert!(html.contains(r#""location":"/es/projects""#), "{html}");
    assert!(
        html.contains(r#"import init from "/app-0123456789ab.js";"#),
        "{html}"
    );
}

#[test]
fn a_page_carries_its_description_canonical_and_alternates() {
    let site = site("origin = \"https://example.com\"");
    let pages = site_pages(&written(vec![at(&["projects"])], &["es", "en"]));
    let location = at(&["projects"]).in_locale(&i18n_core::locale_tag!("en"));
    let html = page_for(
        &base(),
        &written(Vec::new(), &[]),
        &site,
        Some(&location),
        &pages,
    )
    .render(DEFAULT_TEMPLATE)
    .unwrap();
    for tag in [
        r#"<link rel="canonical" href="https://example.com/en/projects/" />"#,
        r#"<link rel="alternate" href="https://example.com/es/projects/" hreflang="es" />"#,
        r#"<link rel="alternate" href="https://example.com/es/projects/" hreflang="x-default" />"#,
        r#"<meta property="og:title" content="Proyectos — Portafolio" />"#,
    ] {
        assert!(html.contains(tag), "{tag} in {html}");
    }
}

#[test]
fn the_page_for_a_missing_address_names_no_place_of_its_own() {
    let site = site("origin = \"https://example.com\"\nbase = \"/docs/\"");
    let page = page_for(
        &base(),
        &written(Vec::new(), &[]),
        &site,
        None,
        &SitePages::root_only(),
    );
    let html = page.render(DEFAULT_TEMPLATE).unwrap();
    assert!(!html.contains("canonical"), "{html}");
    assert!(html.contains(r#"<base href="/docs/" />"#), "{html}");
    assert!(
        html.contains(r#"import init from "/docs/app-0123456789ab.js";"#),
        "{html}"
    );
}

#[test]
fn the_pages_of_a_site_whose_addresses_carry_a_locale_fall_back_to_its_base_locale() {
    let mut root = written(vec![at(&["projects"])], &["en", "es"]);
    root.base_locale = Some(i18n_core::locale_tag!("es"));
    let pages = site_pages(&root);
    assert_eq!(pages.base_locale, Some(i18n_core::locale_tag!("es")));
    assert_eq!(pages.pages.len(), 4);
    assert!(!pages.pages.contains(&PageLocation::root()));

    let plain = site_pages(&written(vec![at(&["projects"]), at(&[".."])], &[]));
    assert_eq!(plain.base_locale, None);
    assert_eq!(plain.pages, [PageLocation::root(), at(&["projects"])]);
}

#[test]
fn a_page_the_app_leaves_for_another_is_not_written_nor_listed() {
    let site = site("origin = \"https://example.com\"");
    let (out, pages) = write(&site, app(vec![at(&["members"]), at(&["projects"])], &[]));
    assert_eq!(pages.pages, [PageLocation::root(), at(&["projects"])]);
    assert!(read(&out, "projects/index.html").is_some());
    assert_eq!(read(&out, "members/index.html"), None);
    let sitemap = site.sitemap(&pages).unwrap();
    assert!(!sitemap.contains("members"), "{sitemap}");
}

#[test]
fn a_page_skipped_in_every_locale_is_an_alternate_of_none() {
    let site = site("origin = \"https://example.com\"");
    let (out, pages) = write(
        &site,
        app(vec![at(&["members"]), at(&["projects"])], &["en", "es"]),
    );
    assert_eq!(pages.pages.len(), 4);
    let projects = read(&out, "es/projects/index.html").unwrap();
    assert!(projects.contains("/en/projects/"), "{projects}");
    assert!(!projects.contains("members"), "{projects}");
}

#[test]
fn what_is_said_of_a_skipped_page_names_where_the_app_went() {
    let location = at(&["members"]);
    let page = app(Vec::new(), &[])(&asking_for(&location)).unwrap();
    let said = skipped(&location, &page);
    for part in ["/members", "/sign-in", "`unlisted`"] {
        assert!(said.contains(part), "{part} in {said}");
    }
}

#[test]
fn a_root_the_app_leaves_is_the_plain_page() {
    let elsewhere = |locales: &'static [&str]| {
        move |request: &PageRequest| {
            let mut page = written(Vec::new(), locales);
            page.shown = matches!(request, PageRequest::At { .. }).then(|| at(&["sign-in"]));
            Ok(page)
        }
    };
    let (out, pages) = write(&site(""), elsewhere(&[]));
    assert!(pages.pages.is_empty());
    assert_eq!(read(&out, "index.html").as_deref(), Some("plain"));

    let (out, pages) = write(&site(""), elsewhere(&["en", "es"]));
    assert!(pages.pages.is_empty());
    let root = read(&out, "es/index.html").expect("the root page sends readers here");
    assert!(root.contains(r#"<html lang="es""#), "{root}");
    assert!(!root.contains("<main"), "{root}");
}

fn link(words: &str, address: &str) -> PageLink {
    PageLink {
        words: words.to_string(),
        address: address.to_string(),
    }
}

fn to_place(page: Option<PageLocation>, anchor: &str) -> AnchorLink {
    let path = page
        .as_ref()
        .map(|page| format!("/{}", page.segments.join("/")));
    AnchorLink {
        link: link(anchor, &format!("{}#{anchor}", path.unwrap_or_default())),
        page,
        anchor: anchor.to_string(),
    }
}

#[test]
fn an_address_with_no_page_is_told_once_with_the_page_and_the_link_it_is_on() {
    let mut home = written(Vec::new(), &[]);
    home.dead_links = vec![link("Old post", "/blog/old"), link("", "/blog/lost")];
    let mut projects = home.clone();
    projects.dead_links.push(link("Team", "/team"));
    let mut not_found = written(Vec::new(), &[]);
    not_found.dead_links = vec![link("Help", "/help")];
    let said = dead_links_of(
        &[(PageLocation::root(), home), (at(&["projects"]), projects)],
        &not_found,
    );
    assert_eq!(
        said,
        [
            "the page at /: the link \"Old post\" goes to /blog/old, which is no page of the app (and from 1 more page(s))",
            "the page at /: a link with no name goes to /blog/lost, which is no page of the app (and from 1 more page(s))",
            "the page at /projects: the link \"Team\" goes to /team, which is no page of the app",
            "the page for a missing address: the link \"Help\" goes to /help, which is no page of the app",
        ]
    );
}

#[test]
fn a_link_to_a_place_is_checked_against_the_names_of_the_page_it_is_on() {
    let mut home = written(Vec::new(), &[]);
    home.anchors = vec!["news".to_string()];
    home.anchor_links = vec![
        to_place(None, "news"),
        to_place(None, "gone"),
        to_place(Some(at(&["projects"])), "first"),
        to_place(Some(at(&["projects"])), "second"),
        to_place(Some(at(&["unlisted"])), "anything"),
    ];
    let mut projects = written(Vec::new(), &[]);
    projects.anchors = vec!["first".to_string()];
    let said = dead_links_of(
        &[(PageLocation::root(), home), (at(&["projects"]), projects)],
        &written(Vec::new(), &[]),
    );
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(said[0].contains("goes to #gone"), "{said:?}");
    assert!(said[1].contains("/projects#second"), "{said:?}");
}

#[test]
fn a_link_every_page_has_to_a_place_none_names_is_told_once() {
    let mut page = written(Vec::new(), &[]);
    page.anchor_links = vec![to_place(None, "top")];
    let mut named = page.clone();
    named.anchors = vec!["top".to_string()];
    let said = dead_links_of(
        &[
            (PageLocation::root(), named),
            (at(&["projects"]), page.clone()),
            (at(&["team"]), page.clone()),
        ],
        &page,
    );
    assert_eq!(
        said,
        [
            "the page at /projects: the link \"top\" goes to #top, and no place on that page is named `top` (and from 2 more page(s))"
        ]
    );
}

#[test]
fn a_dead_link_fails_the_build_only_where_the_project_denies_them() {
    let run = |_: &PageRequest| {
        let mut page = written(Vec::new(), &[]);
        page.shown = None;
        page.dead_links = vec![link("Old post", "/blog/old")];
        Ok(page)
    };
    let write = |dead_links| {
        let out = tempfile::tempdir().unwrap();
        write_site(
            out.path(),
            &base(),
            DEFAULT_TEMPLATE,
            &site(""),
            &PrerenderSection {
                dead_links: Some(dead_links),
                ..PrerenderSection::default()
            },
            NonZeroUsize::MIN,
            run,
        )
    };
    assert!(write(DeadLinks::Warn).is_ok());
    let refused = write(DeadLinks::Deny).expect_err("the build fails");
    assert!(refused.contains("1 link(s)"), "{refused}");
}

/// Every file under `dir` by its path within it, with what it holds.
fn files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(at) = dirs.pop() {
        for entry in std::fs::read_dir(at).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
                continue;
            }
            let name = path.strip_prefix(dir).unwrap().to_path_buf();
            found.insert(name, std::fs::read(&path).unwrap());
        }
    }
    found
}

#[test]
fn a_site_is_the_same_files_however_many_pages_are_run_at_once() {
    let listed: Vec<PageLocation> = (0..40)
        .map(|n| at(&["item", &n.to_string()]))
        .chain([at(&["members"])])
        .collect();
    let site = site("origin = \"https://example.com\"");
    let write = |threads: usize| {
        let out = tempfile::tempdir().unwrap();
        let pages = write_site(
            out.path(),
            &base(),
            DEFAULT_TEMPLATE,
            &site,
            &PrerenderSection::default(),
            NonZeroUsize::new(threads).unwrap(),
            app(listed.clone(), &["en", "es"]),
        );
        (files(out.path()), pages.unwrap())
    };
    let (files, pages) = write(1);
    assert_eq!(files.len(), 2 * 41 + 2, "every page, the root and the 404");
    assert_eq!(write(8), (files, pages));
}

/// An app that is dark for whoever prefers it, and has a menu on a phone.
struct Adapting;

impl PageSource for Adapting {
    fn page(&self, request: &PageRequest) -> Result<PrerenderedPage, String> {
        app(Vec::new(), &[])(request)
    }

    fn views(
        &self,
        request: &PageRequest,
        _state: &PrerenderState,
        readers: &[Reader],
    ) -> Result<Vec<PageDocument>, String> {
        let written = self.page(request)?.document;
        let shown = |reader: &Reader| {
            let is_dark = reader.preferences.color_scheme == Some(platform_core::ColorScheme::Dark);
            let color = if is_dark { "white" } else { "black" };
            let menu = match reader.surface.width < 768 {
                true => "<nav data-telar-id=\"9\">Menú</nav>",
                false => "",
            };
            PageDocument {
                markup: format!(
                    "<main data-telar-id=\"4\" style=\"color:{color}\">Hola</main>{menu}"
                ),
                ..written.clone()
            }
        };
        Ok(readers.iter().map(shown).collect())
    }
}

#[test]
fn a_page_carries_what_fits_it_to_every_reader_ahead_of_its_other_styles() {
    let out = tempfile::tempdir().unwrap();
    let settings = PrerenderSection::default();
    write_site(
        out.path(),
        &base(),
        DEFAULT_TEMPLATE,
        &site(""),
        &settings,
        NonZeroUsize::MIN,
        Adapting,
    )
    .unwrap();
    for file in ["index.html", "404.html"] {
        let html = read(&out, file).unwrap();
        let fits = html.find("<style id=\"telar-readers\">").expect(file);
        assert!(fits < html.find("<style id=\"telar-reset\">").unwrap());
        assert!(html.contains(
            "@media (prefers-color-scheme:dark){[data-telar-id=\"4\"]{color:white!important}}"
        ));
        assert!(!html.contains("Menú"), "what the page lacks is only told");
    }
}

#[test]
fn a_page_for_one_reader_alone_is_written_as_it_is() {
    let out = tempfile::tempdir().unwrap();
    let settings = PrerenderSection {
        widths: Some(vec![1280]),
        color_schemes: Some(vec![platform_core::ColorScheme::Light]),
        ..PrerenderSection::default()
    };
    write_site(
        out.path(),
        &base(),
        DEFAULT_TEMPLATE,
        &site(""),
        &settings,
        NonZeroUsize::MIN,
        Adapting,
    )
    .unwrap();
    assert!(!read(&out, "index.html").unwrap().contains("telar-readers"));
}

#[test]
fn the_prerender_host_build_forwards_the_cargo_arguments_verbatim() {
    let passthrough: Vec<String> = ["--package=site", "-r", "--features=analytics"]
        .map(str::to_string)
        .to_vec();
    assert_eq!(
        host_binary_args(&passthrough, &["--no-default-features".to_string()]),
        [
            "build",
            "--bins",
            "--package=site",
            "-r",
            "--features=analytics",
            "--no-default-features",
            "--features",
            "telar/prerender",
            "--message-format=json",
        ]
    );
}
