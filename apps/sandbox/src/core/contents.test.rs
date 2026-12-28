use std::collections::HashSet;

use telar::Location;

use super::*;

#[test]
fn every_section_stands_under_one_area_once() {
    let listed: Vec<Section> = Section::all().collect();
    let distinct: HashSet<Section> = listed.iter().copied().collect();
    assert_eq!(listed.len(), distinct.len(), "{listed:?}");
    for area in Area::ALL {
        assert!(!area.sections().is_empty(), "{area:?} lists no section");
    }
}

#[test]
fn a_section_stands_at_the_address_of_its_folder() {
    for section in Section::all() {
        for concept in section.page().concepts {
            let folders: Vec<&str> = concept.file.split('/').take(2).collect();
            assert_eq!(section.to_location().segments(), folders, "{section:?}");
        }
    }
    assert_eq!(Section::pages(), Section::all().collect::<Vec<_>>());
}

#[test]
fn every_concept_shows_the_source_of_its_own_example() {
    for section in Section::all() {
        let page = section.page();
        assert!(!page.concepts.is_empty(), "{section:?} shows no concept");
        for concept in page.concepts {
            assert!(
                concept.file.ends_with(".rsx"),
                "{section:?}: {}",
                concept.file
            );
            assert!(
                concept.source.text.contains("[view]"),
                "{section:?}: {} has no view",
                concept.file
            );
        }
    }
}

#[test]
fn a_concept_names_the_handles_its_source_hands_on() {
    let concepts = Section::all().flat_map(|section| section.page().concepts);
    let handles: Vec<&str> = concepts
        .flat_map(|concept| {
            let source = concept.source;
            source
                .handles
                .iter()
                .map(move |at| &source.text[at.clone()])
        })
        .collect();
    assert!(!handles.is_empty());
    for handle in handles {
        assert!(
            handle
                .chars()
                .all(|c| c.is_alphanumeric() || "._".contains(c)),
            "`{handle}` is no name"
        );
    }
}

#[test]
fn a_search_finds_a_section_by_the_concepts_it_shows() {
    telar::set_locale(telar::locale_tag!("en"));
    assert!(Section::Ruby.matches("FURIGANA"));
    assert!(Section::Ruby.matches("  ruby "));
    assert!(!Section::Flex.matches("furigana"));
    assert!(Section::all().all(|section| section.matches("")));
}

#[test]
fn every_section_is_read_back_from_its_own_address() {
    let addresses: HashSet<Location> = Section::all()
        .map(|section| section.to_location())
        .collect();
    assert_eq!(addresses.len(), Section::all().count());
    for section in Section::all() {
        assert_eq!(
            Section::from_location(&section.to_location()),
            Some(section)
        );
    }
    assert_eq!(
        Section::from_location(&Location::root()),
        Some(Section::Flex)
    );
    assert_eq!(
        Section::from_location(&Location::root().segment("nowhere")),
        None
    );
}

#[test]
fn the_page_on_what_is_built_again_shows_the_examples_the_guide_runs() {
    let page = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/when-built-again.md"
    ))
    .expect("the page is read");
    let shown: Vec<&str> = page
        .split("```rsx\n")
        .skip(1)
        .filter_map(|rest| rest.split_once("```"))
        .map(|(block, _)| block)
        .collect();
    let run: Vec<&str> = Section::BuiltAgain
        .page()
        .concepts
        .iter()
        .map(|concept| concept.source.text)
        .collect();
    assert_eq!(shown, run);
}
