use super::*;
use std::path::PathBuf;

fn context_at_end(view_line: &str) -> Option<CompletionKind> {
    let source = format!("[view]\n{view_line}\n");
    completion_context(&source, 1, view_line.len() as u32)
}

fn project(library: bool, theme_fields: &[&str]) -> ProjectInfo {
    ProjectInfo {
        root: PathBuf::from("/nowhere"),
        component_root: PathBuf::from("/nowhere"),
        theme_type: (!library).then(|| "Palette".to_string()),
        theme_fields: theme_fields.iter().map(|f| f.to_string()).collect(),
        library,
        i18n_keys: HashSet::new(),
        previews: Default::default(),
    }
}

fn labels(items: &[CompletionItem]) -> Vec<&str> {
    items.iter().map(|item| item.label.as_str()).collect()
}

fn ra_item(label: &str, kind: CompletionItemKind) -> CompletionItem {
    CompletionItem {
        label: label.to_string(),
        kind: Some(kind),
        ..Default::default()
    }
}

fn component(name: &str, module: &str) -> PreludeComponent {
    PreludeComponent {
        name: name.to_string(),
        module: module.to_string(),
        detail: Some(format!("fn {name}(…)")),
        documentation: Some(Documentation::String(format!("The {name}."))),
    }
}

#[test]
fn a_theme_read_is_completed_wherever_markup_can_hold_one() {
    for line in [
        "box fill:$theme.",
        "box fill:$theme.pri",
        "box radius:$theme.",
        "box pad:($theme.",
        "text \"drawn in {$theme.",
        "text \"drawn in {$theme.na",
    ] {
        assert_eq!(
            context_at_end(line),
            Some(CompletionKind::ThemeToken),
            "{line}"
        );
    }
}

#[test]
fn theme_text_that_is_not_a_theme_read_is_left_alone() {
    assert_eq!(context_at_end("text \"costs $theme."), None);
    assert_eq!(context_at_end("text \"done {$x} $theme."), None);
    assert_eq!(
        context_at_end("box fill:my$theme."),
        Some(CompletionKind::ColorValue)
    );
    assert_eq!(
        context_at_end("box fill:$theme"),
        Some(CompletionKind::ColorValue)
    );
}

#[test]
fn a_library_reads_the_shared_theme_tokens() {
    let items = theme_items(Some(&project(true, &[])));
    let expected: Vec<&str> = telar_project::theme_tokens::all().collect();
    assert_eq!(labels(&items), expected);
    assert!(
        items
            .iter()
            .all(|item| item.detail.as_deref() == Some("ThemeTokens"))
    );
}

#[test]
fn an_application_reads_its_own_theme_fields() {
    let items = theme_items(Some(&project(false, &["surface", "brand", "ink"])));
    assert_eq!(labels(&items), ["brand", "ink", "surface"]);
    assert!(
        items
            .iter()
            .all(|item| item.detail.as_deref() == Some("Palette"))
    );
}

#[test]
fn outside_a_project_the_theme_offers_nothing() {
    assert!(theme_items(None).is_empty());
}

#[test]
fn a_component_is_a_function_exported_beside_its_props() {
    let items = [
        ra_item("button(…)", CompletionItemKind::FUNCTION),
        ra_item("ButtonProps", CompletionItemKind::STRUCT),
        ra_item("text_field", CompletionItemKind::FUNCTION),
        ra_item("TextFieldProps {…}", CompletionItemKind::STRUCT),
        ra_item("greeting_card", CompletionItemKind::MODULE),
        ra_item("greeting_card", CompletionItemKind::FUNCTION),
        ra_item("GreetingCardProps", CompletionItemKind::STRUCT),
        ra_item("helper", CompletionItemKind::FUNCTION),
        ra_item("OrphanProps", CompletionItemKind::STRUCT),
        ra_item("Navigator", CompletionItemKind::STRUCT),
    ];
    let found: Vec<String> = component_items(&items)
        .into_iter()
        .map(|item| PreludeComponent::from_item("widgets", item).name)
        .collect();
    assert_eq!(found, ["button", "text_field", "greeting_card"]);
}

#[test]
fn a_crate_with_no_components_contributes_no_tags() {
    let items = [
        ra_item("TabStacks", CompletionItemKind::STRUCT),
        ra_item("Navigator", CompletionItemKind::STRUCT),
        ra_item("transition", CompletionItemKind::MODULE),
    ];
    assert!(component_items(&items).is_empty());
}

