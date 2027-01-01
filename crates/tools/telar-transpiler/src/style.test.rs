use super::*;
use telar_parser::{StyleProp, StyleSection};

fn call(key: &str, value: &str) -> Option<String> {
    match layout_prop_call(key, value, ThemeAccess::Handle) {
        PropCall::Call(call) => Some(call),
        _ => None,
    }
}

fn invalid(key: &str, value: &str) -> Option<String> {
    match layout_prop_call(key, value, ThemeAccess::Handle) {
        PropCall::Invalid(message) => Some(message),
        _ => None,
    }
}

#[test]
fn hex_expands() {
    assert_eq!(
        hex_to_color_expr("#3d78fa"),
        "Color::rgba(61.0 / 255.0, 120.0 / 255.0, 250.0 / 255.0, 255.0 / 255.0)"
    );
}

#[test]
fn width_prop() {
    assert_eq!(call("width", "240").as_deref(), Some(".width(240.0)"));
}

#[test]
fn a_size_key_takes_the_content_s_own_size() {
    for (key, expected) in [
        ("width", ".width(SizeDimension::Content)"),
        ("height", ".height(SizeDimension::Content)"),
        ("basis", ".basis(SizeDimension::Content)"),
    ] {
        assert_eq!(
            call(key, "content").as_deref(),
            Some(expected),
            "`{key}:content`"
        );
    }
}

#[test]
fn block_edge_props_map_to_their_builder_calls() {
    for (key, expected) in [
        ("pad_top", ".pad_top(12.0)"),
        ("pad_bottom", ".pad_bottom(12.0)"),
        ("margin_top", ".margin_top(12.0)"),
        ("margin_bottom", ".margin_bottom(12.0)"),
    ] {
        assert_eq!(call(key, "12").as_deref(), Some(expected), "{key}");
    }
}

/// The narrower padding wins whichever was written first, so moving an attribute along its line never changes the box.
#[test]
fn a_padding_naming_fewer_edges_is_applied_after_one_naming_more() {
    let keys = ["pad_top", "width", "pad", "pad_y", "gap"];
    let ordered: Vec<&&str> = in_application_order(&keys, |key| key);
    assert_eq!(
        ordered,
        [&"pad", &"width", &"pad_y", &"pad_top", &"gap"],
        "only the paddings move, among their own places"
    );
}

#[test]
fn logical_edge_props_map_to_their_builder_calls() {
    for (key, expected) in [
        ("pad_start", ".pad_start(12.0)"),
        ("pad_end", ".pad_end(12.0)"),
        ("margin_start", ".margin_start(12.0)"),
        ("inset_end", ".inset_end(12.0)"),
        ("main_size", ".main_size(12.0)"),
        ("min_cross_size", ".min_cross_size(12.0)"),
        ("pad_main_start", ".pad_main_start(12.0)"),
        ("inset_cross_end", ".inset_cross_end(12.0)"),
    ] {
        assert_eq!(call(key, "12").as_deref(), Some(expected), "{key}");
    }
}

#[test]
fn direction_row_reverse_is_the_physical_one() {
    assert_eq!(call("axis", "row").as_deref(), Some(".flex_row()"));
    assert_eq!(
        call("axis", "row_reverse").as_deref(),
        Some(".flex_row_reverse()")
    );
}

/// The `theme` binding the view makes is read like any other reactive handle, in any numeric prop.
#[test]
fn a_theme_read_resolves_in_any_numeric_prop() {
    for (key, expected) in [
        ("pad", ".pad(theme.get().gutter)"),
        ("gap", ".gap(theme.get().gutter)"),
        ("width", ".width(theme.get().gutter)"),
        ("margin_start", ".margin_start(theme.get().gutter)"),
    ] {
        assert_eq!(
            call(key, "$theme.gutter").as_deref(),
            Some(expected),
            "{key}"
        );
    }
}

/// A bare name is the author's own, whatever the theme happens to call a field of its own.
#[test]
fn a_bare_ident_is_the_name_the_author_wrote() {
    assert_eq!(
        call("pad", "card_gap").as_deref(),
        Some(
            ".declaring_if((&::telar::__markup::Handed(card_gap)).declared(), |__s, __v| __s.pad(__v))"
        )
    );
}

#[test]
fn radius_is_ignored() {
    assert!(
        matches!(
            layout_prop_call("radius", "6", ThemeAccess::Handle),
            PropCall::Other
        ),
        "radius is painted, not laid out"
    );
}

