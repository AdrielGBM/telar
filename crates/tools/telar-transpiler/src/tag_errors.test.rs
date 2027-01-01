use super::*;

fn rewrite_tag_error(
    code: &str,
    generated: &str,
    span: (usize, usize),
    prelude: &[PreludeEntry],
    candidates: &[String],
) -> Option<String> {
    tag_error_message(
        code,
        &generated_site(generated, span.0, span.1)?,
        "",
        prelude,
        &|_| None,
        candidates,
    )
}

fn prelude(entries: &[&str]) -> Vec<PreludeEntry> {
    entries
        .iter()
        .map(|entry| PreludeEntry::parse(entry).unwrap())
        .collect()
}

/// Real transpiler output for `view`, against `entries` as the prelude, so the recognizer is tested against what the emitter writes today rather than against a copy of it.
fn generated(view: &str, entries: &[&str]) -> String {
    let prelude = prelude(entries);
    crate::transpile_buffer(
        std::path::Path::new("/p/src/home.rsx"),
        &format!("[view]\n{view}\n"),
        &crate::PackageOptions {
            src_dir: std::path::Path::new("/p/src"),
            theme_type: None,
            assets: None,
            prelude: &prelude,
            library: false,
            flavor: telar_project::BuildFlavor::Plain,
        },
    )
    .unwrap()
    .rust_code
}

fn span_of(code: &str, needle: &str) -> (usize, usize) {
    let at = code
        .find(needle)
        .unwrap_or_else(|| panic!("`{needle}` is not in:\n{code}"));
    (at, at + needle.len())
}

fn assert_spans_name_the_tag(code: &str, needles: [&str; 2], tag: &str, holder: Option<&str>) {
    for needle in needles {
        let identifier = |c: char| c.is_alphanumeric() || c == '_';
        let name = needle
            .trim_start_matches(|c: char| !identifier(c))
            .split(|c: char| !identifier(c))
            .next()
            .unwrap();
        let (at, _) = span_of(code, needle);
        let start = at + needle.find(name).unwrap();
        assert_eq!(
            generated_site(code, start, start + name.len()),
            Some(GeneratedSite::Tag { tag, name, holder }),
            "{code}"
        );
    }
}

#[test]
fn a_span_on_a_calls_tag_or_props_type_is_that_tag() {
    let code = generated("buton label:\"Go\"", &[]);
    assert_spans_name_the_tag(&code, ["buton(", "ButonProps"], "buton", None);
}

/// Inside another call's children a call is handed to the sink, and its line still names the tag beside its `Props`.
#[test]
fn a_call_inside_children_is_recognized_by_its_tag_and_props() {
    let code = generated("column\n    buton label:\"Go\"", &[]);
    assert_spans_name_the_tag(&code, [", buton)", "ButonProps"], "buton", Some("column"));
}

/// A call whose own keys apply to what it builds names the component before the closure applying them, on the line that names its `Props`, and so does one placing it, whose props are handed through `in_flow`.
#[test]
fn a_call_inside_children_with_keys_of_its_own_is_recognized_too() {
    for view in [
        "column\n    buton label:\"Go\" a11y_label:\"Start\"",
        "column\n    buton label:\"Go\" width:40",
    ] {
        let code = generated(view, &[]);
        assert_spans_name_the_tag(&code, [", buton, ", "ButonProps"], "buton", Some("column"));
    }
}