#[test]
fn a_prelude_component_is_offered_with_where_it_came_from() {
    let items = element_name_items(None, &[component("button", "telar_components")]);
    let button = items
        .iter()
        .find(|item| item.label == "button")
        .expect("the prelude component is offered");
    assert_eq!(
        button
            .label_details
            .as_ref()
            .and_then(|d| d.description.as_deref()),
        Some("telar_components")
    );
    assert_eq!(button.detail.as_deref(), Some("fn button(…)"));
    assert_eq!(
        button.documentation,
        Some(Documentation::String("The button.".to_string()))
    );
    assert!(items.iter().any(|item| item.label == "col"));
}

#[test]
fn a_placement_is_offered_the_views_of_the_file_with_what_each_takes() {
    assert!(matches!(
        context_at_end("view ca"),
        Some(CompletionKind::ViewName)
    ));
    assert!(matches!(
        context_at_end("view card wi"),
        Some(CompletionKind::AttributeKey(tag)) if tag == "view"
    ));
    let doc = telar_parser::parse(
        "[view]\nrow\n[view \"card\" with:(label: &'static str, value: f32)]\nrow\n[view \"rule\"]\nrow\n",
    )
    .unwrap();
    let items = view_name_items(&doc);
    assert_eq!(labels(&items), ["card", "rule"]);
    assert_eq!(
        items[0].insert_text.as_deref(),
        Some("card with:(label, value)")
    );
    assert_eq!(
        items[0].detail.as_deref(),
        Some("label: &'static str, value: f32")
    );
}

#[test]
fn every_tag_name_is_offered_once() {
    let dir = std::env::temp_dir().join(format!("telar-tag-names-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src").join("badge.rsx"), "[view]\ncol\n").unwrap();
    std::fs::write(dir.join("src").join("card.rsx"), "[view]\ncol\n").unwrap();

    let items = element_name_items(
        Some(&dir),
        &[component("badge", "widgets"), component("text", "widgets")],
    );
    std::fs::remove_dir_all(&dir).ok();

    let badges: Vec<&CompletionItem> = items.iter().filter(|i| i.label == "badge").collect();
    assert_eq!(badges.len(), 1, "{:?}", labels(&items));
    assert!(
        badges[0].label_details.is_some(),
        "the prelude entry wins over the bare stem"
    );
    let texts: Vec<&CompletionItem> = items.iter().filter(|i| i.label == "text").collect();
    assert_eq!(texts.len(), 1);
    assert_eq!(
        texts[0].kind,
        Some(CompletionItemKind::KEYWORD),
        "a built-in shadows a component of the same name"
    );
    assert!(items.iter().any(|i| i.label == "card"));
}

fn header_context(header: &str) -> Option<CompletionKind> {
    let source = format!("[view]\ncol\n\n{header}\n");
    completion_context(&source, 3, header.len() as u32)
}

#[test]
fn a_preview_header_completes_its_options_and_their_values() {
    assert_eq!(
        header_context("[preview \"A\" "),
        Some(CompletionKind::PreviewOption(HeaderKind::Variant))
    );
    assert_eq!(
        header_context("[previews \"Forms/Box\" lay"),
        Some(CompletionKind::PreviewOption(HeaderKind::Meta))
    );
    assert_eq!(
        header_context("[preview \"A\" layout:"),
        Some(CompletionKind::PreviewOptionValue(PreviewOption::Layout))
    );
    assert_eq!(
        header_context("[preview \"A\" matrix:("),
        Some(CompletionKind::MatrixAxis)
    );
    assert_eq!(
        header_context("[preview \"A\" matrix:(dir:["),
        Some(CompletionKind::MatrixAxisValue("dir".into()))
    );
    assert_eq!(header_context("[preview \"Na"), None, "in the name");
    assert_eq!(header_context("[preview \"A\" signals(on:"), None);
}

#[test]
fn only_a_variant_declares_args() {
    let variant = preview_option_items(HeaderKind::Variant);
    let meta = preview_option_items(HeaderKind::Meta);
    for declares in ["signals(…)", "args(…)", "controls(…)"] {
        assert!(labels(&variant).contains(&declares));
        assert!(!labels(&meta).contains(&declares));
    }
    for option in PreviewOption::ALL {
        assert!(labels(&meta).contains(&option.key()), "{}", option.key());
    }
    let layout = variant.iter().find(|item| item.label == "layout").unwrap();
    assert!(
        layout.command.is_some(),
        "a key with listable values opens the list again"
    );
}

fn with_previews(toml_text: &str) -> ProjectInfo {
    ProjectInfo {
        previews: toml::from_str(toml_text).unwrap(),
        ..project(false, &[])
    }
}

