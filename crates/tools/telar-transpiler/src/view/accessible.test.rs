fn transpile(view: &str) -> String {
    let src = format!("[logic]\nlet name = signal(String::from(\"Ada\"));\n[view]\n{view}");
    crate::transpile_source(&src, "demo", None, None)
        .unwrap()
        .rust_code
}

/// The case the attributes exist for: a word drawn one letter per box reads as the word, once, rather than as five letters.
#[test]
fn split_letters_are_named_by_their_parent_and_hidden_one_by_one() {
    let code = transpile(
        "row a11y_label:\"Hola\" lang:\"es\"\n    text \"H\" a11y:hidden\n    text \"o\" a11y:hidden\n",
    );
    assert!(!code.contains("compile_error!"), "{code}");
    assert!(
        code.contains(".a11y_label(|| \"Hola\")"),
        "the row carries the word:\n{code}"
    );
    assert!(
        code.contains(".lang(|| ::telar::i18n::locale_tag!(\"es\"))"),
        "and its language:\n{code}"
    );
    assert_eq!(
        code.matches(".a11y_hidden()").count(),
        2,
        "each letter is hidden:\n{code}"
    );
}

/// A name that reads state is re-read, so it can follow a signal or a locale rather than freezing at construction.
#[test]
fn a_reactive_label_is_a_closure_that_reads() {
    let code = transpile("col\n    svg a11y_label:$name width:16 height:16\n");
    let call = code.split(".a11y_label(").nth(1).expect("the svg is named");
    assert!(
        call.starts_with("{ let name = name.clone(); move || ") && call.contains("name.get()"),
        "the signal is cloned in and read:\n{code}"
    );
}

/// A swatch shows its colors, so a browser that forces its own palette leaves them.
#[test]
fn a_box_says_its_colors_are_what_it_shows() {
    let code = transpile("box color_content width:24 height:24 fill:#ff0000\n");
    assert!(!code.contains("compile_error!"), "{code}");
    assert!(code.contains(".color_content()"), "{code}");
}

#[test]
fn a11y_takes_only_the_words_it_knows() {
    let code = transpile("text \"x\" a11y:invisible\n");
    assert!(
        code.contains("compile_error!"),
        "an unknown a11y value is refused:\n{code}"
    );
}

/// A box says the direction it and everything under it is laid out and read in, from the closed set the language names.
#[test]
fn a_box_says_its_own_direction() {
    let code = transpile("row dir:ltr\n    text \"+56 9 1234 5678\"\n");
    assert!(!code.contains("compile_error!"), "{code}");
    assert!(
        code.contains(".dir(::telar::Direction::Ltr)"),
        "the row reads left to right:\n{code}"
    );
}

/// A box reads each text under it in the direction of its own first strong letter, as fixed text beside a field does.
#[test]
fn a_box_reads_its_texts_in_their_own_direction() {
    let code = transpile("row dir:auto\n    text \"https://\"\n");
    assert!(!code.contains("compile_error!"), "{code}");
    assert!(
        code.contains(".dir_auto()"),
        "the row reads its texts in their own direction:\n{code}"
    );
}

/// A box takes its direction from an expression and follows it, as the way a locale writes a date is.
#[test]
fn a_box_follows_the_direction_an_expression_yields() {
    let code = transpile("row dir:(reads())\n    text \"x\"\n");
    assert!(!code.contains("compile_error!"), "{code}");
    assert!(
        code.contains(".dir(Reactive::follow(move ||") && code.contains("::into(reads())"),
        "{code}"
    );
}

/// Only `ltr`, `rtl` and `auto` name a direction, and only a box, a row, a column or a grid takes one.
#[test]
fn dir_takes_only_the_directions_it_knows_and_only_on_a_box() {
    for view in ["box dir:sideways\n", "text \"x\" dir:ltr\n"] {
        let code = transpile(view);
        assert!(
            code.contains("compile_error!"),
            "{view} is refused:\n{code}"
        );
    }
}

