use super::*;

const LIGHT: ColorScheme = ColorScheme::Light;
const DARK: ColorScheme = ColorScheme::Dark;
const OWN: Reader = reader(LIGHT, 1280);
const HOST: &str = " data-telar=\"\" style=\"position:relative;background-color:#ffffff;\"";

const fn reader(scheme: ColorScheme, width: u32) -> Reader {
    Reader { scheme, width }
}

fn written(markup: &str) -> Written<'_> {
    Written {
        host_attributes: HOST,
        head: "",
        markup,
    }
}

fn fit(page: &str, others: &[(Reader, &str)]) -> Fitted {
    let others: Vec<(Reader, Written)> = others
        .iter()
        .map(|(reader, markup)| (*reader, written(markup)))
        .collect();
    fit_to_readers(written(page), OWN, &others)
}

/// The rules of the page, with no element around them.
fn rules(page: &str, others: &[(Reader, &str)]) -> String {
    let fitted = fit(page, others);
    assert_eq!(fitted.misfits, [], "every difference is one a rule can say");
    let sheet = fitted.stylesheet;
    if sheet.is_empty() {
        return sheet;
    }
    sheet
        .strip_prefix("<style id=\"telar-readers\">")
        .and_then(|sheet| sheet.strip_suffix("</style>"))
        .expect("a style element of the page's own")
        .to_string()
}

fn lacks(page: &str, others: &[(Reader, &str)]) -> Vec<(String, Lack, Vec<Reader>)> {
    fit(page, others)
        .misfits
        .into_iter()
        .map(|misfit| (misfit.element, misfit.lack, misfit.readers))
        .collect()
}

#[test]
fn a_page_everybody_is_shown_alike_has_no_rules() {
    let page = "<p data-telar-id=\"1\" style=\"color:red;\">Hi</p>";
    let others = [(reader(DARK, 1280), page), (reader(LIGHT, 390), page)];
    assert_eq!(fit(page, &others), Fitted::default());
}

#[test]
fn what_differs_by_scheme_is_said_once_for_every_width() {
    let light = "<p data-telar-id=\"1\" style=\"color:black;width:10px;\">Hi</p>";
    let dark = "<p data-telar-id=\"1\" style=\"color:white;width:10px;\">Hi</p>";
    let others = [
        (reader(DARK, 1280), dark),
        (reader(LIGHT, 390), light),
        (reader(DARK, 390), dark),
    ];
    assert_eq!(
        rules(light, &others),
        "@media (prefers-color-scheme:dark){[data-telar-id=\"1\"]{color:white!important}}"
    );
}

#[test]
fn a_width_serves_from_its_own_up_to_the_next() {
    let at = |size: u32| format!("<h1 data-telar-id=\"1\" style=\"font-size:{size}px;\">Hi</h1>");
    let (own, narrow, middle, wide) = (at(64), at(20), at(38), at(80));
    let others = [
        (reader(LIGHT, 1920), wide.as_str()),
        (reader(LIGHT, 390), narrow.as_str()),
        (reader(LIGHT, 768), middle.as_str()),
    ];
    assert_eq!(
        rules(&own, &others),
        "@media (width<1280px){[data-telar-id=\"1\"]{font-size:38px!important}}\
         @media (width<768px){[data-telar-id=\"1\"]{font-size:20px!important}}\
         @media (width>=1920px){[data-telar-id=\"1\"]{font-size:80px!important}}"
    );
}

#[test]
fn a_width_that_looks_as_the_one_beside_it_says_nothing_again() {
    let own = "<p data-telar-id=\"1\" style=\"width:9px;\"></p>";
    let narrow = "<p data-telar-id=\"1\" style=\"width:3px;\"></p>";
    let others = [(reader(LIGHT, 390), narrow), (reader(LIGHT, 768), narrow)];
    assert_eq!(
        rules(own, &others),
        "@media (width<1280px){[data-telar-id=\"1\"]{width:3px!important}}"
    );
}

#[test]
fn a_look_of_one_scheme_at_one_width_is_said_of_both_together() {
    let page = |color: &str| format!("<p data-telar-id=\"1\" style=\"color:{color};\"></p>");
    let (own, dark, narrow, narrow_dark) =
        (page("black"), page("white"), page("navy"), page("sky"));
    let others = [
        (reader(DARK, 390), narrow_dark.as_str()),
        (reader(DARK, 1280), dark.as_str()),
        (reader(LIGHT, 390), narrow.as_str()),
    ];
    assert_eq!(
        rules(&own, &others),
        "@media (width<1280px){[data-telar-id=\"1\"]{color:navy!important}}\
         @media (prefers-color-scheme:dark){[data-telar-id=\"1\"]{color:white!important}}\
         @media (prefers-color-scheme:dark) and (width<1280px){[data-telar-id=\"1\"]{color:sky!important}}"
    );
}

