fn transpiled(view: &str) -> String {
    let src = format!("[logic]\nlet open = signal(false);\n[view]\n{view}");
    crate::transpile_source(&src, "demo", None, None)
        .unwrap()
        .rust_code
}

#[test]
fn named_keys_become_the_constants_they_spell() {
    let code =
        transpiled("box focus_style(fill:#ffffff) consumes_keys:arrows,space\n    text \"x\"\n");
    assert!(
        code.contains(
            ".consumes_keys(|| ::telar::ConsumedKeys::ARROWS | ::telar::ConsumedKeys::SPACE)"
        ),
        "{code}"
    );
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn a_parenthesized_list_may_be_spaced() {
    let code = transpiled("box on_focus:(|_f| ()) consumes_keys:(up down home)\n    text \"x\"\n");
    assert!(
        code.contains(
            ".consumes_keys(|| ::telar::ConsumedKeys::ARROW_UP | ::telar::ConsumedKeys::ARROW_DOWN | ::telar::ConsumedKeys::HOME)"
        ),
        "{code}"
    );
}

#[test]
fn none_keeps_nothing() {
    let code = transpiled("box on_focus:(|_f| ()) consumes_keys:none\n    text \"x\"\n");
    assert!(
        code.contains(".consumes_keys(|| ::telar::ConsumedKeys::EMPTY)"),
        "{code}"
    );
}

#[test]
fn a_misspelled_key_is_a_compile_error_not_a_key_handed_back() {
    let code = transpiled("box on_focus:(|_f| ()) consumes_keys:arows\n    text \"x\"\n");
    assert!(code.contains("compile_error!"), "{code}");
    assert!(code.contains("`arows`"), "{code}");
}

#[test]
fn a_signal_reading_expression_is_re_read_every_render() {
    let code = transpiled(
        "box on_focus:(|_f| ()) consumes_keys:(if $open { ConsumedKeys::ARROWS } else { ConsumedKeys::EMPTY })\n    text \"x\"\n",
    );
    assert!(code.contains(".consumes_keys("), "{code}");
    assert!(code.contains("move ||"), "{code}");
    assert!(code.contains("open.get()"), "{code}");
}

#[test]
fn declaring_keys_makes_a_plain_col_a_styled_container() {
    let code = transpiled("col consumes_keys:arrows\n    text \"x\"\n");
    assert!(code.contains("StyledContainer::new("), "{code}");
}

#[test]
fn a_destination_makes_a_row_a_link_box() {
    let code = transpiled("row to:Page::Project(\"telar\".into())\n    text \"Telar\"\n");
    assert!(code.contains("StyledContainer::new("), "{code}");
    assert!(
        code.contains(".to(move || Page::Project(\"telar\".into()))"),
        "{code}"
    );
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn an_anchor_and_an_external_uri_are_written_as_they_read() {
    let code = transpiled("box to:anchor(\"contact\")\n    text \"x\"\n");
    assert!(code.contains(".to(move || anchor(\"contact\"))"), "{code}");
    let code = transpiled("box to:external(\"mailto:a@b.c\")\n    text \"x\"\n");
    assert!(
        code.contains(".to(move || external(\"mailto:a@b.c\"))"),
        "{code}"
    );
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn a_parenthesized_destination_is_read_without_its_parentheses() {
    let code = transpiled("box to:(Page::Section($open))\n    text \"x\"\n");
    assert!(code.contains("move || Page::Section(open.get())"), "{code}");
    assert!(!code.contains("move || (Page::Section"), "{code}");
}

#[test]
fn a_parenthesized_external_uri_is_checked_as_one_written_bare() {
    let code = transpiled("box to:(external(\"example.com\"))\n    text \"x\"\n");
    assert!(code.contains("names no scheme"), "{code}");
}

#[test]
fn a_destination_reading_state_follows_it() {
    let code = transpiled("box to:Page::Section($open)\n    text \"x\"\n");
    assert!(code.contains(".to("), "{code}");
    assert!(code.contains("open.get()"), "{code}");
}

#[test]
fn an_external_uri_without_a_scheme_is_a_build_error() {
    let code = transpiled("box to:external(\"example.com\")\n    text \"x\"\n");
    assert!(code.contains("compile_error!"), "{code}");
    assert!(code.contains("names no scheme"), "{code}");
}

#[test]
fn an_external_uri_no_app_may_open_is_a_build_error() {
    for (literal, reason) in [
        (
            "javascript:alert(1)",
            "`javascript:` is a scheme no app may open",
        ),
        (
            "JavaScript:alert(1)",
            "`javascript:` is a scheme no app may open",
        ),
        (
            "vbscript:msgbox(1)",
            "`vbscript:` is a scheme no app may open",
        ),
        ("data:text/html,hi", "`data:` is a scheme no app may open"),
        ("file:///etc/passwd", "`file:` is a scheme no app may open"),
        ("C:/x.exe", "`c:` is a drive path"),
        ("https://example.com/a b", "whitespace or control character"),
    ] {
        let code = transpiled(&format!("box to:external(\"{literal}\")\n    text \"x\"\n"));
        assert!(code.contains("compile_error!"), "{literal}: {code}");
        assert!(code.contains(reason), "{literal}: {code}");
    }
}

#[test]
fn an_external_uri_in_an_app_scheme_is_left_to_the_app_to_allow() {
    let code = transpiled("box to:external(\"myapp://settings\")\n    text \"x\"\n");
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn a_link_cannot_let_the_pointer_through() {
    let code = transpiled("box input_transparent to:anchor(\"a\")\n    text \"x\"\n");
    assert!(code.contains("compile_error!"), "{code}");
}

#[test]
fn a_role_a_person_operates_makes_the_box_a_control() {
    let code = transpiled("box role:button on_press:(|| ())\n    text \"x\"\n");
    assert!(code.contains(".control(::telar::Role::Button)"), "{code}");
    assert!(!code.contains(".role("), "{code}");
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn a_region_is_described_and_not_made_a_tab_stop() {
    let code = transpiled("col role:navigation\n    text \"x\"\n");
    assert!(code.contains("Container::new("), "{code}");
    assert!(!code.contains("StyledContainer::new("), "{code}");
    assert!(code.contains(".role(::telar::Role::Navigation)"), "{code}");
    assert!(!code.contains(".control("), "{code}");
}

#[test]
fn a_control_role_makes_a_plain_row_a_styled_container() {
    let code = transpiled("row role:switch on_press:(|| ())\n    text \"x\"\n");
    assert!(code.contains("StyledContainer::new("), "{code}");
    assert!(code.contains(".control(::telar::Role::Switch)"), "{code}");
}

#[test]
fn an_alias_is_the_role_it_stands_for() {
    let code = transpiled("box role:toggle on_press:(|| ())\n    text \"x\"\n");
    assert!(code.contains(".control(::telar::Role::Switch)"), "{code}");
}

#[test]
fn a_state_is_read_after_the_box_became_the_control_that_carries_it() {
    let code = transpiled(
        "box role:switch toggled:$open a11y_label:\"Open\" on_press:(|| open.set(!open.get()))\n    text \"x\"\n",
    );
    let control = code
        .find(".control(::telar::Role::Switch)")
        .unwrap_or_else(|| panic!("a control: {code}"));
    let toggled = code
        .find(".toggled(")
        .unwrap_or_else(|| panic!("a state: {code}"));
    assert!(
        control < toggled,
        "`toggled` is only kept by a box already registered as a control: {code}"
    );
    assert!(code.contains("open.get()"), "{code}");
    assert!(code.contains(".a11y_label("), "{code}");
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn a_toggle_button_is_a_button_with_a_state() {
    let code = transpiled("box role:button toggled:$open on_press:(|| ())\n    text \"B\"\n");
    assert!(code.contains(".control(::telar::Role::Button)"), "{code}");
    assert!(code.contains(".toggled("), "{code}");
    assert!(!code.contains("compile_error!"), "{code}");
}

/// A parenthesized state is the expression inside, so the closure reading it raises no `unused_parens` in the crate it lands in.
#[test]
fn a_parenthesized_state_is_read_without_its_parentheses() {
    let code = transpiled("box role:button toggled:(!$open) on_press:(|| ())\n    text \"B\"\n");
    assert!(code.contains("move || !open.get()"), "{code}");
    assert!(!code.contains("move || (!open.get())"), "{code}");
}

#[test]
fn a_state_on_a_role_without_one_is_a_build_error() {
    for view in [
        "box toggled:$open on_press:(|| ())\n    text \"x\"\n",
        "box role:slider toggled:$open\n    text \"x\"\n",
        "col role:navigation toggled:$open\n    text \"x\"\n",
    ] {
        let code = transpiled(view);
        assert!(code.contains("compile_error!"), "{view}: {code}");
        assert!(code.contains("`toggled:` needs a role"), "{view}: {code}");
    }
}

#[test]
fn a_busy_control_says_so_once_it_is_a_control() {
    let code = transpiled("box role:button busy:$saving on_press:(|| ())\n    text \"Save\"\n");
    let control = code
        .find(".control(::telar::Role::Button)")
        .unwrap_or_else(|| panic!("a control: {code}"));
    let busy = code
        .find(".busy(")
        .unwrap_or_else(|| panic!("a busy state: {code}"));
    assert!(control < busy, "{code}");
    assert!(code.contains("saving.get()"), "{code}");
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn busy_on_a_box_no_one_operates_is_a_build_error() {
    for view in [
        "box busy:$saving\n    text \"x\"\n",
        "col role:navigation busy:$saving\n    text \"x\"\n",
    ] {
        let code = transpiled(view);
        assert!(code.contains("`busy:` says a control"), "{view}: {code}");
    }
}

#[test]
fn a_control_role_with_a_destination_is_a_build_error() {
    let code = transpiled("box role:button to:anchor(\"a\")\n    text \"x\"\n");
    assert!(code.contains("compile_error!"), "{code}");
    assert!(
        code.contains("a box with a destination is a link"),
        "{code}"
    );
    let code = transpiled("box role:link to:anchor(\"a\")\n    text \"x\"\n");
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn a_current_link_reads_its_state_after_its_destination() {
    let code = transpiled(
        "box to:anchor(\"web\") current:($here.as_deref() == Some(\"web\"))\n    text \"Web\"\n",
    );
    let to = code
        .find(".to(")
        .unwrap_or_else(|| panic!("a link: {code}"));
    let current = code
        .find(".current(")
        .unwrap_or_else(|| panic!("a current state: {code}"));
    assert!(to < current, "{code}");
    assert!(code.contains("here.get()"), "{code}");
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn a_bare_current_marks_the_link_for_good() {
    let code = transpiled("row to:anchor(\"web\") current\n    text \"Web\"\n");
    assert!(code.contains("StyledContainer::new("), "{code}");
    assert!(code.contains(".current(|| true)"), "{code}");
}

#[test]
fn current_without_a_destination_is_a_build_error() {
    let code = transpiled("box current:$here on_press:(|| ())\n    text \"x\"\n");
    assert!(code.contains("compile_error!"), "{code}");
    assert!(code.contains("`current:` marks a link"), "{code}");
}

#[test]
fn a_link_run_cannot_be_marked_current() {
    let code = transpiled("text\n    span \"Web\" to:anchor(\"web\") current\n");
    assert!(code.contains("compile_error!"), "{code}");
    assert!(
        code.contains("`current` is not an attribute of `span`"),
        "{code}"
    );
}

#[test]
fn a_hit_outset_grows_the_target_of_a_styled_box() {
    let code =
        transpiled("row role:button hit_outset:(4.0 - 1.0) on_press:(|| ())\n    text \"x\"\n");
    assert!(code.contains("StyledContainer::new("), "{code}");
    assert!(
        code.contains(
            ".hit_outset(::telar::Reactive::of(move || ::telar::Insets::all((4.0 - 1.0) as f32)))"
        ),
        "{code}"
    );
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn a_hit_outset_alone_makes_a_row_a_styled_box() {
    let code = transpiled("row hit_outset:3\n    text \"x\"\n");
    assert!(code.contains("StyledContainer::new("), "{code}");
    assert!(code.contains("Insets::all((3) as f32)"), "{code}");
}

#[test]
fn a_hit_outset_without_a_length_is_a_build_error() {
    let code = transpiled("row hit_outset\n    text \"x\"\n");
    assert!(code.contains("compile_error!"), "{code}");
    assert!(code.contains("`hit_outset:` takes"), "{code}");
}

#[test]
fn a_value_is_read_from_state_by_the_box_that_carries_it() {
    let code = transpiled(
        "row role:progressbar valued:(NumericValue::new(0.0..=100.0, $done).ok())\n    text \"x\"\n",
    );
    assert!(
        code.contains(".valued(")
            && code.contains("NumericValue::new(0.0..=100.0, done.get()).ok()"),
        "{code}"
    );
    assert!(
        code.contains("StyledContainer::"),
        "only a styled box carries a value: {code}"
    );
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn a_value_written_bare_is_a_build_error() {
    let code = transpiled("box role:progressbar valued\n    text \"x\"\n");
    assert!(code.contains("compile_error!"), "{code}");
    assert!(code.contains("`valued:` needs the value to read"), "{code}");
}

#[test]
fn a_corner_is_kept_by_a_box_that_paints_nothing_at_rest() {
    let code = transpiled("row radius:6 hover_style(fill:$theme.surface)\n    text \"x\"\n");
    assert!(
        code.contains("RectStyle::default().with_radius(BorderRadius::all(6.0))"),
        "{code}"
    );
}

#[test]
fn a_closure_written_in_place_is_the_press() {
    let code = transpiled("row on_press:(|| open.set(true))\n    text \"x\"\n");
    assert!(code.contains(".on_press(move "), "{code}");
    assert!(!code.contains("maybe_on_press"), "{code}");
}

/// What the box is handed is decided by the forwarded value's type, so a closure binding, a `Handler` and an `Option<Handler>` are all written the same.
#[test]
fn a_forwarded_press_is_handed_over_whatever_it_holds() {
    let src = "[logic]\nlet add = move || {};\n[view]\nrow on_press:add\n    text \"x\"\n";
    let code = crate::transpile_source(src, "demo", None, None)
        .unwrap()
        .rust_code;
    let call = code
        .split_once(".maybe_on_press(::telar::IntoHandler::into_handler(")
        .expect("a forwarded press goes through IntoHandler")
        .1;
    assert!(call.split_once(')').unwrap().0.ends_with("add"), "{code}");
}
