use super::*;
// Placement types the transpiler produces output *for*: a codegen test that then checks where the output lands touches both crates, which is what the split makes visible.
use std::path::{Path, PathBuf};
use telar_project::{
    ASSET_ARTIFACT_FORMAT, AssetContext, AssetEntry, AssetIndex, AssetKind, content_hash,
    relative_output_path, static_name_for_path,
};

/// A class on a component call used to compile to nothing.
///
/// `[style]` is the DSL's vocabulary for paint, and until now it stopped at the component boundary: a `box @squared` came out square and a `menu @squared` came out exactly as the catalog drew it, with no diagnostic to say the class had been read and thrown away. The only remaining lever was the theme's radius, which moves every rounded thing in the application — so an app wanting one square trigger either restyled everything or edited the catalog.
///
/// The class now lands on the callee's principal surface, and only the properties it names: what it does not mention, the component still decides for itself.
#[test]
fn a_class_on_a_component_call_reaches_the_surface_it_paints() {
    let out = transpile_source(
        "[style]\n@squared\n    radius: 0\n\n[view]\nmenu @squared label:\"File\" items:items\n",
        "demo",
        None,
        None,
    )
    .unwrap();
    assert!(
        out.rust_code
            .contains(".with_radius(BorderRadius::all(0.0))"),
        "the class's radius reaches the menu's trigger:\n{}",
        out.rust_code
    );
    assert!(
        !out.rust_code.contains("RectStyle {"),
        "as an amendment, not a wholesale style that would cost the trigger its border:\n{}",
        out.rust_code
    );

    let plain = transpile_source(
        "[style]\n@squared\n    radius: 0\n\n[view]\nspinner @squared\n",
        "demo",
        None,
        None,
    )
    .unwrap();
    assert!(
        plain.rust_code.contains(".style("),
        "the class reaches the callee, which is what lets rustc say it has no surface:\n{}",
        plain.rust_code
    );
}

const PART_CLASSES: &str =
    "[style]\n@flat\n    radius: 0\n    pad: 4\n@inked\n    stroke: #000000\n\n[view]\n";

/// `header_style:@flat` hands the class to the header part through the same amendment `@flat` hands the principal surface, and carries only what the class says about paint.
#[test]
fn a_class_as_a_value_reaches_the_part_its_key_names() {
    let code = transpile_source(
        &format!("{PART_CLASSES}sidebar header_style:@flat\n"),
        "demo",
        None,
        None,
    )
    .unwrap()
    .rust_code;
    assert!(
        code.contains(
            "SidebarProps::props().header_style(move |__s: RectStyle, _: Rect| __s.with_radius(BorderRadius::all(0.0))).build()"
        ),
        "{code}"
    );
    let call = code.lines().find(|line| line.contains("sidebar(")).unwrap();
    assert!(
        !call.contains(".style(") && !call.contains("padding"),
        "{code}"
    );
}

/// Several classes for one part stack as they do on the call itself, the later winning, parenthesized as any value holding a space is.
#[test]
fn a_part_takes_several_classes_in_parens() {
    let code = transpile_source(
        &format!("{PART_CLASSES}sidebar @inked header_style:(@flat @inked)\n"),
        "demo",
        None,
        None,
    )
    .unwrap()
    .rust_code;
    assert!(
        code.contains(
            ".style(move |__s: RectStyle, _: Rect| __s.with_border(Border::uniform(Color::rgba(0.0 / 255.0, 0.0 / 255.0, 0.0 / 255.0, 255.0 / 255.0), 1.0))).header_style(move |__s: RectStyle, _: Rect| __s.with_border(Border::uniform(Color::rgba(0.0 / 255.0, 0.0 / 255.0, 0.0 / 255.0, 255.0 / 255.0), 1.0)).with_radius(BorderRadius::all(0.0)))"
        ),
        "{code}"
    );
}

#[test]
fn a_principal_class_still_compiles_to_the_style_setter() {
    let code = transpile_source(
        &format!("{PART_CLASSES}sidebar @flat\n"),
        "demo",
        None,
        None,
    )
    .unwrap()
    .rust_code;
    assert!(
        code.contains(
            "SidebarProps::props().style(move |__s: RectStyle, _: Rect| __s.with_radius(BorderRadius::all(0.0))).build()"
        ),
        "{code}"
    );
}

/// On a box a state key paints that state; on a component call it would name a part called `hover`, and a component's states are its own, so it is an error that says where a class reaches them.
#[test]
fn a_state_key_on_a_component_call_is_an_error_naming_where_a_class_restyles_it() {
    for (line, key) in [
        ("sidebar hover_style:@flat", "hover_style"),
        ("sidebar active_style:(@flat @inked)", "active_style"),
        ("sidebar disabled_style(fill:#ffffff)", "disabled_style"),
        ("sidebar focus_style:@flat", "focus_style"),
    ] {
        let code = transpile_source(&format!("{PART_CLASSES}{line}\n"), "demo", None, None)
            .unwrap()
            .rust_code;
        assert!(
            code.contains(&format!(
                "compile_error!(\"`{key}` paints a state of a `box`, and a component's states are its own: a class restyles them in every state, on the call, `sidebar @…`, or on a part, `<part>_style:@…`\")"
            )),
            "{line}:\n{code}"
        );
        assert_eq!(code.matches("compile_error!").count(), 1, "{line}:\n{code}");
        assert!(!code.contains(&format!(".{key}(")), "{line}:\n{code}");
    }
}

#[test]
fn a_class_value_that_cannot_be_handed_over_is_an_error_on_its_line() {
    let errors = |line: &str| {
        let code = transpile_source(&format!("{PART_CLASSES}{line}\n"), "demo", None, None)
            .unwrap()
            .rust_code;
        assert!(
            !code.contains('@') || code.contains("compile_error!"),
            "{code}"
        );
        code
    };
    for (line, expected) in [
        (
            "sidebar header_style:@missing",
            "no class `@missing` here: declare it in `[style]`",
        ),
        (
            "sidebar label:@flat",
            "`label:@…` hands a class to a part, and a part's prop is named for it, `<part>_style`: `label_style:@flat`",
        ),
        (
            "sidebar style:(@flat @inked)",
            "`style:@…` names the principal surface, which takes its classes on the call itself: `sidebar @flat @inked`",
        ),
        (
            "box fill:@flat",
            "`fill:@…` hands a class to a component's part, and `box` is no component: its classes go on the element, `box @flat`",
        ),
        (
            "sidebar header_style:(@flat inked)",
            "`(@flat inked)` is no class list",
        ),
    ] {
        let code = errors(line);
        assert!(
            code.contains(expected),
            "expected {expected:?} for {line:?}:\n{code}"
        );
    }
    assert!(
        !errors("box fill:@flat").contains("with_fill"),
        "the class never reaches the box's Rust, where it would be a syntax error on no line of the markup"
    );
}

/// A class handed to a part is there for its paint and nothing else, so one that names none is an error on its line; on the call itself a class may be there for something else, and stays silent.
#[test]
fn a_part_handed_classes_without_paint_is_an_error_naming_what_a_part_takes() {
    let emitted = |line: &str| {
        transpile_source(
            &format!("[style]\n@roomy\n    pad: 8\n@airy\n    gap: 4\n\n[view]\n{line}\n"),
            "demo",
            None,
            None,
        )
        .unwrap()
        .rust_code
    };
    let single = emitted("sidebar header_style:@roomy");
    assert!(
        single.contains(
            "compile_error!(\"`header_style:@roomy` hands the part nothing: a part takes `fill`, `stroke`, `stroke_width`, `radius` from its classes, and `@roomy` names none of them\")"
        ),
        "{single}"
    );
    let several = emitted("sidebar header_style:(@roomy @airy)");
    assert!(
        several.contains("`header_style:(@roomy @airy)` hands the part nothing")
            && several.contains("and `@roomy @airy` names none of them"),
        "{several}"
    );
    let principal = emitted("sidebar @roomy");
    assert!(
        !principal.contains("compile_error!") && !principal.contains(".style("),
        "{principal}"
    );
}

/// `keep:` is what turns a viewport into one whose position survives its tree being rebuilt; without it the emission must not change at all, since every scroll that never asked to be kept is one whose position belongs to the tree it was built with.
#[test]
fn a_scroll_keeps_its_position_only_when_it_is_asked_to() {
    let plain = transpile_source("[view]\nscroll\n    text \"x\"\n", "demo", None, None).unwrap();
    assert!(
        plain.rust_code.contains("LayoutScrollArea::new(") && !plain.rust_code.contains("new_kept"),
        "unkeyed scrolls compile exactly as before:\n{}",
        plain.rust_code
    );

    let kept = transpile_source(
        "[view]\nscroll keep:\"panel.body\"\n    text \"x\"\n",
        "demo",
        None,
        None,
    )
    .unwrap();
    assert!(
        kept.rust_code
            .contains("LayoutScrollArea::new_kept(\"panel.body\""),
        "a keyed scroll is built through the surface's store:\n{}",
        kept.rust_code
    );
}

/// `arrival_margin:` declares the margin on the scroll it is written on, in the shorthand `scroll-padding` takes or one edge at a time; a scroll that names none is emitted as before.
#[test]
fn a_scroll_declares_its_arrival_margin_in_the_shorthand_or_by_edge() {
    let emitted = |source: &str| {
        transpile_source(source, "demo", None, None)
            .unwrap()
            .rust_code
    };
    let plain = emitted("[view]\nscroll\n    text \"x\"\n");
    assert!(!plain.contains("arrival_margin"), "{plain}");

    let shorthand = emitted("[view]\nscroll arrival_margin:\"40 0 0\"\n    text \"x\"\n");
    assert!(
        shorthand.contains(".arrival_margin(move || Insets::new(40.0, 0.0, 0.0, 0.0))"),
        "{shorthand}"
    );

    let uniform = emitted("[view]\nscroll arrival_margin:12\n    text \"x\"\n");
    assert!(
        uniform.contains(".arrival_margin(move || Insets::all(12.0))"),
        "{uniform}"
    );

    let by_edge = emitted(
        "[view]\nscroll keep:\"list\" arrival_margin_top:48 arrival_margin_bottom:$footer\n    text \"x\"\n",
    );
    assert!(
        by_edge.contains(
            "?.arrival_margin({ let footer = footer.clone(); move || Insets::new(48.0, 0.0, (&::telar::__markup::Handed(footer.get())).declared().unwrap_or(0.0), 0.0) })"
        ),
        "{by_edge}"
    );
}

/// `snap_x:` or `snap_y:` makes the scroll come to rest at snap points along that axis, `snap_near` and `snap_several` say how, and `snapped:` and `track_snap_count:` hand it the signals that read the point it rests at; a scroll that names none is emitted as before.
#[test]
fn a_scroll_comes_to_rest_at_snap_points_along_the_axis_it_names() {
    let emitted = |source: &str| {
        transpile_source(source, "demo", None, None)
            .unwrap()
            .rust_code
    };
    let plain = emitted("[view]\nscroll\n    text \"x\"\n");
    assert!(!plain.contains(".snap("), "{plain}");

    let across = emitted("[view]\nscroll snap_x:center\n    text \"x\"\n");
    assert!(
        across.contains(
            ".snap(::telar::Snap::new(::telar::Axis::Horizontal, ::telar::Align::Center))"
        ),
        "{across}"
    );

    let worked_out = emitted("[view]\nscroll snap_x:(props.align)\n    text \"x\"\n");
    assert!(
        worked_out.contains(".snap(::telar::Snap::new(::telar::Axis::Horizontal, props.align))"),
        "{worked_out}"
    );

    let down = emitted(
        "[view]\nscroll snap_y:start snap_near snap_several snapped:page track_snap_count:pages\n    text \"x\"\n",
    );
    assert!(
        down.contains(
            ".snap(::telar::Snap::new(::telar::Axis::Vertical, ::telar::Align::Start).near().several()).snapped(page.clone()).track_snap_count(pages.clone())"
        ),
        "{down}"
    );
}

/// `snap_every:` gives a scroll one snap point for each run of that many boxes, `drag_scrolls` lets a mouse drag its content and `bars_hidden` draws no bars; a scroll that names none of them is emitted as before.
#[test]
fn a_scroll_snaps_at_every_few_boxes_and_takes_a_mouse_drag_only_when_asked_to() {
    let emitted = |source: &str| {
        transpile_source(source, "demo", None, None)
            .unwrap()
            .rust_code
    };
    let plain = emitted("[view]\nscroll snap_x:start\n    text \"x\"\n");
    assert!(!plain.contains(".snap_every("), "{plain}");
    assert!(!plain.contains(".drag_scrolls()"), "{plain}");
    assert!(!plain.contains(".bars_hidden()"), "{plain}");

    let paged = emitted(
        "[view]\nscroll drag_scrolls bars_hidden snap_x:start snap_every:3\n    text \"x\"\n",
    );
    assert!(
        paged.contains(
            ".drag_scrolls().bars_hidden().snap(::telar::Snap::new(::telar::Axis::Horizontal, ::telar::Align::Start)).snap_every(move || 3)"
        ),
        "{paged}"
    );
}

/// `wheel_scrolls_sideways` lets a vertical wheel move a scroll sideways; a scroll that names it not leaves the wheel as it turns.
#[test]
fn a_scroll_takes_a_vertical_wheel_sideways_only_when_asked_to() {
    let emitted = |source: &str| {
        transpile_source(source, "demo", None, None)
            .unwrap()
            .rust_code
    };
    let plain = emitted("[view]\nscroll\n    text \"x\"\n");
    assert!(!plain.contains(".wheel_scrolls_sideways()"), "{plain}");

    let sideways = emitted("[view]\nscroll wheel_scrolls_sideways\n    text \"x\"\n");
    assert!(sideways.contains(".wheel_scrolls_sideways()"), "{sideways}");
}

/// `fade_edges` makes the scroll fade its edges where there is more past them; a scroll that names it not is emitted as before.
#[test]
fn a_scroll_fades_its_edges_only_when_it_is_asked_to() {
    let emitted = |source: &str| {
        transpile_source(source, "demo", None, None)
            .unwrap()
            .rust_code
    };
    let plain = emitted("[view]\nscroll\n    text \"x\"\n");
    assert!(!plain.contains(".fade_edges()"), "{plain}");

    let faded = emitted("[view]\nscroll fade_edges snap_x:start\n    text \"x\"\n");
    assert!(
        faded.contains(".fade_edges().snap(::telar::Snap::new("),
        "{faded}"
    );
}

/// A scroll snaps along one axis, a `$` on `snapped:` reads the signal it should be handed, and what says how a scroll snaps needs an axis to snap along: each is refused where it is written.
#[test]
fn a_scroll_refuses_snapping_it_cannot_do() {
    let emitted = |source: &str| {
        transpile_source(source, "demo", None, None)
            .unwrap()
            .rust_code
    };
    let both = emitted("[view]\nscroll snap_x:start snap_y:start\n    text \"x\"\n");
    assert!(
        both.contains("compile_error!(\"a scroll comes to rest along one axis"),
        "{both}"
    );

    let read = emitted("[view]\nscroll snap_x:start snapped:$page\n    text \"x\"\n");
    assert!(read.contains(".snapped(compile_error!("), "{read}");

    let axisless = emitted("[view]\nscroll snapped:page\n    text \"x\"\n");
    assert!(
        axisless.contains("compile_error!(\"`snapped` says how a scroll comes to rest"),
        "{axisless}"
    );
}

/// `follow_end`, `following:`, `open_at:` and `track_page_anchors:` tell the scroll to follow its end, hand it the signal that reads and asks for that, say where it opens and hand it the signal that reads which anchors it shows; a scroll that names none is emitted as before.
#[test]
fn a_scroll_follows_its_end_opens_where_it_is_told_and_says_what_it_shows() {
    let emitted = |source: &str| {
        transpile_source(source, "demo", None, None)
            .unwrap()
            .rust_code
    };
    let plain = emitted("[view]\nscroll\n    text \"x\"\n");
    for call in [
        ".follow_end(",
        ".following(",
        ".open_at(",
        ".track_page_anchors(",
    ] {
        assert!(!plain.contains(call), "{plain}");
    }

    let log = emitted(
        "[view]\nscroll follow_end following:live open_at:end track_page_anchors:seen\n    text \"x\"\n",
    );
    assert!(
        log.contains(
            ".follow_end(|| true).following(live.clone()).open_at(::telar::OpenAt::End).track_page_anchors(seen.clone())"
        ),
        "{log}"
    );

    let live = emitted("[view]\nscroll follow_end:$arriving\n    text \"x\"\n");
    assert!(
        live.contains(".follow_end({ let arriving = arriving.clone(); move || arriving.get() })"),
        "{live}"
    );

    let turn = emitted("[view]\nscroll open_at:(last_turn())\n    text \"x\"\n");
    assert!(
        turn.contains(".open_at((&::telar::__markup::Handed(::telar::untrack(|| last_turn()))).declared().map(::telar::OpenAt::from).unwrap_or_default())"),
        "{turn}"
    );
}

/// `following:` needs a scroll that follows its end, it and `track_page_anchors:` take the signal bare, and `open_at:` takes `start`, `end` or an expression: each is refused where it is written.
#[test]
fn a_scroll_refuses_following_it_cannot_do() {
    let emitted = |source: &str| {
        transpile_source(source, "demo", None, None)
            .unwrap()
            .rust_code
    };
    let unfollowed = emitted("[view]\nscroll following:live\n    text \"x\"\n");
    assert!(
        unfollowed.contains("compile_error!(\"`following` says whether a scroll follows"),
        "{unfollowed}"
    );
    let read = emitted(
        "[view]\nscroll follow_end following:$live track_page_anchors:$seen\n    text \"x\"\n",
    );
    assert!(read.contains(".following(compile_error!("), "{read}");
    assert!(
        read.contains(".track_page_anchors(compile_error!("),
        "{read}"
    );
    let unknown = emitted("[view]\nscroll open_at:middle\n    text \"x\"\n");
    assert!(unknown.contains(".open_at(compile_error!("), "{unknown}");
}

/// A bare name is the author's own binding, whatever a theme happens to call a field of its own — a theme used to make every bare lowercase name a candidate token, so a `let` three lines above was unreachable from the view and a binding named after a real token read the theme instead of itself.
#[test]
fn a_bare_name_is_the_binding_not_a_theme_token() {
    let logic = "let muted = telar::Color::WHITE;\nlet size = 16.0;\n";
    let out = transpile_source(
        &format!(
            "[logic]\n{logic}\n[view]\nbox fill:muted\n    spinner color:$theme.accent size:size\n"
        ),
        "demo",
        Some("crate::Theme"),
        None,
    )
    .unwrap();
    assert!(
        out.rust_code
            .contains("Handed(muted)).declared(), |__s, __v| __s.with_fill(__v)"),
        "a bound color is itself, not a token lookup:\n{}",
        out.rust_code
    );
    assert!(
        out.rust_code.contains(".__forward_size(size)"),
        "a bound number reaches a prop that is not a color at all:\n{}",
        out.rust_code
    );
    assert!(
        out.rust_code.contains("theme.get().accent"),
        "a theme read is a read wherever it is written:\n{}",
        out.rust_code
    );
}

/// Only the zone's own bindings are in scope where the view is emitted: a `let` inside a nested `fn` body is not, and claiming it would shadow a token the author does mean.
#[test]
fn a_binding_nested_inside_a_fn_is_not_in_view_scope() {
    // `props` is always bound first, whether or not `[logic]` declares anything.
    let locals = logic_bindings("let outer = 1.0;\nfn helper() {\n    let inner = 2.0;\n}\n");
    assert_eq!(locals, vec!["props".to_string(), "outer".to_string()]);
    assert_eq!(
        logic_bindings("let (a, b) = pair();\nlet mut c: f32 = 0.0;\n"),
        vec![
            "props".to_string(),
            "a".to_string(),
            "b".to_string(),
            "c".to_string()
        ],
        "a destructuring pattern contributes every name it binds, and a type annotation none"
    );
}

/// Every pattern a `let` takes, each long enough for the formatter to break it, and the names it binds the view: the closures of the view copy them, and a call is handed them rather than a word of the markup.
#[test]
fn a_pattern_the_formatter_breaks_generates_the_code_it_did_on_one_line() {
    let long = "a_transaction_with_a_long_name";
    let patterns = [
        format!(
            "let PortEdit {{ {long}, change }} = port_edit(crate::ports::the_port_of_the_node(&props));"
        ),
        format!(
            "let PortEdit {{ port: {long}, change: ref change, .. }} = port_edit(crate::ports::of(&props));"
        ),
        format!(
            "let ({long}, mut change) = port_edit(crate::ports::the_port_of_the_node_that_is_shown(&props));"
        ),
        format!(
            "let crate::ports::PortEdit({long}, (_, [change, ..])) = port_edit(crate::ports::of_the_node(&props));"
        ),
        format!(
            "let {long} @ crate::ports::PortEdit {{ change, .. }} = port_edit(crate::ports::of_the_node(&props));"
        ),
        format!(
            "let Some(({long}, change)) = port_edit(crate::ports::of_the_node(&props)) else {{ return empty(&props) }};"
        ),
        format!(
            "let ({long}, change): (Transaction<Option<Port>>, Box<dyn Iterator<Item = Port>>) = port_edit(&props);"
        ),
    ];
    for pattern in &patterns {
        let given = format!(
            "[logic]\n{pattern}\n\n[view]\ncol\n    number_input transaction:{long} on_change:change\n    text \"{{{long}}} {{change}}\"\n"
        );
        let written = crate::format::format_document(&given).unwrap().source;
        assert!(
            written.lines().count() > given.lines().count(),
            "the formatter breaks it:\n{written}"
        );
        for source in [&given, &written] {
            let code = transpile_source(source, "demo", None, None)
                .unwrap()
                .rust_code;
            assert!(!code.contains("__markup::kw::"), "{code}");
            for name in [long, "change"] {
                assert!(
                    code.contains(&format!("{name} = {name}.clone();")),
                    "{name}: {code}"
                );
            }
        }
    }
}