/// rustc's error for content refusing a call's props lands on the sink the call is handed to, which is the call too, and names the tag whose content holds it.
#[test]
fn a_span_on_the_sink_a_call_is_handed_to_is_that_call_in_its_holder() {
    let code = generated(
        "column\n    menu\n        group label:\"Edit\"\n            buton label:\"Go\"\n        if shown\n            buton label:\"Go\"",
        &[],
    );
    let lines: Vec<(usize, &str)> = code
        .match_indices("::telar::__markup::MarkupCall::call(__m, ButonProps")
        .collect();
    assert_eq!(lines.len(), 2, "{code}");
    let sink = "::telar::__markup::MarkupCall::call(".len();
    for ((at, _), holder) in lines.into_iter().zip(["group", "menu"]) {
        assert_eq!(
            generated_site(&code, at + sink, at + sink + SINK.len()),
            Some(GeneratedSite::Tag {
                tag: "buton",
                name: SINK,
                holder: Some(holder),
            }),
            "{code}"
        );
    }
}

/// A refused row is said of the tag written and the tag whose content refused it, keeping what rustc said its rows are keyed by.
#[test]
fn a_call_its_holder_refuses_is_said_of_both_tags() {
    let code = generated("column\n    list\n        button label:\"Go\"", &[]);
    let at = code
        .find("::telar::__markup::MarkupCall::call(__m, ButtonProps")
        .unwrap()
        + "::telar::__markup::MarkupCall::call(".len();
    let site = generated_site(&code, at, at + SINK.len()).unwrap();
    let rewrite = |message: &str| tag_error_message("E0277", &site, message, &[], &|_| None, &[]);
    assert_eq!(
        rewrite(
            "`ButtonProps` is no row of a list, a select or a menu whose rows are keyed by `u32`"
        )
        .as_deref(),
        Some("a `button` is no row of a `list` whose rows are keyed by `u32`")
    );
    assert_eq!(
        rewrite("`ButtonProps<u8>` is no row of what holds it").as_deref(),
        Some("a `button` is no row of a `list`")
    );
    assert_eq!(
        rewrite("`RowsSink<u32>` holds no built-in tag"),
        None,
        "a refusal said of something other than the call's props keeps rustc's words"
    );
    assert_eq!(
        rewrite("`ItemProps` is no row of a list"),
        None,
        "nor one said of another tag's props"
    );
}

#[test]
fn a_tag_starting_with_a_vowel_is_an_one() {
    assert_eq!(with_article("item"), "an `item`");
    assert_eq!(with_article("ui::option"), "an `ui::option`");
    assert_eq!(with_article("list"), "a `list`");
}

/// A call with children is emitted without a `let`, inside the block that builds them.
#[test]
fn a_call_with_children_is_recognized_too() {
    let code = generated("panel\n    text \"inside\"", &[]);
    let (start, end) = span_of(&code, "PanelProps");
    assert_eq!(
        generated_site(&code, start, end),
        Some(GeneratedSite::Tag {
            tag: "panel",
            name: "PanelProps",
            holder: None,
        }),
        "{code}"
    );
}

#[test]
fn a_path_tag_reports_the_segment_under_the_span() {
    let code = generated("topbar::strip", &[]);
    let (start, end) = span_of(&code, "topbar");
    assert_eq!(
        generated_site(&code, start, end),
        Some(GeneratedSite::Tag {
            tag: "topbar::strip",
            name: "topbar",
            holder: None,
        }),
        "{code}"
    );
}

/// An error inside an attribute value on the same line is about that value, not about the tag.
#[test]
fn a_span_elsewhere_on_the_call_line_is_not_the_tag() {
    let code = generated("button label:(missing_name + 1)", &[]);
    let (start, end) = span_of(&code, "missing_name");
    assert_eq!(generated_site(&code, start, end), None, "{code}");
}

#[test]
fn the_glob_imports_are_recognized_by_path() {
    let code = generated("text \"x\"", &["telar-components", "my_plugin::prelude"]);
    for path in ["telar", "telar_components", "my_plugin::prelude", "crate"] {
        let (start, end) = span_of(&code, &format!("{path}::*"));
        assert_eq!(
            generated_site(&code, start, end),
            Some(GeneratedSite::Glob(path)),
            "{code}"
        );
    }
}