#[test]
fn aspect_maps_to_aspect_ratio() {
    assert_eq!(call("aspect", "1").as_deref(), Some(".aspect(1.0)"));
}

/// A key has one name, and the one it once had is refused wherever it is written, naming the one to write instead of the generic unknown key.
#[test]
fn a_key_s_former_name_is_refused_with_the_one_to_write() {
    let refused = |source: &str, former: &str, now: &str| {
        let code = crate::transpile_source(source, "demo", None, None)
            .unwrap()
            .rust_code;
        let expected = format!("`{former}:` is spelled `{now}:`: a key has one name");
        assert!(code.contains(&expected), "`{former}` in:\n{source}\n{code}");
        assert!(!code.contains("is not an attribute"), "{code}");
        assert!(!code.contains("is not a style property"), "{code}");
    };
    for (former, now) in [
        ("padding", "pad"),
        ("padding_x", "pad_x"),
        ("padding_y", "pad_y"),
        ("padding_start", "pad_start"),
        ("padding_end", "pad_end"),
        ("padding_top", "pad_top"),
        ("padding_bottom", "pad_bottom"),
        ("flex_basis", "basis"),
        ("aspect_ratio", "aspect"),
        ("self", "align_self"),
        ("stroke_top", "stroke_width_top"),
        ("hit_outset_left", "hit_outset_start"),
    ] {
        refused(
            &format!("[view]\nbox {former}:8\n    text \"x\"\n"),
            former,
            now,
        );
        refused(
            &format!("[style]\n@card\n    {former}: 8\n[view]\nbox @card\n    text \"x\"\n"),
            former,
            now,
        );
    }
    for (former, now) in [
        ("flex_basis", "basis"),
        ("aspect_ratio", "aspect"),
        ("self", "align_self"),
    ] {
        let source = format!("[view]\nbutton label:\"Open\" {former}:1\n");
        refused(&source, former, now);
        let code = crate::transpile_source(&source, "demo", None, None)
            .unwrap()
            .rust_code;
        assert!(!code.contains(&format!(".{former}(1")), "{code}");
    }
}

/// A value the transpiler cannot resolve is the author's own Rust and reaches rustc, which names it against this `.rsx` line through the source map. There used to be a rejection here for anything that was not name-shaped, which is a judgment about Rust made by something that does not parse Rust.
#[test]
fn a_name_the_author_has_in_scope_is_carried_through() {
    for value in ["side", "props.pad", "crate::scale::md()", "TRACK_H"] {
        assert!(
            call("gap", value).is_some(),
            "`gap:{value}` names something the author has in scope"
        );
    }
}

/// A percentage resolves against the containing block wherever CSS says it does — every length, not the six size keys that happened to call the parser that knew about `%`.
#[test]
fn a_percentage_is_a_length_wherever_a_length_is() {
    for key in ["width", "pad", "pad_x", "gap", "margin_start", "inset_top"] {
        assert!(
            call(key, "50%")
                .as_deref()
                .is_some_and(|c| c.contains("SizeDimension::Percent(0.5)")),
            "`{key}:50%` should resolve"
        );
    }
    for key in ["grow", "aspect"] {
        assert!(
            call(key, "50%")
                .as_deref()
                .is_some_and(|c| c.contains("SizeDimension::Percent(0.5)")),
            "`{key}:50%` expands and is rustc's to reject"
        );
    }
}

#[test]
fn a_fraction_of_the_surface_is_a_length_wherever_a_length_is() {
    for (value, expected) in [
        ("50sw", "SizeDimension::SurfaceWidth(0.5)"),
        ("100sh", "SizeDimension::SurfaceHeight(1.0)"),
        ("12.5smin", "SizeDimension::SurfaceMin(0.125)"),
        ("80smax", "SizeDimension::SurfaceMax(0.8)"),
    ] {
        for key in [
            "width",
            "max_height",
            "pad",
            "gap",
            "margin_start",
            "inset_top",
        ] {
            assert!(
                call(key, value)
                    .as_deref()
                    .is_some_and(|c| c.contains(expected)),
                "`{key}:{value}` should be {expected}"
            );
        }
    }
}

