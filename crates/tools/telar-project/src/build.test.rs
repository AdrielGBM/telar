use super::*;

/// `DIR_NAMES` is read by `cargo-telar` to recognize a generated path, and `dir_name` is what writes one. Two lists of the same thing, so a flavor added to one and not the other makes every diagnostic in it point at generated Rust instead of at the `.rsx`.
#[test]
fn every_flavor_writes_a_directory_the_list_names() {
    for flavor in BuildFlavor::ALL {
        assert!(
            BuildFlavor::DIR_NAMES.contains(&flavor.dir_name()),
            "{flavor:?} writes `{}`, which nothing downstream recognizes",
            flavor.dir_name()
        );
    }
    let mut names: Vec<&str> = BuildFlavor::ALL.iter().map(|f| f.dir_name()).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(
        names.len(),
        BuildFlavor::DIR_NAMES.len(),
        "one directory per flavor, and no two sharing one"
    );
}

#[test]
fn a_flavor_reports_whether_it_was_built_hot() {
    for hot in [false, true] {
        assert_eq!(BuildFlavor::new(hot).is_hot(), hot);
    }
}
