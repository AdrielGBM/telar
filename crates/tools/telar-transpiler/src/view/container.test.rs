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
fn a_chord_is_named_after_the_modifiers_it_holds() {
    let code = transpiled(
        "box on_focus:(|_f| ()) consumes_keys:(alt+vertical_arrows alt+edges enter)\n    text \"x\"\n",
    );
    assert!(
        code.contains(
            ".consumes_keys(|| ::telar::ConsumedKeys::VERTICAL_ARROWS.chord(::telar::ChordModifiers::ALT) | ::telar::ConsumedKeys::EDGES.chord(::telar::ChordModifiers::ALT) | ::telar::ConsumedKeys::ENTER)"
        ),
        "{code}"
    );
}

#[test]
fn a_misspelled_modifier_is_a_compile_error() {
    let code = transpiled("box on_focus:(|_f| ()) consumes_keys:hyper+home\n    text \"x\"\n");
    assert!(code.contains("compile_error!"), "{code}");
    assert!(code.contains("`hyper+home`"), "{code}");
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

fn transpiled_with_table(view: &str) -> String {
    let src = format!("[logic]\nlet open = signal(false);\nlet table = edits();\n[view]\n{view}");
    crate::transpile_source(&src, "demo", None, None)
        .unwrap()
        .rust_code
}

#[test]
fn a_box_binds_a_table_of_commands_or_several_and_is_a_styled_container_for_it() {
    let code = transpiled_with_table("col commands:table\n    text \"x\"\n");
    assert!(code.contains("StyledContainer::new("), "{code}");
    assert!(code.contains(".commands(table)"), "{code}");
    let code = transpiled(
        "col commands:([CommandTable::from(files()), CommandTable::from(edits())])\n    text \"x\"\n",
    );
    assert!(
        code.contains(".commands([CommandTable::from(files()), CommandTable::from(edits())])"),
        "{code}"
    );
}

/// A branch built again binds its table again, so the table is copied into it rather than moved out of what declared it.
#[test]
fn a_table_bound_in_a_branch_is_copied_into_each_building_of_it() {
    let code = transpiled_with_table(
        "col\n    if $open\n        box commands:table\n            text \"x\"\n",
    );
    assert!(!code.contains(".commands(table)"), "{code}");
    assert!(code.contains(".commands("), "{code}");
}

#[test]
fn declaring_keys_makes_a_plain_col_a_styled_container() {
    let code = transpiled("col consumes_keys:arrows\n    text \"x\"\n");
    assert!(code.contains("StyledContainer::new("), "{code}");
}

#[test]
fn a_box_that_keeps_keys_is_a_stop_whatever_its_role() {
    let item = transpiled("row role:listitem consumes_keys:arrows on_key:step\n    text \"x\"\n");
    assert!(item.contains(".stop(::telar::Role::ListItem)"), "{item}");
    assert!(!item.contains("compile_error!"), "{item}");

    let held = transpiled("col role:dialog takes_focus consumes_keys:escape\n    text \"x\"\n");
    assert!(
        held.contains(".takes_focus(::telar::Role::Dialog)"),
        "{held}"
    );
    assert!(!held.contains(".stop("), "{held}");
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
    let code = transpiled("box to:page_anchor(\"contact\")\n    text \"x\"\n");
    assert!(
        code.contains(".to(move || page_anchor(\"contact\"))"),
        "{code}"
    );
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
    let code = transpiled("box input_transparent to:page_anchor(\"a\")\n    text \"x\"\n");
    assert!(code.contains("compile_error!"), "{code}");
}

#[test]
fn a_role_a_person_operates_makes_the_box_a_control() {
    let code = transpiled("box role:button on_press:(|| ())\n    text \"x\"\n");
    assert!(code.contains(".stop(::telar::Role::Button)"), "{code}");
    assert!(!code.contains(".role("), "{code}");
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn a_region_is_described_and_not_made_a_tab_stop() {
    let code = transpiled("col role:navigation\n    text \"x\"\n");
    assert!(code.contains("Container::new("), "{code}");
    assert!(!code.contains("StyledContainer::new("), "{code}");
    assert!(code.contains(".role(::telar::Role::Navigation)"), "{code}");
    assert!(!code.contains(".stop("), "{code}");
}

#[test]
fn a_control_role_makes_a_plain_row_a_styled_container() {
    let code = transpiled("row role:switch on_press:(|| ())\n    text \"x\"\n");
    assert!(code.contains("StyledContainer::new("), "{code}");
    assert!(code.contains(".stop(::telar::Role::Switch)"), "{code}");
}

#[test]
fn an_alias_is_the_role_it_stands_for() {
    let code = transpiled("box role:listitem\n    text \"x\"\n");
    assert!(code.contains("::telar::Role::ListItem"), "{code}");
}

#[test]
fn a_state_is_read_after_the_box_became_the_control_that_carries_it() {
    let code = transpiled(
        "box role:switch toggled:$open a11y_label:\"Open\" on_press:(|| open.set(!open.get()))\n    text \"x\"\n",
    );
    let control = code
        .find(".stop(::telar::Role::Switch)")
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
    assert!(code.contains(".stop(::telar::Role::Button)"), "{code}");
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
        .find(".stop(::telar::Role::Button)")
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
    let code = transpiled("box role:button to:page_anchor(\"a\")\n    text \"x\"\n");
    assert!(code.contains("compile_error!"), "{code}");
    assert!(
        code.contains("a box with a destination is a link"),
        "{code}"
    );
    let code = transpiled("box role:link to:page_anchor(\"a\")\n    text \"x\"\n");
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn a_current_link_reads_its_state_after_its_destination() {
    let code = transpiled(
        "box to:page_anchor(\"web\") current:($here.as_deref() == Some(\"web\"))\n    text \"Web\"\n",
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
    let code = transpiled("row to:page_anchor(\"web\") current\n    text \"Web\"\n");
    assert!(code.contains("StyledContainer::new("), "{code}");
    assert!(code.contains(".current(|| true)"), "{code}");
}

#[test]
fn a_link_says_whether_its_page_is_prepared_ahead_however_its_destination_is_written() {
    for (view, chained) in [
        (
            "box to:page_anchor(\"web\") prefetch:false\n    text \"x\"\n",
            ".prefetch(move || false)",
        ),
        (
            "box role:button to:props.to prefetch:false\n    text \"x\"\n",
            ".maybe_to(props.to).prefetch(move || false)",
        ),
        (
            "text\n    span \"x\" to:page_anchor(\"web\") prefetch:false\n",
            ".prefetch(move || false)",
        ),
        (
            "box to:page_anchor(\"web\") prefetch:$here\n    text \"x\"\n",
            "here.get()",
        ),
    ] {
        let code = transpiled(view);
        assert!(code.contains(chained), "{view}: {code}");
        assert!(!code.contains("compile_error!"), "{view}: {code}");
    }
}

#[test]
fn prefetch_on_what_is_no_link_is_a_build_error() {
    for view in [
        "box role:button prefetch:false on_press:(|| ())\n    text \"x\"\n",
        "text\n    span \"x\" prefetch:false\n",
    ] {
        let code = transpiled(view);
        assert!(
            code.contains("`prefetch:` says whether a link has its page prepared"),
            "{view}: {code}"
        );
    }
}

#[test]
fn a_control_or_a_row_with_no_destination_is_marked_current_too() {
    for view in [
        "box role:button current:$here on_press:(|| ())\n    text \"x\"\n",
        "box role:row current:$here\n    text \"x\"\n",
        "box role:listitem current:$here\n    text \"x\"\n",
        "row role:listitem current:$here\n    text \"x\"\n",
        "box role:(kind.role()) current:$here\n    text \"x\"\n",
    ] {
        let code = transpiled(view);
        assert!(code.contains(".current("), "{view}: {code}");
        assert!(!code.contains("compile_error!"), "{view}: {code}");
    }
}

#[test]
fn current_on_a_box_that_is_no_link_control_or_row_is_a_build_error() {
    for view in [
        "box current:$here on_press:(|| ())\n    text \"x\"\n",
        "box role:group current:$here\n    text \"x\"\n",
        "box role:section a11y_label:\"Notes\" current:$here\n    text \"x\"\n",
    ] {
        let code = transpiled(view);
        assert!(code.contains("compile_error!"), "{view}: {code}");
        assert!(
            code.contains("`current:` marks the current one of a set"),
            "{view}: {code}"
        );
    }
}

#[test]
fn a_link_run_cannot_be_marked_current() {
    let code = transpiled("text\n    span \"Web\" to:page_anchor(\"web\") current\n");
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
        code.contains(".hit_outset(::telar::Reactive::of(move || Insets::all(4.0 - 1.0)))"),
        "{code}"
    );
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn a_hit_outset_alone_makes_a_row_a_styled_box() {
    let code = transpiled("row hit_outset:3\n    text \"x\"\n");
    assert!(code.contains("StyledContainer::new("), "{code}");
    assert!(code.contains("Insets::all(3.0)"), "{code}");
}

#[test]
fn a_hit_outset_without_a_length_is_a_build_error() {
    let code = transpiled("row hit_outset\n    text \"x\"\n");
    assert!(code.contains("compile_error!"), "{code}");
    assert!(code.contains("`hit_outset` needs a value"), "{code}");
}

#[test]
fn a_hit_outset_takes_the_css_shorthand() {
    let code = transpiled("row hit_outset:\"2 4\"\n    text \"x\"\n");
    assert!(
        code.contains(
            ".hit_outset(::telar::Reactive::of(move || Insets::new(2.0, 4.0, 2.0, 4.0)))"
        ),
        "{code}"
    );
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn a_hit_outset_of_five_edges_is_a_build_error() {
    let code = transpiled("row hit_outset:\"1 2 3 4 5\"\n    text \"x\"\n");
    assert!(code.contains("compile_error!"), "{code}");
    assert!(code.contains("names 5 edges"), "{code}");
}

/// An edge or an axis named on its own grows that side alone, outranks the shorthand however the two are ordered, and leaves every side nothing names where it was.
#[test]
fn a_hit_outset_names_an_edge_or_an_axis_and_leaves_the_rest_at_zero() {
    let axis = transpiled("row hit_outset_x:6\n    text \"x\"\n");
    assert!(
        axis.contains("move || Insets::new(0.0, 6.0, 0.0, 6.0)"),
        "{axis}"
    );
    let edge = transpiled("row hit_outset_top:1 hit_outset:2\n    text \"x\"\n");
    assert!(
        edge.contains("move || Insets::new(1.0, 2.0, 2.0, 2.0)"),
        "{edge}"
    );
    assert!(!edge.contains("compile_error!"), "{edge}");
}

/// Which edge a start is depends on the direction the box reads in, which only the running page knows, so it goes out through the helper that asks for it; a fixed left or right is no edge an outset has.
#[test]
fn a_hit_outset_s_start_and_end_follow_the_writing_direction() {
    let code = transpiled("row hit_outset:2 hit_outset_start:4\n    text \"x\"\n");
    assert!(
        code.contains(
            "move || ::telar::__markup::logical_insets(2.0, 2.0, 2.0, 2.0, Some(4.0), None)"
        ),
        "{code}"
    );
    assert!(!code.contains("compile_error!"), "{code}");
    let fixed = transpiled("row hit_outset_left:4\n    text \"x\"\n");
    assert!(
        fixed.contains("`hit_outset_left:` is spelled `hit_outset_start:`"),
        "{fixed}"
    );
}

/// What an edge reads is followed on every event, from the box's own copy of the handle it reads.
#[test]
fn a_hit_outset_edge_reads_state_when_the_pointer_asks() {
    let code = transpiled("row hit_outset_y:(reach($open))\n    text \"x\"\n");
    assert!(
        code.contains(
            "{ let open = open.clone(); move || Insets::new((&::telar::__markup::Handed(reach(open.get()))).declared().unwrap_or(0.0), 0.0, (&::telar::__markup::Handed(reach(open.get()))).declared().unwrap_or(0.0), 0.0) }"
        ),
        "{code}"
    );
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

fn position(code: &str, needle: &str) -> usize {
    code.find(needle)
        .unwrap_or_else(|| panic!("`{needle}` is emitted: {code}"))
}

#[test]
fn a_command_is_given_once_the_box_is_a_control() {
    let code = transpiled("box role:button command:Edit::Save\n    text \"Save\"\n");
    let control = position(&code, ".stop(::telar::Role::Button)");
    let command = position(&code, ".command(");
    assert!(
        control < command,
        "a command is run only by a box already registered as a control: {code}"
    );
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn a_command_on_a_box_no_one_operates_is_a_build_error() {
    for view in [
        "box command:(save.clone())\n    text \"x\"\n",
        "col role:navigation command:(save.clone())\n    text \"x\"\n",
    ] {
        let code = transpiled(view);
        assert!(
            code.contains("`command:` makes the box a control"),
            "{view}: {code}"
        );
    }
}

#[test]
fn a_control_names_the_box_it_decides_once_it_is_a_control_and_follows_what_it_reads() {
    let code = transpiled(
        "row role:tab controls:(if $shown { panel.get() } else { None })\n    text \"Fill\"\n",
    );
    let control = position(&code, ".stop(::telar::Role::Tab)");
    let controls = position(&code, ".controls(");
    assert!(
        control < controls,
        "what a box decides is kept only by a box already registered as a control: {code}"
    );
    assert!(code.contains("move || if shown.get() {"), "{code}");
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn a_box_no_one_operates_controls_nothing() {
    let code = transpiled("col role:tabpanel controls:(panel.get())\n    text \"x\"\n");
    assert!(
        code.contains("`controls:` names the box whose content a control decides"),
        "{code}"
    );
}

#[test]
fn a_command_or_a_cursor_written_bare_is_a_build_error() {
    let code = transpiled("box role:button command keyboard_cursor\n    text \"x\"\n");
    assert!(code.contains("`command:` needs the command"), "{code}");
    assert!(code.contains("`keyboard_cursor:` needs the ring"), "{code}");
}

#[test]
fn a_keyboard_cursor_makes_a_plain_row_a_styled_box_that_follows_what_it_reads() {
    let code = transpiled("row keyboard_cursor:($open.then(focus_ring))\n    text \"x\"\n");
    assert!(code.contains("StyledContainer::new("), "{code}");
    assert!(
        code.contains(
            ".keyboard_cursor({ let open = open.clone(); move || open.get().then(focus_ring) })"
        ),
        "{code}"
    );
}

#[test]
fn a_box_with_a_reach_is_presented_and_one_without_stays_a_control() {
    let code = transpiled(
        "box role:button reached_by:reach toggled:$open busy:$open disabled:$open command:(save.clone()) on_press:(|| ())\n    text \"B\"\n",
    );
    assert!(
        code.contains("let __presented = match ::telar::IntoReachedBy::into_reached_by(reach) {"),
        "{code}"
    );
    let presented = position(
        &code,
        "::core::option::Option::Some(__reach) => __presented.presented(::telar::Role::Button, __reach),",
    );
    let control = position(
        &code,
        "::core::option::Option::None => __presented.stop(::telar::Role::Button),",
    );
    let disabled = position(&code, ".disabled(");
    assert!(disabled < presented, "{code}");
    for state in [".toggled(", ".busy(", ".command("] {
        let at = position(&code, state);
        assert!(
            presented < at && control < at,
            "`{state}` is kept by the box however it was registered: {code}"
        );
    }
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn a_reach_written_in_place_is_a_closure_handed_over_as_one() {
    let code = transpiled("box role:option reached_by:(|| open.set(true))\n    text \"x\"\n");
    assert!(
        code.contains("::telar::IntoReachedBy::into_reached_by(move || open.set(true))"),
        "{code}"
    );
    assert!(
        code.contains("__presented.presented(::telar::Role::Option, __reach)"),
        "{code}"
    );
}

#[test]
fn a_described_box_with_a_reach_is_presented_or_stays_described() {
    let code = transpiled("col role:tabpanel reached_by:reach\n    text \"x\"\n");
    assert!(code.contains("StyledContainer::new("), "{code}");
    assert!(
        code.contains("__presented.presented(::telar::Role::TabPanel, __reach)"),
        "{code}"
    );
    assert!(
        code.contains("::core::option::Option::None => __presented.role(::telar::Role::TabPanel),"),
        "{code}"
    );
}

/// The two cases of a box whose role is worked out: what is built when the role is a control, then what is built when it is not.
fn role_arms(code: &str) -> (&str, &str) {
    code.split_once("__role => {")
        .expect("a box with a computed role is built for each case")
}

/// A box's role worked out from state is decided when the box is built: a control's role makes it a control and any other only describes it, so no attribute of a control is refused on it.
#[test]
fn a_box_role_given_as_an_expression_is_decided_when_the_box_is_built() {
    let code = transpiled(
        "box role:(props.filter.then_some(Role::Button)) toggled:props.selected busy:$loading command:(save()) cursor:pointer\n    text \"x\"\n",
    );
    assert!(!code.contains("compile_error!"), "{code}");
    assert!(
        code.contains("::telar::IntoRole::into_role(props.filter.then_some(Role::Button))"),
        "{code}"
    );
    let (controlled, uncontrolled) = role_arms(&code);
    assert!(controlled.contains("StyledContainer::"), "{code}");
    assert!(
        uncontrolled.contains("StyledContainer::"),
        "a box is painted whatever its role: {code}"
    );
    for state in [".maybe_toggled(", ".busy(", ".command("] {
        assert!(controlled.contains(state), "{state}: {code}");
        assert!(!uncontrolled.contains(state), "{state}: {code}");
    }
    assert!(controlled.contains(".stop(__role)"), "{code}");
    assert!(
        uncontrolled.contains(".maybe_described_role(__role)"),
        "{code}"
    );
}

#[test]
fn what_a_box_declares_to_paint_applies_whether_or_not_its_role_is_a_control() {
    let code = transpiled(
        "row role:(props.filter.then_some(Role::Button)) fill:#112233 radius:4 on_press:(|| ()) cursor:pointer hover_style(fill:#445566)\n    text \"x\"\n",
    );
    assert!(!code.contains("compile_error!"), "{code}");
    let (controlled, uncontrolled) = role_arms(&code);
    assert!(
        uncontrolled.contains(".with_fill(Color::rgba(17.0"),
        "its fill: {code}"
    );
    assert!(uncontrolled.contains(".with_radius("), "its corner: {code}");
    assert!(uncontrolled.contains(".on_press("), "{code}");
    assert!(
        !uncontrolled.contains(".hover_style(") && !uncontrolled.contains(".cursor("),
        "what answers the pointer is the control's: {code}"
    );
    assert!(controlled.contains(".with_fill(Color::rgba(17.0"), "{code}");
    assert!(
        controlled.contains(".hover_style(") && controlled.contains(".cursor("),
        "{code}"
    );
}

/// Only what a box declares to answer the pointer is a control's; what else it says is the box's whether or not its role is a control.
#[test]
fn what_is_not_the_pointer_s_applies_whether_or_not_the_role_is_a_control() {
    let code = transpiled(
        "col role:(props.filter.then_some(Role::Button)) valued:(value()) inert:$away disabled:$off consumes_keys:(keys()) commands:(edits()) on_focus:(|_| ()) keyboard_cursor:(ring()) input_opaque on_hover:(|_| ()) hit_outset:2\n    text \"x\"\n",
    );
    assert!(!code.contains("compile_error!"), "{code}");
    let (controlled, uncontrolled) = role_arms(&code);
    for call in [
        ".valued(",
        ".inert(",
        ".disabled(",
        ".consumes_keys(",
        ".commands(",
        ".on_focus(",
        ".keyboard_cursor(",
        ".input_opaque()",
    ] {
        assert!(controlled.contains(call), "{call}: {code}");
        assert!(uncontrolled.contains(call), "{call}: {code}");
    }
    for call in [".on_hover(", ".hit_outset("] {
        assert!(controlled.contains(call), "{call}: {code}");
        assert!(!uncontrolled.contains(call), "{call}: {code}");
    }
}

#[test]
fn a_box_with_nothing_to_paint_stays_a_plain_container_whatever_its_role() {
    let code = transpiled("col role:(props.region.then_some(Role::Navigation))\n    text \"x\"\n");
    assert!(!code.contains("compile_error!"), "{code}");
    let (_, uncontrolled) = role_arms(&code);
    assert!(uncontrolled.contains("Container::"), "{code}");
    assert!(!uncontrolled.contains("StyledContainer::"), "{code}");
    assert!(uncontrolled.contains(".maybe_described_role("), "{code}");
}

#[test]
fn a_role_written_by_name_and_one_worked_out_share_one_attribute() {
    let named = transpiled("box role:button\n    text \"x\"\n");
    assert!(named.contains(".stop(::telar::Role::Button)"), "{named}");
    assert!(!named.contains("IntoRole"), "{named}");
    let computed = transpiled("box role:(Role::Heading(level))\n    text \"x\"\n");
    assert!(
        computed.contains("IntoRole::into_role(Role::Heading(level))"),
        "{computed}"
    );
    assert!(!computed.contains("compile_error!"), "{computed}");
}

#[test]
fn a_control_attribute_still_needs_a_role_when_none_is_written() {
    for attribute in ["toggled:on", "busy:$loading", "command:(save())"] {
        let code = transpiled(&format!("box {attribute}\n    text \"x\"\n"));
        assert!(code.contains("compile_error!"), "{attribute}: {code}");
    }
}

/// A role is worked out whatever its spelling: parentheses or none, spaces inside, a path.
#[test]
fn a_role_is_worked_out_by_what_the_value_spells_not_by_its_characters() {
    for role in [
        "(Role::Heading(level))",
        "Role::Navigation",
        "(maybe_role())",
    ] {
        let code = transpiled(&format!("col role:{role}\n    text \"x\"\n"));
        assert!(code.contains("IntoRole::into_role("), "{role}: {code}");
        assert!(!code.contains("compile_error!"), "{role}: {code}");
    }
}

/// What the runtime makes a control or a link whatever the role turns out to be cannot be said with a role worked out.
#[test]
fn a_role_worked_out_cannot_be_combined_with_what_decides_the_box_without_it() {
    for attribute in ["to:page_anchor(\"top\")", "input_transparent"] {
        let code = transpiled(&format!(
            "box role:(props.role()) {attribute}\n    text \"x\"\n"
        ));
        assert!(
            code.contains(&format!(
                "`role:` worked out when the box is built cannot be combined with `{}:`",
                attribute.split(':').next().unwrap()
            )),
            "{attribute}: {code}"
        );
    }
}

/// A target handed bare makes the box a link once it is handed one, whichever role is worked out, as it does a box whose role is named.
#[test]
fn a_role_worked_out_takes_a_target_handed_bare_in_either_case() {
    let code = transpiled("box role:(props.role()) to:props.to\n    text \"x\"\n");
    assert!(!code.contains("compile_error!"), "{code}");
    let (controlled, uncontrolled) = role_arms(&code);
    for arm in [controlled, uncontrolled] {
        assert!(arm.contains(".maybe_to(props.to"), "{code}");
    }
}

/// A focus id and a tracked rect are written from the box as built in each case; only a control has an id to write.
#[test]
fn a_role_worked_out_writes_a_focus_id_from_the_control_and_a_rect_from_either() {
    let code = transpiled(
        "box role:(props.role()) track_focus_id:held track_rect:rect fill:#112233\n    text \"x\"\n",
    );
    assert!(!code.contains("compile_error!"), "{code}");
    let (controlled, uncontrolled) = role_arms(&code);
    assert!(controlled.contains("held.set(__id.clone());"), "{code}");
    assert!(!uncontrolled.contains("held.set("), "{code}");
    for arm in [controlled, uncontrolled] {
        assert!(
            arm.contains("layout_signal(__built.layout_node())"),
            "{code}"
        );
        assert!(arm.contains("box_item(__built)"), "{code}");
    }
}

/// A role worked out when the box is built presents the box when it is one a person operates, or a row a cursor walks, and a reach is handed, and makes it a stop of its own when the reach is `None`.
#[test]
fn a_reach_with_a_role_worked_out_presents_the_control_it_makes() {
    let code = transpiled("box role:(cell_role(at)) reached_by:reach\n    text \"x\"\n");
    assert!(!code.contains("compile_error!"), "{code}");
    let controlled = code
        .find("if __role.takes_current()")
        .unwrap_or_else(|| panic!("a control arm: {code}"));
    let presented = position(&code, "__built.presented(__role, __reach)");
    let stop = position(&code, "__built.stop(__role)");
    assert!(controlled < presented && presented < stop, "{code}");
    assert!(
        code.contains("::telar::IntoReachedBy::into_reached_by(reach)"),
        "{code}"
    );
}

#[test]
fn a_reach_without_a_role_is_a_build_error() {
    let code = transpiled("box reached_by:reach on_press:(|| ())\n    text \"x\"\n");
    assert!(
        code.contains("`reached_by:` announces the box as an item"),
        "{code}"
    );
    assert!(!code.contains(".presented("), "{code}");
    let code = transpiled("box role:buton reached_by:reach on_press:(|| ())\n    text \"x\"\n");
    assert!(code.contains("compile_error!"), "{code}");
    assert!(!code.contains(".presented("), "{code}");
    let code = transpiled("box role:button reached_by\n    text \"x\"\n");
    assert!(
        code.contains("`reached_by:` needs what reaches the box"),
        "{code}"
    );
}

/// A presented item can be a link, whether its destination is always there or handed to it: it is presented with its role and becomes a link after.
#[test]
fn a_presented_item_can_be_a_link() {
    for view in [
        "box role:link to:page_anchor(\"top\") reached_by:reach\n    text \"x\"\n",
        "box role:button to:props.to reached_by:reach on_press:(|| ())\n    text \"x\"\n",
    ] {
        let code = transpiled(view);
        assert!(!code.contains("compile_error!"), "{view}: {code}");
        let link = code
            .find("__presented.to(")
            .or_else(|| code.find("__presented.maybe_to("))
            .unwrap_or_else(|| panic!("a link: {view}: {code}"));
        assert!(position(&code, ".presented(") < link, "{view}: {code}");
    }
}

fn transpiled_with_target(view: &str) -> String {
    let src = format!("[logic]\nlet target = LinkTarget::from(anchor(\"top\"));\n[view]\n{view}");
    crate::transpile_source(&src, "demo", None, None)
        .unwrap()
        .rust_code
}

/// A handle written bare is a target the box may not have been handed, decided when it is built, so `maybe_to` takes it after the role: the box is the control its role makes it unless handed a target.
#[test]
fn a_bare_target_handle_is_a_destination_the_box_may_lack() {
    let code = transpiled("box role:button to:props.to on_press:(|| ())\n    text \"B\"\n");
    assert!(!code.contains("compile_error!"), "{code}");
    assert!(
        code.contains(".stop(::telar::Role::Button).maybe_to(props.to)"),
        "{code}"
    );
    let code = transpiled_with_target("row to:target\n    text \"B\"\n");
    assert!(!code.contains("compile_error!"), "{code}");
    assert!(code.contains("StyledContainer::new("), "{code}");
    assert!(code.contains(".maybe_to(target)"), "{code}");
    assert!(!code.contains(".to(move ||"), "{code}");
}

#[test]
fn a_target_handle_read_by_two_boxes_is_copied_for_each() {
    let code = transpiled_with_target(
        "col\n    box to:target\n        text \"a\"\n    box to:target\n        text \"b\"\n",
    );
    assert!(!code.contains("compile_error!"), "{code}");
    assert!(
        code.contains(".maybe_to(::core::clone::Clone::clone(&target))"),
        "{code}"
    );
}

/// Only a handle written bare is handed: a destination read with `$`, built by a call or named by a path that is no binding is read as it changes.
#[test]
fn every_other_destination_is_read_as_it_changes() {
    for to in [
        "target.read()",
        "Page::Home",
        "anchor(\"top\")",
        "external(\"https://example.com\")",
    ] {
        let code = transpiled_with_target(&format!("box to:{to}\n    text \"x\"\n"));
        assert!(code.contains(".to(move ||"), "{to}: {code}");
        assert!(!code.contains(".maybe_to("), "{to}: {code}");
    }
    let code = transpiled("box to:$open\n    text \"x\"\n");
    assert!(code.contains(".to("), "{code}");
    assert!(code.contains("open.get()"), "{code}");
    assert!(!code.contains(".maybe_to("), "{code}");
}

/// A control's states apply to the control a box is when it is handed no target, and a link's current state to the link it is when it is.
#[test]
fn a_control_handed_a_target_keeps_its_states() {
    let code = transpiled(
        "box role:button to:props.to toggled:props.selected busy:$loading command:(save()) current:$here track_focus_id:held on_press:(|| ())\n    text \"x\"\n",
    );
    assert!(!code.contains("compile_error!"), "{code}");
    let to = position(&code, ".maybe_to(props.to)");
    assert!(
        position(&code, ".stop(::telar::Role::Button)") < to,
        "{code}"
    );
    assert!(to < position(&code, ".current("), "{code}");
    let code = transpiled("box to:props.to track_focus_id:held\n    text \"x\"\n");
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn a_focus_id_is_written_from_the_built_box_and_withdrawn_with_it() {
    let code = transpiled("box role:button track_focus_id:held on_press:(|| ())\n    text \"x\"\n");
    let built = position(&code, "let __built = StyledContainer::new(");
    let read = position(&code, "let __id = __built.focus_id();");
    let written = position(&code, "held.set(__id.clone());");
    assert!(built < read && read < written, "{code}");
    assert!(
        code.contains("on_cleanup(move || if held.peek() == __id { held.set(None); });"),
        "{code}"
    );
    assert!(
        written < position(&code, "\n        __built\n"),
        "the box is what the block yields: {code}"
    );
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn a_presented_box_writes_the_focus_id_it_was_given() {
    let code =
        transpiled("box role:treeitem reached_by:reach track_focus_id:held\n    text \"x\"\n");
    let presented = position(&code, "let __presented = match");
    let built = position(&code, "let __built = __presented");
    let written = position(&code, "held.set(__id.clone());");
    assert!(presented < built && built < written, "{code}");
}

#[test]
fn a_focus_id_and_a_tracked_rect_read_the_same_built_box() {
    let code = transpiled(
        "box role:button track_focus_id:held track_rect:rect on_press:(|| ())\n    text \"x\"\n",
    );
    assert_eq!(code.matches("let __built = ").count(), 1, "{code}");
    assert!(
        code.contains("layout_signal(__built.layout_node())"),
        "{code}"
    );
    assert!(code.contains("let __id = __built.focus_id();"), "{code}");
}

#[test]
fn keys_on_a_box_that_can_never_hold_focus_are_refused_with_the_attribute_that_answers_them_anywhere()
 {
    for (attrs, named) in [
        ("on_key:keys", "`commands:`"),
        ("on_press:(|_| go()) on_key:keys", "`commands:`"),
        ("role:navigation on_key:keys", "`commands:`"),
        ("consumes_keys:arrows", "`commands:`"),
    ] {
        let code = transpiled(&format!("box {attrs}\n    text \"x\"\n"));
        assert!(
            code.contains("nothing lets this one hold it") && code.contains(named),
            "{attrs}: {code}"
        );
    }
    for attrs in [
        "role:slider",
        "role:(role)",
        "to:target",
        "on_focus:held",
        "focus_style(stroke:#ff0000)",
        "role:navigation takes_focus",
        "role:listbox active_descendant:(cursor.get())",
    ] {
        let code = transpiled(&format!(
            "box {attrs} consumes_keys:arrows on_key:keys\n    text \"x\"\n"
        ));
        assert!(
            !code.contains("nothing lets this one hold it"),
            "{attrs}: {code}"
        );
    }
}

#[test]
fn a_focus_id_the_box_cannot_have_or_one_read_with_a_dollar_is_a_build_error() {
    for view in [
        "box track_focus_id:held\n    text \"x\"\n",
        "col role:navigation track_focus_id:held\n    text \"x\"\n",
    ] {
        let code = transpiled(view);
        assert!(
            code.contains("`track_focus_id:` writes the id the box holds focus by"),
            "{view}: {code}"
        );
    }
    let code =
        transpiled("box role:button track_focus_id:$open on_press:(|| ())\n    text \"x\"\n");
    assert!(
        code.contains("`track_focus_id` writes to the signal itself"),
        "{code}"
    );
    for view in [
        "box focus_style(fill:#ffffff) track_focus_id:held\n    text \"x\"\n",
        "box to:page_anchor(\"top\") track_focus_id:held\n    text \"x\"\n",
    ] {
        let code = transpiled(view);
        assert!(!code.contains("compile_error!"), "{view}: {code}");
    }
}

/// A handle written bare is a state the box may not have been handed, decided when it is built, so `maybe_toggled` takes it; a `$` read is followed as it always was.
#[test]
fn a_bare_toggled_handle_is_a_state_the_box_may_lack() {
    let code = transpiled("box role:button toggled:open on_press:(|| ())\n    text \"B\"\n");
    assert!(
        code.contains(".stop(::telar::Role::Button).maybe_toggled(open)"),
        "{code}"
    );
    let code = transpiled("box role:button toggled:$open on_press:(|| ())\n    text \"B\"\n");
    assert!(
        code.contains(".toggled({ let open = open.clone(); move || open.get() })"),
        "{code}"
    );
    assert!(!code.contains("maybe_toggled"), "{code}");
}

#[test]
fn a_handle_in_redundant_parentheses_is_handed_like_a_bare_one() {
    let to = "(target)";
    let code = transpiled_with_target(&format!("box to:{to}\n    text \"x\"\n"));
    assert!(!code.contains("compile_error!"), "{to}: {code}");
    assert!(code.contains(".maybe_to("), "{to}: {code}");
    assert!(!code.contains(".to(move ||"), "{to}: {code}");
}

#[test]
fn a_control_is_described_invalid_and_required_once_it_is_a_control() {
    let code = transpiled(
        "box role:checkbox toggled:$open described:(Some(String::from(\"Hint\"))) invalid:$open required on_press:(|| ())\n    text \"x\"\n",
    );
    let control = code
        .find(".stop(::telar::Role::CheckBox)")
        .unwrap_or_else(|| panic!("a control: {code}"));
    for call in [".described(", ".invalid(", ".required(|| true)"] {
        let said = code.find(call).unwrap_or_else(|| panic!("{call}: {code}"));
        assert!(control < said, "{call}: {code}");
    }
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn a_box_no_one_operates_is_described_on_itself_and_by_the_box_it_names() {
    let code = transpiled(
        "col role:namedgroup a11y_label:\"Export\" described:(Some(String::from(\"Choose one\"))) described_by:(note.get()) invalid:$open\n    text \"x\"\n",
    );
    assert!(code.contains("StyledContainer::"), "{code}");
    assert!(code.contains(".role(::telar::Role::NamedGroup)"), "{code}");
    assert!(
        code.contains(".described(move || Some(String::from(\"Choose one\")))"),
        "{code}"
    );
    assert!(code.contains(".described_by(move || note.get())"), "{code}");
    assert!(code.contains(".invalid("), "{code}");
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn a_box_still_loading_stands_in_as_a_placeholder_whatever_its_role() {
    for source in [
        "box skeleton:$loading fill:#112233\n    text \"x\"\n",
        "col skeleton:$loading\n    text \"x\"\n",
    ] {
        let code = transpiled(source);
        assert!(code.contains("StyledContainer::"), "{code}");
        assert!(code.contains(".skeleton("), "{code}");
        assert!(!code.contains("compile_error!"), "{code}");
    }
    let code = transpiled("row role:(props.role) skeleton:$loading\n    text \"x\"\n");
    let (controlled, uncontrolled) = role_arms(&code);
    assert!(controlled.contains(".skeleton("), "{code}");
    assert!(uncontrolled.contains("StyledContainer::"), "{code}");
    assert!(uncontrolled.contains(".skeleton("), "{code}");
}

#[test]
fn a_positioned_box_says_its_place_as_it_reads_it() {
    let code = transpiled("row role:listitem positioned:($row.place)\n    text \"x\"\n");
    assert!(code.contains("StyledContainer::"), "{code}");
    assert!(code.contains(".role(::telar::Role::ListItem)"), "{code}");
    assert!(code.contains(".positioned_by("), "{code}");
    assert!(code.contains("move || row.get().place })"), "{code}");
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn positioned_needs_what_it_reads() {
    let code = transpiled("row positioned\n    text \"x\"\n");
    assert!(code.contains("`positioned:` needs"), "{code}");
}

#[test]
fn a_live_region_says_what_it_reads_as_it_changes() {
    let code = transpiled("box role:status absolute:fill announces:(said.get())\n");
    assert!(code.contains(".role(::telar::Role::Status)"), "{code}");
    assert!(code.contains(".announces(move || said.get())"), "{code}");
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn announces_needs_a_live_role_and_nothing_inside() {
    let without_role = transpiled("box announces:(said.get())\n");
    assert!(
        without_role.contains("`announces:` makes the box a live region"),
        "{without_role}"
    );
    let not_live = transpiled("box role:section announces:(said.get())\n");
    assert!(
        not_live.contains("`announces:` makes the box a live region"),
        "{not_live}"
    );
    let holding = transpiled("box role:status announces:(said.get())\n    text \"x\"\n");
    assert!(
        holding.contains("so the box holds nothing else"),
        "{holding}"
    );
    let bare = transpiled("box role:status announces\n");
    assert!(bare.contains("`announces:` needs"), "{bare}");
}

#[test]
fn described_needs_what_it_reads() {
    let code = transpiled("box described\n    text \"x\"\n");
    assert!(code.contains("`described:` needs"), "{code}");
}

#[test]
fn an_axis_written_as_an_expression_lays_the_box_out_along_it_and_a_keyword_stays_a_keyword() {
    let code = transpiled(
        "col axis:(::telar::Axis::Horizontal)\n    text \"a\"\n    text \"b\"\nrow axis:col\n    text \"c\"\n",
    );
    assert!(
        code.contains("Handed(::telar::Axis::Horizontal)") && code.contains("__s.flex_axis(__v)"),
        "{code}"
    );
    assert!(code.contains(".flex_column()"), "{code}");
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn an_axis_read_from_state_is_followed() {
    let code = transpiled(
        "col axis:(if $open { ::telar::Axis::Horizontal } else { ::telar::Axis::Vertical })\n    text \"a\"\n",
    );
    assert!(code.contains("__s.flex_axis(__v)"), "{code}");
    assert!(code.contains("open.get()"), "{code}");
    assert!(code.contains("styled_by("), "{code}");
}

#[test]
fn a_misspelled_axis_keyword_is_refused_with_the_spellings() {
    let code = transpiled("col axis:rows\n    text \"a\"\n");
    assert!(code.contains("compile_error!"), "{code}");
    assert!(code.contains("`row_reverse`"), "{code}");
}

#[test]
fn a_row_of_several_boxes_runs_along_an_axis_read_at_build() {
    let src = "[logic]\nlet names = signal(vec![String::from(\"a\")]);\n[view]\ncol axis:(::telar::Axis::Horizontal)\n    for name in $names\n        text \"{name}\"\n        text \"{name}\"\n";
    let code = crate::transpile_source(src, "demo", None, None)
        .unwrap()
        .rust_code;
    assert!(code.contains("fragment_positional("), "{code}");
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn required_on_a_box_no_one_operates_is_a_build_error() {
    for view in [
        "col required\n    text \"x\"\n",
        "col role:namedgroup a11y_label:\"Export\" required:$open\n    text \"x\"\n",
    ] {
        let code = transpiled(view);
        assert!(
            code.contains("`required:` says a control"),
            "{view}: {code}"
        );
    }
}

#[test]
fn oriented_tells_a_reader_the_axis_spelled_or_worked_out_once_the_box_is_what_it_is() {
    let code = transpiled(
        "box role:separator oriented:vertical\nbox role:separator oriented:(::telar::Axis::Horizontal)\n",
    );
    assert!(code.contains(".role(::telar::Role::Separator)"), "{code}");
    assert!(
        code.contains(".oriented(::telar::Axis::Vertical)"),
        "{code}"
    );
    assert!(
        code.contains(
            ".maybe_oriented((&::telar::__markup::Handed(::telar::Axis::Horizontal)).declared())"
        ),
        "{code}"
    );
    assert!(!code.contains("compile_error!"), "{code}");
    let misspelled = transpiled("box role:separator oriented:sideways\n");
    assert!(misspelled.contains("`vertical`"), "{misspelled}");
}

#[test]
fn a_box_frames_the_focus_of_the_control_it_reads() {
    let code = transpiled("row frames_focus_of:(line.get())\n    text \"x\"\n");
    assert!(code.contains("StyledContainer::new("), "{code}");
    assert!(
        code.contains(".frames_focus_of(move || line.get())"),
        "{code}"
    );
}

#[test]
fn a_box_mirrors_what_it_knows_of_its_text_into_a_signal() {
    let code = transpiled("col track_text:held\n    text \"x\"\n");
    assert!(code.contains(".track_text(held.clone())"), "{code}");
    let refused = transpiled("col track_text:$held\n    text \"x\"\n");
    assert!(refused.contains("compile_error!"), "{refused}");
}

#[test]
fn a_box_reads_the_rows_of_the_text_it_holds() {
    let code = transpiled("col min_height:($text.line * 3.0)\n    text \"x\"\n");
    assert!(code.contains(".track_text("), "{code}");
    assert!(code.contains(".line * 3.0"), "{code}");
}

#[test]
fn a_box_passes_its_tap_to_the_control_it_reads() {
    let code = transpiled("row presses:(line.get())\n    text \"x\"\n");
    assert!(code.contains("StyledContainer::new("), "{code}");
    assert!(code.contains(".presses(move || line.get())"), "{code}");
    let both = transpiled("row presses:(line.get()) on_press:(|| {})\n    text \"x\"\n");
    assert!(both.contains("cannot also run `on_press:`"), "{both}");
}

#[test]
fn a_box_passes_its_tap_to_the_control_it_reads_as_focus_alone() {
    let code = transpiled("row focuses:(line.get())\n    text \"x\"\n");
    assert!(code.contains("StyledContainer::new("), "{code}");
    assert!(code.contains(".focuses(move || line.get())"), "{code}");
    let pressed = transpiled("row focuses:(line.get()) on_press:(|| {})\n    text \"x\"\n");
    assert!(
        pressed.contains("cannot also run `on_press:` or `presses:`"),
        "{pressed}"
    );
    let passed = transpiled("row focuses:(line.get()) presses:(line.get())\n    text \"x\"\n");
    assert!(
        passed.contains("cannot also run `on_press:` or `presses:`"),
        "{passed}"
    );
}

#[test]
fn a_box_writes_its_node_from_the_built_box_and_withdraws_it_with_it() {
    let code = transpiled("row track_node_id:note\n    text \"Recommended\"\n");
    assert!(
        code.contains("let __id = Some(__built.layout_node());"),
        "{code}"
    );
    assert!(code.contains("note.set(__id.clone());"), "{code}");
    assert!(
        code.contains("on_cleanup(move || if note.peek() == __id { note.set(None); });"),
        "{code}"
    );
}

const ENGAGEMENT_KEYS: [&str; 2] = ["track_engaged", "track_revealed"];

#[test]
fn a_box_writes_whether_it_is_engaged_or_revealed_into_the_signal_it_names() {
    for key in ENGAGEMENT_KEYS {
        let code = transpiled(&format!("row {key}:open\n    text \"x\"\n"));
        assert!(code.contains("StyledContainer::new("), "{code}");
        assert!(code.contains(&format!(".{key}(open.clone())")), "{code}");
        assert!(!code.contains("compile_error!"), "{code}");

        let read = transpiled(&format!("row {key}:$open\n    text \"x\"\n"));
        assert!(read.contains("write it bare"), "{read}");
        let bare = transpiled(&format!("row {key}\n    text \"x\"\n"));
        assert!(bare.contains("needs the signal it writes into"), "{bare}");
    }
    let both = transpiled("row track_engaged:open track_revealed:open\n    text \"x\"\n");
    assert!(
        both.contains(".track_engaged(open.clone()).track_revealed(open.clone())"),
        "{both}"
    );
}

#[test]
fn a_box_whose_role_only_describes_it_is_still_engaged_and_revealed() {
    for key in ENGAGEMENT_KEYS {
        let code = transpiled(&format!(
            "col role:(Role::Group) {key}:open\n    text \"x\"\n"
        ));
        assert_eq!(
            code.matches(&format!(".{key}(open.clone())")).count(),
            2,
            "as a control and as a described box: {code}"
        );
    }
}

#[test]
fn an_engaged_or_revealed_box_claims_the_pointer_it_watches() {
    for key in ENGAGEMENT_KEYS {
        let code = transpiled(&format!(
            "row {key}:open input_transparent\n    text \"x\"\n"
        ));
        assert!(
            code.contains(&format!(
                "`input_transparent` cannot be combined with `{key}`"
            )),
            "{code}"
        );
    }
}

#[test]
fn being_engaged_or_revealed_lays_no_hover_fill_from_a_look() {
    for key in ENGAGEMENT_KEYS {
        let src = format!(
            "[logic]\nlet look = shown();\nlet open = signal(false);\n[view]\nrow look:look {key}:open\n    text \"x\"\n"
        );
        let code = crate::transpile_source(&src, "demo", None, None)
            .unwrap()
            .rust_code;
        assert!(!code.contains(".hover_style("), "{code}");
    }
}

#[test]
fn an_anchored_box_is_set_by_what_it_reads_as_it_changes() {
    let code = transpiled("col anchored:(Anchored::below(anchor).gap($gap))\n    text \"x\"\n");
    assert!(code.contains("StyledContainer::new("), "{code}");
    assert!(
        code.contains(".anchored(") && code.contains("Anchored::below(anchor).gap(gap.get())"),
        "{code}"
    );
    let turned = transpiled("col anchored:(Anchored::below(anchor)) rotate:45\n    text \"x\"\n");
    assert!(turned.contains("takes no `rotate`"), "{turned}");
}

#[test]
fn an_anchored_box_writes_the_side_it_is_on_into_the_signal_it_names() {
    let code =
        transpiled("col track_side:side anchored:(Anchored::below(anchor))\n    text \"x\"\n");
    assert!(code.contains("?.track_side(side.clone())?"), "{code}");
    assert!(!code.contains("compile_error!"), "{code}");
    let alone = transpiled("col track_side:side\n    text \"x\"\n");
    assert!(
        alone.contains("it needs `anchored:` on the same box"),
        "{alone}"
    );
    let read =
        transpiled("col anchored:(Anchored::below(anchor)) track_side:$side\n    text \"x\"\n");
    assert!(read.contains("write it bare"), "{read}");
}

#[test]
fn a_box_whose_role_is_worked_out_is_still_set_beside_its_target() {
    let code = transpiled(
        "col role:(props.role()) anchored:(Anchored::below(anchor)) track_side:side\n    text \"x\"\n",
    );
    for branch in code.split("StyledContainer::new(").skip(1) {
        assert!(branch.contains(".anchored("), "{branch}");
        assert!(branch.contains(".track_side(side.clone())"), "{branch}");
    }
    assert!(!code.contains("= Container::new("), "{code}");
}

#[test]
fn an_overlay_with_on_dismiss_is_one_something_asks_to_close() {
    let code =
        transpiled("overlay on_dismiss:(|_| open.set(false)) owned_by:anchor\n    text \"x\"\n");
    assert!(code.contains("Overlay::dismissable("), "{code}");
    assert!(
        code.contains("::telar::__markup::on_dismiss(move"),
        "a closure reads what it is handed from the overlay: {code}"
    );
    assert!(
        code.contains("::telar::Modality::Modal, ::telar::Modality::Modal.press_away(), ||"),
        "modal, and a press away does what it does to a modal overlay: {code}"
    );
    assert!(code.contains(".owned_by(anchor)"), "{code}");
    let plain = transpiled("overlay\n    text \"x\"\n");
    assert!(plain.contains("Overlay::new("), "{plain}");
}

#[test]
fn a_click_through_overlay_takes_no_pointer_and_nothing_asks_it_to_close() {
    let code = transpiled("overlay click_through\n    text \"x\"\n");
    assert!(code.contains("Overlay::click_through("), "{code}");
    assert!(!code.contains("compile_error!"), "{code}");
    let dismissed = transpiled("overlay click_through on_dismiss:close\n    text \"x\"\n");
    assert!(dismissed.contains("compile_error!"), "{dismissed}");
    assert!(dismissed.contains("on_dismiss"), "{dismissed}");
}

#[test]
fn a_disclosed_overlay_is_modeless_leaves_the_keyboard_and_closes_on_a_press_away_unless_said() {
    let code = transpiled("overlay disclosed on_dismiss:close owned_by:anchor\n    text \"x\"\n");
    assert!(
        code.contains("Overlay::disclosed(")
            && code.contains("::telar::PressAway::DismissesOnPress, ||"),
        "{code}"
    );
    assert!(code.contains(".owned_by(anchor)"), "{code}");
    assert!(!code.contains("compile_error!"), "{code}");
    let held = transpiled(
        "overlay disclosed on_dismiss:close press_away:holds owned_by:anchor\n    text \"x\"\n",
    );
    assert!(held.contains("::telar::PressAway::Holds, ||"), "{held}");
    for view in [
        "overlay disclosed\n    text \"x\"\n",
        "overlay disclosed on_dismiss:close modality:modeless\n    text \"x\"\n",
        "overlay disclosed click_through\n    text \"x\"\n",
        "overlay disclosed on_dismiss:close\n    text \"x\"\n",
    ] {
        let code = transpiled(view);
        assert!(code.contains("compile_error!"), "{view}: {code}");
    }
}

#[test]
fn modality_says_whether_an_overlay_holds_the_page_and_sets_what_a_press_away_does_unless_said() {
    let modeless = transpiled("overlay on_dismiss:close modality:modeless\n    text \"x\"\n");
    assert!(
        modeless
            .contains("::telar::Modality::Modeless, ::telar::Modality::Modeless.press_away(), ||"),
        "{modeless}"
    );
    assert!(!modeless.contains("compile_error!"), "{modeless}");
    let dismissed = transpiled(
        "overlay on_dismiss:close modality:modeless press_away:dismisses_on_release\n    text \"x\"\n",
    );
    assert!(
        dismissed
            .contains("::telar::Modality::Modeless, ::telar::PressAway::DismissesOnRelease, ||"),
        "{dismissed}"
    );
    let chosen = transpiled("overlay on_dismiss:close modality:(props.modality)\n    text \"x\"\n");
    assert!(
        chosen.contains("_modality: ::telar::Modality = props.modality;"),
        "read once: {chosen}"
    );
    assert!(
        chosen.contains("__overlay_0_modality, __overlay_0_modality.press_away(), ||"),
        "{chosen}"
    );
    for view in [
        "overlay modality:modeless\n    text \"x\"\n",
        "overlay click_through modality:modeless\n    text \"x\"\n",
        "overlay on_dismiss:close modality:floating\n    text \"x\"\n",
    ] {
        let code = transpiled(view);
        assert!(code.contains("compile_error!"), "{view}: {code}");
    }
}

#[test]
fn a_box_hears_a_press_away_from_what_it_holds_as_it_is_let_go_unless_said() {
    let closure = transpiled("box on_press_away:(|| open.set(false))\n    text \"x\"\n");
    assert!(
        closure.contains(".on_press_away(::telar::PressAway::DismissesOnRelease, move || "),
        "{closure}"
    );
    let passed_on = transpiled("box on_press_away:close press_away:(kind.press_away())\n");
    assert!(
        passed_on.contains(".maybe_on_press_away(kind.press_away(), "),
        "{passed_on}"
    );
    for view in [
        "box press_away:holds\n",
        "box on_press_away:close press_away:stays\n",
    ] {
        let code = transpiled(view);
        assert!(
            code.contains("compile_error!") && code.contains("press_away"),
            "{view}: {code}"
        );
    }
}

#[test]
fn press_away_says_whether_a_press_away_from_what_an_overlay_holds_closes_it() {
    let held = transpiled("overlay on_dismiss:close press_away:holds\n    text \"x\"\n");
    assert!(held.contains("::telar::PressAway::Holds"), "{held}");
    assert!(!held.contains("compile_error!"), "{held}");
    let chosen =
        transpiled("overlay on_dismiss:close press_away:(kind.press_away())\n    text \"x\"\n");
    assert!(chosen.contains(", kind.press_away(), ||"), "{chosen}");
    for view in [
        "overlay press_away:holds\n    text \"x\"\n",
        "overlay on_dismiss:close press_away:stays\n    text \"x\"\n",
    ] {
        let code = transpiled(view);
        assert!(code.contains("compile_error!"), "{view}: {code}");
        assert!(code.contains("press_away"), "{view}: {code}");
    }
}

#[test]
fn takes_focus_makes_a_dialog_a_styled_box_that_holds_the_keyboard_as_its_role() {
    let code = transpiled("col role:dialog takes_focus\n    text \"x\"\n");
    assert!(code.contains("StyledContainer::new("), "{code}");
    assert!(
        code.contains(".takes_focus(::telar::Role::Dialog)"),
        "{code}"
    );
    assert!(!code.contains(".role("), "{code}");
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn takes_focus_without_a_role_no_one_operates_is_a_build_error() {
    for view in [
        "col takes_focus\n    text \"x\"\n",
        "box role:button takes_focus on_press:(|| ())\n    text \"x\"\n",
        "col role:dialog takes_focus on_focus:(|_f| ())\n    text \"x\"\n",
    ] {
        let code = transpiled(view);
        assert!(code.contains("compile_error!"), "{view}: {code}");
        assert!(code.contains("`takes_focus`"), "{view}: {code}");
    }
}

#[test]
fn takes_focus_with_a_role_worked_out_takes_focus_as_that_role_on_the_whole_styled_box() {
    let code = transpiled("col role:(kind.role()) takes_focus fill:#ffffff\n    text \"x\"\n");
    assert!(code.contains("StyledContainer::new("), "{code}");
    assert!(code.contains(".takes_focus(kind.role())"), "{code}");
    assert!(!code.contains("__role"), "{code}");
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn a_box_that_moves_the_window_is_built_as_one() {
    let code = transpiled("row moves_window\n    text \"x\"\n");
    assert!(code.contains("StyledContainer::"), "{code}");
    assert!(code.contains(".moves_window(true)"), "{code}");
}

#[test]
fn a_box_that_only_holds_the_stroke_still_holds_it() {
    let code = transpiled("row holds_stroke\n    text \"x\"\n");
    assert!(code.contains(".holds_stroke()"), "{code}");
}

#[test]
fn a_transparent_box_cannot_move_the_window() {
    let code = transpiled("row moves_window input_transparent\n    text \"x\"\n");
    assert!(code.contains("compile_error!"), "{code}");
}

#[test]
fn a_box_moves_the_window_as_an_expression_decides_when_it_is_built() {
    let code = transpiled("row moves_window:(open.get_untracked())\n    text \"x\"\n");
    assert!(
        code.contains(".declaring_if(bool::then_some(open.get_untracked(), ()), |__s, ()| __s.moves_window(true))"),
        "{code}"
    );
}

/// `presence:` makes a box a styled one, whatever else it says, since only a styled box plays an exit; an expression may yield an `Option`, whose `None` declares none.
#[test]
fn a_box_declares_how_it_comes_and_goes_with_presence() {
    let faded =
        transpiled("col\n    if $open\n        col presence:fade\n            text \"x\"\n");
    assert!(!faded.contains("compile_error!"), "{faded}");
    assert!(
        faded.contains("StyledContainer::")
            && faded.contains(".presence(::telar::Transition::default())"),
        "{faded}"
    );

    let slid =
        transpiled("col\n    if $open\n        row presence:(slide())\n            text \"x\"\n");
    assert!(
        slid.contains(".maybe_presence((&::telar::__markup::Handed(slide())).declared())"),
        "{slid}"
    );
}

/// An overlay is drawn apart from where it is declared, so the boxes it holds declare how they come and go rather than the overlay itself.
#[test]
fn an_overlay_takes_no_presence_of_its_own() {
    let code = transpiled("col\n    if $open\n        overlay presence:fade\n            col\n");
    assert!(
        code.contains("`presence` is not an attribute of `overlay`"),
        "{code}"
    );
}

#[test]
fn an_anchored_box_with_contents_is_refused() {
    let refused = transpiled("col anchored:(Anchored::below(anchor)) contents\n    text \"x\"\n");
    assert!(
        refused.contains("`anchored` says nothing on a box with `contents`"),
        "{refused}"
    );
}

#[test]
fn a_flag_written_with_a_condition_holds_only_where_it_does_as_the_box_is_built() {
    for (written, call) in [
        ("box input_opaque:(props.solid)", "__s.input_opaque()"),
        ("scroll bars_hidden:(props.solid)", "__s.bars_hidden()"),
        (
            "input value:text select_on_focus:(props.solid)",
            "__s.select_on_focus()",
        ),
    ] {
        let code = transpiled(&format!("{written}\n"));
        let expected = format!(".declaring_if(bool::then_some(props.solid, ()), |__s, ()| {call})");
        assert!(code.contains(&expected), "{written}: {code}");
        assert!(!code.contains("compile_error!"), "{written}: {code}");
    }
    let refused = transpiled("box input_opaque:true\n");
    assert!(
        refused.contains("takes the condition in parentheses"),
        "{refused}"
    );
}

#[test]
fn two_flags_contradict_each_other_only_when_both_always_hold() {
    let code = transpiled("box input_opaque input_transparent:(props.through)\n    text \"x\"\n");
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn an_overlay_whose_flag_is_a_condition_opens_as_one_or_the_other() {
    let code = transpiled("overlay click_through:(props.passive)\n    text \"x\"\n");
    assert!(
        code.contains("(match props.passive { true => ::telar::Overlay::click_through(")
            || code.contains("(match props.passive { true => Overlay::click_through("),
        "{code}"
    );
    assert!(code.contains("let __build = || {"), "{code}");
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn contents_that_holds_under_a_condition_lays_the_box_out_by_its_other_keys_while_it_does_not() {
    let code = transpiled("row gap:4 contents:$open\n    text \"x\"\n");
    assert!(
        code.contains(
            "true => LayoutStyle::new().contents(), false => LayoutStyle::new().flex_row().gap(4"
        ),
        "{code}"
    );
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn a_control_says_what_it_opens_shows_and_lets_be_chosen() {
    let code = transpiled(
        "box role:button on_press:(|| ()) has_popup:menu expanded:$open checked:open readonly:$open active_descendant:(cursor.get()) on_assign:assign\n    text \"x\"\n",
    );
    for call in [
        ".has_popup(::telar::HasPopup::Menu)",
        ".expanded(",
        ".maybe_checked(",
        ".readonly(",
        ".active_descendant(",
        ".on_assign(",
    ] {
        assert!(code.contains(call), "{call}: {code}");
    }
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn a_list_the_keyboard_stays_on_is_the_control_its_items_are_reached_from() {
    let code = transpiled(
        "col role:listbox a11y_label:\"Fruit\" multiselectable active_descendant:(cursor.get())\n    text \"x\"\n",
    );
    assert!(code.contains(".stop(::telar::Role::ListBox)"), "{code}");
    assert!(code.contains(".multiselectable()"), "{code}");
    assert!(!code.contains("compile_error!"), "{code}");
    let nameless = transpiled("col active_descendant:(cursor.get())\n    text \"x\"\n");
    assert!(nameless.contains("it needs a role"), "{nameless}");
    let described = transpiled("col role:listbox\n    text \"x\"\n");
    assert!(
        described.contains(".role(::telar::Role::ListBox)"),
        "one whose items are stops of their own is none: {described}"
    );
    let worked_out =
        transpiled("col role:(kind.role()) active_descendant:(cursor.get())\n    text \"x\"\n");
    assert!(
        worked_out.contains("::core::option::Option::Some(__role) => {"),
        "{worked_out}"
    );
}

#[test]
fn a_number_handed_none_is_what_the_box_has_without_the_key() {
    for (written, unset) in [
        ("opacity:(props.fade)", ".unwrap_or(1.0)"),
        ("backdrop_blur:(props.blur)", ".unwrap_or(0.0)"),
        ("rotate:(props.turn)", ".map_or(0.0, |__v| __v as f32)"),
        ("scale:(props.zoom)", ".map_or(1.0, |__v| __v as f32)"),
        ("hit_outset:(props.reach)", ".unwrap_or(0.0)"),
        (
            "stroke:$theme.border stroke_width:(props.line)",
            ".unwrap_or(1.0)",
        ),
        ("radius:8 radius_top:(props.corner)", ".unwrap_or(8.0)"),
        ("shadow_y:(props.lift)", ".unwrap_or(4.0)"),
    ] {
        let code = transpiled(&format!("box {written}\n"));
        assert!(code.contains(unset), "{written}: {code}");
    }
    let fixed = transpiled("box opacity:0.5 radius:$theme.border_radius\n");
    assert!(!fixed.contains("Handed("), "{fixed}");
}

#[test]
fn what_only_a_control_says_is_refused_on_a_box_no_one_operates() {
    for key in [
        "has_popup:menu",
        "expanded:$open",
        "checked:$open",
        "multiselectable",
        "readonly:$open",
        "active_descendant:(cursor.get())",
        "on_assign:assign",
    ] {
        let code = transpiled(&format!("box role:navigation {key}\n    text \"x\"\n"));
        assert!(
            code.contains("compile_error!") && code.contains("a person operates"),
            "{key}: {code}"
        );
    }
    let sorted = transpiled("box role:columnheader sorted:(by.get())\n    text \"x\"\n");
    assert!(sorted.contains(".sorted("), "{sorted}");
    assert!(!sorted.contains("compile_error!"), "{sorted}");
}

#[test]
fn a_box_is_left_out_of_what_a_reader_is_told_by_a_word_or_while_an_expression_says_so() {
    let always = transpiled("box a11y:hidden\n    text \"x\"\n");
    assert!(always.contains(".a11y_hidden()"), "{always}");
    let read = transpiled("box a11y:((!$open).then_some(A11y::Hidden))\n    text \"x\"\n");
    assert!(
        read.contains(".a11y({") && read.contains(".then_some(A11y::Hidden)"),
        "{read}"
    );
    let named_by_its_caller = transpiled("box a11y:decorative\n    text \"x\"\n");
    assert!(
        named_by_its_caller.contains(".a11y_decorative()"),
        "{named_by_its_caller}"
    );
    let mistyped = transpiled("box a11y:hiden\n    text \"x\"\n");
    assert!(mistyped.contains("compile_error!"), "{mistyped}");
}

#[test]
fn an_item_a_session_carries_sets_the_drag_of_its_box_itself() {
    let code = transpiled("box drag_item:(session, DragItem::new(payload))\n    text \"x\"\n");
    assert!(
        code.contains(".maybe_drag_item((session, DragItem::new(payload)))"),
        "{code}"
    );
    let both = transpiled("box drag_item:(carried) on_drag:(|_, _| ())\n    text \"x\"\n");
    assert!(both.contains("compile_error!"), "{both}");
}

#[test]
fn a_scroll_with_a_role_is_the_control_itself_and_says_what_a_control_says() {
    let code = transpiled(
        "scroll role:listbox a11y_label:\"Fruit\" on_key:walk consumes_keys:arrows active_descendant:(cursor.get()) multiselectable stop_while:$open track_focus_id:held\n    text \"x\"\n",
    );
    for call in [
        "__s.stop(__role)",
        ".a11y_label(",
        ".consumes_keys(",
        ".active_descendant(",
        ".multiselectable()",
        ".stop_while(",
        ".focus_id()",
    ] {
        assert!(code.contains(call), "{call}: {code}");
    }
    assert!(!code.contains("stop_label"), "{code}");
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn a_scroll_follows_the_role_it_is_handed() {
    let code = transpiled(
        "scroll role:(if $nested { Role::TreeGrid } else { Role::Grid })\n    text \"x\"\n",
    );
    assert!(code.contains("move || "), "{code}");
    assert!(code.contains("if nested.get()"), "{code}");
    assert!(!code.contains("compile_error!"), "{code}");
}

#[test]
fn a_scroll_that_is_no_control_says_nothing_only_a_control_does() {
    for key in [
        "on_key:walk",
        "multiselectable",
        "presented",
        "track_focus_id:held",
    ] {
        let code = transpiled(&format!("scroll {key}\n    text \"x\"\n"));
        assert!(
            code.contains("compile_error!") && code.contains("give it the `role:`"),
            "{key}: {code}"
        );
    }
    let described = transpiled("scroll role:navigation\n    text \"x\"\n");
    assert!(
        described.contains("write it on a box around the scroll"),
        "{described}"
    );
}

#[test]
fn a_scroll_hands_its_viewport_to_the_signal_it_names() {
    let code = transpiled("scroll track_viewport:view\n    text \"x\"\n");
    assert!(code.contains("Some(__viewport.clone())"), "{code}");
    assert!(!code.contains("compile_error!"), "{code}");
}