/// A `scroll` in markup is never a control, so its name is the one a reader hears while it is a Tab stop of its own, and a region that fits is not announced inside the box that already names it.
#[test]
fn a_scroll_is_named_as_a_stop() {
    let code = transpile("scroll a11y_label:$name max_height:40\n    text \"x\"\n");
    assert!(!code.contains("compile_error!"), "{code}");
    let call = code
        .split(".stop_label(")
        .nth(1)
        .expect("the scroll names its stop");
    assert!(
        call.contains("name.get()"),
        "the name follows its signal:\n{code}"
    );
    assert!(!code.contains("a11y_label"), "{code}");
}

/// `label` is always visible text, so on a built-in tag, which has none to take, it is refused with the spelling that names the box for a reader.
#[test]
fn a_built_in_label_is_refused_with_the_new_spelling() {
    for (view, tag) in [
        ("box label:\"Save\"\n", "box"),
        ("col\n    svg label:$name width:16 height:16\n", "svg"),
        (
            "scroll label:$name max_height:40\n    text \"x\"\n",
            "scroll",
        ),
    ] {
        let code = transpile(view);
        assert!(
            code.contains(&format!(
                "compile_error!(\"`label:` on `{tag}` is spelled `a11y_label:`"
            )),
            "{code}"
        );
        assert!(
            !code.contains(".a11y_label(") && !code.contains(".stop_label("),
            "the old key names nothing:\n{code}"
        );
    }
}

/// On a component `label` is one of its props, and taking it would steal the button's own text.
#[test]
fn a_component_keeps_its_label_prop() {
    let code = transpile("button label:\"Save\"\n");
    assert!(!code.contains("compile_error!"), "{code}");
    assert!(code.contains(".label(\"Save\")"), "{code}");
    assert!(!code.contains("a11y_label"), "{code}");
}

/// Any built-in box can be a place on the page, named by a literal or by what it reads.
#[test]
fn an_anchor_names_a_place_a_link_reaches() {
    let code =
        transpile("col page_anchor:\"contact\"\n    text \"Hi\"\n    box page_anchor:$name\n");
    assert!(!code.contains("compile_error!"), "{code}");
    assert!(
        code.contains(".page_anchor(|| \"contact\")"),
        "a literal name:\n{code}"
    );
    let call = code
        .split(".page_anchor(")
        .nth(1)
        .expect("the box is named");
    assert!(
        call.contains("name.get()"),
        "a name read from state follows it:\n{code}"
    );
}

/// A box's passage through the view lands in a signal the author owns, over the range they name.
#[test]
fn view_progress_writes_a_boxs_passage_into_a_signal() {
    let src = "[logic]\nlet p = signal(0.0f32);\nlet q = signal(0.0f32);\n[view]\ncol track_view_progress:p view_range:contain\n    box track_view_progress:q\n";
    let code = crate::transpile_source(src, "demo", None, None)
        .unwrap()
        .rust_code;
    assert!(!code.contains("compile_error!"), "{code}");
    assert!(
        code.contains(".track_view_progress(ViewRange::Contain, p.clone())"),
        "the named range:\n{code}"
    );
    assert!(
        code.contains(".track_view_progress(ViewRange::Cover, q.clone())"),
        "cover when none is named:\n{code}"
    );
}

/// A component call names, tags and hides the item the component returns under the spellings a built-in tag takes, none of them passed as a prop, so its own `label` stays its visible text.
#[test]
fn a_component_call_is_annotated_as_a_built_in_tag_is() {
    let code = transpile(
        "button label:\"Open\" a11y_label:\"Open {$name} in the canvas\" lang:\"es\" a11y:hidden\n",
    );
    assert!(!code.contains("compile_error!"), "{code}");
    assert!(
        code.contains(".label(\"Open\")"),
        "the prop is the button's:\n{code}"
    );
    assert!(
        code.contains("ButtonProps::props().label(\"Open\").build()"),
        "not passed as a prop:\n{code}"
    );
    let call = code
        .split(".a11y_label(")
        .nth(1)
        .expect("the returned item is named");
    assert!(
        call.starts_with("{ let name = name.clone(); move || format!(\"Open {} in the canvas\""),
        "a quoted name interpolates, reading its signal:\n{code}"
    );
    assert!(
        code.contains(".lang(|| ::telar::i18n::locale_tag!(\"es\"))"),
        "{code}"
    );
    assert!(code.contains(".a11y_hidden()"), "{code}");
}