#[test]
fn a_matrix_is_named_from_the_package_and_the_built_in() {
    let project = with_previews(
        "[viewports]\nphone = \"390x844\"\n\n[matrices.screens]\nviewport = [\"phone\", \"1280x800\"]\nmode = [\"light\", \"dark\"]\n",
    );
    let items = preview_option_value_items(PreviewOption::Matrix, Some(&project));
    assert_eq!(labels(&items), ["screens", "themes", "(…)"]);
    let screens = items[0].label_details.as_ref().unwrap();
    assert_eq!(screens.detail.as_deref(), Some(" mode × viewport"));

    let own_themes = with_previews("[matrices.themes]\nmode = [\"light\", \"dark\"]\n");
    let items = preview_option_value_items(PreviewOption::Matrix, Some(&own_themes));
    assert_eq!(
        labels(&items),
        ["themes", "(…)"],
        "the package's own takes the built-in's place"
    );

    let viewports = matrix_axis_value_items("viewport", Some(&project));
    assert_eq!(labels(&viewports), ["phone"]);
}

#[test]
fn an_option_value_is_listed_where_it_can_be() {
    assert_eq!(
        labels(&preview_option_value_items(PreviewOption::Layout, None)),
        ["padded", "centered", "fullscreen"]
    );
    assert_eq!(
        labels(&preview_option_value_items(PreviewOption::Dir, None)),
        ["ltr", "rtl"]
    );
    assert_eq!(
        labels(&preview_option_value_items(PreviewOption::Args, None)),
        ["none"]
    );
    assert!(preview_option_value_items(PreviewOption::Bg, None).is_empty());
}

#[test]
fn an_inline_matrix_varies_the_environment_or_an_arg() {
    let src = "[view]\ncol\n\n[preview \"A\" signals(count:1) matrix:()]\ntally label:\"Pears\" value:$count on_tap:(|| {})\n";
    let doc = telar_parser::parse(src).unwrap();
    let header = src.lines().nth(3).unwrap();
    let items = matrix_axis_items(&doc, 3, header);
    let mut expected: Vec<&str> = telar_project::MATRIX_GLOBAL_AXES.to_vec();
    expected.extend(["count", "label"]);
    assert_eq!(labels(&items), expected);
}

#[test]
fn a_preview_body_reads_its_own_args_rather_than_the_components_signals() {
    let src = "[logic]\nlet open = signal(false);\n\n[view]\ncol\n\n[preview \"A\" signals(agree:false) args(tone:Tone::Ink)]\ncheckbox selected:$agree\n";
    assert_eq!(labels(&signal_items(src, 7)), ["$agree"]);
    assert_eq!(labels(&signal_items(src, 4)), ["$open"]);
}

