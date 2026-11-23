use super::glyph_for;

#[test]
fn the_fallback_glyph_depends_on_the_name_and_not_the_set() {
    assert_eq!(glyph_for("lucide:search"), "⚲");
    assert_eq!(glyph_for("mdi:search"), "⚲");
    assert_eq!(glyph_for("search"), "⚲");
}

#[test]
fn the_icons_a_control_is_commonly_handed_have_a_stand_in() {
    assert_eq!(glyph_for("lucide:x"), "✕");
    assert_eq!(glyph_for("lucide:external-link"), "↗");
    assert_eq!(glyph_for("lucide:chevron-left"), "‹");
    assert_eq!(glyph_for("lucide:chevron-right"), "›");
    assert_eq!(glyph_for("lucide:chevron-up"), "˄");
    assert_eq!(glyph_for("lucide:chevron-down"), "˅");
    assert_eq!(glyph_for("lucide:no-such-icon"), "•");
}
