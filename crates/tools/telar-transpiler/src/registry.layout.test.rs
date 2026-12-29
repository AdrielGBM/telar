use super::*;

/// What `tag` is refused for when it is written with `key`, in place and in a class, or `None` where it is taken. A flag has no value to write in a class, so it is only written in place.
fn refused(tag: &str, key: &str) -> Vec<Option<String>> {
    let value = match value_kind("box", key) {
        _ if key == "clip" => "",
        Some(ValueKind::Keywords(words) | ValueKind::KeywordsOrExpression(words)) => {
            words.iter().map(|(word, _)| *word).max().unwrap_or("")
        }
        Some(ValueKind::Boolean) => "true",
        _ => "2",
    };
    let inline = match value {
        "" => key.to_string(),
        value => format!("{key}:{value}"),
    };
    let holds = match tag {
        "text" | "image" | "svg" | "path" | "canvas" | "input" | "outlet" => "",
        _ => "    text \"a\"\n    text \"b\"\n",
    };
    let needs = match tag {
        "outlet" => "panel",
        "grid" => "cols:2",
        "lazy" => "when:true",
        "path" => "d:\"M0 0 L1 1\"",
        "image" => "src:(picture) alt:\"\"",
        "canvas" => "paint:(|_rect| ())",
        _ => "",
    };
    let mut sources = vec![format!("[view]\n{tag} {needs} {inline}\n{holds}")];
    if !value.is_empty() {
        sources.push(format!(
            "[style]\n@probe\n    {key}: {value}\n[view]\n{tag} {needs} @probe\n{holds}"
        ));
    }
    sources
        .into_iter()
        .map(|source| {
            let code = crate::transpile_source(&source, "demo", None, None)
                .unwrap_or_else(|error| panic!("{error:?}\n{source}"))
                .rust_code;
            let (_, after) = code.split_once("compile_error!(")?;
            Some(after.lines().next().unwrap_or_default().to_string())
        })
        .collect()
}

#[test]
fn what_places_the_boxes_a_tag_holds_is_refused_on_one_that_places_none_and_says_where_it_goes() {
    for key in ["gap", "gap_x", "gap_y", "axis", "align", "justify", "wrap"] {
        for why in refused("scroll", key) {
            let why = why.unwrap_or_else(|| panic!("`scroll {key}:` is taken"));
            assert!(
                why.contains(&format!("`{key}:`")) && why.contains("the `col` or the `row` inside"),
                "{why}"
            );
        }
        for tag in ["text", "image", "svg", "path", "canvas", "input"] {
            for why in refused(tag, key) {
                let why = why.unwrap_or_else(|| panic!("`{tag} {key}:` is taken"));
                assert!(why.contains("holds none"), "{why}");
            }
        }
    }
}

#[test]
fn padding_is_refused_on_a_tag_that_holds_nothing_and_taken_by_one_that_holds_something() {
    for key in [
        "pad",
        "pad_x",
        "pad_y",
        "pad_start",
        "pad_end",
        "pad_top",
        "pad_bottom",
    ] {
        for tag in ["text", "svg", "path", "canvas", "input"] {
            for why in refused(tag, key) {
                let why = why.unwrap_or_else(|| panic!("`{tag} {key}:` is taken"));
                assert!(why.contains("on a `box` around it"), "{why}");
            }
        }
        for tag in [
            "box", "row", "col", "grid", "scroll", "layer", "overlay", "mask", "lazy", "image",
            "outlet",
        ] {
            assert_eq!(refused(tag, key), [None, None], "`{tag} {key}:`");
        }
    }
}

#[test]
fn a_side_named_by_the_axis_is_taken_where_an_axis_is_and_refused_naming_the_side_elsewhere() {
    for key in ["main_size", "inset_cross_end", "pad_main"] {
        for tag in ["box", "row", "col", "lazy", "outlet"] {
            assert_eq!(refused(tag, key), [None, None], "`{tag} {key}:`");
        }
        for tag in ["text", "grid", "scroll", "canvas"] {
            for why in refused(tag, key) {
                let why = why.unwrap_or_else(|| panic!("`{tag} {key}:` is taken"));
                assert!(why.contains("name the side itself"), "{why}");
            }
        }
    }
}

#[test]
fn every_layout_attribute_is_taken_or_refused_saying_why() {
    let keys: std::collections::BTreeSet<&str> = builtin_tags()
        .iter()
        .flat_map(|(tag, _)| tag_attr_keys(tag))
        .filter(|key| layout_attrs().any(|spec| spec.key == *key))
        .collect();
    let mut wrong = Vec::new();
    for (tag, _) in builtin_tags() {
        if matches!(*tag, "span" | "children" | "view") {
            continue;
        }
        for key in &keys {
            let taken = tag_attr_keys(tag).contains(key);
            let said = idle_layout_attr_error(tag, key);
            if taken == said.is_some() || refused(tag, key).iter().any(|why| why.is_none() != taken)
            {
                wrong.push(format!("`{tag} {key}:` taken {taken}, {said:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_tag_laid_out_by_itself_declares_what_of_a_layout_it_has() {
    for (tag, _) in builtin_tags() {
        let laid_out = !matches!(*tag, "span" | "children" | "view");
        assert_eq!(!layout_parts(tag).is_empty(), laid_out, "`{tag}`");
    }
}

#[test]
fn a_box_with_contents_takes_only_whether_it_is_shown_and_says_where_the_rest_goes() {
    let keys: std::collections::BTreeSet<&str> = tag_attr_keys("box")
        .into_iter()
        .filter(|key| layout_attrs().any(|spec| spec.key == *key))
        .chain(["col_at", "row_at", "col_span", "row_span"])
        .collect();
    for key in keys {
        for tag in ["box", "row", "col"] {
            for why in refused(&format!("{tag} contents"), key) {
                match key {
                    "shown" => assert_eq!(why, None),
                    _ => {
                        let why = why.unwrap_or_else(|| panic!("`{tag} contents {key}` is taken"));
                        assert!(why.contains("on the box around it"), "{why}");
                    }
                }
            }
        }
    }
}