#[test]
fn an_unknown_tag_lists_the_prelude_it_was_looked_up_in() {
    let code = generated("buton", &[]);
    let span = span_of(&code, "buton");

    let none = rewrite_tag_error("E0425", &code, span, &[], &[]).unwrap();
    assert_eq!(
        none,
        "unknown tag `buton`: not a built-in, not a `.rsx` in this package, and not exported by any `[telar] prelude` entry (this package declares none); a tag is a function and its props type, here `buton` and `ButonProps`, and both have to be in scope"
    );
    let some = rewrite_tag_error(
        "E0433",
        &code,
        span_of(&code, "ButonProps"),
        &prelude(&["telar-components", "telar-navigate"]),
        &[],
    )
    .unwrap();
    assert!(
        some.contains("(`telar_components`, `telar_navigate`);"),
        "{some}"
    );
}

/// The advice imports both names a bare tag is, since both clash and settling one leaves the other an error.
#[test]
fn a_clash_names_both_crates_and_the_use_that_settles_it() {
    let code = generated("button", &["telar-components"]);
    let message = rewrite_tag_error(
        "E0659",
        &code,
        span_of(&code, "ButtonProps"),
        &[],
        &["telar".to_string(), "telar_components".to_string()],
    )
    .unwrap();
    assert_eq!(
        message,
        "tag `button` is exported by both `telar` and `telar_components`; pick one with `use telar::{button, ButtonProps};` in `[logic]`"
    );
    assert_eq!(
        rewrite_tag_error("E0659", &code, span_of(&code, "button("), &[], &[]),
        None,
        "with no candidates there is nothing better to say than rustc's own message"
    );
}

#[test]
fn other_errors_at_a_tag_keep_rustcs_wording() {
    let code = generated("button", &[]);
    assert_eq!(
        rewrite_tag_error("E0308", &code, span_of(&code, "button("), &[], &[]),
        None
    );
}

#[test]
fn the_tag_is_found_where_its_line_opens() {
    assert_eq!(tag_columns("    buton label:\"Go\"", "buton"), Some((4, 9)));
    assert_eq!(tag_columns("topbar::strip", "topbar::strip"), Some((0, 13)));
    assert_eq!(tag_columns("    button_row", "button"), None);
    assert_eq!(tag_columns("    topbar::strip", "topbar"), None);
    assert_eq!(tag_columns("    text \"button\"", "button"), None);
}

/// rustc's words for a setter the props of `tag` do not have, as it says them of the builder.
fn no_setter(setter: &str, props: &str) -> String {
    format!("no method named `{setter}` found for struct `{props}Builder<S0>` in the current scope")
}

fn explained(view: &str, needle: &str, name: &str, code: &str, message: &str) -> Option<String> {
    let generated = generated(view, &[]);
    let (at, _) = span_of(&generated, needle);
    let start = at + needle.find(name).unwrap();
    tag_error_message(
        code,
        &generated_site(&generated, start, start + name.len())?,
        message,
        &[],
        &|_| None,
        &[],
    )
}

/// However its value reaches the setter: a number as it is, a name forwarded, a reading followed.
#[test]
fn a_text_attribute_a_component_does_not_take_goes_on_a_box_around_the_call() {
    for (view, setter) in [
        ("button font_size:12", "font_size"),
        ("button font_size:($large)", "__follow_font_size"),
        ("button font_size:Sizes::LARGE", "__forward_font_size"),
        ("column\n    button font_size:12", "font_size"),
    ] {
        assert_eq!(
            explained(
                view,
                &format!(".{setter}("),
                setter,
                "E0599",
                &no_setter(setter, "ButtonProps")
            )
            .as_deref(),
            Some(
                "`font_size` is an attribute of text, and `button` takes no prop of that name: set it on a box around the call"
            ),
            "{view}"
        );
    }
}

