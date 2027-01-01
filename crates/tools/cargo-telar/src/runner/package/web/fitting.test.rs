use super::*;

fn misfit(element: &str, lack: Lack, readers: &[(ColorScheme, u32)]) -> Misfit {
    Misfit {
        element: element.to_string(),
        lack,
        readers: readers
            .iter()
            .map(|(scheme, width)| renderer_dom::Reader {
                scheme: *scheme,
                width: *width,
            })
            .collect(),
    }
}

#[test]
fn what_a_site_shows_as_another_s_is_told_once_with_who_it_is_so_for() {
    let menu = misfit(
        "<button> \"Menu\"",
        Lack::Missing,
        &[(ColorScheme::Light, 768), (ColorScheme::Dark, 390)],
    );
    let toggle = misfit(
        "<button> \"Theme\"",
        Lack::Attribute("aria-pressed".to_string()),
        &[(ColorScheme::Dark, 390)],
    );
    let site = [
        ("the page at /".to_string(), vec![toggle, menu.clone()]),
        ("the page at /docs".to_string(), vec![menu]),
    ];
    assert_eq!(
        told(&site),
        [
            "until the app runs, some readers see what is written for another:",
            "  the page at /: <button> \"Menu\" is not there, at 390, 768 px (and on 1 more page(s))",
            "  the page at /: <button> \"Theme\" has another `aria-pressed`, at 390 px in the dark scheme",
        ]
    );
}

#[test]
fn a_long_list_is_cut_and_counted() {
    let many = (0..14)
        .map(|n| {
            misfit(
                &format!("<p> \"{n}\""),
                Lack::Words,
                &[(ColorScheme::Dark, 390)],
            )
        })
        .collect();
    let said = told(&[("the page at /".to_string(), many)]);
    assert_eq!(said.len(), 12);
    assert_eq!(said.last().unwrap(), "  and 4 more");
}

#[test]
fn a_site_that_fits_everybody_says_nothing() {
    assert!(told(&[("the page at /".to_string(), Vec::new())]).is_empty());
}
