use super::*;

/// A file is drawn with the mark of the kind its extension says it is, whatever case it is written in, and the plain page where its extension says nothing the catalog draws apart.
#[test]
fn a_file_is_drawn_with_the_mark_of_its_kind() {
    let drawn: Vec<(&str, Mark)> = [
        "Harbor.JPG",
        "Interview.mp3",
        "Launch.mov",
        "Assets.zip",
        "Sales.pdf",
        "Budget.xlsx",
        "Poster.fig",
        "README",
    ]
    .into_iter()
    .map(|name| (name, kind_mark(name)))
    .collect();
    assert_eq!(
        drawn,
        [
            ("Harbor.JPG", Mark::Image),
            ("Interview.mp3", Mark::Audio),
            ("Launch.mov", Mark::Video),
            ("Assets.zip", Mark::Archive),
            ("Sales.pdf", Mark::Document),
            ("Budget.xlsx", Mark::Document),
            ("Poster.fig", Mark::File),
            ("README", Mark::File),
        ]
    );
}