#[test]
fn an_attribute_of_a_box_or_of_one_tag_says_whose_it_is() {
    let said = |view: &str, key: &str| {
        explained(
            view,
            &format!(".{key}("),
            key,
            "E0599",
            &no_setter(key, "ButtonProps"),
        )
    };
    assert_eq!(
        said("button gap:4", "gap").as_deref(),
        Some(
            "`gap` is an attribute of a box, and `button` takes no prop of that name: set it on a box around the call"
        )
    );
    assert_eq!(
        said("button alt:\"A cat\"", "alt").as_deref(),
        Some("`alt` is an attribute of `image`, and `button` takes no prop of that name")
    );
}

/// A word stops rustc before it looks for the setter, so nothing there says whether the component has a prop so called.
#[test]
fn a_word_only_a_text_attribute_has_says_so_and_how_a_prop_would_be_written() {
    assert_eq!(
        explained(
            "button font_weight:medium",
            "kw::medium",
            "medium",
            "E0425",
            "cannot find value `medium` in module `::telar::__markup::kw`"
        )
        .as_deref(),
        Some(
            "no prop of `button` takes the word `medium`: `font_weight` is an attribute of text, so set it on a box around the call, or write the value in Rust if `button` has a prop of that name"
        )
    );
}

/// The module the words are in is ours: a name the author forgot to declare says so in terms of the file it is missing from.
#[test]
fn a_word_that_names_nothing_says_what_the_prop_takes_or_where_a_name_is_declared() {
    let unknown = |line: &str, word: &str| {
        explained(
            line,
            &format!("kw::{word}"),
            word,
            "E0425",
            &format!("cannot find value `{word}` in module `::telar::__markup::kw`"),
        )
    };
    assert_eq!(
        unknown("button transaction:edit", "edit").as_deref(),
        Some(
            "`edit` is no value of `transaction`, and the view sees nothing of that name: declare it with a `let` in `[logic]` or in the view above the call, or bring it in with a `use`"
        )
    );
    assert_eq!(
        unknown("button size:medium", "medium").as_deref(),
        Some(
            "`medium` is no value of `size`, and the view sees nothing of that name: `size` takes small, regular, large"
        )
    );
}

#[test]
fn a_prop_no_component_has_and_an_error_about_anything_else_keep_rustc_s_words() {
    assert_eq!(
        explained(
            "button labl:12",
            ".labl(",
            "labl",
            "E0599",
            &no_setter("labl", "ButtonProps")
        ),
        None
    );
    assert_eq!(
        explained(
            "button font_size:12",
            ".font_size(",
            "font_size",
            "E0599",
            "the method `font_size` exists for struct `ButtonPropsBuilder<S0>`, but its trait bounds were not satisfied"
        ),
        None,
        "a prop another one excludes is still a prop"
    );
    assert_eq!(
        explained(
            "button on_press:(|| pen.font_size(12))",
            ".font_size(",
            "font_size",
            "E0599",
            "no method named `font_size` found for struct `Pen` in the current scope"
        ),
        None,
        "a method called in a handler is no setter of the call"
    );
}

#[test]
fn an_attribute_is_found_on_its_line_by_its_whole_name() {
    assert_eq!(
        attribute_columns("    button label:\"font_size:1\" font_size:12", "font_size"),
        Some((31, 40))
    );
    assert_eq!(
        attribute_columns("button underline", "underline"),
        Some((7, 16))
    );
    assert_eq!(
        attribute_columns("button underline_offset:2", "underline"),
        None
    );
    assert_eq!(
        attribute_columns("button label:\"é\" gap(4)", "gap"),
        Some((18, 21))
    );
    assert_eq!(
        attribute_columns("text \"{f(\"a gap b\")}\" gap:4", "gap"),
        Some((22, 25))
    );
}

/// The file on disk can change between rustc compiling it and this reading it back, so an offset may land anywhere.
#[test]
fn an_offset_past_the_end_or_inside_a_character_is_no_site() {
    let code = generated("text \"é\"", &[]);
    assert_eq!(generated_site(&code, code.len() + 1, code.len() + 2), None);
    let inside = code.find('é').unwrap() + 1;
    assert_eq!(generated_site(&code, inside, inside), None);
}