/// The language a component call says is the language of the item it returns, re-read when it reads state, as on a built-in tag.
#[test]
fn a_component_calls_lang_sets_its_items_language() {
    let code = transpile("card lang:$name\n    text \"Hola\"\n");
    assert!(!code.contains("compile_error!"), "{code}");
    let call = code
        .split(".lang(")
        .nth(1)
        .expect("the returned item says its language");
    assert!(call.contains("name.get()"), "{code}");
}

/// A quoted language is read as a tag where the `.rsx` is transpiled: written in its canonical form, or refused naming what does not parse.
#[test]
fn a_quoted_language_is_checked_and_written_canonical() {
    let code = transpile("text \"Hola\" lang:\"es_cl\"\n");
    assert!(
        code.contains(".lang(|| ::telar::i18n::locale_tag!(\"es-CL\"))"),
        "{code}"
    );
    let code = transpile("text \"Hola\" lang:\"spanish please\"\n");
    assert!(
        code.contains(
            "`lang:\\\"spanish please\\\"`: `spanish please` is not a BCP 47 language tag"
        ),
        "{code}"
    );
}

/// The spelling a component call once said its language with is refused on every tag, naming the one that replaced it, and reaches no component as a prop.
#[test]
fn the_former_language_key_names_lang() {
    for (view, tag) in [
        ("button label:\"Open\" a11y_lang:\"es\"\n", "button"),
        ("text \"Hola\" a11y_lang:\"es\"\n", "text"),
    ] {
        let code = transpile(view);
        let expected = format!(
            "`a11y_lang:` on `{tag}` is spelled `lang:`, as on every tag: the language decides how the text is shaped and broken, not only what a reader is told"
        );
        assert_eq!(
            code.matches(&format!("compile_error!({expected:?})"))
                .count(),
            1,
            "{code}"
        );
        assert!(!code.contains(".lang("), "{code}");
    }
}

/// The value check covers a component call's `a11y:` as it does a built-in's.
#[test]
fn a_component_calls_a11y_takes_only_the_words_it_knows() {
    let code = transpile("button label:\"x\" a11y:invisible\n");
    assert!(code.contains("compile_error!"), "{code}");
    assert!(!code.contains(".a11y_hidden()"), "{code}");
}

/// A call says what the item it gets back is with a role that only describes it, chained as an annotation rather than passed as a prop.
#[test]
fn a_component_call_says_a_describing_role_of_its_item() {
    let code = transpile("col\n    heading text:\"Recent\" role:h2\n    card role:navigation\n");
    assert!(!code.contains("compile_error!"), "{code}");
    assert!(
        code.contains(".a11y_role(::telar::Role::Heading(::telar::HeadingLevel::Two))"),
        "{code}"
    );
    assert!(
        code.contains(".a11y_role(::telar::Role::Navigation)"),
        "an alias is the role it means:\n{code}"
    );
    assert!(!code.contains(".role("), "not passed as a prop:\n{code}");
}

fn transpiled(view: &str) -> crate::TranspiledSource {
    crate::transpile_source(&format!("[view]\n{view}"), "demo", None, None).unwrap()
}

/// The `.rsx` line the generated line holding `needle` was written for, counted from 1.
fn rsx_line_of(out: &crate::TranspiledSource, needle: &str) -> Option<u32> {
    let generated = out
        .rust_code
        .lines()
        .position(|line| line.contains(needle))?;
    out.source_map[generated].map(|line| line + 1)
}

/// A role a person operates, or one that promises what the item holds, is the component's to say: a call writing one is an error on its own line, and nothing is chained.
#[test]
fn a_component_call_cannot_say_a_role_that_would_lie_about_its_item() {
    for (role, why) in [
        ("button", "a role a person operates"),
        ("switch", "a role a person operates"),
        ("list", "promises what the boxes inside the item are"),
        ("dialog", "promises what the boxes inside the item are"),
    ] {
        let out = transpiled(&format!("col\n    card role:{role}\n"));
        let message = format!("`role:{role}` is the component's to say, not the call's");
        assert!(
            out.rust_code.contains(&message),
            "{role}:\n{}",
            out.rust_code
        );
        assert!(out.rust_code.contains(why), "{role}:\n{}", out.rust_code);
        assert!(
            !out.rust_code.contains(".a11y_role("),
            "{role}:\n{}",
            out.rust_code
        );
        assert_eq!(rsx_line_of(&out, &message), Some(3), "{role}");
    }
}

