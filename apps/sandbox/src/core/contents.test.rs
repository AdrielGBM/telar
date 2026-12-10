use std::collections::HashSet;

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
                concept.source.contains("[view]"),
                "{section:?}: {} has no view",
                concept.file
            );
        }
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