/// What a prop says over several lines, its attribute or its type, is what it says on one, and so is what `Props` derives.
#[test]
fn a_prop_the_formatter_breaks_generates_the_code_it_did_on_one_line() {
    let given = "[logic]\n#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash, std::fmt::Debug, serde::Serialize)] pub struct Props { #[props(into, extend = a_function_with_a_long_name_that_answers_the_rest_of_the_options)] #[allow(dead_code)] pub title: Reactive<String>, pub(crate) pick: Handler<(crate::ports::PortOfTheNode, crate::ports::EdgeOfTheNode, crate::ports::Side)>, }\n\n[view]\ntext \"x\"\n";
    let written = crate::format::format_document(given).unwrap().source;
    assert!(
        written.lines().count() > given.lines().count() + 8,
        "the formatter breaks it:\n{written}"
    );
    for source in [given, &written] {
        let code = transpile_source(source, "demo", None, None)
            .unwrap()
            .rust_code;
        let words: String = code.split_whitespace().collect();
        for said in [
            "#[derive(Clone,PartialEq,Eq,PartialOrd,Ord,Hash,std::fmt::Debug,serde::Serialize)]",
            "#[props(into,extend=a_function_with_a_long_name_that_answers_the_rest_of_the_options",
            "#[allow(dead_code)]pubtitle:Reactive<String>,",
            "#[props(default)]pubpick:Handler<(crate::ports::PortOfTheNode,crate::ports::EdgeOfTheNode,crate::ports::Side",
        ] {
            assert!(words.contains(said), "{said}\n{source}\n{code}");
        }
    }
}

/// `name: Type = expr` is no Rust, so the formatter leaves it as its author broke it.
#[test]
fn a_default_and_the_attribute_beside_it_are_read_whole_over_several_lines() {
    let source = "[logic]\npub struct Props {\n    #[props(\n        into,\n    )]\n    pub tone:\n        Tone =\n        Tone::of(\n            \"a, b\", // the = first\n            [1, 2],\n        ),\n    pub(crate) wide: bool = 1 < 2, pub last: u8,\n}\n\n[view]\ntext \"x\"\n";
    let code = transpile_source(source, "demo", None, None)
        .unwrap()
        .rust_code;
    let words: String = code.split_whitespace().collect();
    for said in [
        "#[props(default=Tone::of(\"a,b\",//the=first[1,2],),into,)]pubtone:Tone,",
        "#[props(default=1<2)]pubwide:bool,publast:u8,}",
    ] {
        assert!(words.contains(said), "{said}\n{code}");
    }
}

/// An unrecognized first word in the view is a component call, so a `//` note used to compile into a call to a component named `//`, with the words after it read as its attributes. It builds nothing now, and it is carried into the generated file — which is what a diagnostic points at.
#[test]
fn a_note_in_the_view_builds_nothing_and_is_carried_through() {
    let src = "[view]\ncol\n    // why this box is here\n    text \"hi\"\n";
    let out = transpile_source(src, "demo", None, None).unwrap();
    let code = &out.rust_code;
    assert!(
        code.contains("// why this box is here"),
        "the note reaches the generated file:\n{code}"
    );
    assert!(
        !code.contains("Props::props()"),
        "the note is not a component call:\n{code}"
    );
    assert_eq!(
        code.matches("Text::declaring").count(),
        1,
        "and it adds no widget of its own:\n{code}"
    );
}

#[test]
fn i18n_markup_text_emits_catalog_lookup() {
    let out = transpile_source("[view]\ntext t\"nav.title\"\n", "demo", None, None).unwrap();
    assert!(
        out.rust_code.contains("telar::i18n::translate"),
        "expected a catalog lookup:\n{}",
        out.rust_code
    );
    assert!(
        out.rust_code.contains("crate::__rsx_i18n::CATALOG"),
        "{}",
        out.rust_code
    );
    assert!(out.rust_code.contains("\"nav.title\""), "{}", out.rust_code);
    let plain = transpile_source("[view]\ntext \"Hi\"\n", "demo", None, None).unwrap();
    assert!(
        !plain.rust_code.contains("i18n::translate"),
        "{}",
        plain.rust_code
    );
}

/// A catalog lookup in a value position is the `t!` macro, spliced like any other Rust — the macro validates its own key and reads the locale signal, so nothing here has to know it is a lookup at all.
#[test]
fn a_lookup_in_a_value_is_the_macro_spliced_verbatim() {
    let out = transpile_source(
        "[view]\nbutton label:t!(\"btn.save\")\n",
        "demo",
        None,
        None,
    )
    .unwrap();
    assert!(
        out.rust_code
            .contains(".__follow_label(move || t!(\"btn.save\"))"),
        "{}",
        out.rust_code
    );
    let plain = transpile_source("[view]\nbutton label:\"Save\"\n", "demo", None, None).unwrap();
    assert!(
        plain.rust_code.contains(".label(\"Save\")"),
        "{}",
        plain.rust_code
    );
}

#[test]
fn source_map_points_generated_logic_back_to_rsx() {
    let src = "[logic]\n#[derive(Props)]\npub struct Props {\n    pub body: &'static st,\n}\nlet count = signal(0i32);\n\n[view]\ncol\n";
    let result = transpile_source(src, "demo", None, None).unwrap();
    let lines: Vec<&str> = result.rust_code.lines().collect();
    assert_eq!(lines.len(), result.source_map.len());

    let body_idx = lines
        .iter()
        .position(|l| l.contains("&'static st"))
        .expect("generated struct field");
    assert_eq!(result.source_map[body_idx], Some(3));

    let let_idx = lines
        .iter()
        .position(|l| l.contains("signal"))
        .expect("generated logic line");
    assert_eq!(result.source_map[let_idx], Some(5));

    let use_idx = lines
        .iter()
        .position(|l| l.contains("use telar::*"))
        .unwrap();
    assert_eq!(result.source_map[use_idx], None);
}

#[test]
fn source_map_points_generated_view_back_to_rsx() {
    let src =
        "[view]\ncol\n    text \"hi\"\n    row\n        button on_press:(|| missing.set(1))\n";
    let result = transpile_source(src, "demo", None, None).unwrap();
    let lines: Vec<&str> = result.rust_code.lines().collect();
    assert_eq!(lines.len(), result.source_map.len());

    assert!(
        !result.rust_code.contains("@RSX@"),
        "a marker survived transpilation:\n{}",
        result.rust_code
    );

    let btn_idx = lines
        .iter()
        .position(|l| l.contains("missing.set(1)"))
        .expect("generated button closure");
    assert_eq!(result.source_map[btn_idx], Some(4));

    let text_idx = lines
        .iter()
        .position(|l| l.contains("\"hi\""))
        .expect("generated text leaf");
    assert_eq!(result.source_map[text_idx], Some(2));

    let row_ctor = lines
        .iter()
        .position(|l| l.contains("flex_row()"))
        .expect("generated row container");
    assert_eq!(result.source_map[row_ctor], Some(3));
}

const COUNTER: &str = r#"[logic]
let count = signal(0i32);

[style]
@card
    width: 240
    pad: 20
    gap: 12
    axis: col
    align: center

[view]
col @card
    text "Count: {$count}" font_size:14 color:$theme.dark
    button label:"Increment" fill:$theme.primary on_press:(|| count.update(|n| *n += 1))
"#;

#[test]
fn relative_output_path_mirrors_tree_and_rejects_out_of_src() {
    let src = Path::new("/proj/src");
    assert_eq!(
        relative_output_path(Path::new("/proj/src/sections/cards.rsx"), src),
        Some(PathBuf::from("sections/cards.rs"))
    );
    assert_eq!(
        relative_output_path(Path::new("/proj/src/counter.rsx"), src),
        Some(PathBuf::from("counter.rs"))
    );
    assert_eq!(
        relative_output_path(Path::new("/proj/examples/foo.rsx"), src),
        None
    );
    assert_eq!(relative_output_path(src, src), None);
}

/// A prop that carries both `#[props(into)]` and an inline `= expr` keeps them both. The derive reads one `#[props]` per field, so dropping the default made the prop required and every call site that left it off stopped building — with an error naming the prop, but never the declaration that lost it.
#[test]
fn an_inline_default_survives_the_attribute_beside_it() {
    let src = "[logic]\npub struct Props {\n    #[props(into)]\n    pub tint: Reactive<Color> = Reactive::of(|| Color::WHITE),\n}\n\n[view]\ncol\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains("#[props(default = Reactive::of(|| Color::WHITE), into)]"),
        "{code}"
    );
}

#[test]
fn generates_counter() {
    let out = transpile_source(COUNTER, "counter", Some("SandboxTheme"), None).unwrap();
    let code = out.rust_code;
    assert!(
        code.contains("pub fn counter(props: CounterProps) ->"),
        "{code}"
    );
    assert!(
        code.contains("move || format!(\"Count: {}\", count.get())"),
        "{code}"
    );
    assert!(code.contains("button(ButtonProps::props()"), "{code}");
    assert!(code.contains(".label(\"Increment\")"), "{code}");
    assert!(
        code.contains(".__follow_fill({ let theme = theme.clone(); move || theme.get().primary })"),
        "{code}"
    );
    assert!(code.contains("count.update(|n| *n += 1)"), "{code}");
    assert!(
        code.contains(
            "Container::new(LayoutStyle::new().flex_column().width(240.0).pad(20.0).gap(12.0).flex_column().align(AlignItems::CENTER), children!["
        ),
        "{code}"
    );
    assert!(code.contains("Ok(Box::new(__col_0))"), "{code}");
}

/// A signal is `Copy`, so a closure takes it as the author wrote it and the binding stays usable after it.
#[test]
fn a_statement_that_captures_signals_reaches_the_code_as_written() {
    for statement in [
        "let b = memo(move || s.get() * 2);",
        "let b =\n    memo(move || s.get() + 1);",
        "let b = memo(move || {\n    let v = s.get();\n\n    v + 1\n});",
        "let b = other\n    .map(|v| v)\n    .and_then(move |v| Some(v + s.get()));",
        "let b = if true {\n    memo(move || s.get())\n} else {\n    memo(move || s.get() + 1)\n};",
        "setup(\n    move || s.set(1),\n);",
        "let save = move || {\n    persist(&Config {\n        s,\n        other: s.peek(),\n    })\n};",
        "let b = memo(move || format!(\"{s:>3} / {{s}}\"));",
        "let b = memo(move || if s.get() { \"s-on\" } else { \"s\" });",
    ] {
        for hot_reload in [false, true] {
            let code = transpile_logic(
                &format!("let s: RwSignal<i32> = signal(0);\n{statement}"),
                hot_reload,
            );
            let emitted: String = statement
                .lines()
                .map(|line| match line {
                    "" => "\n".to_string(),
                    line => format!("    {line}\n"),
                })
                .collect();
            assert!(code.contains(&emitted), "{statement}\n{code}");
        }
    }
}

#[test]
fn self_alignment_maps_to_align_self() {
    let src = "[view]\ncol\n    box align_self:center width:20 height:20\n    box align_self:stretch\n    text \"x\"\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains(".align_self(AlignItems::CENTER)"),
        "align_self:center should center it:\n{code}"
    );
    assert!(
        code.contains(".align_self(AlignItems::STRETCH)"),
        "align_self:stretch should still stretch it:\n{code}"
    );
}

/// A preview of a component that reads ambient state needs that state seeded first, and the seeding is not the same for every preview of the same component — that is the whole point of naming one per block.
#[test]
fn a_preview_fixture_runs_before_the_component_is_built() {
    let src = "[view]\ntext \"x\"\n\n[preview \"Charging\" fixture:mock_battery]\ndemo\n\n[preview \"Plain\"]\ndemo\n";
    let out = transpile_source(src, "demo", None, None).unwrap();
    let code = &out.rust_code;
    let charging = code.find("demo_preview_0").unwrap();
    let plain = code.find("demo_preview_1").unwrap();
    let first = &code[charging..plain];
    assert!(
        first.contains("mock_battery();"),
        "the named fixture runs first:\n{first}"
    );
    assert!(
        !code[plain..].contains("mock_battery();"),
        "and only for the preview that named it:\n{}",
        &code[plain..]
    );
}

/// A decorator wraps the preview's root, so the entry carries it rather than the build fn, and every host mounts the preview inside it.
#[test]
fn a_preview_decorator_wraps_its_entry() {
    let src = "[view]\ntext \"x\"\n\n[preview \"Framed\" decorator:frames::card]\ndemo\n\n[preview \"Quoted\" decorator:\"frames::dark\"]\ndemo\n\n[preview \"Bare\"]\ndemo\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains(".decorator(frames::card)"),
        "a bare path reaches the entry:\n{code}"
    );
    assert!(
        code.contains(".decorator(frames::dark)"),
        "and a quoted one the same way:\n{code}"
    );
    assert_eq!(
        code.matches(".decorator(").count(),
        2,
        "a preview naming none is not decorated:\n{code}"
    );
    let framed = code.find("demo_preview_0").unwrap();
    let quoted = code.find("demo_preview_1").unwrap();
    assert!(
        !code[framed..quoted].contains("frames::card"),
        "the build fn is left bare:\n{code}"
    );
}

/// `surface:WxH` turns a preview from a tree into a window: the entry carries the size the compositor would give it and, with `animate`, the enter transition its root plays. A size that does not parse is named where it was written rather than quietly falling back to a tree, which would answer a question the author never asked.
#[test]
fn a_preview_can_declare_the_surface_it_is() {
    let src = "[view]\ntext \"x\"\n\n[preview \"Float\" surface:360x240 animate]\ndemo\n\n[preview \"Tree\"]\ndemo\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains(".surface(::telar::preview::PreviewSurface::new(360.0, 240.0).animate())"),
        "the size and the transition reach the entry:\n{code}"
    );
    assert_eq!(
        code.matches(".surface(").count(),
        1,
        "and a preview that declares none is still a tree:\n{code}"
    );

    let bad = "[view]\ntext \"x\"\n\n[preview \"Float\" surface:wide]\ndemo\n";
    let code = transpile_source(bad, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains("compile_error!(\"[preview \\\"Float\\\"] surface: expects WIDTHxHEIGHT"),
        "a size that does not parse names itself:\n{code}"
    );
}

#[test]
fn a_card_and_a_heading_resolve_as_component_calls() {
    let src = "[view]\ncard title:\"Cards\"\n    heading text:\"Subtitle\"\n    text \"Body\" size:14 color:dark\n";
    let code = transpile_source(src, "cards", None, None)
        .unwrap()
        .rust_code;
    assert!(
        code.contains(
            "card(CardProps::props().title(\"Cards\").children(__recipe_children).build())"
        ),
        "expected card component call in:\n{code}"
    );
    assert!(
        code.contains(
            "::telar::__markup::MarkupCall::call(__m, HeadingProps::props().text(\"Subtitle\").build(), heading)?;"
        ),
        "expected heading component call in the card's children:\n{code}"
    );
}

#[test]
fn extracts_props_struct_to_file_scope() {
    let src = "[logic]\n#[derive(Props)]\npub struct Props { pub title: &'static str }\n[view]\ntext \"hi\"\n";
    let out = transpile_source(src, "card", None, None).unwrap();
    let code = &out.rust_code;
    assert!(
        code.contains("pub struct CardProps"),
        "struct should be renamed CardProps"
    );
    assert!(
        code.contains("pub fn card(props: CardProps) ->"),
        "fn signature must use CardProps"
    );
    let struct_pos = code.find("pub struct CardProps").unwrap();
    let fn_pos = code.find("pub fn card").unwrap();
    assert!(
        struct_pos < fn_pos,
        "Props struct must precede the function"
    );
    assert!(
        code.contains("#[derive(Props)]"),
        "derive attribute must be preserved"
    );
}

/// A props struct is emitted as a sibling of the component function, so everything it needs has to reach file scope with it: the imports its field types name, and the comment that says what it is. Both used to stay behind in the function body — the first as a compile error at the struct, the second as a doc comment describing whichever statement happened to follow it.
#[test]
fn a_props_struct_takes_its_imports_and_its_comment_with_it() {
    let src = "[logic]\nuse crate::model::Item;\n\n/// What the card shows.\npub struct Props {\n    pub item: Option<Item> = None,\n}\n\nlet item = props.item;\n[view]\ntext \"hi\"\n";
    let out = transpile_source(src, "card", None, None).unwrap();
    let code = &out.rust_code;
    let struct_pos = code.find("pub struct CardProps").unwrap();
    assert!(
        code.find("use crate::model::Item;").unwrap() < struct_pos,
        "the import the field type names must precede the struct:\n{code}"
    );
    assert!(
        code.find("/// What the card shows.").unwrap() < struct_pos,
        "the struct's comment travels with it:\n{code}"
    );
    assert!(
        !code.contains("    use crate::model::Item;"),
        "the import is moved, not duplicated into the body:\n{code}"
    );
}

/// A field's own comment is prose, and prose has commas in it. Splitting the struct body on every comma tore such a field away from its type and dropped it silently — the first sign was a missing field at a call site, nowhere near the comment that caused it.
#[test]
fn a_comma_inside_a_comment_or_string_does_not_split_a_props_field() {
    let src = "[logic]\npub struct Props {\n    // One meter, never two, because a card is a glance.\n    pub meter: Option<f32> = None,\n    pub label: String = \"a, b\".to_string(),\n    pub tail: bool = false,\n}\n[view]\ntext \"hi\"\n";
    let out = transpile_source(src, "card", None, None).unwrap();
    let code = &out.rust_code;
    for field in ["meter", "label", "tail"] {
        assert!(
            code.contains(&format!("pub {field}:")),
            "field `{field}` must survive the split:\n{code}"
        );
    }
}

/// A prop's description is read off the derive's `#[doc]`, so a `///` above a field has to reach the generated struct, in order, ahead of the attributes that follow it.
#[test]
fn a_props_field_keeps_its_doc_lines() {
    let src = "[logic]\n/// What the card shows.\npub struct Props {\n    /// The heading.\n    /// Shown in bold.\n    #[props(into)]\n    pub title: String,\n    // Not a doc.\n    pub tail: bool = false,\n}\n[view]\ntext \"hi\"\n";
    let out = transpile_source(src, "card", None, None).unwrap();
    let code = &out.rust_code;
    assert!(
        code.contains("/// What the card shows.\n#[derive(::telar::Props)]"),
        "the struct's doc survives:\n{code}"
    );
    assert!(
        code.contains(
            "    /// The heading.\n    /// Shown in bold.\n    #[props(into)]\n    pub title: String,"
        ),
        "the field's docs precede its attributes:\n{code}"
    );
    assert!(
        !code.contains("Not a doc"),
        "a plain comment is not a doc:\n{code}"
    );
}

/// The component's function carries its props struct's doc, where a link to a prop through `Self` would resolve to nothing, so the function's copy names the props type.
#[test]
fn a_prop_linked_in_the_component_doc_resolves_from_the_function() {
    let src = "[logic]\n/// Hands what was typed to [`on_submit`](Self::on_submit).\npub struct Props {\n    #[props(default)]\n    pub on_submit: bool,\n}\n[view]\ntext \"hi\"\n";
    let code = transpile_source(src, "card", None, None).unwrap().rust_code;
    assert!(
        code.contains(
            "/// Hands what was typed to [`on_submit`](Self::on_submit).\n#[derive(::telar::Props)]"
        ),
        "the struct keeps its own `Self`:\n{code}"
    );
    assert!(
        code.contains(
            "/// Hands what was typed to [`on_submit`](CardProps::on_submit).\n#[allow(dead_code, unused_variables, unused_mut)]\npub fn card("
        ),
        "and the function names the props type:\n{code}"
    );
}

#[test]
fn expr_spans_map_interpolation_verbatim() {
    let src = "[logic]\nlet count = signal(0i32);\n[view]\ntext \"Count: {count}\"\n";
    let out = transpile_source(src, "demo", None, None).unwrap();

    assert!(!out.rust_code.contains("@RSX@"), "markers must be stripped");

    assert_eq!(out.expr_spans.len(), 1, "expected one expression span");
    let span = &out.expr_spans[0];

    let rsx_frag = &src[span.rsx_start as usize..(span.rsx_start + span.len) as usize];
    assert_eq!(rsx_frag, "count");

    let gen_frag = &out.rust_code[span.gen_start as usize..(span.gen_start + span.len) as usize];
    assert_eq!(gen_frag, "count");
    assert!(
        out.rust_code.is_char_boundary(span.gen_start as usize),
        "gen_start {} splits a char in:\n{}",
        span.gen_start,
        out.rust_code
    );
}