/// rustc's error for a `<Tag>Props` no import brings in lands on the props path, which the source map takes back to the tag's own line, and the tag is found there to underline.
#[test]
fn an_error_on_the_props_type_lands_on_the_tags_line() {
    for (view, tag) in [
        ("column\n    card label:\"Go\"", "card"),
        (
            "column\n    card label:\"Go\"\n        text \"inside\"",
            "card",
        ),
        ("column\n    ui::card label:\"Go\"", "ui::card"),
    ] {
        let rsx = format!("[view]\n{view}\n");
        let out = crate::transpile_source(&rsx, "home", None, None).unwrap();
        let map = crate::SourceMap::new(out.source_map.clone(), out.expr_spans.clone());
        let props = props_type(tag);
        let (start, end) = span_of(&out.rust_code, &format!("{props}::props()"));
        let end = end - "::props()".len();

        assert_eq!(
            map.locate(&out.rust_code, start as u32, end as u32, &rsx),
            Some(crate::RsxSpan::Line(2)),
            "{view}:\n{}",
            out.rust_code
        );
        let line = crate::nth_line(&rsx, 2).unwrap();
        assert_eq!(tag_columns(line, tag), Some((4, 4 + tag.len())), "{view}");
        assert!(
            rewrite_tag_error("E0433", &out.rust_code, (start, end), &[], &[])
                .is_some_and(|message| message.contains(&format!("here `{tag}` and `{props}`"))),
            "{view}"
        );
    }
}

/// A tag a crate no longer has, and a built-in tag under a name it once had, are told by what is written now, on a bare tag and on one called by its path; a tag nothing ever had keeps the full account of where a tag comes from.
#[test]
fn a_former_tag_is_told_what_is_written_now() {
    let told = |view: &str, tag: &str| {
        let code = generated(view, &[]);
        let at = code.find(&format!("{tag}(")).unwrap();
        tag_error_message(
            "E0425",
            &generated_site(&code, at, at + 1).unwrap(),
            "",
            &[],
            &|tag| {
                (tag.rsplit("::").next() == Some("toggle"))
                    .then(|| FormerTag::Written("switch".to_string()))
            },
            &[],
        )
        .unwrap()
    };
    assert_eq!(
        told("toggle", "toggle"),
        "`toggle` is written `switch` now: `cargo telar docs switch` prints what it takes"
    );
    assert!(
        told("kit::toggle", "kit::toggle").starts_with("`kit::toggle` is written `switch` now")
    );
    assert!(told("img src:\"cat.png\"", "img").starts_with("`img` is written `image` now"));
    assert!(told("togle", "togle").starts_with("unknown tag `togle`"));
}

/// What a component's props say of a prop it no longer has reaches the author as it is, whatever else has an attribute of that name.
#[test]
fn a_former_prop_is_told_what_is_written_now() {
    let refusal = "`font_size` of `toggle` is spelled `size`: a prop has one name";
    assert_eq!(
        explained(
            "toggle font_size:12",
            ".font_size(",
            "font_size",
            "E0599",
            refusal
        )
        .as_deref(),
        Some(refusal)
    );
}

/// Children under a component that takes none are refused as children, not as the setter they became.
#[test]
fn children_a_component_does_not_take_are_told_as_children() {
    let message =
        "no method named `children` found for struct `TogglePropsBuilder` in the current scope";
    assert_eq!(
        explained(
            "toggle\n    text \"On\"",
            ".children(",
            "children",
            "E0599",
            message
        )
        .as_deref(),
        Some(
            "`toggle` takes nothing nested under it but what a `slot:` of its own names: `cargo telar docs toggle` prints its slots"
        )
    );
}
