use super::*;

fn rule_for(font: &FontDeclaration, url: &str) -> String {
    let weight = font.weight().unwrap();
    font_face(font, weight.unwrap_or(FontWeight::fixed(400).unwrap()), url)
}

fn declared(toml: &str) -> FontDeclaration {
    toml::from_str::<telar_project::TelarManifest>(toml)
        .unwrap()
        .telar
        .fonts
        .remove(0)
}

#[test]
fn a_static_face_writes_one_weight_and_leaves_out_what_it_did_not_declare() {
    let font = declared("[[telar.fonts]]\nfamily = \"Mono\"\nsrc = \"m.woff2\"\nweight = 500\n");
    assert_eq!(
        rule_for(&font, "./fonts/m-0.woff2"),
        "@font-face {\n  font-family: \"Mono\";\n  src: url(\"./fonts/m-0.woff2\") format(\"woff2\");\n  font-weight: 500;\n  font-style: normal;\n  font-display: swap;\n}\n"
    );
}

#[test]
fn a_variable_face_writes_its_ranges() {
    let font = declared(
        "[[telar.fonts]]\nfamily = \"V\"\nsrc = \"v.otf\"\naxes = { wght = [200, 800], wdth = [75, 100] }\ndisplay = \"optional\"\nsize_adjust = 0.9\n",
    );
    let rule = rule_for(&font, "./v.otf");
    assert!(rule.contains("format(\"opentype\")"), "{rule}");
    assert!(rule.contains("font-weight: 200 800;"), "{rule}");
    assert!(rule.contains("font-stretch: 75% 100%;"), "{rule}");
    assert!(rule.contains("font-display: optional;"), "{rule}");
    assert!(rule.contains("size-adjust: 90%;"), "{rule}");
}

#[test]
fn a_family_cannot_close_the_style_element_or_the_string() {
    let font =
        declared("[[telar.fonts]]\nfamily = \"a\\\"b\\\\c</style>\\n}\"\nsrc = \"m.woff2\"\n");
    let rule = rule_for(&font, "./fonts/m-0.woff2");
    assert!(
        rule.contains("  font-family: \"a\\\"b\\\\c\\3c /style>\\a }\";\n"),
        "{rule}"
    );
}
