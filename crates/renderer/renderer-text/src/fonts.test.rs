use renderer_core::{Color, FontFamily, FontWeight, TextMetrics, TextStyle};

use super::*;
use crate::TextShaper;

const TEST_FACE: &[u8] = include_bytes!("../test-fonts/TelarTest.ttf");

// One test rather than several: the installed database is process-wide, so separate tests would race.
#[test]
fn the_database_only_grows_and_every_shaper_takes_a_face_that_arrives() {
    let _installing = FACES_STABLE
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    // A family nothing resolves to and faces nothing can read, so every install changes which `Fonts` is in force without changing a face — the tests measuring text beside this keep measuring the same widths.
    let named = FontConfig {
        sans_serif_family_candidates: vec!["a family no system has".to_string()],
        ..FontConfig::default()
    };
    let installed = install(named.clone());
    assert!(
        Arc::ptr_eq(&installed, &install(named.clone())),
        "the same configuration twice must load nothing and replace nothing"
    );
    assert!(
        Arc::ptr_eq(&installed, &install(FontConfig::default())),
        "a default-configured shaper built after the application's must shape in the application's fonts rather than throw them away"
    );

    let one = FontConfig {
        faces: vec![FontAsset::file("/nonexistent/one.ttf")],
        ..named.clone()
    };
    let two = FontConfig {
        faces: vec![FontAsset::file("/nonexistent/two.ttf")],
        ..named.clone()
    };
    install(one.clone());
    let both = install(two);
    assert!(
        Arc::ptr_eq(&both, &install(one)),
        "a shaper naming faces already read must find them, and must not cost another shaper the ones it added"
    );

    let stack = TextStyle::new(16.0, Color::BLACK).with_font_family(FontFamily::stack([
        FontFamily::Named("Telar Declared".into()),
        FontFamily::Monospace,
    ]));
    let mut drawing = TextShaper::new();
    assert!(!drawing.family_available("Telar Declared"));
    let fallback = drawing.measure_text("Wide Words", None, 1000.0, &stack);

    let generation = crate::ShaperMetrics.generation();
    let arrived = add_faces(vec![
        FontAsset::embedded(TEST_FACE)
            .named("Telar Declared")
            .with_weight(FontWeight::range(100, 900).unwrap()),
    ]);
    assert_eq!(
        arrived.families(),
        both.families(),
        "a face that arrives must not take the default family away from the configuration that chose it"
    );
    assert!(
        crate::ShaperMetrics.generation() > generation,
        "layout must hear that its measurements may be stale"
    );
    assert!(
        drawing.family_available("Telar Declared"),
        "a shaper built before the face arrived must take it, answering to the family its declaration named"
    );
    assert!(
        drawing.family_available("Telar Test"),
        "and to the family the file itself declares"
    );
    assert!(crate::font_family_available("Telar Declared"));
    assert!(!both.family_names().contains(&"Telar Declared".to_string()));
    assert!(
        crate::font_families().contains(&"Telar Declared".to_string()),
        "the list is read from the database text resolves in, so a face that arrives is offered"
    );
    assert!(
        std::ptr::eq(arrived.family_names(), arrived.family_names()),
        "and read out of it once"
    );
    let resolved = drawing.measure_text("Wide Words", None, 1000.0, &stack);
    assert_ne!(
        resolved, fallback,
        "the stack must re-resolve to the face that arrived rather than keep the fallback it cached"
    );

    let generation = crate::ShaperMetrics.generation();
    let again = add_faces(vec![
        FontAsset::embedded(TEST_FACE)
            .named("Telar Declared")
            .with_weight(FontWeight::range(100, 900).unwrap()),
    ]);
    assert!(Arc::ptr_eq(&arrived, &again));
    assert_eq!(
        crate::ShaperMetrics.generation(),
        generation,
        "a face already loaded changes no measurement"
    );
}

#[test]
fn a_file_that_is_not_there_loads_nothing_rather_than_failing() {
    let mut database = FaceDatabase::default();
    assert!(load_asset(&mut database, &FontAsset::file("/nonexistent/face.ttf")).is_empty());
}

