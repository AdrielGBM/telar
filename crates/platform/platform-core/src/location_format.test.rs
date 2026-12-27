use super::*;

fn projects() -> Location {
    Location::from_segments(["es", "projects"])
}

#[test]
fn the_root_is_the_base_itself() {
    assert_eq!(LocationFormat::root().format(&Location::root()), "/");
    assert_eq!(
        LocationFormat::new("portfolio").format(&Location::root()),
        "/portfolio/"
    );
}

#[test]
fn every_spelling_of_a_base_means_the_same_directory() {
    for base in [
        "portfolio",
        "/portfolio",
        "portfolio/",
        "/portfolio/",
        " /portfolio// ",
    ] {
        assert_eq!(LocationFormat::new(base).base(), "/portfolio/", "{base:?}");
    }
    assert_eq!(LocationFormat::new("").base(), "/");
    assert_eq!(LocationFormat::new("/").base(), "/");
}

#[test]
fn segments_params_and_fragment_are_written_in_uri_order() {
    let location = projects()
        .with_param("tag", "rust")
        .with_param("page", "2")
        .with_fragment("telar");
    assert_eq!(
        LocationFormat::root().format(&location),
        "/es/projects?tag=rust&page=2#telar"
    );
}

#[test]
fn a_trailing_slash_is_written_only_below_the_root() {
    let format = LocationFormat::new("/site").with_trailing_slash(true);
    assert_eq!(format.format(&projects()), "/site/es/projects/");
    assert_eq!(format.format(&Location::root()), "/site/");
    assert_eq!(
        format.format(&Location::from_segments(["es"]).with_fragment("top")),
        "/site/es/#top"
    );
}

#[test]
fn reserved_characters_are_escaped_where_they_would_be_misread() {
    let location = Location::from_segments(["a/b", "c d", "ñ"])
        .with_param("q", "1+1=2&more")
        .with_fragment("x y");
    let written = LocationFormat::root().format(&location);
    assert_eq!(written, "/a%2Fb/c%20d/%C3%B1?q=1%2B1%3D2%26more#x%20y");
    assert_eq!(LocationFormat::root().parse(&written), Some(location));
}

#[test]
fn what_is_written_reads_back_under_any_base() {
    let location = projects()
        .with_param("tag", "a")
        .with_param("tag", "b")
        .with_fragment("section-2");
    for format in [
        LocationFormat::root(),
        LocationFormat::new("/portfolio"),
        LocationFormat::new("deep/base").with_trailing_slash(true),
    ] {
        let written = format.format(&location);
        assert_eq!(format.parse(&written), Some(location.clone()), "{written}");
        assert_eq!(
            format.parse(&format.format(&Location::root())),
            Some(Location::root())
        );
    }
}

#[test]
fn a_path_outside_the_base_names_no_location() {
    let format = LocationFormat::new("/portfolio");
    assert_eq!(format.parse("/other/es"), None);
    assert_eq!(format.parse("/portfolios/es"), None);
    assert_eq!(format.parse("/portfolio"), Some(Location::root()));
}

#[test]
fn an_absolute_uri_loses_its_scheme_and_authority() {
    let format = LocationFormat::root();
    for uri in [
        "https://example.com/es/projects",
        "myapp:/es/projects",
        "myapp://open/es/projects",
    ] {
        assert_eq!(format.parse(uri), Some(projects()), "{uri}");
    }
    assert_eq!(
        format.parse("https://example.com?x=1"),
        Some(Location::root().with_param("x", "1"))
    );
}

#[test]
fn a_relative_reference_is_read_against_the_base() {
    assert_eq!(
        LocationFormat::new("/portfolio").parse("es/projects"),
        Some(projects())
    );
}

#[test]
fn empty_segments_params_and_fragments_are_not_locations() {
    let format = LocationFormat::root();
    assert_eq!(format.parse("//es///projects/"), Some(projects()));
    assert_eq!(format.parse("/?&&#"), Some(Location::root()));
    assert_eq!(
        format.parse("/?flag"),
        Some(Location::root().with_param("flag", ""))
    );
}

#[test]
fn a_plus_in_a_query_is_a_space_and_in_a_path_is_itself() {
    assert_eq!(
        LocationFormat::root().parse("/c++?q=a+b"),
        Some(Location::from_segments(["c++"]).with_param("q", "a b"))
    );
}

#[test]
fn a_broken_escape_is_kept_as_written() {
    assert_eq!(
        LocationFormat::root().parse("/100%/%zz"),
        Some(Location::from_segments(["100%", "%zz"]))
    );
}

#[test]
fn a_locale_is_the_first_segment_and_its_root_a_directory() {
    let format = LocationFormat::new("/portfolio");
    assert_eq!(
        format.format(&Location::root().with_locale(semantics_core::locale_tag!("es"))),
        "/portfolio/es/"
    );
    assert_eq!(
        format.format(
            &Location::from_segments(["projects"])
                .with_locale(semantics_core::locale_tag!("en"))
                .with_fragment("telar")
        ),
        "/portfolio/en/projects#telar"
    );
    assert_eq!(
        format.with_trailing_slash(true).format(
            &Location::from_segments(["projects"]).with_locale(semantics_core::locale_tag!("en"))
        ),
        "/portfolio/en/projects/"
    );
}

#[test]
fn a_locale_is_read_back_only_where_the_format_ships_it() {
    let format = LocationFormat::new("/portfolio").with_locales([
        semantics_core::locale_tag!("es"),
        semantics_core::locale_tag!("en"),
    ]);
    for written in ["/portfolio/es/", "/portfolio/es", "/portfolio/ES/"] {
        assert_eq!(
            format.parse(written),
            Some(Location::root().with_locale(semantics_core::locale_tag!("es"))),
            "{written:?}"
        );
    }
    let deep = Location::from_segments(["projects"])
        .with_locale(semantics_core::locale_tag!("en"))
        .with_param("tag", "rust")
        .with_fragment("telar");
    assert_eq!(format.parse(&format.format(&deep)), Some(deep));
    assert_eq!(
        format.parse("/portfolio/fr/projects"),
        Some(Location::from_segments(["fr", "projects"])),
        "a locale the app does not ship is a segment like any other"
    );
    assert_eq!(
        LocationFormat::new("/portfolio").parse("/portfolio/es/projects"),
        Some(Location::from_segments(["es", "projects"])),
        "an app whose addresses carry no locale reads none"
    );
    assert_eq!(
        LocationFormat::root()
            .with_locales([
                semantics_core::locale_tag!("es"),
                semantics_core::locale_tag!("en")
            ])
            .parse("myapp://open/en/projects"),
        Some(Location::from_segments(["projects"]).with_locale(semantics_core::locale_tag!("en")))
    );
}

#[test]
fn a_location_has_an_absolute_address_only_where_the_app_is_served_at_an_origin() {
    let format = LocationFormat::new("/portfolio");
    assert_eq!(format.absolute(&projects()), None);
    let absolute = |origin: &str| format.clone().with_origin(origin).absolute(&projects());
    assert_eq!(
        absolute("https://example.com").map(|uri| uri.to_string()),
        Some("https://example.com/portfolio/es/projects".to_owned())
    );
    assert_eq!(absolute("null"), None, "a page with no origin of its own");
}