#[test]
fn what_an_element_no_longer_declares_goes_ahead_of_what_it_does() {
    let own = "<p data-telar-id=\"1\" style=\"background:red;max-width:9px;\"></p>";
    let narrow = "<p data-telar-id=\"1\" style=\"background-color:blue;\"></p>";
    assert_eq!(
        rules(own, &[(reader(LIGHT, 390), narrow)]),
        "@media (width<1280px){[data-telar-id=\"1\"]\
         {background:initial!important;max-width:revert!important;background-color:blue!important}}"
    );
}

#[test]
fn elements_that_change_alike_share_a_rule() {
    let page = |color: &str| {
        format!(
            "<p data-telar-id=\"1\" style=\"color:{color};\">A</p><p data-telar-id=\"2\" style=\"color:{color};\">B</p>"
        )
    };
    assert_eq!(
        rules(&page("black"), &[(reader(DARK, 1280), &page("white"))]),
        "@media (prefers-color-scheme:dark)\
         {[data-telar-id=\"1\"],[data-telar-id=\"2\"]{color:white!important}}"
    );
}

#[test]
fn what_is_no_box_is_found_by_its_place_in_the_one_around_it() {
    let page = |color: &str| {
        format!(
            "<p data-telar-id=\"1\">A <span>b</span><span style=\"color:{color};\">c</span></p>"
        )
    };
    assert_eq!(
        rules(&page("black"), &[(reader(DARK, 1280), &page("white"))]),
        "@media (prefers-color-scheme:dark){[data-telar-id=\"1\"]>:nth-child(2){color:white!important}}"
    );
}

#[test]
fn the_surface_and_the_place_a_link_arrives_at_are_fitted_too() {
    let arrival = |px: u32| {
        format!("<style id=\"telar-arrival\">:root{{scroll-padding:{px}px 0px 0px 0px}}</style>")
    };
    let (own_head, dark_head) = (arrival(64), arrival(48));
    let page = Written {
        head: &own_head,
        ..written("")
    };
    let dark = Written {
        host_attributes: " data-telar=\"\" style=\"position:relative;background-color:#000000;\"",
        head: &dark_head,
        markup: "",
    };
    let fitted = fit_to_readers(page, OWN, &[(reader(DARK, 1280), dark)]);
    assert_eq!(
        fitted.stylesheet,
        "<style id=\"telar-readers\">@media (prefers-color-scheme:dark)\
         {:root{scroll-padding:48px 0px 0px 0px!important}\
         [data-telar]{background-color:#000000!important}}</style>"
    );
}

#[test]
fn a_shape_is_recolored_and_redrawn() {
    let page = |fill: &str, end: u32| {
        format!(
            "<svg data-telar-id=\"1\"><g transform=\"translate({end},0)\"><path d=\"M0 0L{end} 0\" fill=\"{fill}\"/></g>\
             <rect x=\"0\" width=\"{end}\" fill=\"none\"/></svg>"
        )
    };
    assert_eq!(
        rules(&page("red", 9), &[(reader(DARK, 1280), &page("blue", 9))]),
        "@media (prefers-color-scheme:dark)\
         {[data-telar-id=\"1\"]>:nth-child(1)>:nth-child(1){fill:blue!important}}"
    );
    assert_eq!(
        rules(&page("red", 9), &[(reader(LIGHT, 390), &page("red", 3))]),
        "@media (width<1280px){[data-telar-id=\"1\"]>:nth-child(1){transform:translate(3px,0px)!important}\
         [data-telar-id=\"1\"]>:nth-child(1)>:nth-child(1){d:path(\"M0 0L3 0\")!important}\
         [data-telar-id=\"1\"]>:nth-child(2){width:3px!important}}"
    );
}