#[test]
fn a_grid_track_takes_a_fraction_of_the_surface_like_any_length() {
    assert_eq!(
        call("cols", "25sw 1fr").as_deref(),
        Some(
            ".display_grid().col_tracks(vec![TemplateTrack::length(SizeDimension::SurfaceWidth(0.25)), TemplateTrack::fr(1.0)])"
        )
    );
    assert!(
        call("cols", "fill 20smin")
            .as_deref()
            .is_some_and(|c| c.contains("TemplateTrack::fill(TemplateTrack::minmax(TemplateTrack::length(SizeDimension::SurfaceMin(0.2)), TemplateTrack::fr(1.0)))")),
        "{:?}",
        call("cols", "fill 20smin")
    );
}

#[test]
fn a_name_ending_like_a_unit_is_still_the_name() {
    assert_eq!(
        format_number("row_sw", ThemeAccess::Handle).as_deref(),
        Ok("row_sw")
    );
    assert_eq!(
        format_number("wsh", ThemeAccess::Handle).as_deref(),
        Ok("wsh")
    );
}

/// S3: a value outside a closed keyword set now says what the set is, on the attribute, instead of the property being dropped and the layout coming out subtly wrong.
#[test]
fn an_unknown_keyword_names_the_set_it_is_not_in() {
    let message = invalid("align", "centre").expect("`align:centre` should not compile");
    assert!(
        message.contains("`align:centre` is not a value of `align`"),
        "the message must name the bad value: {message}"
    );
    assert!(
        message.contains("`center`") && message.contains("`stretch`"),
        "and list what was allowed: {message}"
    );
    assert!(
        invalid("justify", "middle").is_some(),
        "an unknown justify value is rejected too"
    );
    assert!(invalid("axis", "sideways").is_some(), "and an unknown axis");
    assert!(
        invalid("align_self", "middle").is_some(),
        "and an unknown self alignment"
    );
}

/// A flag key still takes its bare form, and still rejects a spelled-out value it does not have.
#[test]
fn a_flag_key_keeps_its_bare_form() {
    assert_eq!(call("wrap", "").as_deref(), Some(".wrap()"));
    assert_eq!(call("absolute", "").as_deref(), Some(".absolute()"));
    assert_eq!(
        call("absolute", "fill").as_deref(),
        Some(".absolute_fill()")
    );
    let message = invalid("absolute", "middle").expect("`absolute:middle` should not compile");
    assert!(message.contains("the bare flag"), "{message}");
}

#[test]
fn sticky_is_a_bare_flag_that_keeps_its_insets() {
    assert_eq!(call("sticky", "").as_deref(), Some(".sticky()"));
}

/// A value is whether it sticks, which is what lets a style that reads state switch it off and on again.
#[test]
fn a_sticky_value_says_whether_it_sticks() {
    assert_eq!(
        call("sticky", "$pinned").as_deref(),
        Some(
            ".declaring_if((&::telar::__markup::Handed(pinned.get())).declared(), |__s, __v| __s.sticky_when(__v))"
        )
    );
    assert_eq!(
        call("sticky", "false").as_deref(),
        Some(".sticky_when(false)")
    );
}

/// A class property is written where no element is, so it has no attribute line — but it is the same misspelling, and it used to be dropped just as silently.
#[test]
fn a_class_property_reports_its_own_bad_value() {
    let section = StyleSection {
        classes: vec![StyleClass {
            name: "card".into(),
            props: vec![StyleProp {
                key: "align".into(),
                value: "centre".into(),
            }],
            line: 1,
            public: false,
        }],
        ..Default::default()
    };
    let out = errors_of(&section.classes);
    assert!(
        out.contains("compile_error!"),
        "a bad class property must fail the build: {out}"
    );
    assert!(out.contains("in `@card`"), "{out}");
}

/// A class property nobody recognizes used to be dropped on the floor, which is how a renamed key goes on compiling and quietly stops laying the class out. Element attributes have been checked this way since keys were checked at all; classes never were.
#[test]
fn a_class_property_with_an_unknown_key_is_rejected() {
    let section = StyleSection {
        classes: vec![StyleClass {
            name: "card".into(),
            props: vec![StyleProp {
                key: "direction".into(),
                value: "col".into(),
            }],
            line: 1,
            public: false,
        }],
        ..Default::default()
    };
    let out = errors_of(&section.classes);
    assert!(out.contains("`direction` is not a style property"), "{out}");
}