#[test]
fn a_file_that_declares_no_component_offers_no_tag() {
    let dir = std::env::temp_dir().join(format!("telar-previews-tags-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("src").join("ui")).unwrap();
    std::fs::write(dir.join("src").join("tally.rsx"), "[view]\ncol\n").unwrap();
    std::fs::write(
        dir.join("src").join("tally.preview.rsx"),
        "[preview \"A\"]\ntally\n",
    )
    .unwrap();
    std::fs::write(dir.join("src").join("ui").join("mod.rsx"), "[logic]\n").unwrap();

    let items = element_name_items(Some(&dir), &[]);
    std::fs::remove_dir_all(&dir).ok();

    let names = labels(&items);
    assert!(names.contains(&"tally"));
    assert!(!names.contains(&"tally.previews"), "{names:?}");
    assert!(!names.contains(&"mod"), "{names:?}");
}

/// A component call is offered what it may say about the item it returns and the keys that place it, beside the props rust-analyzer lists.
#[test]
fn component_calls_offer_the_annotations_and_the_placement_of_their_item() {
    let labels: Vec<String> = component_instance_items()
        .into_iter()
        .map(|item| item.label)
        .collect();
    assert_eq!(labels[..4], ["a11y_label", "lang", "a11y", "role"]);
    for key in ["width", "grow", "align_self", "shown"] {
        assert!(labels.iter().any(|label| label == key), "{key}: {labels:?}");
    }
    assert!(!labels.iter().any(|label| label == "pad"), "{labels:?}");
}

/// The classes a `@` may name include the ones the file's `[style]` imports.
#[test]
fn imported_classes_are_offered_after_the_files_own() {
    let doc =
        telar_parser::parse("[style]\nuse crate::styles::mono;\n@card\n    gap: 4\n[view]\ncol\n")
            .unwrap();
    let mut imports = telar_transpiler::ResolvedImports::default();
    imports.classes.push(telar_transpiler::ImportedClass {
        class: telar_parser::StyleClass {
            name: "mono".into(),
            props: Vec::new(),
            line: 2,
            public: true,
        },
        source: std::path::PathBuf::from("/pkg/src/styles.rsx"),
        line: 2,
    });
    let labels: Vec<String> = style_class_items(&doc, &imports)
        .into_iter()
        .map(|item| item.label)
        .collect();
    assert_eq!(labels, ["card", "mono"]);
}

/// A built-in tag and a component call complete the accessible name under the same key, and no built-in tag offers `label`, which is always visible text.
#[test]
fn the_accessible_name_completes_as_a11y_label_everywhere() {
    for tag in ["box", "row", "text", "svg", "scroll"] {
        let items = attribute_key_items(tag);
        let keys = labels(&items);
        assert!(keys.contains(&"a11y_label"), "`{tag}`: {keys:?}");
        assert!(!keys.contains(&"label"), "`{tag}`: {keys:?}");
    }
    let image = attribute_key_items("image");
    let image = labels(&image);
    assert!(
        image.contains(&"alt") && !image.contains(&"a11y_label"),
        "an image is named by its `alt`: {image:?}"
    );
    assert!(labels(&component_instance_items()).contains(&"a11y_label"));
}

/// A built-in tag and a component call complete the language under the same key, and the former spelling is offered nowhere.
#[test]
fn the_language_completes_as_lang_everywhere() {
    for tag in ["box", "row", "text", "image", "svg", "scroll"] {
        let items = attribute_key_items(tag);
        let keys = labels(&items);
        assert!(keys.contains(&"lang"), "`{tag}`: {keys:?}");
        assert!(!keys.contains(&"a11y_lang"), "`{tag}`: {keys:?}");
    }
    let items = component_instance_items();
    let keys = labels(&items);
    assert!(keys.contains(&"lang"), "{keys:?}");
    assert!(!keys.contains(&"a11y_lang"), "{keys:?}");
}

#[test]
fn a_component_prop_named_after_an_axis_is_offered_its_words() {
    assert_eq!(
        context_at_end("button label:\"Go\" size:"),
        Some(CompletionKind::VocabularyWord("size".to_string()))
    );
    assert_eq!(
        context_at_end("tag tone:da"),
        Some(CompletionKind::VocabularyWord("tone".to_string()))
    );
    assert_eq!(
        context_at_end("text \"x\" size:"),
        None,
        "a built-in's `size` is a length"
    );
    assert_eq!(context_at_end("button label:"), None);
    assert_eq!(
        labels(&vocabulary_items("variant")),
        ["solid", "soft", "outline", "ghost"]
    );
    assert!(vocabulary_items("label").is_empty());
}

#[test]
fn a_matrix_axis_named_after_an_axis_is_offered_its_words() {
    assert_eq!(
        labels(&matrix_axis_value_items("size", None)),
        ["small", "regular", "large"]
    );
}

#[test]
fn an_inline_matrix_skips_a_prop_handed_an_arg() {
    let src = "[view]\ncol\n\n[preview \"A\" signals(agree:false) matrix:()]\ncheckbox selected:agree label:\"Ok\"\n";
    let doc = telar_parser::parse(src).unwrap();
    let header = src.lines().nth(3).unwrap();
    let items = matrix_axis_items(&doc, 3, header);
    let mut expected: Vec<&str> = telar_project::MATRIX_GLOBAL_AXES.to_vec();
    expected.extend(["agree", "label"]);
    assert_eq!(labels(&items), expected);
}

#[test]
fn a_continuation_line_completes_the_attributes_of_its_element() {
    let source = "[view]\ncol\n    box gap:4\n            fill:red \n        text \"a\"\n";
    let line_end = source.lines().nth(3).unwrap().len() as u32;
    assert_eq!(
        completion_context(source, 3, line_end),
        Some(CompletionKind::AttributeKey("box".into()))
    );
    assert_eq!(
        completion_context(source, 3, 14),
        Some(CompletionKind::AttributeKey("box".into())),
        "the key opening the line"
    );
    assert_eq!(
        completion_context(source, 3, 17),
        Some(CompletionKind::ColorValue)
    );
    assert_eq!(
        completion_context(source, 4, 9),
        Some(CompletionKind::ElementName),
        "a child still opens with a tag"
    );
}

#[test]
fn completing_a_preview_option_writes_its_own_key() {
    for item in preview_option_items(HeaderKind::Variant) {
        let written = item.insert_text.expect("an option inserts text");
        let key = item.label.trim_end_matches("(…)");
        assert!(written.starts_with(key), "`{key}` inserts `{written}`");
    }
}

#[test]
fn a_text_offers_markup_again_only_once_it_is_closed() {
    for line in [
        "text \"{f(\"a\"), $",
        "text \"{f(\"a\")} $",
        "text \"{f(\"a b ",
        "text \"{f(\"a\") ",
    ] {
        assert_eq!(context_at_end(line), None, "{line}");
    }
    assert_eq!(
        context_at_end("text \"{f(\"a\")} b\" $"),
        Some(CompletionKind::SignalRef)
    );
}