#[test]
fn a_drawing_no_rule_can_redraw_takes_its_colors_alone() {
    let page = |fill: &str, end: u32| {
        format!(
            "<svg data-telar-id=\"1\" aria-label=\"Sales\"><rect width=\"{end}\" fill=\"{fill}\"/><line x2=\"{end}\"/></svg>"
        )
    };
    let narrow = reader(LIGHT, 390);
    let fitted = fit(&page("red", 9), &[(narrow, &page("blue", 3))]);
    assert_eq!(
        fitted.stylesheet,
        "<style id=\"telar-readers\">@media (width<1280px)\
         {[data-telar-id=\"1\"]>:nth-child(1){fill:blue!important}}</style>"
    );
    assert_eq!(
        fitted.misfits,
        [Misfit {
            element: "<svg> \"Sales\"".to_string(),
            lack: Lack::Drawing,
            readers: vec![narrow],
        }]
    );
}

#[test]
fn an_element_the_reader_is_not_shown_is_taken_off_and_put_back() {
    let with =
        "<nav data-telar-id=\"1\" style=\"display:flex;\"><a data-telar-id=\"2\">Home</a></nav>";
    let without = "<nav data-telar-id=\"1\" style=\"display:flex;\"></nav>";
    let others = [(reader(LIGHT, 390), with), (reader(LIGHT, 768), without)];
    assert_eq!(
        rules(with, &others),
        "@media (width<1280px){[data-telar-id=\"2\"]{display:none!important}}\
         @media (width<768px){[data-telar-id=\"2\"]{display:revert!important}}"
    );
}

#[test]
fn a_part_the_app_builds_again_for_a_reader_is_restyled_where_it_stands() {
    let light = "<main data-telar-id=\"1\"><nav data-telar-id=\"2\" style=\"color:black;\"><a data-telar-id=\"3\" style=\"gap:4px;\">Home</a></nav><p data-telar-id=\"4\">Hi</p></main>";
    let dark = "<main data-telar-id=\"1\"><nav data-telar-id=\"8\" style=\"color:white;\"><a data-telar-id=\"9\" style=\"gap:8px;\">Home</a></nav><p data-telar-id=\"4\">Hi</p></main>";
    assert_eq!(
        rules(light, &[(reader(DARK, 1280), dark)]),
        "@media (prefers-color-scheme:dark){[data-telar-id=\"2\"]{color:white!important}\
         [data-telar-id=\"3\"]{gap:8px!important}}"
    );
}

#[test]
fn what_stands_in_place_of_another_is_told_and_the_other_kept() {
    let wide = "<nav data-telar-id=\"1\"><a data-telar-id=\"2\">Home</a></nav>";
    let narrow =
        "<nav data-telar-id=\"1\"><button data-telar-id=\"9\" aria-label=\"Menu\"></button></nav>";
    let (phone, tablet) = (reader(LIGHT, 390), reader(LIGHT, 768));
    let fitted = fit(wide, &[(phone, narrow), (tablet, narrow)]);
    assert_eq!(fitted.stylesheet, "");
    assert_eq!(
        lacks(wide, &[(phone, narrow), (tablet, narrow)]),
        [
            (
                "<button> \"Menu\"".into(),
                Lack::Missing,
                vec![tablet, phone]
            ),
            ("<a> \"Home\"".into(), Lack::Replaced, vec![tablet, phone]),
        ]
    );
}

#[test]
fn other_words_another_address_and_another_order_are_told() {
    let own = "<a data-telar-id=\"1\" href=\"/a\">Light</a><p data-telar-id=\"2\">B</p>";
    let dark = "<p data-telar-id=\"2\">B</p><a data-telar-id=\"1\" href=\"/b\">Dark</a>";
    let night = reader(DARK, 1280);
    let lacks: Vec<Lack> = lacks(own, &[(night, dark)])
        .into_iter()
        .map(|(_, lack, _)| lack)
        .collect();
    assert_eq!(
        lacks,
        [
            Lack::Attribute("href".to_string()),
            Lack::Words,
            Lack::Moved
        ]
    );
}

#[test]
fn the_width_a_picture_is_chosen_for_is_no_misfit() {
    let at = |px: u32| format!("<img data-telar-id=\"1\" sizes=\"{px}px\" src=\"/a.png\">");
    assert_eq!(rules(&at(900), &[(reader(LIGHT, 390), &at(300))]), "");
}

#[test]
fn an_end_tag_inside_an_address_does_not_end_the_stylesheet() {
    let page = |address: &str| {
        format!("<p data-telar-id=\"1\" style=\"background-image:url('{address}');\"></p>")
    };
    let fitted = fit(&page("a"), &[(reader(DARK, 1280), &page("&lt;/style&gt;"))]);
    assert_eq!(fitted.stylesheet.matches("</style>").count(), 1);
    assert!(fitted.stylesheet.contains("url('<\\/style>')"));
}