#[test]
fn expr_spans_are_char_boundary_safe_with_multibyte() {
    let src = "[logic]\nlet count = signal(0i32);\n[view]\ntext \"caf\u{e9} {count}\"\n";
    let out = transpile_source(src, "demo", None, None).unwrap();
    assert_eq!(out.expr_spans.len(), 1);
    let span = &out.expr_spans[0];
    let (rs, re) = (
        span.rsx_start as usize,
        (span.rsx_start + span.len) as usize,
    );
    let (gs, ge) = (
        span.gen_start as usize,
        (span.gen_start + span.len) as usize,
    );
    assert!(
        src.is_char_boundary(rs) && src.is_char_boundary(re),
        "the rsx span {rs}..{re} splits a char in: {src}"
    );
    assert!(
        out.rust_code.is_char_boundary(gs) && out.rust_code.is_char_boundary(ge),
        "the generated span {gs}..{ge} splits a char in:\n{}",
        out.rust_code
    );
    assert_eq!(&src[rs..re], "count");
    assert_eq!(&out.rust_code[gs..ge], "count");
}

#[test]
fn expr_spans_cover_if_and_let() {
    let src = "[logic]\n[view]\ncol\n    let n = 1\n    if n > 0\n        text \"hi\"\n";
    let out = transpile_source(src, "demo", None, None).unwrap();
    assert!(
        !out.rust_code.contains("@RSX@"),
        "a marker survived transpilation:\n{}",
        out.rust_code
    );

    for span in &out.expr_spans {
        let rsx_frag = &src[span.rsx_start as usize..(span.rsx_start + span.len) as usize];
        let gen_frag =
            &out.rust_code[span.gen_start as usize..(span.gen_start + span.len) as usize];
        assert_eq!(rsx_frag, gen_frag, "span fragment must be verbatim");
    }
    let frags: Vec<&str> = out
        .expr_spans
        .iter()
        .map(|s| &src[s.rsx_start as usize..(s.rsx_start + s.len) as usize])
        .collect();
    assert!(frags.contains(&"let n = 1"), "let span missing: {frags:?}");
    assert!(
        frags.contains(&"n > 0"),
        "if-condition span missing: {frags:?}"
    );
}

#[test]
fn component_with_quoted_string_attr() {
    let src = "[logic]\n[view]\nmy_widget label:\"hello\" size:16\n";
    let out = transpile_source(src, "demo", None, None).unwrap();
    let code = &out.rust_code;
    assert!(
        code.contains("my_widget(MyWidgetProps::props()"),
        "should call component fn with Props"
    );
    assert!(
        code.contains(".label(\"hello\")"),
        "an unknown component's quoted attr stays a string literal"
    );
    assert!(
        code.contains(".size(::telar::__markup::Int(16))"),
        "a numeric attr is handed over untyped, for the prop to type"
    );
}

#[test]
fn preview_section_generates_build_fn_and_entry() {
    let src = "[logic]\n[view]\ncol\n    text \"x\"\n\n[preview \"Default\"]\ncounter\n";
    let out = transpile_source(src, "demo", None, None).unwrap();
    let code = &out.rust_code;
    assert!(
        code.contains("pub fn demo_preview_0(__preview: &::telar::preview::PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError>"),
        "missing preview build fn:\n{code}"
    );
    assert!(
        code.contains("counter(CounterProps::props().build())?"),
        "preview body should call the component, logging nothing of a component other than the one under preview:\n{code}"
    );
    assert!(
        code.contains("\"demo\", \"Default\", demo_preview_0)"),
        "entry should point at the preview fn:\n{code}"
    );
    assert!(
        code.contains("concat!(env!(\"CARGO_CRATE_NAME\"), \"--demo--default\")"),
        "the id is the crate, the component and the slugged name:\n{code}"
    );
    assert!(
        code.contains(".location(\"\", 6)"),
        "with no package the entry records only its line:\n{code}"
    );
    assert_eq!(out.preview_names, vec!["Default".to_string()]);
}

/// An id names one preview for as long as its name stays the same, so two names that slug alike are refused on the later one rather than numbered by their order in the file.
#[test]
fn previews_whose_names_slug_alike_are_refused() {
    let src =
        "[view]\ntext \"x\"\n\n[preview \"Long body\"]\ndemo\n\n[preview \"long-body\"]\ndemo\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains("--demo--long-body\"), \"demo\", \"Long body\", demo_preview_0)"),
        "the first keeps its id:\n{code}"
    );
    assert!(
        code.contains("compile_error!(\"[preview \\\"long-body\\\"] has the same id as [preview \\\"Long body\\\"] on line 4"),
        "the second is refused, naming the first:\n{code}"
    );
}

#[test]
fn a_preview_name_with_no_letter_or_digit_is_refused() {
    let src = "[view]\ntext \"x\"\n\n[preview \"— · —\"]\ndemo\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains("needs a letter or digit in its name to form its id"),
        "{code}"
    );
}

#[test]
fn dollar_marks_reactive_reads_and_clones_closure_captures() {
    let src = "[logic]\nlet count = signal(0i32);\n[view]\ncol\n    text \"{$count}\"\n    button on_press:(|| count.update(|n| *n += 1))\n";
    let out = transpile_source(src, "demo", None, None).unwrap();
    let code = &out.rust_code;
    assert!(
        code.contains("count.get()"),
        "interpolation read missing:\n{code}"
    );
    assert!(
        code.contains("count.update(|n| *n += 1)"),
        "closure handle missing:\n{code}"
    );
    assert_eq!(
        code.matches("let count = count.clone();").count(),
        2,
        "expected one clone per capturing closure:\n{code}"
    );
    assert!(
        !code.contains('$'),
        "the `$` marker must not reach output:\n{code}"
    );
}

#[test]
fn an_image_src_value_carries_an_expr_span() {
    let src = "[logic]\nlet hero = 1i32;\n[view]\ncol\n    image src:hero alt:\"\" width:100\n";
    let out = transpile_source(src, "demo", None, None).unwrap();
    let spans: Vec<&str> = out
        .expr_spans
        .iter()
        .map(|s| &src[s.rsx_start as usize..(s.rsx_start + s.len) as usize])
        .collect();
    assert!(
        spans.contains(&"hero"),
        "an image's src value should map back to `hero`; got spans {spans:?}"
    );
    let span = out
        .expr_spans
        .iter()
        .find(|s| &src[s.rsx_start as usize..(s.rsx_start + s.len) as usize] == "hero")
        .unwrap();
    let gs = span.gen_start as usize;
    assert_eq!(&out.rust_code[gs..gs + span.len as usize], "hero");
}

#[test]
fn svg_generates_src_color_and_layout() {
    let src =
        "[view]\ncol\n    svg src:props.icon color:Color::hex(\"#ff5722\") width:24 height:24\n";
    let out = transpile_source(src, "demo", None, None).unwrap();
    let code = &out.rust_code;
    assert!(code.contains("Svg::new("), "missing Svg::new:\n{code}");
    assert!(
        code.contains("let __src = Reactive::follow("),
        "the src is worked out through a reading:\n{code}"
    );
    assert!(
        code.contains("move || __src.get(),"),
        "missing src closure:\n{code}"
    );
    assert!(
        code.contains("move || (&::telar::__markup::Handed(Color::hex(\"#ff5722\"))).declared(),"),
        "missing color closure:\n{code}"
    );
    assert!(
        code.contains(".width(24.0)") && code.contains(".height(24.0)"),
        "missing layout dims:\n{code}"
    );
}

#[test]
fn an_svg_draws_its_strokes_in_pixels_while_the_attribute_reads_true() {
    let src = "[view]\ncol\n    svg src:props.icon stroke_width:2 stroke_in_pixels:true\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains(".stroke_in_pixels(") && !code.contains("compile_error!"),
        "{code}"
    );
}

#[test]
fn svg_color_signal_reads_reactively_and_clones_into_the_closure() {
    let src = "[logic]\nlet accent = signal(Color::WHITE);\n[view]\ncol\n    svg src:props.icon color:$accent width:24 height:24\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        !code.contains("compile_error!"),
        "a signal color must not error:\n{code}"
    );
    assert!(
        code.contains("{ let accent = accent.clone(); move || (&::telar::__markup::Handed(accent.get())).declared() }"),
        "the color should reactively read the cloned signal:\n{code}"
    );
}

/// A component reads the scroll it is shown in with `use_scroll_viewport()`, which answers only while the scroll builds its content: one built before the scroll existed found none.
#[test]
fn a_scroll_builds_a_component_inside_its_viewport() {
    for body in [
        "    section_body",
        "    children props.children",
        "    let _ = 1\n    text \"x\"",
    ] {
        let src = format!("[view]\nscroll height:400\n{body}\n");
        let code = transpile_source(&src, "demo", None, None)
            .unwrap()
            .rust_code;
        assert!(
            code.contains("LayoutScrollArea::new_with("),
            "{body:?} is built inside the scroll's viewport:\n{code}"
        );
    }
}

/// `VirtualList` was built, exported, and referenced by nothing in the toolchain, so every `.rsx` list built a widget per row up front and long lists were capped instead. It is opt-in rather than inferred: it needs a fixed row height and an enclosing viewport, and neither is safe to assume of a loop.
#[test]
fn a_virtual_loop_builds_only_the_rows_its_scroll_shows() {
    let src = "[logic]\nlet rows = signal(Vec::<Row>::new());\n[view]\nscroll height:400\n    for row in $rows key row.id virtual row_height:32\n        text \"{$row.name}\"\n";
    let out = transpile_source(src, "demo", None, None).unwrap();
    let code = &out.rust_code;
    assert!(
        code.contains("VirtualList::new("),
        "the loop builds a virtual list:\n{code}"
    );
    assert!(
        code.contains("LayoutScrollArea::new_with(") && code.contains("__viewport"),
        "and the scroll hands its viewport over for it:\n{code}"
    );
    assert!(
        code.contains("move |_, row|"),
        "with the item's reading handed to the row:\n{code}"
    );
}

/// A scroll with no virtual loop under it keeps the cheaper constructor: the viewport is handed over only where something asked for it.
#[test]
fn an_ordinary_scroll_does_not_expose_a_viewport() {
    let src = "[logic]\nlet rows = signal(Vec::<Row>::new());\n[view]\nscroll height:400\n    for row in $rows\n        text \"{$row.name}\"\n";
    let out = transpile_source(src, "demo", None, None).unwrap();
    assert!(
        !out.rust_code.contains("__viewport"),
        "no viewport is bound:\n{}",
        out.rust_code
    );
}

/// Outside a scroll there is no viewport to ask what is visible, so this is refused where it is written rather than quietly building every row.
#[test]
fn a_virtual_loop_outside_a_scroll_is_refused() {
    let src = "[logic]\nlet rows = signal(Vec::<Row>::new());\n[view]\ncol\n    for row in $rows virtual row_height:32\n        text \"x\"\n";
    let out = transpile_source(src, "demo", None, None).unwrap();
    assert!(
        out.rust_code.contains("needs an enclosing `scroll`"),
        "the requirement is named:\n{}",
        out.rust_code
    );
}

/// What a `virtual` loop says of its rows' heights, and the handle it makes for each.
const HEIGHTS: [(&str, &str); 2] = [
    ("row_height", "VirtualRows::fixed"),
    ("estimated_height", "VirtualRows::measured"),
];

/// Where the rows stand, all one height or measured as they are built, is told by a handle the loop makes, builds its list over and hands to whoever asked for it.
#[test]
fn a_virtual_loop_of_either_kind_builds_over_a_rows_handle() {
    for (height, made) in HEIGHTS {
        let src = format!(
            "[logic]\nlet rows = signal(Vec::<Row>::new());\nlet handle = signal(None::<VirtualRows<u32>>);\n[view]\nscroll height:400\n    for row in $rows key row.id virtual {height}:48 overscan:120 rows:handle\n        text \"{{row.name}}\"\n"
        );
        let code = transpile_source(&src, "demo", None, None)
            .unwrap()
            .rust_code;
        assert!(
            code.contains(&format!("{made}(__viewport.clone(), (48) as f32)")),
            "the handle is made from the viewport and the height:\n{code}"
        );
        assert!(code.contains("VirtualList::new("), "{code}");
        assert!(
            code.contains("(120) as f32,"),
            "with the overscan in px:\n{code}"
        );
        assert!(
            code.contains("handle.set(Some("),
            "and the handle is given to the signal:\n{code}"
        );
    }
}

#[test]
fn a_virtual_loop_hands_its_rows_the_words_each_copies() {
    let of = |clause: &str| {
        let src = format!(
            "[logic]\nlet rows = signal(Vec::<Row>::new());\nlet unit = signal(String::new());\n[view]\nscroll height:400\n    for row in $rows {clause}\n        text \"{{$row.name}}\"\n"
        );
        let code = transpile_source(&src, "demo", None, None)
            .unwrap()
            .rust_code;
        assert!(!code.contains("compile_error!"), "{code}");
        code
    };

    let keyed = of("key row.id virtual row_height:32 copies:\"{row.id}\\t{row.name} {$unit}\"");
    assert!(
        keyed.contains(
            ".map(|row| (row.id, ::std::string::ToString::to_string(&(format!(\"{}\\t{} {}\", row.id, row.name, unit.get())))))"
        ),
        "each row's words go with its key:\n{keyed}"
    );
    assert!(
        keyed.contains("let unit = unit.clone();") || keyed.contains("*/unit = unit.clone();"),
        "what the words read beside the item is kept for the others that read it:\n{keyed}"
    );

    let keyless = of("virtual row_height:32 copies:(row.name.clone())");
    assert!(
        keyless.contains(".enumerate().filter_map(|(__at, row)| ::telar::__markup::Said(&(row.name.clone())).words().map(|__words| (__at, __words)"),
        "a row with no key goes by its place, and one whose words are `None` copies nothing:\n{keyless}"
    );
}

fn virtual_loop(clause: &str) -> String {
    let src = format!(
        "[logic]\nlet rows = signal(Vec::<Row>::new());\nlet cursor = signal(None::<u32>);\n[view]\ncol\n    text \"{{$cursor:?}}\"\n    scroll height:400\n        for row in $rows {clause}\n            text \"{{$row.name}}\"\n"
    );
    transpile_source(&src, "demo", None, None)
        .unwrap()
        .rust_code
}

#[test]
fn a_virtual_loop_reads_the_group_of_each_row_over_its_item() {
    let code = virtual_loop("key row.id virtual row_height:32 group:(row.group())");
    assert!(code.contains("VirtualList::grouped("), "{code}");
    assert!(
        code.contains("move |row| ::core::convert::Into::<::core::option::Option<::telar::RowGroup>>::into(row.group()),"),
        "one group or an option of one:\n{code}"
    );
    assert!(
        code.contains("::telar::RunMotion::Instant,"),
        "rows come and go at once unless it says how:\n{code}"
    );

    let moving = virtual_loop("key row.id virtual row_height:32 motion:(unfolding())");
    assert!(moving.contains("|_| None,"), "{moving}");
    assert!(moving.contains("    unfolding(),"), "{moving}");
}