/// A paint key is not a layout property and must not be mistaken for an unknown one: it reaches the `RectStyle` by another path entirely.
#[test]
fn a_paint_property_in_a_class_is_not_mistaken_for_an_unknown_key() {
    let section = StyleSection {
        classes: vec![StyleClass {
            name: "card".into(),
            props: vec![StyleProp {
                key: "fill".into(),
                value: "#fff".into(),
            }],
            line: 1,
            public: false,
        }],
        ..Default::default()
    };
    assert!(
        !errors_of(&section.classes).contains("compile_error!"),
        "a paint property belongs in a class: {}",
        errors_of(&section.classes)
    );
}

#[test]
fn a_length_in_the_box_s_text_reads_its_text_lengths() {
    assert_eq!(
        call("min_width", "1lh").as_deref(),
        Some(".min_width(1.0 * __text.get().lh)")
    );
    assert_eq!(
        call("pad_x", "(scale)em").as_deref(),
        Some(".pad_x((scale) * __text.get().em)")
    );
    assert_eq!(
        call("min_width", "(1lh + pad * 2.0)").as_deref(),
        Some(".min_width((1.0 * __text.get().lh) + pad * 2.0)")
    );
}

#[test]
fn a_unit_is_only_a_unit_after_a_number_or_a_paren() {
    assert_eq!(text_lengths("item.lh"), None);
    assert_eq!(text_lengths("x1em"), None);
    assert_eq!(text_lengths("f(\"2em\")"), None);
    assert_eq!(text_lengths("1emx"), None);
}

#[test]
fn a_rewritten_length_is_never_read_again() {
    assert_eq!(
        text_lengths("1lh").as_deref(),
        Some("1.0 * __text.get().lh")
    );
    assert_eq!(text_lengths("f().lh"), None);
}

fn errors_of(classes: &[StyleClass]) -> String {
    classes
        .iter()
        .map(|class| class_errors(class, &[], ThemeAccess::Handle))
        .collect()
}

#[test]
fn a_grid_track_is_as_wide_as_what_it_holds_or_kept_between_two_sizes() {
    assert_eq!(
        call("cols", "auto content minmax(160 1fr)").as_deref(),
        Some(
            ".display_grid().col_tracks(vec![TemplateTrack::auto(), TemplateTrack::max_content(), TemplateTrack::minmax(TemplateTrack::px(160.0), TemplateTrack::fr(1.0))])"
        )
    );
    for wrong in [
        "minmax(160)",
        "minmax(1fr 160)",
        "minmax(160 1fr auto)",
        "minmax(160 minmax(20 1fr))",
        "auto minmax(160 1fr",
    ] {
        assert!(
            invalid("cols", wrong).is_some_and(|why| why.contains("not a track list")),
            "cols({wrong})"
        );
    }
}

#[test]
fn a_count_of_columns_is_a_grid_of_even_columns() {
    assert_eq!(
        call("cols", "7").as_deref(),
        Some(".display_grid().cols(7)")
    );
}

#[test]
fn a_line_of_a_grid_is_a_number_or_an_expression() {
    assert_eq!(call("col_at", "2").as_deref(), Some(".col_at(2)"));
    assert_eq!(call("row_at", "-1").as_deref(), Some(".row_at(-1)"));
    assert!(call("col_at", "($line + 1)").is_some_and(|call| call.contains("line.get() + 1")));
    for wrong in ["0", "first", "1.5", "50%"] {
        assert!(
            invalid("col_at", wrong).is_some_and(|why| why.contains(&format!("`col_at:{wrong}`"))),
            "{wrong}"
        );
    }
}

#[test]
fn contents_is_a_flag() {
    assert_eq!(call("contents", "").as_deref(), Some(".contents()"));
}

#[test]
fn a_count_of_columns_worked_out_in_rust_is_a_grid_of_even_columns() {
    assert_eq!(
        call("cols", "(columns)").as_deref(),
        Some(".display_grid().cols(columns)")
    );
    for (value, count) in [
        ("$columns", "columns.get()"),
        (
            "(if $narrow { 1 } else { 2 })",
            "if narrow.get() { 1 } else { 2 }",
        ),
        ("columns.get()", "columns.get()"),
        ("(Self::COLUMNS)", "Self::COLUMNS"),
    ] {
        assert_eq!(
            call("cols", value),
            Some(format!(".display_grid().cols({count})")),
            "cols:{value}"
        );
    }
    for list in ["(240 1fx)", "240px", "1fx", "atuo", "auto atuo", "fill"] {
        assert!(
            invalid("cols", list).is_some_and(|m| m.contains("not a track list")),
            "cols:{list}"
        );
    }
    assert!(invalid("cols", "0").is_some_and(|m| m.contains("no columns")));
}