/// A word no role answers to is the ordinary value error, listing what a call may say.
#[test]
fn a_component_calls_role_takes_only_the_words_it_knows() {
    let out = transpiled("card role:landmark\n");
    assert!(
        out.rust_code
            .contains("`role:landmark` is not a value of `role`: expected `group`"),
        "{}",
        out.rust_code
    );
    assert!(
        !out.rust_code.contains("`button`"),
        "only the roles a call may say are offered:\n{}",
        out.rust_code
    );
    assert!(!out.rust_code.contains(".a11y_role("), "{}", out.rust_code);
}

/// `autofocus` marks where the keyboard lands as a layer opens, on a box and on a component call alike, bare or while what it reads is true, and is no prop of the component.
#[test]
fn autofocus_marks_a_box_and_the_item_a_component_returns() {
    let code = transpile(
        "col\n    row autofocus\n        text \"x\"\n    button label:\"Cancel\" autofocus\n    button label:\"Save\" autofocus:($name.is_empty())\n",
    );
    assert!(!code.contains("compile_error!"), "{code}");
    assert_eq!(
        code.matches(".autofocus(move || true)").count()
            + code.matches(".autofocus(|| true)").count(),
        2,
        "the box and the first call are marked:\n{code}"
    );
    assert!(
        code.contains("name.get().is_empty()"),
        "the second reads its predicate:\n{code}"
    );
    assert!(
        !code.contains(".autofocus(true)"),
        "no prop is set:\n{code}"
    );
}

/// `autofocus:fallback` marks the lower-ranked start wherever `autofocus` is taken: a box, an `input` and the item a component returns, and is no prop of the component.
#[test]
fn autofocus_fallback_marks_a_box_an_input_and_the_item_a_component_returns() {
    let code = transpile(
        "col\n    row autofocus:fallback\n        text \"x\"\n    input value:(signal(String::new())) autofocus:fallback\n    button label:\"Save\" autofocus:fallback\n",
    );
    assert!(!code.contains("compile_error!"), "{code}");
    assert_eq!(
        code.matches(".autofocus_fallback()").count(),
        3,
        "the box, the field and the call are marked:\n{code}"
    );
    assert!(!code.contains(".autofocus("), "{code}");
    assert!(!code.contains("fallback)"), "no prop is set:\n{code}");
}

/// `on_arrived:` runs once the box's entrance has played, so a box without `presence:` is refused it.
#[test]
fn on_arrived_needs_a_presence() {
    let code = transpile("col\n    col presence:fade on_arrived:(|| {})\n        text \"x\"\n");
    assert!(!code.contains("compile_error!"), "{code}");
    assert!(
        code.contains(".presence(") && code.contains(".on_arrived("),
        "{code}"
    );

    let code = transpile("col\n    col on_arrived:(|| {})\n        text \"x\"\n");
    assert!(code.contains("needs `presence:`"), "{code}");
}

/// `autofocus` on an `input` is the layer mark every other tag takes, and `focus_when_built` is what takes the keyboard as the field is built.
#[test]
fn an_input_is_marked_for_a_layer_by_autofocus_and_takes_the_keyboard_as_built_by_focus_when_built()
{
    let marked = transpile("input value:(signal(String::new())) autofocus\n");
    assert!(!marked.contains("compile_error!"), "{marked}");
    assert!(
        marked.contains(".autofocus(move || true)") || marked.contains(".autofocus(|| true)"),
        "{marked}"
    );
    assert!(!marked.contains(".focus_when_built()"), "{marked}");
    let built = transpile("input value:(signal(String::new())) focus_when_built\n");
    assert!(built.contains(".focus_when_built()"), "{built}");
    assert!(!built.contains(".autofocus("), "{built}");
}