#[test]
fn a_virtual_loop_keeps_the_rows_it_names_built() {
    let code = virtual_loop("key row.id virtual row_height:32 keep:$cursor");
    assert!(
        code.contains(".keep_built(")
            && code.contains("::core::iter::IntoIterator::into_iter(cursor.get())"),
        "{code}"
    );
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn a_virtual_loop_stands_over_the_rows_it_is_handed_in_whatever_scroll_they_name() {
    let src = "[logic]\nlet items = signal(Vec::<Row>::new());\n[view]\ncol\n    for row in $items key row.id virtual over:(places.rows()) overscan:80\n        text \"{$row.name}\"\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(!code.contains("compile_error!"), "{code}");
    assert!(code.contains("= places.rows();"), "{code}");
    assert!(!code.contains("VirtualRows::"), "none is made:\n{code}");
    assert!(code.contains("(80) as f32,"), "{code}");
}

#[test]
fn a_virtual_loop_without_a_key_has_neither_groups_nor_motion() {
    for clause in ["group:(row.group())", "motion:motion"] {
        let code = virtual_loop(&format!("virtual row_height:32 {clause}"));
        assert!(code.contains("give the loop a `key`"), "{code}");
    }
}

/// A row that is one branch of a condition is that branch's box, so nothing stands between it and the list that places it.
#[test]
fn a_virtual_row_that_is_a_choice_alone_is_the_branch_taken() {
    let src = "[logic]\nlet rows = signal(Vec::<Row>::new());\n[view]\nscroll height:400\n    for row in $rows key row.id virtual row_height:32\n        if tall\n            text \"a\"\n        else\n            text \"b\"\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(code.contains("::telar::__markup::branch_cell("), "{code}");
}

#[test]
fn a_virtual_loop_of_either_kind_builds_two_rows_past_each_edge_by_default() {
    for (height, _) in HEIGHTS {
        let src = format!(
            "[logic]\nlet rows = signal(Vec::<Row>::new());\n[view]\nscroll height:400\n    for row in $rows virtual {height}:48\n        text \"{{$row.name}}\"\n"
        );
        let code = transpile_source(&src, "demo", None, None)
            .unwrap()
            .rust_code;
        assert!(code.contains("(48) as f32 * 2.0,"), "{code}");
    }
}

#[test]
fn a_keyless_virtual_loop_keys_rows_on_their_index_and_reads_the_item_signal() {
    let fixed = "[logic]\nlet rows = signal(Vec::<Row>::new());\n[view]\nscroll height:400\n    for row in $rows virtual row_height:32\n        text \"{$row.name}\"\n";
    let measured = "[logic]\nlet rows = signal(Vec::<Row>::new());\n[view]\nscroll height:400\n    for row in $rows virtual estimated_height:48\n        text \"{$row.name}\"\n";
    for src in [fixed, measured] {
        let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
        assert!(code.contains("VirtualList::positional("), "{code}");
        assert!(
            !code.contains("|row| __index") && !code.contains("compile_error!"),
            "no key closure is written for it:\n{code}"
        );
        assert!(
            code.contains("move |_, row|")
                && code.contains("move || format!(\"{}\", row.get().name)"),
            "the row takes its item signal and its text follows it:\n{code}"
        );
    }
}

#[test]
fn a_keyless_virtual_loop_binds_a_reading_of_each_name_its_pattern_takes() {
    let src = "[logic]\n[view]\nscroll height:400\n    for (a, b) in $pairs virtual row_height:32\n        text \"{$b}\"\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains("VirtualList::positional(") && code.contains("move |_, __item|"),
        "{code}"
    );
    assert!(
        code.contains("let b = ::telar::memo(") && code.contains("b.get()"),
        "{code}"
    );
    assert!(
        !code.contains("let a = ::telar::memo("),
        "a name the row does not read is not followed:\n{code}"
    );
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn a_measured_virtual_loop_outside_a_scroll_is_refused() {
    let src = "[logic]\nlet rows = signal(Vec::<Row>::new());\n[view]\ncol\n    for row in $rows virtual estimated_height:48\n        text \"x\"\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(code.contains("needs an enclosing `scroll`"), "{code}");
}

#[test]
fn both_virtual_heights_are_a_parse_error() {
    let src = "[logic]\n[view]\nscroll\n    for row in $rows virtual row_height:32 estimated_height:48\n        text \"x\"\n";
    let err = transpile_source(src, "demo", None, None).unwrap_err();
    assert!(format!("{err}").contains("alternatives"), "{err}");
}

/// The box a view writes is the only one built, whatever conditions and loops stand in one another inside it.
#[test]
fn regions_in_one_another_build_no_box_of_their_own() {
    let boxes = |view: &str| {
        let src = format!("[logic]\nlet rows = signal(vec![1]);\n[view]\n{view}");
        let code = transpile_source(&src, "demo", None, None)
            .unwrap()
            .rust_code;
        code.matches("Container::").count() + code.matches("ReactiveList::").count()
    };
    let nested = "\n    for row in $rows key *row\n        text \"a\"\n        if $open\n            match $kind\n                1\n                    text \"b\"\n                    text \"c\"\n                _\n                    text \"d\"\n";
    for host in ["row", "col", "grid", "box", "col axis:axis"] {
        assert_eq!(boxes(&format!("{host}{nested}")), 1, "{host}");
    }
    for host in ["overlay", "layer", "lazy when:$open"] {
        assert_eq!(boxes(&format!("{host}{nested}")), 0, "{host}");
    }
}

/// A layout prop reading a signal makes the whole style reactive: the node keeps an effect that re-resolves it, because a `LayoutStyle` is a value handed to the tree once — unlike paint, which is a closure the renderer re-runs. Without this a dragged panel width changed the signal and nothing moved.
#[test]
fn a_signal_sized_container_follows_its_signal() {
    let out = transpile_source(
        "[view]\ncol width:$panel_w\n    text \"body\"\n",
        "demo",
        None,
        None,
    )
    .unwrap();
    assert!(
        out.rust_code.contains(".styled_by("),
        "the container keeps a style effect:\n{}",
        out.rust_code
    );
    assert!(
        out.rust_code.contains("panel_w.get()"),
        "and the effect reads the signal:\n{}",
        out.rust_code
    );

    let constant = transpile_source(
        "[view]\ncol width:300\n    text \"body\"\n",
        "demo",
        None,
        None,
    )
    .unwrap();
    assert!(
        !constant.rust_code.contains(".styled_by("),
        "a constant size costs no effect:\n{}",
        constant.rust_code
    );
}

/// An attribute a tag does not accept used to map to a builder call that did nothing, or to nothing at all — `cols:` on a plain `box` compiled and had no effect. The table it checks is the one the analyzer completes from, so what the editor never suggests is what the build now refuses.
#[test]
fn an_attribute_a_tag_does_not_take_is_named() {
    let out = transpile_source("[view]\nbox nonsense:4 width:10\n", "demo", None, None).unwrap();
    assert!(
        out.rust_code
            .contains("`nonsense` is not an attribute of `box`"),
        "the offending key and tag are both named:\n{}",
        out.rust_code
    );

    let component = transpile_source("[view]\nmy_widget anything:4\n", "demo", None, None).unwrap();
    assert!(
        !component.rust_code.contains("is not an attribute"),
        "a component tag is exempt:\n{}",
        component.rust_code
    );
}

/// The idiom `layout_signal` is used for in Rust, reachable from the view: read where a node ended up so a sibling can be drawn from it. With a transform transition it is the whole of a sliding indicator, which is why the two landed together.
///
/// **The copy is guarded**, and that is the difference between a rect somebody can build on and one nothing can afford to read: the layout runs on every frame something moves and a signal notifies on every write, so an unguarded mirror wakes each of its readers whether or not the rectangle moved.
#[test]
fn track_rect_mirrors_a_node_into_a_signal_and_keeps_the_effect() {
    let src = "[logic]\nlet active = signal(Rect::ZERO);\n[view]\ncol\n    box track_rect:active width:20\n";
    let out = transpile_source(src, "demo", None, None).unwrap();
    let code = &out.rust_code;
    assert!(
        code.contains("layout_signal(__built.layout_node())"),
        "the node's own rect signal is the source:\n{code}"
    );
    assert!(
        code.contains("active.set(__now);"),
        "and it is mirrored into the author's signal:\n{code}"
    );
    assert!(
        code.contains("if active.peek() != __now"),
        "only when it moved, or every reader of it wakes on every frame:\n{code}"
    );
    assert!(
        code.contains("effect(move || {"),
        "as a bare effect, owned by the scope that built the widget rather than parked on it:\n{code}"
    );
}

/// `cursor:` names a variant or works one out, because a box's shape is as often picked as it is written: a strip that could run either way would otherwise have to be two components with one attribute between them.
#[test]
fn a_cursor_is_a_keyword_or_the_expression_that_answers_with_one() {
    let named = transpile_source("[view]\nbox cursor:col_resize\n", "demo", None, None).unwrap();
    assert!(
        named.rust_code.contains(".cursor(Cursor::ColResize)"),
        "a name in the table is the variant it names:\n{}",
        named.rust_code
    );
    let worked_out =
        transpile_source("[view]\nbox cursor:(along(axis))\n", "demo", None, None).unwrap();
    assert!(
        worked_out
            .rust_code
            .contains(".maybe_cursor(::telar::__markup::follow_declared(move || (&::telar::__markup::Handed(along(axis))).declared()))"),
        "and anything else is the expression the author wrote, without its delimiters, followed as it reads:\n{}",
        worked_out.rust_code
    );
}

/// And a shape that reads something follows it, like a color: the box takes a `Reactive<Cursor>`, so what is written once is written once and what is read is read again.
#[test]
fn a_cursor_that_reads_a_signal_keeps_reading_it() {
    let out = transpile_source(
        "[logic]\nlet busy = signal(false);\n[view]\nbox cursor:(shape($busy))\n",
        "demo",
        None,
        None,
    )
    .unwrap();
    assert!(
        out.rust_code
            .contains("::telar::__markup::follow_declared(move || (&::telar::__markup::Handed(shape(busy.get()))).declared())"),
        "the read is kept as one:\n{}",
        out.rust_code
    );
}

/// A number that is not a literal used to be dropped where it stood — no cursor call, no threshold, no diagnostic — which is the one failure a value grammar must not have.
#[test]
fn a_computed_number_reaches_the_property_it_was_written_on() {
    let out = transpile_source(
        "[logic]\nconst REACH: f32 = 18.0;\n[view]\nbox drag_threshold:(REACH * 0.5) line_height:(UNIT / 11.0)\n    text \"long\" max_lines:(rows.saturating_add(1))\n",
        "demo",
        None,
        None,
    )
    .unwrap();
    let code = &out.rust_code;
    assert!(
        code.contains(".drag_threshold(REACH * 0.5)"),
        "a threshold is an expression:\n{code}"
    );
    assert!(
        code.contains(".with_line_height(UNIT / 11.0)"),
        "so is a line height:\n{code}"
    );
    assert!(
        code.contains(".declaring_if((&::telar::__markup::Handed(rows.saturating_add(1))).declared(), |__s, __v| __s.with_clamp(__v, false))"),
        "and a count stays a count, not a float:\n{code}"
    );
}

/// The parens a `when:` needs to hold its spaces are the markup's delimiters, like everywhere else: left on, they warn `unused_parens` in generated code the author cannot edit.
#[test]
fn a_lazy_condition_leaves_its_delimiters_behind() {
    let out = transpile_source(
        "[logic]\nlet shown = signal(false);\n[view]\ncol\n    lazy when:(ready(&held, 2))\n        text \"there\"\n",
        "demo",
        None,
        None,
    )
    .unwrap();
    assert!(
        out.rust_code.contains("move || ready(&held, 2)"),
        "the condition is spliced without them:\n{}",
        out.rust_code
    );
}

/// `shown:` is a layout property and not a block, which is the whole point of it: the subtree it takes out of flow is still there, with its scroll where it was and its canvas measured — and it comes back because the style says so, where a `display_none` written once could never be undone.
#[test]
fn shown_is_a_layout_value_that_re_resolves() {
    let out = transpile_source(
        "[logic]\nlet open = signal(true);\n[view]\nbox shown:$open width:20\n",
        "demo",
        None,
        None,
    )
    .unwrap();
    let code = &out.rust_code;
    assert!(
        code.contains(
            ".declaring_if((&::telar::__markup::Handed(open.get())).declared(), |__s, __v| __s.shown(__v))"
        ),
        "the flag is read where it is written:\n{code}"
    );
    assert!(
        code.contains(".styled_by("),
        "and a value that reads something makes the whole style follow it:\n{code}"
    );
}

/// The same box sticks or does not as state says, without being rebuilt: a reduced-motion variant that switches the sticking off rather than faking it with a track the box cannot travel.
#[test]
fn sticky_follows_what_it_reads() {
    let out = transpile_source(
        "[logic]\nlet pinned = signal(true);\n[view]\ncol height:600\n    box sticky:$pinned inset_top:0 height:40\n",
        "demo",
        None,
        None,
    )
    .unwrap();
    let code = &out.rust_code;
    assert!(code.contains(".declaring_if((&::telar::__markup::Handed(pinned.get())).declared(), |__s, __v| __s.sticky_when(__v))"), "{code}");
    assert!(code.contains(".styled_by("), "{code}");

    let negated = transpile_source(
        "[logic]\nlet reduced = signal(false);\n[view]\ncol height:600\n    box sticky:!$reduced inset_top:0 height:40\n",
        "demo",
        None,
        None,
    )
    .unwrap();
    assert!(
        negated.rust_code.contains(".declaring_if((&::telar::__markup::Handed(!reduced.get())).declared(), |__s, __v| __s.sticky_when(__v))"),
        "{}",
        negated.rust_code
    );

    let constant = transpile_source(
        "[view]\ncol height:600\n    box sticky inset_top:0 height:40\n",
        "demo",
        None,
        None,
    )
    .unwrap();
    assert!(
        !constant.rust_code.contains(".styled_by("),
        "the bare flag cannot change:\n{}",
        constant.rust_code
    );
}

/// A field that opens holding the keyboard, says who holds it, and can be given up — the three things a field that stands in for something else needs, and the three that used to keep one in hand-written Rust. `track_focus_id:` in particular is not something `[logic]` could do: it runs before the widget exists.
#[test]
fn a_field_can_open_focused_say_so_and_be_given_up() {
    let out = transpile_source(
        "[logic]\nlet typed = signal(String::new());\nlet holds = signal(None);\n[view]\ninput value:typed focus_when_built track_focus_id:holds on_cancel:(|| typed.set(String::new()))\n",
        "demo",
        None,
        None,
    )
    .unwrap();
    let code = &out.rust_code;
    assert!(
        code.contains(".focus_when_built()"),
        "it opens focused:\n{code}"
    );
    assert!(
        code.contains(
            ".on_cancel({ let typed = typed.clone(); move || typed.set(String::new()) })"
        ),
        "escape is answerable, with its own copy of the signal `value:` reads too:\n{code}"
    );
    assert!(
        code.contains("let __id = Some(__field.focus_id());")
            && code.contains("holds.set(__id.clone());"),
        "and it publishes the id it holds the keyboard under:\n{code}"
    );
    assert!(
        code.contains("on_cleanup(move || if holds.peek() == __id { holds.set(None); });"),
        "withdrawn when the field goes, unless a field built since holds it:\n{code}"
    );
}

/// A transform is read per frame from a closure the renderer already re-runs, so animating one costs a repaint and no relayout — which is what lets `transition(…)` reach past paint without breaking the invariant the whole design rests on. It is also the half of a sliding indicator that is not `track_rect`.
#[test]
fn a_transform_can_be_transitioned() {
    let src = "[logic]\nlet x = signal(0.0f32);\n[view]\nbox translate_x:$x transition(translate_x 200ms)\n";
    let out = transpile_source(src, "demo", None, None).unwrap();
    let code = &out.rust_code;
    assert!(
        code.contains("motion::Animated::new") && code.contains(".retarget("),
        "the value is retargeted through a persistent Animated:\n{code}"
    );
    assert!(
        code.contains("transform("),
        "and still lands on the transform closure:\n{code}"
    );
}

/// The layout box stays out: animating it would put a layout pass in every frame of every transition, which is a separate decision from this one.
#[test]
fn transitioning_the_layout_box_is_still_refused() {
    let src = "[view]\nbox width:40 transition(width 200ms)\n";
    let out = transpile_source(src, "demo", None, None).unwrap();
    assert!(
        out.rust_code.contains("compile_error!"),
        "an unsupported property is named, not ignored:\n{}",
        out.rust_code
    );
}

/// The shape `if` could never express, and the reason 14 of the 16 `widget "…"` escapes in a real launcher config are icons: three arms of different structure, a payload bound out of the matched variant, and a key that is the payload's own identity rather than the variant — so re-arriving at the same picture does not rebuild.
#[test]
fn a_reactive_match_extracts_a_payload_and_keys_on_it() {
    let src = "[logic]\nlet state = signal(RemoteState::Loading);\n[view]\ncol\n    match $state as s key s.as_ready().map(|svg| svg.id())\n        RemoteState::Ready(svg)\n            svg src:svg\n        RemoteState::Failed(_)\n            box width:16 height:16\n        _\n            text \"…\"\n";
    let out = transpile_source(src, "demo", None, None).unwrap();
    let code = &out.rust_code;
    assert!(
        code.contains("RemoteState::Ready(svg) => ((0usize, __key)"),
        "the payload is taken by the arm's own pattern:\n{code}"
    );
    assert!(
        code.contains("let svg = ::telar::memo("),
        "and the arm reads what it holds now:\n{code}"
    );
    assert!(
        code.contains("s.as_ready().map(|svg| svg.id())"),
        "the key is the payload's identity, not the variant:\n{code}"
    );
    assert!(
        code.contains("state.get()"),
        "and the scrutinee is read reactively:\n{code}"
    );
}

/// What tells one build from another is which arm matches, its guard included, whatever the type matched: two arms on one variant are two builds, and a payload changing under one arm is none.
#[test]
fn a_keyless_reactive_match_reconciles_on_the_arm_that_matches() {
    let src = "[logic]\nlet state = signal(Some(0u8));\n[view]\ncol\n    match $state\n        Some(n) if n > 9\n            text \"many {$n}\"\n        Some(n)\n            text \"{$n}\"\n        None\n            text \"none\"\n";
    let out = transpile_source(src, "demo", None, None).unwrap();
    for arm in [
        "Some(n) if n > 9 => (0usize, __Arms0::Arm0((n.to_owned(),))),",
        "Some(n) => (1usize, __Arms0::Arm1((n.to_owned(),))),",
        "None => (2usize, __Arms0::Arm2(())),",
    ] {
        assert!(out.rust_code.contains(arm), "{arm}:\n{}", out.rust_code);
    }
}

/// `None` reads as a name wherever a pattern may bind one, and an arm that hands the value on is not reading what it matched.
#[test]
fn a_bare_variant_in_an_arm_is_no_name_the_arm_binds() {
    let src = "[logic]\nlet state = signal(None::<u8>);\n[view]\ncol\n    match $state\n        None\n            badge status:None\n        Some(n)\n            badge status:n\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains("None => (0usize, __Arms0::Arm0(()))"),
        "{code}"
    );
    assert!(!code.contains("let None"), "{code}");
}

#[test]
fn a_name_deep_in_a_loops_pattern_reads_its_own_part_of_the_item() {
    let src = "[logic]\n[view]\ncol\n    for (at, Entry { label, .. }) in $entries key *at\n        text \"{$label}\"\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains("let label = ::telar::memo(move || __item.with(|__value| { #[allow(unused_variables)] let (at, Entry { label, .. }) = __value; label.to_owned() }));"),
        "{code}"
    );
    assert!(code.contains("label.get()"), "{code}");
}

/// A scrutinee with no `$` is chosen once when what it read cannot change, and rebuilt whenever it can: the run tells which, so a scrutinee reading state through a method nothing in the source shows is still followed.
#[test]
fn a_match_without_a_signal_follows_what_its_scrutinee_read() {
    let src = "[view]\ncol\n    match props.kind\n        Kind::One\n            text \"one\"\n        _\n            text \"other\"\n";
    let out = transpile_source(src, "demo", None, None).unwrap();
    let code = &out.rust_code;
    assert!(
        code.contains("::telar::__markup::branches(") && code.contains("let _ = &(__props_kind)"),
        "the run decides by what the scrutinee reads:\n{code}"
    );
    assert!(
        code.contains("Kind::One => {") && code.contains("__slots.extend("),
        "and its arm is built among its siblings:\n{code}"
    );
}

/// `Svg::stroke_width` is how a theme draws every icon at one weight without editing the assets, and it was reachable only from Rust — which is one of the two reasons a themed icon could not be a `.rsx` component.
#[test]
fn svg_stroke_overrides_the_documents_own_weight() {
    let literal = transpile_source(
        "[view]\ncol\n    svg src:props.icon stroke_width:1.5\n",
        "demo",
        None,
        None,
    )
    .unwrap();
    assert!(
        literal.rust_code.contains(".stroke_width("),
        "stroke reaches the builder:\n{}",
        literal.rust_code
    );

    let live = transpile_source(
        "[logic]\nlet weight = signal(2.0f32);\n[view]\ncol\n    svg src:props.icon stroke_width:$weight\n",
        "demo",
        None,
        None)
    .unwrap();
    assert!(
        live.rust_code.contains(".stroke_width(") && live.rust_code.contains("weight.get()"),
        "and a signal is read inside the closure:\n{}",
        live.rust_code
    );

    let none =
        transpile_source("[view]\ncol\n    svg src:props.icon\n", "demo", None, None).unwrap();
    assert!(
        !none.rust_code.contains(".stroke_width("),
        "an svg that asks for no stroke keeps the document's own:\n{}",
        none.rust_code
    );
}

#[test]
fn svg_without_color_generates_none() {
    let src = "[view]\ncol\n    svg src:props.icon\n";
    let out = transpile_source(src, "demo", None, None).unwrap();
    assert!(
        out.rust_code.contains("|| None,"),
        "missing default color closure:\n{}",
        out.rust_code
    );
}

#[test]
fn lazy_defers_its_subtree_behind_a_when_condition() {
    let src = "[logic]\nlet show = signal(false);\nlet count = signal(0i32);\n[view]\ncol\n    lazy when:$show\n        text \"count {$count}\"\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(!code.contains("compile_error!"), "{code}");
    assert!(
        code.contains("Lazy::new("),
        "no Lazy widget emitted:\n{code}"
    );
    assert!(
        code.contains("{ let show = show.clone(); move || show.get() }"),
        "the condition must read the signal through its own clone:\n{code}"
    );
    assert!(
        code.contains("let count = count.clone();"),
        "the deferred subtree's signals must be cloned into the build closure:\n{code}"
    );
    assert!(
        code.contains("move || -> Result<Vec<Box<dyn LayoutItem>>, LayoutError>"),
        "missing deferred build closure:\n{code}"
    );
}

// Regression: a signal read inside a reactive branch was moved into the branch closure, breaking later reads.
#[test]
fn a_reactive_if_clones_the_signals_its_branches_read() {
    let src = "[logic]\nlet show = signal(true);\nlet count = signal(0i32);\n[view]\ncol\n    if $show\n        text \"in branch {$count}\"\n    text \"outside {$count}\"\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(!code.contains("compile_error!"), "{code}");
    assert!(
        code.contains("let count = count.clone();"),
        "the branch closure must clone the signal it reads, not move it:\n{code}"
    );
    assert!(
        code.contains("move || (show.get(), ())"),
        "the condition still clones separately:\n{code}"
    );
}

#[test]
fn a_branch_clones_what_a_class_it_names_reads() {
    let src = "[logic]\nlet start = true;\nlet corner = std::rc::Rc::new(|| 4.0f32);\n[style]\n@rounded\n    radius: (corner())\n[view]\nif start\n    col @rounded\nelse\n    row @rounded\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(!code.contains("compile_error!"), "{code}");
    assert!(
        code.contains("let corner = ::core::clone::Clone::clone(&corner);"),
        "the branch closure must clone what the class reads, not move it:\n{code}"
    );
}

#[test]
fn a_reactive_for_clones_the_signals_its_body_reads() {
    let src = "[logic]\nlet items = signal(vec![1i32, 2]);\nlet scale = signal(2i32);\n[view]\ncol\n    for n in $items\n        text \"{$scale}\"\n    text \"outside {$scale}\"\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(!code.contains("compile_error!"), "{code}");
    assert!(
        code.contains("let scale = scale.clone();"),
        "the item builder must clone the signal its body reads:\n{code}"
    );
}

// The loop variable is the closure parameter, so a prelude clone would name a binding that does not exist.
#[test]
fn a_reactive_for_never_clones_its_own_loop_variable() {
    let src = "[logic]\nlet items = signal(vec![1i32, 2]);\n[view]\ncol\n    for n in $items\n        text \"{n}\"\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    // Only the line above the builder matters; the clone inside it is the leaf emitter cloning the parameter.
    let lines: Vec<&str> = code.lines().collect();
    let builder = lines
        .iter()
        .position(|l| l.contains("move |n| ->"))
        .expect("item builder closure");
    assert!(
        !lines[builder - 1].contains("let n = n.clone();"),
        "the loop variable must not be cloned above its own closure:\n{code}"
    );
}

/// A `$name` is a capture only where `name` comes from outside the closure. A view `let` at the top of a loop body declares *inside* it, so `track_rect:rect` under `let rect = …` names that binding — and the prelude that cloned it emitted `let rect = rect.clone();` above the closure, against a name nothing had bound yet.
#[test]
fn a_view_let_inside_a_loop_is_not_cloned_above_it() {
    let src = "[logic]\nlet chips = signal(vec![1i32, 2]);\nlet rects = 3i32;\n[view]\ncol\n    text \"{rects}\"\n    for m in $chips key m\n        let rect = chip_rect(&rects, m)\n        row track_rect:rect\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    let builder = code.find("move |m| ->").expect("item builder closure");
    assert!(
        !code[..builder].contains("let rect = rect.clone();"),
        "the loop's own `let` must not be cloned above the closure that makes it:\n{code}"
    );
    assert!(
        code[..builder].contains("let rects = rects.clone();"),
        "while the `[logic]` binding the `let` reads, which the text reads too, still is:\n{code}"
    );
}

/// The same for a name the loop's own pattern binds: `for (m, rect) in $chips` makes `rect` a closure parameter, and a prelude above the closure reaches nothing.
#[test]
fn a_loop_pattern_binding_read_as_a_signal_is_not_cloned_above_it() {
    let src = "[logic]\nlet chips = signal(vec![(1i32, 2i32)]);\n[view]\ncol\n    for (m, rect) in $chips key *m\n        row track_rect:rect\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    let builder = code.find("move |__item| ->").expect("item builder closure");
    assert!(
        !code[..builder].contains("let rect = rect.clone();"),
        "a pattern binding must not be cloned above its own closure:\n{code}"
    );
}

#[test]
fn a_signal_free_reactive_branch_takes_only_what_its_condition_reads() {
    let src =
        "[logic]\nlet show = signal(true);\n[view]\ncol\n    if $show\n        text \"static\"\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(code.contains("::telar::__markup::branches("), "{code}");
    assert_eq!(
        code.matches(".clone();").count(),
        2,
        "the condition is cloned into its source and its build, and nothing else:\n{code}"
    );
}

#[test]
fn lazy_without_a_condition_is_a_compile_error() {
    let src = "[view]\ncol\n    lazy\n        text \"hi\"\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains("compile_error!(\"lazy: needs a `when:` condition"),
        "a `lazy` with nothing to defer until must not silently build eagerly:\n{code}"
    );
}

#[test]
fn svg_missing_src_falls_back_to_undefined_placeholder() {
    let src = "[view]\ncol\n    svg width:24 height:24\n";
    let out = transpile_source(src, "demo", None, None).unwrap();
    assert!(
        out.rust_code.contains("__svg_data"),
        "missing placeholder identifier:\n{}",
        out.rust_code
    );
}

#[test]
fn svg_src_value_carries_an_expr_span() {
    let src = "[logic]\nlet icon = 1i32;\n[view]\ncol\n    svg src:icon width:24\n";
    let out = transpile_source(src, "demo", None, None).unwrap();
    let spans: Vec<&str> = out
        .expr_spans
        .iter()
        .map(|s| &src[s.rsx_start as usize..(s.rsx_start + s.len) as usize])
        .collect();
    assert!(
        spans.contains(&"icon"),
        "svg src value should map back to `icon`; got spans {spans:?}"
    );
}

#[test]
fn svg_color_token_resolves_through_theme() {
    let src = "[view]\ncol\n    svg src:props.icon color:$theme.accent width:18 height:18\n";
    let code = transpile_source(src, "demo", Some("NordTheme"), None)
        .unwrap()
        .rust_code;
    assert!(
        code.contains("move || Some(theme.get().accent) }"),
        "a tint re-reads the theme each frame:\n{code}"
    );
}

#[test]
fn svg_src_signal_is_reactive_and_clones_the_handle() {
    let src = "[logic]\nlet glyph = signal(props.icon.clone());\n[view]\ncol\n    svg src:$glyph color:theme.accent width:18 height:18\n";
    let code = transpile_source(src, "demo", Some("NordTheme"), None)
        .unwrap()
        .rust_code;
    assert!(
        code.contains("{ let glyph = glyph.clone(); move || glyph.get() }"),
        "reactive src should clone + read the signal each view:\n{code}"
    );
    assert!(
        !code.contains("let __src = glyph"),
        "reactive src must not freeze the handle at construction:\n{code}"
    );
}

#[test]
fn svg_src_expr_is_held_as_itself_when_it_reads_nothing() {
    let src = "[view]\ncol\n    svg src:icon(\"bell\") width:18 height:18\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains("let __src = Reactive::follow(move || icon(\"bell\").clone());")
            && code.contains("move || __src.get(),"),
        "worked out once, and held as itself when that read no state:\n{code}"
    );
}

#[test]
fn transition_opacity_hoists_animated_and_wraps_reactive_read() {
    let src = "[logic]\nlet fade = signal(1.0f32);\n[view]\nbox opacity:$fade transition(opacity 200ms ease_out)\n    text \"hi\"\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains("let __transition_0 = motion::Animated::new((&::telar::__markup::Handed(fade.get())).declared().unwrap_or(1.0), motion::tween(std::time::Duration::from_millis(200), motion::Easing::EaseOut));"),
        "missing hoisted Animated:\n{code}"
    );
    assert!(
        code.contains(".opacity({ let fade = fade.clone(); move || { __transition_0.retarget((&::telar::__markup::Handed(fade.get())).declared().unwrap_or(1.0)); __transition_0.get() } })"),
        "missing opacity retarget+get:\n{code}"
    );
}

#[test]
fn transition_fill_with_theme_color_and_cubic_bezier() {
    let src = "[view]\nbox fill:$theme.primary transition(fill 150ms cubic_bezier(0.4,0,0.2,1))\n    text \"x\"\n";
    let code = transpile_source(src, "demo", Some("SandboxTheme"), None)
        .unwrap()
        .rust_code;
    assert!(
        code.contains("let __transition_0 = motion::Animated::new(theme.get().primary, motion::tween(std::time::Duration::from_millis(150), motion::Easing::CubicBezier(0.4, 0.0, 0.2, 1.0)));"),
        "missing cubic_bezier Animated:\n{code}"
    );
    assert!(
        code.contains(
            ".with_fill({ __transition_0.retarget(theme.get().primary); __transition_0.get() })"
        ),
        "missing fill retarget+get:\n{code}"
    );
}

#[test]
fn transition_fill_spring() {
    let src = "[view]\nbox fill:#3d78fa transition(fill spring(170,26))\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains("motion::spring(170.0, 26.0)"),
        "missing spring curve:\n{code}"
    );
    assert!(
        code.contains("motion::Animated::new(Color::rgba(61.0 / 255.0, 120.0 / 255.0, 250.0 / 255.0, 255.0 / 255.0), motion::spring(170.0, 26.0))"),
        "spring Animated should seed from the fill color:\n{code}"
    );
}

#[test]
fn transition_multiple_properties_comma_separated() {
    let src = "[logic]\nlet fade = signal(1.0f32);\n[view]\nbox fill:#3d78fa opacity:$fade transition(opacity 200ms, fill 150ms linear)\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains(
            "motion::tween(std::time::Duration::from_millis(150), motion::Easing::Linear)"
        ),
        "missing fill linear tween:\n{code}"
    );
    assert!(
        code.contains(
            "motion::tween(std::time::Duration::from_millis(200), motion::Easing::EaseOut)"
        ),
        "missing opacity default-easing tween:\n{code}"
    );
    assert!(
        code.contains("let __transition_0 =") && code.contains("let __transition_1 ="),
        "expected two hoisted animations:\n{code}"
    );
}