#[test]
fn a_declared_family_style_and_weight_are_what_the_face_answers_to() {
    let mut database = FaceDatabase::default();
    let asset = FontAsset::embedded(TEST_FACE)
        .named("Display")
        .with_style(renderer_core::FontStyle::Italic)
        .with_weight(FontWeight::fixed(700).unwrap());
    let ids = load_asset(&mut database, &asset);
    let face = database.db.face(ids[0]).unwrap();
    assert_eq!(face.families[0].0, "Display");
    assert!(face.families.iter().any(|(name, _)| name == "Telar Test"));
    assert_eq!(face.style, fontdb::Style::Italic);
    assert_eq!(face.weight, fontdb::Weight(700));
}

#[test]
fn families_are_listed_sorted_once_each_without_the_ones_a_platform_hides() {
    let mut database = FaceDatabase::default();
    for (family, weight) in [
        ("Display", 400),
        (".LastResort", 400),
        ("Display", 700),
        ("Alpha", 400),
        ("  ", 400),
    ] {
        load_asset(
            &mut database,
            &FontAsset::embedded(TEST_FACE)
                .named(family)
                .with_weight(FontWeight::fixed(weight).unwrap()),
        );
    }
    assert_eq!(listed_families(&database.db), ["Alpha", "Display"]);
}

#[test]
fn only_the_faces_given_are_loaded_and_the_default_face_is_routed_to_the_first() {
    let _installing = FACES_STABLE
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let declared = || {
        vec![
            FontAsset::embedded(TEST_FACE)
                .named("Snapshot Face")
                .with_weight(FontWeight::range(100, 900).unwrap()),
        ]
    };
    let mut slot = None;
    let generation = AtomicU64::new(0);
    let fonts = install_only_into(&mut slot, &generation, declared(), Vec::new()).unwrap();
    assert_eq!(
        fonts.family_names(),
        ["Snapshot Face".to_string()],
        "nothing but the declared face is loaded"
    );
    assert_eq!(fonts.families(), ["Snapshot Face".to_string()]);
    assert!(
        Arc::ptr_eq(
            &fonts,
            &install_only_into(&mut slot, &generation, declared(), Vec::new()).unwrap()
        ),
        "the same faces again load nothing and replace nothing"
    );

    add_into(
        &mut slot,
        &generation,
        FaceSources {
            faces: vec![FontAsset::file("/nonexistent/other.ttf")],
            ..FaceSources::none()
        },
        None,
    );
    assert_eq!(
        install_only_into(&mut slot, &generation, declared(), Vec::new()).err(),
        Some(ExclusiveFontsError::OtherFacesLoaded),
        "a face loaded beyond the declared ones cannot be taken back"
    );
    assert_eq!(
        install_only_into(&mut None, &generation, Vec::new(), Vec::new()).err(),
        Some(ExclusiveFontsError::NoFaces)
    );
}

/// The face `family` resolves to in `fonts`, by the name it was published under.
fn resolved_face(fonts: &Fonts, family: fontdb::Family) -> Option<String> {
    let system = fonts.font_system();
    let db = system.db();
    let id = db.query(&fontdb::Query {
        families: &[family],
        ..fontdb::Query::default()
    })?;
    db.face(id).map(|face| face.post_script_name.clone())
}

/// A hot-reloaded library's copy of this crate starts with an empty database and, left alone, scans the platform for one routed the way a bare scan routes it, while its host loaded the application's faces with the platform's own routing: the guest laid labels out in one face and the host drew them in another.
#[test]
fn a_second_copy_given_the_sources_resolves_every_family_as_the_first_does() {
    let declared = vec![FontAsset::embedded(TEST_FACE).named("App Face")];
    let mut host = None;
    let host_generation = AtomicU64::new(0);
    let host_fonts = add_into(
        &mut host,
        &host_generation,
        FaceSources::of(None, declared),
        Some(Vec::new()),
    );
    let mut guest = None;
    let guest_generation = AtomicU64::new(0);
    add_into(&mut guest, &guest_generation, FaceSources::platform(), None);

    let guest_fonts = install_sources_into(&mut guest, &guest_generation, host_fonts.sources());

    assert_eq!(guest_fonts.sources(), host_fonts.sources());
    for family in [
        fontdb::Family::SansSerif,
        fontdb::Family::Serif,
        fontdb::Family::Monospace,
    ] {
        assert_eq!(
            resolved_face(&guest_fonts, family),
            resolved_face(&host_fonts, family),
            "{family:?} must resolve to the face the host draws it in"
        );
    }
    assert!(guest_fonts.family_names().contains(&"App Face".to_string()));
    assert!(
        Arc::ptr_eq(
            &guest_fonts,
            &install_sources_into(&mut guest, &guest_generation, host_fonts.sources())
        ),
        "the same sources again load nothing and replace nothing"
    );
}