#[test]
fn transition_unsupported_property_emits_compile_error() {
    let src = "[view]\nbox fill:#3d78fa transition(radius 200ms)\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains("compile_error!(\"transition: unsupported property `radius`"),
        "unsupported prop should emit a compile_error:\n{code}"
    );
}

#[test]
fn transition_invalid_duration_emits_compile_error() {
    let src = "[view]\nbox opacity:0.5 transition(opacity 200)\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains("compile_error!(\"transition `opacity` has an invalid duration `200`"),
        "invalid duration should emit a compile_error:\n{code}"
    );
}

#[test]
fn transition_inside_for_loop_hoists_animated_per_iteration() {
    let src = "[logic]\nlet items = vec![1,2,3];\n[view]\ncol\n    for item in items.iter()\n        box fill:#3d78fa transition(fill 200ms)\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        !code.contains("compile_error!"),
        "transition inside a for must be accepted:\n{code}"
    );
    assert!(
        code.contains("let __transition_0 = motion::Animated::new(Color::rgba(61.0 / 255.0, 120.0 / 255.0, 250.0 / 255.0, 255.0 / 255.0), motion::tween(std::time::Duration::from_millis(200), motion::Easing::EaseOut));"),
        "missing hoisted Animated:\n{code}"
    );
    let for_pos = code
        .find("for item in items.iter() {")
        .expect("for loop emitted");
    let hoist_pos = code
        .find("let __transition_0 =")
        .expect("hoisted Animated present");
    let ctor_pos = code
        .find("StyledContainer::new")
        .expect("styled container emitted");
    assert!(
        for_pos < hoist_pos && hoist_pos < ctor_pos,
        "Animated hoist must sit inside the loop body, before its widget's constructor:\n{code}"
    );
}

#[test]
fn transition_inside_for_loop_uses_distinct_counters_per_element() {
    let src = "[logic]\nlet items = vec![1,2,3];\n[view]\ncol\n    for item in items.iter()\n        box fill:#3d78fa transition(fill 150ms)\n        box stroke:#111111 transition(stroke 150ms)\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        !code.contains("compile_error!"),
        "both transitions inside the for must be accepted:\n{code}"
    );
    assert!(
        code.contains("let __transition_0 =") && code.contains("let __transition_1 ="),
        "expected two distinct hoisted animations, one per element in the loop body:\n{code}"
    );
}

#[test]
fn reactive_opacity_without_transition_reads_signal_each_run() {
    let src = "[logic]\nlet fade = signal(0.5f32);\n[view]\nbox opacity:$fade\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains(".opacity({ let fade = fade.clone(); move || (&::telar::__markup::Handed(fade.get())).declared().unwrap_or(1.0) })"),
        "reactive opacity should read the signal in a closure:\n{code}"
    );
    assert!(
        !code.contains("motion::"),
        "no transition means no motion usage:\n{code}"
    );
}

#[test]
fn static_opacity_still_supported_as_closure() {
    let src = "[view]\nbox fill:#3d78fa opacity:0.5\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains(".opacity(|| 0.5)"),
        "static opacity should emit a capture-free closure:\n{code}"
    );
}

#[test]
fn a_faded_box_is_kept_reachable_only_when_it_says_so() {
    let src = "[logic]\nlet shown = signal(0.0f32);\n[view]\nrow opacity:$shown reachable_when_faded\n    text \"x\"\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(code.contains(".reachable_when_faded()"), "{code}");
    assert!(!code.contains("compile_error!"), "{code}");

    let plain = "[view]\nrow opacity:0.0\n    text \"x\"\n";
    let code = transpile_source(plain, "demo", None, None)
        .unwrap()
        .rust_code;
    assert!(!code.contains(".reachable_when_faded()"), "{code}");
}

#[test]
fn reachable_when_faded_needs_an_opacity_to_fade_by() {
    let src = "[view]\nbox width:20 reachable_when_faded\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains("compile_error!") && code.contains("needs `opacity:`"),
        "{code}"
    );

    let classed = "[style]\n@ghost\n    opacity: 0\n[view]\nrow @ghost reachable_when_faded\n    text \"x\"\n";
    let code = transpile_source(classed, "demo", None, None)
        .unwrap()
        .rust_code;
    assert!(
        code.contains(".reachable_when_faded()") && !code.contains("compile_error!"),
        "an opacity from a class fades the box as well:\n{code}"
    );
}

#[test]
fn transition_fill_from_class_is_wired_without_false_error() {
    let src = "[style]\n@card\n    fill: #3d78fa\n    radius: 12\n[view]\ncol @card transition(fill 150ms)\n    text \"x\"\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        !code.contains("compile_error!"),
        "class-provided fill should be animatable:\n{code}"
    );
    assert!(
        code.contains("motion::Animated::new"),
        "class fill transition should be wired:\n{code}"
    );
}

#[test]
fn dynamic_radius_forwards_the_expression_not_zero() {
    let code = transpile_source(
        "[logic]\nlet accent = signal(Color::WHITE);\n[view]\nbox fill:$accent radius:rad\n",
        "demo",
        None,
        None,
    )
    .unwrap()
    .rust_code;
    assert!(
        code.contains("with_radius(BorderRadius::all((&::telar::__markup::Handed(rad)).declared().unwrap_or(0.0)))"),
        "a variable radius should forward verbatim:\n{code}"
    );
    let lit = transpile_source(
        "[logic]\nlet accent = signal(Color::WHITE);\n[view]\nbox fill:$accent radius:8\n",
        "demo",
        None,
        None,
    )
    .unwrap()
    .rust_code;
    assert!(
        lit.contains("with_radius(BorderRadius::all(8.0))"),
        "a literal radius still works:\n{lit}"
    );
}

fn paint_code(view: &str) -> String {
    transpile_source(&format!("[view]\n{view}\n"), "demo", None, None)
        .unwrap()
        .rust_code
}

/// The shorthand every `border-b` in a ported app turns into, and the one attribute it has to stay.
#[test]
fn the_stroke_width_shorthand_names_one_side() {
    let code = paint_code("box stroke:#ff0000 stroke_width:\"0 0 1 0\"");
    assert!(
        code.contains("[0.0, 0.0, 1.0, 0.0])"),
        "the four values reach the style in CSS order:\n{code}"
    );
}

/// The other 22 components' worth of existing markup: a plain width still emits nothing per-side, so the stroke keeps deciding its own thickness.
#[test]
fn a_plain_stroke_width_stays_uniform() {
    let code = paint_code("box stroke:#ff0000 stroke_width:2");
    assert!(
        code.contains("Border::new(Paint::Solid(Color::rgba(255.0 / 255.0, 0.0 / 255.0, 0.0 / 255.0, 255.0 / 255.0)), [2.0; 4])"),
        "a uniform border puts its one width on all four sides:\n{code}"
    );
}

/// A width that is not a literal is emitted as written: it used to be parsed as one, fail, and draw a one-pixel border whatever the theme said.
#[test]
fn a_uniform_stroke_width_that_reads_is_not_replaced_by_a_hairline() {
    let themed = paint_code("box stroke:#ff0000 stroke_width:$theme.border_width");
    assert!(
        themed.contains("border_width; 4]") && !themed.contains("[1.0; 4]"),
        "the theme's width reaches all four sides:\n{themed}"
    );
    let called = paint_code("box stroke:#ff0000 stroke_width:(hairline() * 2.0)");
    assert!(
        called.contains(
            "[(&::telar::__markup::Handed(hairline() * 2.0)).declared().unwrap_or(1.0); 4])"
        ),
        "an expression is spliced as written, a hairline only where it answers `None`:\n{called}"
    );
    let unwritten = paint_code("box stroke:#ff0000");
    assert!(
        unwritten.contains("[1.0; 4])"),
        "a stroke with no width is still a hairline:\n{unwritten}"
    );
}

/// The same silent default the stroke width had: a shadow's offsets and blur were parsed as literals and fell back to `0`, `4` and `8` for anything else.
#[test]
fn a_shadow_number_that_reads_is_emitted_as_written() {
    let code = paint_code(
        "box fill:#ff0000 shadow_x:offset() shadow_y:$theme.lift shadow_blur:(blur * 2.0)",
    );
    assert!(
        code.contains(
            "Shadow::new((&::telar::__markup::Handed(offset())).declared().unwrap_or(0.0), "
        ) && code.contains(
            ".lift, (&::telar::__markup::Handed(blur * 2.0)).declared().unwrap_or(8.0), "
        ),
        "every shadow number reaches `Shadow::new`:\n{code}"
    );
    let unwritten = paint_code("box fill:#ff0000 shadow_color:#000000");
    assert!(
        unwritten.contains("Shadow::new(0.0, 4.0, 8.0, "),
        "an unwritten one keeps its default:\n{unwritten}"
    );
    let invalid = paint_code("box fill:#ff0000 shadow_blur:5x%");
    assert!(
        invalid.contains("compile_error!"),
        "a value the key cannot mean is refused rather than defaulted:\n{invalid}"
    );
}

/// A class's paint values are checked as an inline attribute's are, since nothing else would stop one reaching a default.
#[test]
fn a_class_paint_value_the_key_cannot_mean_is_refused() {
    let code = transpile_source(
        "[style]\n@card\n    stroke: #ff0000\n    stroke_width: 5x%\n[view]\nbox @card\n",
        "demo",
        None,
        None,
    )
    .unwrap()
    .rust_code;
    assert!(
        code.contains("compile_error!(\"in `@card`: `5x%` is not a percentage\")"),
        "{code}"
    );
}

/// A class on a component strokes its surface with the width the class names, read as written.
#[test]
fn a_component_class_stroke_width_is_emitted_as_written() {
    let code = transpile_source(
        "[style]\n@outlined\n    stroke: #ff0000\n    stroke_width: hairline()\n[view]\nbutton @outlined label:\"Save\"\n",
        "demo",
        None,
        None,
    )
    .unwrap()
    .rust_code;
    assert!(
        code.contains(", hairline()))"),
        "the width reaches `Border::uniform`:\n{code}"
    );
}

/// `fill_rule` used to fall back to winding for any spelling it did not know, so a misspelled `even_odd` filled the other way with nothing to say why.
#[test]
fn a_path_fill_rule_takes_only_the_words_it_knows() {
    let even =
        paint_code("path d:\"M0,0 L10,0 Z\" fill:#ff0000 fill_rule:even_odd width:10 height:10");
    assert!(even.contains("fill_rule: FillRule::EvenOdd"), "{even}");
    let misspelled =
        paint_code("path d:\"M0,0 L10,0 Z\" fill:#ff0000 fill_rule:even_od width:10 height:10");
    assert!(
        misspelled.contains("compile_error!(\"`fill_rule:even_od` is not a value of `fill_rule`"),
        "{misspelled}"
    );
}

/// An empty quoted family used to become sans-serif, a choice nobody wrote.
#[test]
fn an_empty_font_family_is_refused() {
    let code = paint_code("text \"x\" font_family:\"\"");
    assert!(
        code.contains("compile_error!(\"`font_family:\\\"\\\"` names no family"),
        "{code}"
    );
}

/// `key(…)` is the only spelling left that admits a space, so every value needing one has to arrive through it. A consumer that only ever saw the quoted or comma-joined spelling would drop the parenthesized one silently, which is the one failure this grammar cannot afford.
#[test]
fn the_parenthesized_form_reaches_every_multi_token_value() {
    let stroke = paint_code("box stroke:#ff0000 stroke_width(0 0 1 0)");
    assert!(
        stroke.contains("[0.0, 0.0, 1.0, 0.0])"),
        "stroke_width:\n{stroke}"
    );
    let cols = paint_code("grid cols(1fr 2fr)");
    assert!(
        cols.contains(".display_grid().col_tracks("),
        "cols:\n{cols}"
    );
    let drag = paint_code("box drag_button(secondary auxiliary)");
    assert!(
        drag.contains(
            ".drag_button(PointerButton::Secondary).drag_button(PointerButton::Auxiliary)"
        ),
        "drag_button:\n{drag}"
    );
}

#[test]
fn a_named_side_needs_no_shorthand() {
    let code = paint_code("box stroke:#ff0000 stroke_width_bottom:1");
    assert!(
        code.contains("[0.0, 0.0, 1.0, 0.0])"),
        "an unnamed side is not drawn, the way CSS leaves it styleless:\n{code}"
    );
}

/// A logical side cannot be resolved here — which edge it lands on is a runtime question — so it goes out through the helper that reads the writing direction inside the paint closure.
#[test]
fn a_logical_side_defers_to_the_writing_direction() {
    let code = paint_code("box stroke:#ff0000 stroke_width_end:1");
    assert!(
        code.contains(
            "::telar::__markup::logical_border_widths(0.0, 0.0, 0.0, 0.0, None, Some(1.0))"
        ),
        "start/end reach the runtime helper:\n{code}"
    );
}

/// `radius` had four corners in `BorderRadius` all along; only the DSL flattened them.
#[test]
fn the_radius_shorthand_reaches_all_four_corners() {
    let code = paint_code("box fill:#ff0000 stroke:#00ff00 radius:\"8 8 0 0\"");
    assert!(
        code.contains(
            "radius: BorderRadius { top_left: 8.0, top_right: 8.0, bottom_right: 0.0, bottom_left: 0.0 }"
        ),
        "the shorthand expands in CSS corner order:\n{code}"
    );
}

#[test]
fn a_named_corner_pair_rounds_one_edge() {
    let code = paint_code("box fill:#ff0000 stroke:#00ff00 radius:8 radius_bottom:0");
    assert!(
        code.contains(
            "radius: BorderRadius { top_left: 8.0, top_right: 8.0, bottom_right: 0.0, bottom_left: 0.0 }"
        ),
        "the named edge overrides the shorthand that seeded it:\n{code}"
    );
}

#[test]
fn a_full_radius_rounds_as_far_as_the_box_allows() {
    let code = paint_code("box fill:#ff0000 radius:full");
    assert!(
        code.contains("with_radius(BorderRadius::all(BorderRadius::FULL))"),
        "`full` is the corner the box fits to its sides:\n{code}"
    );
    assert!(
        !code.contains("full.clone()"),
        "and a keyword, not a name the closure captures:\n{code}"
    );
}

#[test]
fn a_full_corner_mixes_with_numbered_ones() {
    let code = paint_code("box fill:#ff0000 radius:full radius_bottom:0");
    assert!(
        code.contains(
            "BorderRadius { top_left: BorderRadius::FULL, top_right: BorderRadius::FULL, bottom_right: 0.0, bottom_left: 0.0 }"
        ),
        "a named corner overrides `full` as it would a number:\n{code}"
    );
}

#[test]
fn a_full_radius_in_a_class_reaches_a_component_s_surface() {
    let out = transpile_source(
        "[style]\n@round\n    radius: full\n\n[view]\nmenu @round label:\"File\" items:items\n",
        "demo",
        None,
        None,
    )
    .unwrap();
    assert!(
        out.rust_code
            .contains(".with_radius(BorderRadius::all(BorderRadius::FULL))"),
        "{}",
        out.rust_code
    );
}

#[test]
fn full_is_a_radius_and_nothing_else() {
    let code = paint_code("box stroke:#ff0000 stroke_width:full");
    assert!(
        !code.contains("BorderRadius::FULL"),
        "a border width has no `full`:\n{code}"
    );
}

/// And a plain one still emits what it always did, so no existing `.rsx` changes shape.
#[test]
fn a_plain_radius_stays_the_one_value_form() {
    let code = paint_code("box fill:#ff0000 radius:8");
    assert!(
        code.contains("with_radius(BorderRadius::all(8.0))"),
        "a single value keeps the shorthand constructor:\n{code}"
    );
}