#[test]
fn a_face_a_library_hands_over_by_its_static_bytes_is_held_in_a_copy_of_the_hosts() {
    let arriving: &'static [u8] = b"bytes in the library's image";
    let [face] = held_by_host(vec![FontAsset::embedded(arriving).named("Arrived")], &[])
        .try_into()
        .expect("one face in, one out");
    let FontSource::Shared(copy) = &face.source else {
        panic!("the library's own bytes are kept");
    };
    assert_eq!(&**copy, arriving);
    assert!(
        !std::ptr::eq(&**copy, arriving),
        "a copy, not the library's bytes"
    );
    assert_eq!(face.family.as_deref(), Some("Arrived"));
}

#[test]
fn a_face_the_host_holds_already_is_handed_back_as_the_host_holds_it() {
    let arrived: Arc<[u8]> = Arc::from(&b"a face that arrived with an earlier build"[..]);
    let held = [
        FontAsset::embedded(TEST_FACE),
        FontAsset::bytes(Arc::clone(&arrived)),
    ];
    let faces = held_by_host(
        vec![
            FontAsset::embedded(TEST_FACE.to_vec().leak()),
            FontAsset::embedded(arrived.to_vec().leak()),
        ],
        &held,
    );
    assert!(
        matches!(faces[0].source, FontSource::Static(bytes) if std::ptr::eq(bytes, TEST_FACE)),
        "a face the host embeds is read from the host's own bytes"
    );
    assert!(
        matches!(&faces[1].source, FontSource::Shared(bytes) if Arc::ptr_eq(bytes, &arrived)),
        "a face an earlier build handed over is read from the copy the host kept of it"
    );
}

#[test]
fn a_bundled_database_and_a_system_one_are_shaped_in_the_same_locale() {
    let bundled = FaceSources {
        system_scan: false,
        dirs: Vec::new(),
        faces: vec![FontAsset::embedded(TEST_FACE)],
    };
    let (bundled_locale, _) = bundled.load();
    let (system_locale, _) = FaceSources::platform().load();
    assert_eq!(bundled_locale, system_locale);
}

fn empty_directory(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("telar-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

#[test]
fn text_is_set_on_a_platform_that_has_no_face_of_its_own() {
    // A shaper built at another generation than the process's takes the faces installed in it.
    let _stable = FACES_STABLE
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let directory = empty_directory("no-fonts");
    let mut slot = None;
    let bare = add_into(
        &mut slot,
        &AtomicU64::new(faces_generation()),
        FaceSources::of(Some(directory.clone()), Vec::new()),
        Some(Vec::new()),
    );
    let mut shaper = TextShaper::with_fonts(&bare);
    let mut width = |family: FontFamily, weight| {
        let style = TextStyle::new(16.0, Color::BLACK)
            .with_font_family(family)
            .with_font_weight(weight);
        shaper.measure_text("Programación", None, 1000.0, &style).0
    };
    let sans = width(FontFamily::SansSerif, 400);
    assert!(sans > 0.0);
    for family in [
        FontFamily::Serif,
        FontFamily::Monospace,
        FontFamily::SystemUi,
        FontFamily::named("Display"),
    ] {
        for weight in [100, 400, 700] {
            assert_eq!(
                width(family.clone(), weight),
                sans,
                "{family:?} at {weight}"
            );
        }
    }
    assert!(
        bare.family_names().is_empty(),
        "the face that stands in is not one to choose"
    );
    std::fs::remove_dir(directory).unwrap();
}

#[test]
fn a_face_that_arrives_before_any_text_is_set_joins_the_platforms_own() {
    let platform = add_into(&mut None, &AtomicU64::new(0), FaceSources::platform(), None);
    let arrived = add_faces_into(
        &mut None,
        &AtomicU64::new(0),
        vec![FontAsset::embedded(TEST_FACE).named("Arrived")],
    );
    let mut expected = platform.family_names().to_vec();
    expected.push("Arrived".to_string());
    expected.sort();
    assert_eq!(arrived.family_names(), expected);
    assert_eq!(
        resolved_face(&arrived, fontdb::Family::SansSerif),
        resolved_face(&platform, fontdb::Family::SansSerif)
    );
}