/// A picture rounds its corners through the same resolver a box does, rather than through a narrower parser that would emit `.with_radius(8 8 0 0)` and not compile.
#[test]
fn a_picture_takes_the_same_radius_forms_a_box_does() {
    let code = paint_code("image src:\"a.png\" alt:\"\" radius:\"8 8 0 0\"");
    assert!(
        code.contains(
            ".radius(BorderRadius { top_left: 8.0, top_right: 8.0, bottom_right: 0.0, bottom_left: 0.0 })"
        ),
        "an image takes the per-corner form:\n{code}"
    );
}

#[test]
fn transition_color_on_text_wraps_text_style() {
    let src = "[view]\ntext \"hi\" color:$theme.primary transition(color 120ms)\n";
    let code = transpile_source(src, "demo", Some("SandboxTheme"), None)
        .unwrap()
        .rust_code;
    assert!(
        code.contains("let __transition_0 = motion::Animated::new(theme.get().primary, motion::tween(std::time::Duration::from_millis(120), motion::Easing::EaseOut));"),
        "missing hoisted color Animated:\n{code}"
    );
    assert!(
        code.contains(
            ".with_color({ __transition_0.retarget(theme.get().primary); __transition_0.get() })"
        ),
        "text color should be wrapped in the transition block:\n{code}"
    );
}

/// A compound callee gets the *recipe* for its children, not the children: they are built inside its context, which is the whole reason a row can ask which menu it is in.
#[test]
fn a_compound_component_receives_its_children_as_a_recipe() {
    let code = paint_code("menu label:\"Edit\"\n    item label:\"Undo\"\n    separator");
    assert!(
        code.contains("let __recipe_children = ::telar::__markup::markup(")
            && code.contains(
                "::telar::__markup::MarkupCall::call(__m, ItemProps::props().label(\"Undo\").build(), item)?;"
            )
            && code.contains("Ok(())"),
        "the children are a closure describing them:\n{code}"
    );
    assert!(
        code.contains(
            "menu(MenuProps::props().label(\"Edit\").children(__recipe_children).build())"
        ),
        "and the recipe is the prop the callee is handed:\n{code}"
    );
}

/// A `.rsx` can be compound too, and the markup names its context type by declaring one: a `Context` struct in `[logic]` is the context its `children` recipe is built inside, lifted to module scope so children in other files can name it.
#[test]
fn a_context_struct_makes_an_rsx_component_compound() {
    let src = "[logic]\n#[derive(Clone)]\npub struct Context {\n    pub pick: u32,\n}\n\npub struct Props {\n    #[props(default)]\n    pub children: Children,\n}\n\nlet ctx = Context { pick: 1 };\n\n[view]\ncol\n    children props.children in:ctx\n";
    let code = transpile_source(src, "picker", None, None)
        .unwrap()
        .rust_code;

    assert!(
        code.contains("pub struct PickerContext"),
        "the type is renamed and lifted to module scope, so children in other files can name it:\n{code}"
    );
    assert!(
        code.contains("#[derive(::telar::Context)]\n#[derive(Clone)]\npub struct PickerContext"),
        "and made a context, so it is provided with `in:` and read with `use_context`, never as a membership:\n{code}"
    );
    assert!(
        code.contains("pub fn picker(props: PickerProps) ->"),
        "and the component takes its children as a prop:\n{code}"
    );
    assert!(
        code.contains("__children.extend(props.children.build_with(ctx)?);"),
        "built inside the context `[logic]` built, where the placeholder stands:\n{code}"
    );
    // An alias is rewritten, not renamed: renaming in place would shift every column rustc reports for the line.
    assert!(
        code.contains("use PickerContext as Context;")
            && code.contains("    let ctx = Context { pick: 1 };"),
        "the body is untouched and an injected alias carries the name:\n{code}"
    );
}

/// The recipe runs again on every open, so a signal it reads is cloned into it rather than moved — the same treatment a reactive `if`/`for` branch gets, and for the same reason.
#[test]
fn a_recipe_clones_the_signals_it_reads_instead_of_moving_them() {
    let code = transpile_source(
        "[logic]\nlet busy = signal(false);\n[view]\nmenu label:\"Edit\"\n    item label:\"Undo\" disabled:busy\n",
        "demo",
        None,
        None)
    .unwrap()
    .rust_code;
    assert!(
        code.contains(".__forward_disabled(::core::clone::Clone::clone(&busy))"),
        "each run of the recipe hands the row its own copy of the handle:\n{code}"
    );
}

/// A childless call sets no `children`, so the prop keeps its declared default.
#[test]
fn a_childless_compound_call_sets_no_recipe() {
    let code = paint_code("menu label:\"Edit\"");
    assert!(
        code.contains("menu(MenuProps::props().label(\"Edit\").build())?"),
        "{code}"
    );
    assert!(!code.contains("Children"), "{code}");
}

#[test]
fn fill_signal_reads_reactively_and_clones_into_the_closure() {
    let src = "[logic]\nlet accent = signal(Color::WHITE);\n[view]\nbox fill:$accent\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        !code.contains("compile_error!"),
        "a signal fill must not error:\n{code}"
    );
    assert!(
        code.contains("{ let accent = accent.clone(); move |_| RectStyle::default().declaring_if((&::telar::__markup::Handed(accent.get())).declared(), |__s, __v| __s.with_fill(__v)) }"),
        "fill should reactively read the cloned signal:\n{code}"
    );
}

#[test]
fn fill_signal_with_spring_transition_seeds_and_retargets_from_the_same_read() {
    let src = "[logic]\nlet accent = signal(Color::WHITE);\n[view]\nbox fill:$accent transition(fill spring(170, 26))\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains(
            "let __transition_0 = motion::Animated::new(accent.get(), motion::spring(170.0, 26.0));"
        ),
        "missing hoisted Animated seeded from accent.get():\n{code}"
    );
    assert!(
        code.contains(
            "{ let accent = accent.clone(); move |_| RectStyle::default().with_fill({ __transition_0.retarget(accent.get()); __transition_0.get() }).with_radius(BorderRadius::zero()) }"
        ),
        "fill retarget+get should read accent.get() through the cloned signal:\n{code}"
    );
}

#[test]
fn stroke_signal_reads_reactively_and_clones_into_the_closure() {
    let src = "[logic]\nlet accent = signal(Color::WHITE);\n[view]\nbox stroke:$accent\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains(
            "{ let accent = accent.clone(); move |_| RectStyle::default().declaring_if((&::telar::__markup::Handed(accent.get())).declared(), |__s, __v| __s.with_border(Border::new(Paint::Solid(__v), [1.0; 4]))) }"
        ),
        "stroke should reactively read the cloned signal:\n{code}"
    );
}

#[test]
fn text_color_signal_reads_reactively_and_clones_into_the_closure() {
    let src = "[logic]\nlet accent = signal(Color::WHITE);\n[view]\ntext \"hi\" color:$accent\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains(
            "{ let accent = accent.clone(); move |__inherited: TextStyle| __inherited.declaring_if((&::telar::__markup::Handed(accent.get())).declared(), |__s, __v| __s.with_color(__v)) }"
        ),
        "text color should reactively read the cloned signal:\n{code}"
    );
}

#[test]
fn hex_theme_and_keyword_colors_are_unaffected_by_signal_support() {
    let src = "[view]\nbox fill:#3d78fa stroke:transparent\n    text \"x\" color:$theme.primary\n";
    let code = transpile_source(src, "demo", Some("SandboxTheme"), None)
        .unwrap()
        .rust_code;
    assert!(
        code.contains("Color::rgba(61.0 / 255.0, 120.0 / 255.0, 250.0 / 255.0, 255.0 / 255.0)"),
        "the hex literal did not survive:\n{code}"
    );
    assert!(code.contains("Color::TRANSPARENT"), "{code}");
    assert!(code.contains("theme.get().primary"), "{code}");
}

/// A package with one baked asset, laid out the way the CLI leaves it: the source file under `assets/` and the index under `.telar/`.
fn baked_package(name: &str, kind: AssetKind, rel: &str, content: &[u8]) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("rsx_assets_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("assets")).unwrap();
    std::fs::create_dir_all(root.join(".telar")).unwrap();
    std::fs::write(root.join("assets").join(rel), content).unwrap();
    let index = AssetIndex {
        format: ASSET_ARTIFACT_FORMAT,
        producer: "test".to_string(),
        telar_version: env!("CARGO_PKG_VERSION").to_string(),
        entries: vec![AssetEntry {
            kind,
            path: rel.to_string(),
            hash: content_hash(content),
            static_name: static_name_for_path(rel),
            monochrome: false,
        }],
    };
    std::fs::write(root.join(".telar/assets.json"), index.to_json()).unwrap();
    root
}

fn asset_context(root: &Path, telar_version: &str) -> AssetContext {
    let telar = telar_project::TelarManifest::load(root).unwrap().telar;
    AssetContext::load(root, &telar, telar_version)
}

#[test]
fn quoted_svg_src_references_the_baked_artifact() {
    let root = baked_package("svg_ref", AssetKind::Svg, "icon.svg", b"<svg/>");
    let assets = asset_context(&root, env!("CARGO_PKG_VERSION"));
    let src = "[view]\ncol\n    svg src:\"icon.svg\" color:Color::WHITE width:24 height:24\n";
    let code = transpile_source(src, "demo", None, Some(&assets))
        .unwrap()
        .rust_code;

    let name = static_name_for_path("icon.svg");
    assert!(
        code.contains(&format!("move || crate::__rsx_assets::{name}.get()")),
        "data_fn should read the artifact's static:\n{code}"
    );
    assert!(
        !code.contains("from_baked_vector")
            && !code.contains("LazyLock")
            && !code.contains("released_static"),
        "the transpiler must decode nothing and hoist no static of its own:\n{code}"
    );
    assert!(
        code.contains("move || Some(Color::WHITE)"),
        "tint should stay on its dynamic closure path:\n{code}"
    );
    assert!(
        !code.contains("let __src ="),
        "a static asset must not hoist a dynamic __src:\n{code}"
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// Two uses of one asset share the artifact's single `static`. The macro used to hoist a `BAKED_SVG_N` per use site, so the same 24 KB of path data was compiled in three times for three icons.
#[test]
fn two_uses_of_one_asset_share_a_single_static() {
    let root = baked_package("svg_shared", AssetKind::Svg, "icon.svg", b"<svg/>");
    let assets = asset_context(&root, env!("CARGO_PKG_VERSION"));
    let src = "[view]\ncol\n    svg src:\"icon.svg\"\n    svg src:\"icon.svg\"\n";
    let code = transpile_source(src, "demo", None, Some(&assets))
        .unwrap()
        .rust_code;

    let name = static_name_for_path("icon.svg");
    assert_eq!(code.matches(&name).count(), 2, "{code}");

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_src_with_no_artifact_at_all_names_the_bake_command() {
    let root = std::env::temp_dir().join(format!("rsx_assets_unbaked_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let assets = asset_context(&root, env!("CARGO_PKG_VERSION"));
    let code = transpile_source(
        "[view]\nsvg src:\"icon.svg\" width:24\n",
        "demo",
        None,
        Some(&assets),
    )
    .unwrap()
    .rust_code;

    assert!(
        code.contains("compile_error!(")
            && code.contains("icon.svg")
            && code.contains("cargo telar bake"),
        "an unbaked asset should name the command that bakes it:\n{code}"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_src_the_artifact_does_not_list_names_the_bake_command() {
    let root = baked_package("svg_unlisted", AssetKind::Svg, "icon.svg", b"<svg/>");
    let assets = asset_context(&root, env!("CARGO_PKG_VERSION"));
    let code = transpile_source(
        "[view]\nsvg src:\"other.svg\" width:24\n",
        "demo",
        None,
        Some(&assets),
    )
    .unwrap()
    .rust_code;

    assert!(
        code.contains("compile_error!(")
            && code.contains("other.svg")
            && code.contains("cargo telar bake"),
        "an asset absent from the index should name the command that adds it:\n{code}"
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// The check that makes an edited asset a compile error rather than a build that silently keeps drawing what was baked last week — the whole reason the macro emits an `include_bytes!` per entry.
#[test]
fn an_asset_edited_since_the_bake_is_a_compile_error() {
    let root = baked_package("svg_stale", AssetKind::Svg, "icon.svg", b"<svg/>");
    std::fs::write(root.join("assets/icon.svg"), b"<svg viewBox=\"0 0 1 1\"/>").unwrap();
    let assets = asset_context(&root, env!("CARGO_PKG_VERSION"));
    let code = transpile_source(
        "[view]\nsvg src:\"icon.svg\" width:24\n",
        "demo",
        None,
        Some(&assets),
    )
    .unwrap()
    .rust_code;

    assert!(
        code.contains("compile_error!(")
            && code.contains("icon.svg")
            && code.contains("has changed since it was baked"),
        "an edited asset should name itself and the command:\n{code}"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_asset_baked_for_another_telar_names_both_and_the_command() {
    let root = baked_package("svg_version", AssetKind::Svg, "icon.svg", b"<svg/>");
    let assets = asset_context(&root, "0.0.1-other");
    let code = transpile_source(
        "[view]\nsvg src:\"icon.svg\" width:24\n",
        "demo",
        None,
        Some(&assets),
    )
    .unwrap()
    .rust_code;

    assert!(
        code.contains("uses telar 0.0.1-other") && code.contains("cargo telar bake"),
        "a version mismatch should name the telar the project builds, not this crate's:\n{code}"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn reactive_for_key_and_gap_is_transparent_gap_fragment() {
    let src = "[logic]\nlet items = signal(vec![1i32, 2, 3]);\n[view]\ncol\n    for n in $items key *n gap:8\n        text \"x\"\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains("fragment(")
            && code.contains("(8) as f32,")
            && !code.contains("ReactiveList"),
        "a keyed `for … gap:N` in a slot host is a transparent gap fragment, not a boxed list:\n{code}"
    );
    assert!(code.contains("|n| *n"), "key closure preserved:\n{code}");
    assert!(
        code.contains("(8) as f32,"),
        "the gap clause is threaded through as the trailing f32 arg:\n{code}"
    );
}

#[test]
fn reactive_for_without_key_compiles_positionally() {
    let src = "[logic]\nlet items = signal(vec![1i32, 2, 3]);\n[view]\ncol\n    for n in $items\n        text \"x\"\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains("fragment_positional("),
        "a keyless reactive for should build via positional:\n{code}"
    );
    assert!(
        !code.contains("compile_error!"),
        "a keyless reactive for must compile, not error:\n{code}"
    );
}

#[test]
fn reactive_for_without_key_with_gap_is_transparent_positional_gap_fragment() {
    let src = "[logic]\nlet items = signal(vec![1i32, 2, 3]);\n[view]\ncol\n    for n in $items gap:8\n        text \"x\"\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains("fragment_positional(") && !code.contains("ReactiveList"),
        "a keyless `for … gap:N` in a slot host is a transparent positional gap fragment:\n{code}"
    );
    assert!(
        code.contains("(8) as f32,"),
        "the gap clause is threaded through as the trailing f32 arg:\n{code}"
    );
}

#[test]
fn a_reactive_for_a_holder_of_items_holds_is_the_loop_a_container_would_hold() {
    let keyed = "[logic]\nlet items = signal(vec![1i32, 2, 3]);\n[view]\noverlay\n    for n in $items key *n gap:8\n        text \"x\"\n";
    let code = transpile_source(keyed, "demo", None, None)
        .unwrap()
        .rust_code;
    assert!(
        code.contains("fragment(")
            && code.contains("(8) as f32,")
            && code.contains("::telar::__markup::slots_as_items(__slots)?"),
        "a keyed `for … gap` in an overlay is the same transparent loop, held as an item:\n{code}"
    );

    let keyless = "[logic]\nlet items = signal(vec![1i32, 2, 3]);\n[view]\noverlay\n    for n in $items gap:8\n        text \"x\"\n";
    let code = transpile_source(keyless, "demo", None, None)
        .unwrap()
        .rust_code;
    assert!(
        code.contains("fragment_positional(")
            && code.contains("(8) as f32,")
            && code.contains("::telar::__markup::slots_as_items(__slots)?"),
        "a keyless `for … gap` in an overlay is the same transparent loop, held as an item:\n{code}"
    );
}

#[test]
fn text_line_height_and_letter_spacing() {
    let src = "[view]\ntext \"Hi\" line_height:1.5 letter_spacing:2\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains(".with_line_height(1.5)"),
        "line_height:\n{code}"
    );
    assert!(
        code.contains(".with_letter_spacing(2.0)"),
        "letter_spacing:\n{code}"
    );
}

#[test]
fn a_picture_says_how_it_is_sampled_only_where_its_markup_does() {
    let code = |image: &str| {
        let source = format!("[logic]\nlet art = art();\n[view]\ncol raster:pixel\n    {image}\n");
        transpile_source(&source, "demo", None, None)
            .expect("transpile")
            .rust_code
    };
    let unsaid = code("image src:art alt:\"\"");
    assert!(!unsaid.contains("Raster::Smooth"), "{unsaid}");
    let said = code("image src:art alt:\"\" raster:smooth");
    assert!(said.contains(".raster(move || Raster::Smooth)"), "{said}");
}

#[test]
fn text_raster_selects_the_glyph_grid() {
    let code = transpile_source("[view]\ntext \"Hi\" raster:pixel\n", "demo", None, None)
        .unwrap()
        .rust_code;
    assert!(
        code.contains(".with_raster(Raster::Pixel)"),
        "raster:pixel:\n{code}"
    );
    let smooth = transpile_source("[view]\ntext \"Hi\"\n", "demo", None, None)
        .unwrap()
        .rust_code;
    assert!(
        !smooth.contains(".with_raster"),
        "the default must not emit the axis at all:\n{smooth}"
    );
}

#[test]
fn path_tag_emits_pathdata_builder_and_widget() {
    let src = "[view]\npath d:\"M0,0 L10,0 Z\" fill:#ff0000 stroke:#000000 stroke_width:2 width:10 height:10\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains(
            "PathData::new().move_to(Point::new(0.0, 0.0)).line_to(Point::new(10.0, 0.0)).close()"
        ),
        "d: compiles to a PathData builder chain:\n{code}"
    );
    assert!(
        code.contains("Path::new(LayoutStyle::new()"),
        "draws a Path widget from the baked path data:\n{code}"
    );
    assert!(!code.contains("Canvas::new("), "{code}");
    assert!(
        code.contains("fill: Some(Paint::Solid(")
            && code.contains("stroke: Some(Stroke::new(")
            && code.contains("Stroke::new(Color::rgba(0.0 / 255.0, 0.0 / 255.0, 0.0 / 255.0, 255.0 / 255.0), 2.0)"),
        "fill/stroke/stroke_width reach the PathStyle:\n{code}"
    );
    assert!(
        code.contains(".width(10") && code.contains(".height(10"),
        "width/height size the path's own box:\n{code}"
    );
}

#[test]
fn path_tag_relative_and_curves() {
    let src = "[view]\npath d:\"m10,10 l10,0 q5,-5 10,0 c1,1 2,2 3,0\" stroke:#111111 width:40 height:40\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains(".move_to(Point::new(10.0, 10.0)).line_to(Point::new(20.0, 10.0))"),
        "relative moveto/lineto resolve to absolute:\n{code}"
    );
    assert!(
        code.contains(".quad_to(Point::new(25.0, 5.0), Point::new(30.0, 10.0))"),
        "relative quad resolves to absolute:\n{code}"
    );
    assert!(
        code.contains(
            ".cubic_to(Point::new(31.0, 11.0), Point::new(32.0, 12.0), Point::new(33.0, 10.0))"
        ),
        "relative cubic resolves to absolute:\n{code}"
    );
    assert!(
        code.contains("fill: None"),
        "no fill attr means PathStyle.fill is None:\n{code}"
    );
}

#[test]
fn path_tag_signal_fill_is_cloned() {
    let src = "[logic]\nlet c = signal(Color::WHITE);\n[view]\npath d:\"M0,0 L10,10 Z\" fill:$c width:10 height:10\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains("let c = c.clone();"),
        "the signal fill is cloned into the closure:\n{code}"
    );
    assert!(
        code.contains("fill: (&::telar::__markup::Handed(c.get())).declared().map(Paint::Solid)"),
        "the fill re-reads the signal inside the style closure:\n{code}"
    );
}

#[test]
fn path_tag_stroke_dash_dashes_the_stroke() {
    let src = "[view]\npath d:\"M0,0 L10,0\" stroke:#000000 stroke_dash:\"1 4\" stroke_dash_offset:2 width:10 height:10\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains("border_width_strong()).with_dash(&[1.0, 4.0], 2.0))"),
        "the pattern and offset chain onto the stroke:\n{code}"
    );
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn path_tag_stroke_dash_without_an_offset_starts_at_zero() {
    let src = "[view]\npath d:\"M0,0 L10,0\" stroke:#000000 stroke_dash:3 width:10 height:10\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(code.contains(".with_dash(&[3.0], 0.0)"), "{code}");
}

#[test]
fn path_tag_stroke_dash_that_cannot_be_a_pattern_is_a_compile_error() {
    for attrs in [
        "stroke:#000000 stroke_dash:\"0 0\"",
        "stroke:#000000 stroke_dash:\"1 -4\"",
        "stroke:#000000 stroke_dash:\"1 4\" stroke_dash_offset:far",
        "stroke:#000000 stroke_dash_offset:2",
        "stroke_dash:\"1 4\"",
    ] {
        let src = format!("[view]\npath d:\"M0,0 L10,0\" {attrs} width:10 height:10\n");
        let code = transpile_source(&src, "demo", None, None)
            .unwrap()
            .rust_code;
        assert!(
            code.contains("compile_error!"),
            "`{attrs}` is refused:\n{code}"
        );
        assert!(
            !code.contains(".with_dash("),
            "`{attrs}` draws no dashes:\n{code}"
        );
    }
}

#[test]
fn path_tag_invalid_d_is_compile_error() {
    let src = "[view]\npath d:\"L10,10\" width:10 height:10\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains("compile_error!"),
        "a `d` that does not start with a moveto is a compile_error:\n{code}"
    );
}

/// A `for` reading state with no sigil, which a construction loop would build once from whatever the memo held and never again: the run sees the read, and the loop follows it.
#[test]
fn a_for_that_reads_a_signal_without_the_sigil_follows_it() {
    let src = "[logic]\nlet rows = memo(move || vec![1, 2]);\n\n[view]\ncolumn\n    for r in rows.get().to_vec()\n        text \"{r}\"\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        !code.contains("compile_error!"),
        "nothing to refuse:\n{code}"
    );
    assert!(
        code.contains("::telar::__markup::MarkupFlow::repeat(")
            && code.contains("let _ = &(rows.get().to_vec())"),
        "the loop is handed to the children's sink, which rebuilds it whenever what it read changes:\n{code}"
    );
}

/// The counterweight, and the reason this cannot simply reject every `for` without a `$`: a loop over a genuine constant is correctly non-reactive and must stay silent.
#[test]
fn a_for_over_a_static_iterable_is_left_alone() {
    let src = "[logic]\nconst HINTS: [&str; 2] = [\"a\", \"b\"];\nlet rows = memo(move || vec![1]);\n\n[view]\ncolumn\n    for h in HINTS\n        text \"{h}\"\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        !code.contains("compile_error!"),
        "a constant iterable names no signal, even with one declared beside it:\n{code}"
    );
}

/// `disabled:$signal` is threaded as a closure, not as a layout value: `width:$sig` re-runs the whole `LayoutStyle` through `styled_by`, and whether a control is usable is not a layout property. The closure is what lets the box re-read the flag instead of sampling it once at construction.
#[test]
fn a_reactive_disabled_flag_is_re_read_rather_than_sampled() {
    let src = "[logic]\nlet ready = signal(false);\n\n[view]\nbox width:20 disabled:$ready on_press:(|| ())\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains(".disabled(") && code.contains("ready.get()"),
        "the flag is read inside the closure:\n{code}"
    );
    assert!(
        code.contains("let ready = ready.clone();"),
        "and cloned in, so the caller's binding stays usable:\n{code}"
    );
    assert!(
        !code.contains(".styled_by"),
        "`disabled` is not a layout prop and must not drag the style into an effect:\n{code}"
    );
}

/// The HTML spelling: an attribute with no value is the assertion itself, as `absolute` and `inert` already are.
#[test]
fn a_bare_disabled_flag_means_always() {
    let src = "[view]\nbox width:20 disabled on_press:(|| ())\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(code.contains(".disabled(|| true)"), "{code}");
}

/// A painted row claims the pointer with a flag rather than an empty `on_press`, and each input flag upgrades a `col` the way any other box-only attribute does.
#[test]
fn an_rsx_container_declares_how_it_takes_input() {
    for (attr, call) in [
        ("input_opaque", ".input_opaque()"),
        ("input_transparent", ".input_transparent()"),
        ("inert", ".inert(|| true)"),
    ] {
        let src = format!("[view]\ncol width:20 {attr}\n");
        let code = transpile_source(&src, "demo", None, None)
            .unwrap()
            .rust_code;
        assert!(code.contains(call), "{attr}:\n{code}");
        assert!(
            code.contains("StyledContainer::"),
            "{attr} upgrades the col:\n{code}"
        );
        assert!(!code.contains("compile_error!"), "{attr}:\n{code}");
    }
}

/// `inert:$signal` is re-read the way `disabled:$signal` is, so a pane goes inert and comes back without being rebuilt.
#[test]
fn a_reactive_inert_flag_is_re_read_rather_than_sampled() {
    let src = "[logic]\nlet locked = signal(false);\n\n[view]\ncol width:20 inert:$locked\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains(".inert(") && code.contains("locked.get()"),
        "{code}"
    );
}

/// `role_description:` says what kind of box a reader calls it, re-read as what it reads changes, so a word from the locale follows it.
#[test]
fn a_role_description_is_said_of_the_box_and_follows_what_it_reads() {
    let src = "[logic]\nlet word = signal(String::from(\"carousel\"));\n\n[view]\ncol role:section a11y_label:\"Templates\" role_description:$word\n    text \"Logo\"\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains(".role_description(") && code.contains("word.get()"),
        "{code}"
    );
}

/// Declarations one box cannot hold together are refused at the element instead of the last one silently winning.
#[test]
fn contradictory_input_declarations_are_refused() {
    for src in [
        "[view]\nbox width:20 input_opaque input_transparent\n",
        "[view]\nbox width:20 input_transparent on_press:(|| ())\n",
    ] {
        let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
        assert!(
            code.contains("compile_error!") && code.contains("input_transparent"),
            "{code}"
        );
    }
}

/// `on_non_primary_press` was reachable from hand-written Rust but had no attribute key, so a `.rsx` author could not arm a right- or middle-click at all. The library was ahead of the grammar; the grammar caught up.
#[test]
fn an_rsx_box_can_arm_a_non_primary_press() {
    let src = "[view]\nbox width:20 on_non_primary_press:(|b| println!(\"{b:?}\"))\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(code.contains(".on_non_primary_press("), "{code}");
    assert!(
        code.contains("StyledContainer::"),
        "the handler lives on StyledContainer, so it must force the upgrade:\n{code}"
    );
}

/// A forwarded (non-literal) value wires the `maybe_` form, so a wrapper component can pass an `Option` through without a no-op stand-in swallowing every right-click.
#[test]
fn a_forwarded_alt_press_wires_the_maybe_form() {
    let src = "[logic]\nlet alt: Option<Handler<fn(PointerButton)>> = None;\n\n[view]\nbox width:20 on_non_primary_press:alt\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains(".maybe_on_non_primary_press(::telar::IntoHandler::into_handler("),
        "{code}"
    );
}

#[test]
fn an_rsx_box_answers_a_context_menu_asked_for_at_a_point() {
    let src = "[view]\nbox width:20 on_context_menu:(|x, y| println!(\"{x} {y}\"))\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(code.contains(".on_context_menu("), "{code}");
    assert!(code.contains("StyledContainer::"), "{code}");

    let src = "[logic]\nlet menu: Option<Handler<fn(f32, f32)>> = None;\n\n[view]\nbox width:20 on_context_menu:menu\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains(".maybe_on_context_menu(::telar::IntoHandler::into_handler("),
        "{code}"
    );
}

/// The one escape hatch a 1069-line application needed: a node paints wherever its commands say, so without a clip an axis line runs straight over the header. `ClippedItem` existed the whole time; the markup had no way to ask for it, so the `.rsx` dropped into Rust and spliced the widget back in.
#[test]
fn a_clip_attribute_cuts_a_node_to_its_own_rect() {
    let src = "[view]\ncol\n    box width:100 height:100 clip\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains("ClippedItem::new(box_item(") && code.contains("Clip::both())"),
        "{code}"
    );
}

/// A clip is a shape, and the shape is a Rust value: the one-way cut CSS cannot say (`overflow: hidden` on one axis forces the other out of `visible`), and the radius the renderer's clip node always took while the markup had no word for it.
#[test]
fn a_clip_is_the_shape_its_value_names() {
    let code = transpile_source(
        "[view]\nrow width:100 clip:Clip::x()\n    text \"a\"\n",
        "demo",
        None,
        None,
    )
    .unwrap()
    .rust_code;
    assert!(code.contains("Clip::x())"), "{code}");

    let rounded = transpile_source(
        "[view]\nbox radius:8 clip:(Clip::both().rounded(8.0).inset(1.0))\n    text \"a\"\n",
        "demo",
        None,
        None,
    )
    .unwrap()
    .rust_code;
    assert!(
        rounded.contains("Clip::both().rounded(8.0).inset(1.0))"),
        "{rounded}"
    );
}

/// A clip reading state is a closure the item re-reads on every render, so it can stop cutting, or change shape, without rebuilding what it wraps.
#[test]
fn a_clip_follows_what_it_reads() {
    let code = transpile_source(
        "[logic]\nlet cut = signal(true);\n[view]\nbox width:100 height:40 clip:$cut\n    text \"a\"\n",
        "demo",
        None,
        None,
    )
    .unwrap()
    .rust_code;
    assert!(
        code.contains("ClippedItem::following(box_item(") && code.contains("move || cut.get()"),
        "{code}"
    );

    let shaped = transpile_source(
        "[logic]\nlet r = signal(4.0_f32);\n[view]\nbox width:100 clip:(Clip::both().rounded($r))\n    text \"a\"\n",
        "demo",
        None,
        None,
    )
    .unwrap()
    .rust_code;
    assert!(
        shaped.contains("move || Clip::both().rounded(r.get())"),
        "{shaped}"
    );
}

/// The ring, spelled like the state paints beside it but composed rather than swapped — and declaring one is what makes the box focusable, or it would be a style nothing could ever satisfy.
#[test]
fn a_focus_style_reaches_the_box() {
    let src = "[view]\nbox width:20 fill:#ffffff focus_style(stroke:#0066ff)\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(code.contains(".focus_style("), "{code}");
}

/// And the paint for the state, spelled like the two states beside it.
#[test]
fn a_disabled_style_reaches_the_box() {
    let src = "[view]\nbox width:20 fill:#ffffff disabled_style(fill:#808080)\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(code.contains(".disabled_style("), "{code}");
}

/// An effect in `[logic]` belongs to the owner the component is built under, so the view keeps nothing for it: no wrapper holding it and no `compile_error!` for an effect nobody bound.
#[test]
fn an_effect_in_logic_needs_nothing_kept_for_it() {
    let src = "[logic]\nlet count = signal(0);\neffect(move || { let _ = count.get(); });\n\n[view]\ntext \"hi\"\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(!code.contains("Holding::new"), "{code}");
    assert!(!code.contains("compile_error!"), "{code}");
}

/// A prop takes its value by ownership, so a `[logic]` binding named at two call sites used to be moved by the first and unavailable to the second — answered, in every `.rsx` that hit it, by the author writing `.clone()` at each one. The `$signal` arm has always done this for them; a binding without the sigil is the same situation and now gets the same answer.
#[test]
fn a_logic_binding_passed_to_a_component_is_cloned_for_the_author() {
    let src = "[logic]\nlet items = vec![\"a\"];\n\n[view]\ncolumn\n    menu label:\"File\" items:items\n    menu label:\"Edit\" items:items\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert_eq!(
        code.matches(".__forward_items(::core::clone::Clone::clone(&items))")
            .count(),
        2,
        "both call sites get their own copy:\n{code}"
    );
}

/// A binding named once is handed over once, and the recipe that holds the call site takes it, since nothing else reads it.
///
/// A component's children are a recipe that may run again, so its body is a rebuilding region and the call site inside takes a copy of the recipe's binding on each run. The consequence is worth stating: a binding that is not `Clone` cannot be forwarded through a component's children at all, and must become an `Rc` or a `Reactive` to cross that line.
#[test]
fn a_logic_binding_forwarded_from_a_recipe_is_copied_on_each_run() {
    let src =
        "[logic]\nlet save = Handler::from(|| {});\n\n[view]\ncolumn\n    save_row on_press:save\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains(".__forward_on_press(::core::clone::Clone::clone(&save))"),
        "each run of the recipe hands over its own copy:\n{code}"
    );
    assert!(
        !code.contains("let save = save.clone();"),
        "and the recipe takes the binding itself, which nothing else reads:\n{code}"
    );
}

/// Inside one it must still be cloned: the builder closure runs again on every re-render and cannot consume its capture.
/// A recipe runs again, so a binding its body takes by value outside any closure — a static loop's iterable, a prop's value, a `props` field handed to a component nested in another's children — takes a copy on each run, and the recipe keeps the one it captured.
#[test]
fn a_recipe_takes_a_copy_of_what_its_body_uses_by_value() {
    let src = "[logic]\npub struct Props {\n    #[props(default)]\n    pub names: Vec<String>,\n}\n\nlet items = vec![1i32, 2];\nlet tags = vec![String::from(\"a\")];\n\n[view]\ncolumn\n    for x in items\n        text \"{x}\"\n    panel\n        chips values:tags names:props.names\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains("for x in ::core::clone::Clone::clone(&items) {"),
        "{code}"
    );
    assert!(
        code.contains(".__forward_values(::core::clone::Clone::clone(&tags))"),
        "{code}"
    );
    assert!(
        code.contains(".__forward_names(::core::clone::Clone::clone(&__props_names))"),
        "the nested recipe copies the field in per run of the outer one, and hands a copy on per run of its own:\n{code}"
    );
    assert_logic_parses(&code);
}

#[test]
fn a_logic_binding_inside_a_reactive_branch_is_still_cloned() {
    let src = "[logic]\nlet open = signal(true);\nlet save = Handler::from(|| {});\n\n[view]\ncolumn\n    if $open\n        save_row on_press:save\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains("::core::clone::Clone::clone(&save)"),
        "a re-runnable branch cannot move its capture:\n{code}"
    );
}

/// And only bindings: a name the logic zone never bound is a path, a constant or an ambient token, and cloning it would be inventing a value rather than copying one.
#[test]
fn a_name_the_logic_zone_never_bound_is_still_passed_verbatim() {
    let src = "[logic]\nconst ITEMS: [&str; 1] = [\"a\"];\n\n[view]\ncolumn\n    menu label:\"File\" items:ITEMS\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(!code.contains("ITEMS.clone()"), "{code}");
    assert!(code.contains("ITEMS"), "{code}");
}

/// And the form the diagnostic is asking for compiles clean.
#[test]
fn a_reactive_for_is_not_flagged() {
    let src = "[logic]\nlet rows = memo(move || vec![1, 2]);\n\n[view]\ncolumn\n    for r in $rows\n        text \"{r}\"\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(!code.contains("compile_error!"), "{code}");
    assert!(
        code.contains("::telar::__markup::MarkupPositional::each_positional("),
        "{code}"
    );
}

/// The expression map is what makes a *column* mean something in `[view]`: go-to-definition and rename resolve a cursor through it, and a value with no span — or one shifted by the delimiting paren — answers nothing at all rather than answering wrongly.
#[test]
fn every_verbatim_view_value_maps_back_to_its_exact_source_bytes() {
    let src = "[logic]\nlet label = props.label;\n\n[view]\ncol\n    text \"{$label}\"\n    row fill:(row_fill(state, 0, false)) on_press:(|| state.press(0)) shadow_color:(glow(state, 0))\n        my_comp bytes:(icon(&e)) color:(ink(state, 0))\n        text \"hi\" color:(text_ink(state, 0))\n";
    let out = transpile_source(src, "demo", None, None).unwrap();
    let spans: Vec<&str> = out
        .expr_spans
        .iter()
        .map(|s| &src[s.rsx_start as usize..(s.rsx_start + s.len) as usize])
        .collect();
    for expected in [
        "row_fill(state, 0, false)",
        "icon(&e)",
        "ink(state, 0)",
        // A builtin element's own color, which reaches the output through a different emitter than a component's — the one this test did not cover, and the one that refused a rename of `state`.
        "text_ink(state, 0)",
        "glow(state, 0)",
        "|| state.press(0)",
        "label",
    ] {
        assert!(
            spans.contains(&expected),
            "no span covers exactly {expected:?}; got {spans:?}"
        );
    }
}

/// A directive's props are re-parsed out of the group's own text, so each one has to be told where that text sits in the file. Standing in a `0` made them all read as attributes at byte zero: the span landed in whatever the file opens with, and a rename inside `hover_style(…)` edited those bytes instead — silently, since a wrong span is not a missing one.
#[test]
fn a_directive_prop_maps_back_to_its_place_in_the_file() {
    let src = "[logic]\nlet label = props.label;\n\n[view]\ncol\n    row hover_style(fill:(hot_fill(state, 0)))\n";
    let out = transpile_source(src, "demo", None, None).unwrap();
    let spans: Vec<&str> = out
        .expr_spans
        .iter()
        .map(|s| &src[s.rsx_start as usize..(s.rsx_start + s.len) as usize])
        .collect();
    assert!(
        spans.contains(&"hot_fill(state, 0)"),
        "no span covers exactly the directive's own value; got {spans:?}"
    );
}

/// The clone pass rebinds a captured name so a `move` closure can take it without consuming the original. rust-analyzer reads those as separate symbols and is right to, so a rename that stopped at the source binding would leave every use inside the closure behind — this is what lets it reach them.
#[test]
fn every_shadow_the_clone_pass_writes_names_the_binding_it_stands_for() {
    let src = "[logic]\nlet name = props.name;\n\n[view]\ncol\n    text \"{$name}\"\n    row on_press:(|| name.go())\n";
    let out = transpile_source(src, "demo", None, None).unwrap();
    eprintln!(
        "RAW: {}",
        out.rust_code
            .lines()
            .filter(|l| l.contains("clone()"))
            .collect::<Vec<_>>()
            .join(" | ")
    );
    let named: Vec<&str> = out.shadows.iter().map(|s| s.name.as_str()).collect();
    assert!(
        named.contains(&"name"),
        "the shadow of `name` went unrecorded: {named:?}"
    );
    for shadow in &out.shadows {
        let at = shadow.gen_decl as usize;
        // The analyzer reads the initializer by stepping over the ` = ` between the two names, so the shape is load-bearing and not merely cosmetic: a rename drops both halves of this statement instead of refusing over them.
        let statement = format!("{} = {}.clone();", shadow.name, shadow.name);
        assert!(
            out.rust_code[at..].starts_with(&statement),
            "a shadow does not read `{statement}` at its recorded offset, which is the shape the analyzer steps through"
        );
    }
}

/// A box nested inside another box: the inner one's `blend` must not be mistaken for an unknown attribute of the outer box, which carries no `blend` of its own.
#[test]
fn blend_on_a_nested_box_stays_the_inner_boxs_own() {
    let src = "[view]\nbox\n    box fill:#123456 blend:multiply\n        text \"x\"\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        !code.contains("compile_error!"),
        "a valid nested blend should not error:\n{code}"
    );
    assert!(
        code.contains(".blend(|| BlendMode::Multiply)"),
        "the inner box should carry its own blend call:\n{code}"
    );
}

#[test]
fn blend_emits_with_blend_of_the_named_mode() {
    let src = "[view]\nbox fill:#3d78fa blend:multiply\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains(".blend(|| BlendMode::Multiply)"),
        "blend:multiply should emit a static closure naming the mode:\n{code}"
    );
}

/// `blend:` alone, with no other paint attribute, still forces the `col`/`row` upgrade to a `StyledContainer` — `blend` is not a `Container` method.
#[test]
fn blend_alone_upgrades_a_plain_row_to_a_styled_container() {
    let src = "[view]\nrow blend:screen\n    text \"x\"\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains("StyledContainer::"),
        "blend with no other paint attr should still upgrade the row:\n{code}"
    );
    assert!(
        code.contains(".blend(|| BlendMode::Screen)"),
        "and the mode should still be wired:\n{code}"
    );
}

#[test]
fn blend_normal_is_the_default_and_still_emits_the_call() {
    let src = "[view]\nbox fill:#3d78fa blend:normal\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains(".blend(|| BlendMode::Normal)"),
        "an explicit `normal` still wires the call; the runtime treats it as a no-op composite:\n{code}"
    );
}

#[test]
fn an_unknown_blend_mode_is_a_compile_error_not_a_silent_drop() {
    let src = "[view]\nbox fill:#3d78fa blend:duplicate\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    assert!(
        code.contains("compile_error!"),
        "an unrecognized blend keyword should be refused, not silently dropped:\n{code}"
    );
}

/// The scroll-scene shape: a root that provides its own theme and a `children` placeholder one box below it. The children are built inside the theme's scope, where the placeholder stands, rather than in `[logic]` before that scope exists.
#[test]
fn placed_children_are_built_inside_the_theme_of_the_node_they_are_placed_in() {
    let src = "[logic]\n#[derive(Clone, Copy)]\npub struct Context {\n    pub pick: u32,\n}\n\npub struct Props {\n    #[props(default)]\n    pub children: Children,\n}\n\nlet palette = follow_theme(|| Palette::night());\nlet ctx = Context { pick: 1 };\n\n[view]\ncol theme:(palette)\n    col sticky\n        children props.children in:ctx\n";
    let code = transpile_source(src, "scene", None, None)
        .unwrap()
        .rust_code;
    let themed = code
        .find("provide_theme(palette, || {")
        .unwrap_or_else(|| panic!("the root provides the palette:\n{code}"));
    let built = code
        .find("props.children.build_with(ctx)?")
        .unwrap_or_else(|| panic!("the placeholder builds its children:\n{code}"));
    assert!(
        themed < built,
        "the children are built inside the theme's scope:\n{code}"
    );
    assert_eq!(
        code.matches(".build_with(").count(),
        1,
        "and nothing builds them up front:\n{code}"
    );
}

/// A placeholder inside a reactive branch builds its children again each time the branch is rebuilt, so the branch clones `props` in rather than moving it.
#[test]
fn placed_children_inside_a_reactive_branch_are_rebuilt_with_it() {
    let src = "[logic]\npub struct Props {\n    #[props(default)]\n    pub children: Children,\n}\n\nlet open = signal(true);\n\n[view]\ncol\n    if $open\n        children props.children\n";
    let code = transpile_source(src, "reveal", None, None)
        .unwrap()
        .rust_code;
    assert!(
        !code.contains("let props = props.clone();"),
        "the branch takes the one field it reads, not all of `props`:\n{code}"
    );
    assert!(
        code.contains(
            "__slots.extend(__props_children.build()?.into_iter().map(ChildSlot::stat));"
        ),
        "and builds the children where the placeholder stands:\n{code}"
    );
}

/// Each prop's children are a recipe of their own, so a placeholder placing the header builds the header and nothing else.
#[test]
fn each_routed_prop_gets_a_recipe_of_its_own() {
    let code = paint_code("card\n    text \"Title\" slot:\"header\"\n    text \"Body\"");
    assert_eq!(
        code.matches(" = ::telar::__markup::markup(").count(),
        2,
        "{code}"
    );
    assert!(
        code.contains(".header(__recipe_header).children(__recipe_children)"),
        "{code}"
    );
    assert_logic_parses(&code);
}

/// A component forwarding its own children into a slot of another hands them to that prop's recipe, which builds them from the forwarding component's `props`.
#[test]
fn forwarded_children_reach_the_prop_they_are_routed_to() {
    let src = "[logic]\npub struct Props {\n    #[props(default)]\n    pub children: Children,\n}\n\n[view]\ncard\n    children props.children slot:\"header\"\n    text \"Body\"\n";
    let code = transpile_source(src, "titled", None, None)
        .unwrap()
        .rust_code;
    let recipe = code
        .find("let __recipe_header = ::telar::__markup::markup(")
        .unwrap_or_else(|| panic!("the forwarded children are the header's recipe:\n{code}"));
    let forwarded = code
        .find("::telar::__markup::MarkupNode::nodes(__m, props.children.build()?);")
        .unwrap_or_else(|| panic!("which builds the forwarded children:\n{code}"));
    let body = code
        .find("let __recipe_children")
        .unwrap_or_else(|| panic!("and the body is the children recipe:\n{code}"));
    assert!(recipe < forwarded && forwarded < body, "{code}");
    assert!(
        !code.contains("let props = props.clone();"),
        "the recipe takes the one field it reads, not all of `props`:\n{code}"
    );
    assert_logic_parses(&code);
}

fn assert_logic_parses(code: &str) {
    if let Err(e) = syn::parse_file(code) {
        panic!("generated code does not parse: {e}\n{code}");
    }
}

/// `shown:(…)` and `opacity:(…)` hold their value in the markup's delimiters, which are not Rust: spliced as written they warn `unused_parens` in generated code the author cannot edit.
#[test]
fn layout_and_opacity_values_leave_their_delimiters_behind() {
    let out = transpile_source(
        "[logic]\nlet open = signal(true);\nlet fade = signal(0.5);\n[view]\nbox shown:(open.get()) opacity:(fade.get() * 0.5) width:20\n",
        "demo",
        None,
        None,
    )
    .unwrap();
    let code = &out.rust_code;
    assert!(
        code.contains(
            ".declaring_if((&::telar::__markup::Handed(open.get())).declared(), |__s, __v| __s.shown(__v))"
        ),
        "{code}"
    );
    assert!(!code.contains(".shown(("), "{code}");
    assert!(
        code.contains(
            "move || (&::telar::__markup::Handed(fade.get() * 0.5)).declared().unwrap_or(1.0)"
        ),
        "{code}"
    );
    assert!(!code.contains("|| (fade"), "{code}");
}

/// So an error the compiler reports inside a closure is relayed on the line the author wrote it on.
#[test]
fn a_statement_over_several_lines_maps_each_to_its_own_source_line() {
    let src = "[logic]\nlet s = signal(0i32);\nlet doubled =\n    memo(move || {\n        s.get() * 2\n    });\n[view]\ntext \"x\"\n";
    let result = transpile_source(src, "demo", None, None).unwrap();
    let lines: Vec<&str> = result.rust_code.lines().collect();
    assert_eq!(lines.len(), result.source_map.len());
    let at = |needle: &str| {
        lines
            .iter()
            .position(|line| line.contains(needle))
            .unwrap_or_else(|| panic!("{needle} in\n{}", result.rust_code))
    };
    assert_eq!(result.source_map[at("let doubled =")], Some(2));
    assert_eq!(result.source_map[at("memo(move || {")], Some(3));
    assert_eq!(result.source_map[at("s.get() * 2")], Some(4));
    assert_eq!(result.source_map[at("});")], Some(5));
}

fn transpile_logic(logic: &str, hot_reload: bool) -> String {
    let src = format!("[logic]\n{logic}\n[view]\ntext \"x\"\n");
    let document = telar_parser::parse(&src).unwrap();
    let code = crate::codegen::transpile(crate::codegen::TranspileInput {
        document: &document,
        source: &src,
        component_name: "demo",
        theme_type: None,
        assets: None,
        prelude: &[],
        library: false,
        hot_reload,
        rsx_path: None,
        imports: &crate::style_import::ResolvedImports::default(),
    })
    .unwrap()
    .rust_code;
    assert_logic_parses(&code);
    code
}

#[test]
fn a_typed_signal_keeps_its_type_in_the_hot_form_on_its_own_line() {
    let code = transpile_logic(
        "enum Open { A }\nlet open: RwSignal<Option<Open>> = signal(None);\nlet count = signal::<u8>(\n    0,\n);\nlet plain = signal(1);",
        true,
    );
    assert!(
        code.contains("    let open: RwSignal<Option<Open>> = telar::signal_auto!(@key \"demo::open\", type RwSignal<Option<Open>>, None);\n"),
        "{code}"
    );
    assert!(
        code.contains("    let count = telar::signal_auto!(@key \"demo::count\", type telar::RwSignal<u8>, \n        0,\n    );\n"),
        "{code}"
    );
    assert!(
        code.contains("    let plain = telar::signal_auto!(@key \"demo::plain\", 1);\n"),
        "{code}"
    );
}

/// A package whose `telar.toml` configures icons with `mode`, holding the baked icon `mdi:home`.
fn icon_package(name: &str, mode: &str) -> std::path::PathBuf {
    icon_package_with(name, mode, "")
}

fn icon_package_with(name: &str, mode: &str, extra: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("rsx_icons_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join(".telar")).unwrap();
    std::fs::write(
        root.join("telar.toml"),
        format!("[telar.icons]\nmode = \"{mode}\"\nsvg = \"icons\"\n{extra}"),
    )
    .unwrap();
    let index = AssetIndex {
        format: ASSET_ARTIFACT_FORMAT,
        producer: "test".to_string(),
        telar_version: env!("CARGO_PKG_VERSION").to_string(),
        entries: vec![AssetEntry {
            kind: AssetKind::Icon,
            path: "mdi:home".to_string(),
            hash: content_hash(b"<svg/>"),
            static_name: static_name_for_path("mdi:home"),
            monochrome: false,
        }],
    };
    std::fs::write(root.join(".telar/assets.json"), index.to_json()).unwrap();
    root
}

fn transpile_in(root: &std::path::Path, src: &str) -> String {
    let assets = asset_context(root, env!("CARGO_PKG_VERSION"));
    transpile_source(src, "demo", None, Some(&assets))
        .unwrap()
        .rust_code
}

#[test]
fn a_baked_icon_id_becomes_the_artifacts_pair() {
    let root = icon_package("pair", "baked");
    let code = transpile_in(&root, "[view]\nicon name:\"mdi:home\" icon_size:20\n");
    let name = static_name_for_path("mdi:home");
    assert!(
        code.contains(&format!(
            "IconProps::props().name((\"mdi:home\", crate::__rsx_assets::{name}.get(), false)).icon_size(::telar::__markup::Int(20)).build()"
        )),
        "{code}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// An icon button hands its `icon` to the `icon` it draws, so a literal id it is given bakes like one on `icon` itself, in a preview too, where it stays fixed rather than becoming an arg. What `icon!` builds, or a signal, reaches it as written.
#[test]
fn a_literal_icon_id_given_to_a_component_that_carries_icons_is_baked() {
    let root = icon_package("carried", "baked");
    let code = transpile_in(
        &root,
        "[logic]\nlet which = signal(String::new());\n\n[view]\ncol\n    button icon:\"mdi:home\" label:\"Home\"\n    button icon:which label:\"Which\"\n    button icon:icon!(\"mdi:home\") label:\"Macro\"\n\n[preview \"Home\"]\nbutton icon:\"mdi:home\" label:\"Home\"\n",
    );
    let name = static_name_for_path("mdi:home");
    let pair = format!(".icon((\"mdi:home\", crate::__rsx_assets::{name}.get(), false))");
    assert_eq!(code.matches(&pair).count(), 2, "{code}");
    assert!(code.contains(".__forward_icon(which)"), "{code}");
    assert!(
        code.contains(".__follow_icon(move || icon!(\"mdi:home\"))"),
        "{code}"
    );
    assert!(!code.contains("compile_error!"), "{code}");
    assert!(
        code.contains(".label(::telar::__preview_arg!(__preview, \"label\", \"Home\"))"),
        "{code}"
    );
    assert!(!code.contains("\"icon\", ("), "{code}");
    let _ = std::fs::remove_dir_all(&root);
}

/// A baked literal is one value whoever takes it, the triple `telar::IconName` converts from, so `button icon:"…"` compiles whether or not its crate draws through `telar-icons`; `telar-components`' `the_triple_a_baked_rsx_literal_becomes_draws_in_every_build` takes it in both builds.
#[test]
fn a_baked_icon_literal_is_the_same_triple_on_the_icon_and_on_a_carrier() {
    let root = icon_package("same_triple", "baked");
    let code = transpile_in(
        &root,
        "[view]\ncol\n    icon name:\"mdi:home\"\n    button icon:\"mdi:home\" label:\"Home\"\n",
    );
    let triple = format!(
        "(\"mdi:home\", crate::__rsx_assets::{}.get(), false)",
        static_name_for_path("mdi:home")
    );
    assert!(code.contains(&format!(".name({triple})")), "{code}");
    assert!(code.contains(&format!(".icon({triple})")), "{code}");
    assert!(!code.contains("telar_icons::"), "{code}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_icon_the_artifact_lacks_names_the_bake() {
    let root = icon_package("unbaked_id", "baked");
    let code = transpile_in(&root, "[view]\nicon name:\"mdi:account\"\n");
    assert!(code.contains(".name(compile_error!("), "{code}");
    assert!(code.contains("cargo telar bake"), "{code}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_computed_icon_id_is_an_error_while_every_id_is_baked() {
    let root = icon_package("dynamic", "baked");
    let code = transpile_in(
        &root,
        "[logic]\nlet which = signal(String::new());\n\n[view]\nicon name:$which\n",
    );
    assert!(code.contains(".name(compile_error!("), "{code}");
    assert!(code.contains("mode = \\\"runtime\\\""), "{code}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_computed_icon_id_reaches_the_component_when_only_literals_are_baked() {
    let root = icon_package("both", "both");
    let code = transpile_in(
        &root,
        "[logic]\nlet which = signal(String::new());\n\n[view]\nicon name:which\nicon name:\"mdi:home\"\n",
    );
    assert!(code.contains(".__forward_name(which)"), "{code}");
    assert!(code.contains(&static_name_for_path("mdi:home")), "{code}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_icon_id_is_a_plain_string_where_nothing_bakes_it() {
    let root = icon_package("runtime", "runtime");
    let code = transpile_in(&root, "[view]\nicon name:\"mdi:home\"\n");
    assert!(code.contains(".name(\"mdi:home\")"), "{code}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_bare_icon_name_is_read_in_the_default_set_and_baked() {
    let root = icon_package_with("bare", "baked", "default_set = \"mdi\"\n");
    let code = transpile_in(&root, "[view]\nicon name:\"home\"\n");
    let name = static_name_for_path("mdi:home");
    assert!(
        code.contains(&format!(
            ".name((\"mdi:home\", crate::__rsx_assets::{name}.get(), false))"
        )),
        "{code}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_bare_icon_name_without_a_default_set_is_an_error_on_its_line() {
    let root = icon_package("bare_unset", "baked");
    let code = transpile_in(&root, "[view]\nicon name:\"home\"\n");
    assert!(code.contains(".name(compile_error!("), "{code}");
    assert!(code.contains("names no icon set"), "{code}");
    assert!(code.contains("[telar.icons] default_set"), "{code}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_bare_icon_name_reaches_the_runtime_spelled_in_full() {
    let root = icon_package_with("bare_runtime", "runtime", "default_set = \"mdi\"\n");
    let code = transpile_in(
        &root,
        "[view]\nicon name:\"home\"\nicon name:\"lucide:home\"\n",
    );
    assert!(code.contains(".name(\"mdi:home\")"), "{code}");
    assert!(code.contains(".name(\"lucide:home\")"), "{code}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_bare_icon_name_resolved_at_run_time_still_needs_a_default_set() {
    let root = icon_package("bare_runtime_unset", "runtime");
    let code = transpile_in(&root, "[view]\nicon name:\"home\"\n");
    assert!(code.contains(".name(compile_error!("), "{code}");
    assert!(code.contains("default_set"), "{code}");
    let _ = std::fs::remove_dir_all(&root);
}

/// A color literal handed to a component prop goes through its `__follow_` setter, the one that converts it into what the prop holds, so `tag`'s `tone`, a `Reactive<Tone>`, takes `tone:#ff8800`.
#[test]
fn a_hex_color_on_a_component_prop_goes_through_its_follow_setter() {
    let code = crate::transpile_source(
        "[view]\ntag label:\"Brand\" tone:#ff8800\n",
        "demo",
        None,
        None,
    )
    .unwrap()
    .rust_code;
    let call = code
        .lines()
        .find(|line| line.contains(".__follow_tone("))
        .unwrap_or_else(|| panic!("{code}"));
    assert!(call.contains(".__follow_tone(move || Color::"), "{call}");
}

#[test]
fn an_element_continued_over_lines_emits_its_one_line_form() {
    let transpile = |view: &str| {
        let source = format!("[logic]\nlet open = signal(false);\n\n[view]\n{view}");
        transpile_source(&source, "demo", None, None)
            .unwrap()
            .rust_code
    };
    let one_line = transpile(concat!(
        "col\n",
        "    row gap:4 align:center pad:(2.0 * 4.0) on_press:(move || open.set(true)) hover_style(fill:#eee)\n",
        "        text \"label\" font_size:14\n",
        "    if $open\n",
        "        box fill:#fff radius:4\n",
    ));
    let continued = transpile(concat!(
        "col\n",
        "    row gap:4\n",
        "            align:center pad:(2.0 * 4.0)\n",
        "            on_press:(move || open.set(true))\n",
        "            hover_style(fill:#eee)\n",
        "        text \"label\"\n",
        "            font_size:14\n",
        "    if $open\n",
        "        box fill:#fff\n",
        "              radius:4\n",
    ));
    assert!(one_line.contains("open.set(true)"), "{one_line}");
    assert_eq!(continued, one_line);
}

#[test]
fn a_continued_attribute_maps_back_to_its_own_line() {
    let source = "[logic]\nlet open = signal(false);\n\n[view]\nrow gap:4\n        on_press:(|| open.set(true))\n";
    let out = transpile_source(source, "demo", None, None).unwrap();
    let written = |start: u32, len: u32| &source[start as usize..][..len as usize];
    let handler = out
        .expr_spans
        .iter()
        .find(|span| written(span.rsx_start, span.len).contains("open.set(true)"))
        .expect("the handler is a mapped expression");
    assert_eq!(source[..handler.rsx_start as usize].lines().count(), 6);
    assert_eq!(
        &out.rust_code[handler.gen_start as usize..][..handler.len as usize],
        written(handler.rsx_start, handler.len)
    );
}

#[test]
fn an_attribute_refused_on_a_continued_line_is_reported_on_that_line() {
    let source = "[view]\nrow gap:4\n        bogus:1\n        align:centre\n";
    let out = transpile_source(source, "demo", None, None).unwrap();
    let line_of = |needle: &str| {
        let at = out
            .rust_code
            .lines()
            .position(|line| line.contains(needle))
            .unwrap_or_else(|| panic!("{needle} is refused:\n{}", out.rust_code));
        out.source_map[at]
    };
    assert_eq!(line_of("`bogus` is not an attribute of `row`"), Some(2));
    assert_eq!(line_of("centre"), Some(3));
}

/// A control set in a frame that draws its ring says so as it is drawn, so one built inside a card and one standing alone come from the same markup.
#[test]
fn a_control_ringed_by_its_frame_reads_whether_it_is() {
    let src = "[logic]\nlet carded = signal(true);\n\n[view]\nrow role:radio on_press:(|| ()) ringed_by_frame:$carded\n    text \"x\"\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    let ringed = code.split(".ringed_by_frame(").nth(1).expect("the call");
    assert!(ringed.contains("carded.get()"), "{code}");
    assert!(!code.contains("compile_error!"), "{code}");
}

/// A control joins the roving group its markup names, or none when the expression yields none, as a radio built outside any group.
#[test]
fn a_control_joins_the_roving_group_it_names() {
    let src = "[view]\nrow role:radio on_press:(|| ()) roving:(group.clone())\n    text \"x\"\n";
    let code = transpile_source(src, "demo", None, None).unwrap().rust_code;
    let control = code
        .find(".stop(")
        .or_else(|| code.find("Role::Radio"))
        .expect("a control");
    let roving = code.find(".maybe_roving(group.clone())").expect(&code);
    assert!(control < roving, "joins once it is a control:\n{code}");
}

/// The Rust in the braces of a text is copied as it was written, so an error in it points at its own column whatever stands before it, escapes of the words included.
#[test]
fn the_code_in_a_text_is_the_rust_written_there_and_maps_back_to_it() {
    let code = [
        r#"names.join(", ")"#,
        r#"t!("key")"#,
        r#"format!("{:?} }}", item)"#,
        r"f('\n', '}')",
        r#"if ready { "a" } else { "b" }"#,
    ];
    for rust in code {
        for view in [
            format!("text \"é\\n\\\"{{{{ {{{rust}}} \\\"\""),
            format!("btn label:\"a\\tb {{{rust}}}\""),
            format!("text\n        size:12 \"{{first}} {{{rust}}}\""),
        ] {
            let source = format!("[view]\ncol\n    {view}\n");
            let out = transpile_source(&source, "demo", None, None)
                .unwrap_or_else(|error| panic!("{source}: {error:?}"));
            assert!(out.rust_code.contains(rust), "{source}:\n{}", out.rust_code);
            let at = source.find(rust).expect("the code is written there");
            let span = out
                .expr_spans
                .iter()
                .find(|span| span.rsx_start as usize == at);
            let span = span.unwrap_or_else(|| panic!("{source}: no span begins at the code"));
            assert_eq!(span.len as usize, rust.len(), "{source}");
        }
    }
}

#[test]
fn a_dollar_in_a_literal_is_its_text_and_outside_one_a_reading() {
    let source = "[logic]\nlet price = signal(1);\n\n[view]\ntext \"{$price.to_string().replace(\"$price\", \"\")}\"\n";
    let code = transpile_source(source, "demo", None, None)
        .unwrap()
        .rust_code;
    assert!(
        code.contains(r#"price.get().to_string().replace("$price", "")"#),
        "{code}"
    );
}

/// What a stroke costs layout is the edges it is drawn on: a rule under a header takes a row of a surface of whole cells, where a frame takes one on every side.
#[test]
fn a_stroke_named_by_its_edges_reserves_room_on_those_alone() {
    let framed = paint_code("box stroke:#ff0000 stroke_width:2");
    assert!(framed.contains(".bordered()"), "{framed}");
    let ruled = paint_code("box stroke:#ff0000 stroke_width_bottom:1");
    assert!(
        ruled.contains(".bordered_edges([0.0, 0.0, 1.0, 0.0], None, None)"),
        "{ruled}"
    );
    let started = paint_code("box stroke:#ff0000 stroke_width_start:1");
    assert!(
        started.contains(".bordered_edges([0.0, 0.0, 0.0, 0.0], Some(1.0), None)"),
        "{started}"
    );
}

/// An edge whose width follows state takes its room and gives it back with it, which a style built once would not.
#[test]
fn the_room_an_edge_takes_follows_its_width() {
    let ruled = paint_code("box stroke:#ff0000 stroke_width_bottom:(rule())");
    assert!(
        ruled.contains(".styled_by(") && ruled.contains(".bordered_edges("),
        "{ruled}"
    );
}
