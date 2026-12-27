use super::*;
use crate::preview::host::PAGE_PADDING;
use crate::preview::{Axis, BuildFn, Layout, Matrices, Matrix, PreviewSurface, by_role, by_text};
use crate::{
    Accessible, Container, Input, Lines, RectStyle, Role, StyledContainer, box_item, signal,
};

type Built = Result<Box<dyn LayoutItem>, LayoutError>;

fn ink() -> TextStyle {
    TextStyle::new(14.0, Color::BLACK)
}

fn label(text: impl Fn() -> String + 'static) -> Box<dyn LayoutItem> {
    box_item(Text::new(text, LayoutStyle::new(), ink).unwrap())
}

fn button(
    text: impl Fn() -> String + 'static,
    on_press: impl Fn() + 'static,
) -> Box<dyn LayoutItem> {
    box_item(
        StyledContainer::new(
            LayoutStyle::new().pad(8.0),
            |_| RectStyle::default(),
            vec![label(text)],
        )
        .unwrap()
        .stop(Role::Button)
        .on_press(move |_| on_press()),
    )
}

fn counter(p: &PreviewContext) -> Built {
    let presses = p.signal("presses", 0u32);
    let actions = p.actions();
    Ok(box_item(Container::new(
        LayoutStyle::new().flex_column(),
        vec![button(
            move || format!("Pressed {}", presses.get()),
            move || {
                presses.update(|count| *count += 1);
                actions.log("on_press", Vec::new());
            },
        )],
    )?))
}

fn two_buttons(_: &PreviewContext) -> Built {
    Ok(box_item(Container::new(
        LayoutStyle::new().flex_row().gap(16.0),
        vec![
            button(|| String::from("One"), || {}),
            button(|| String::from("Two"), || {}),
        ],
    )?))
}

fn field(_: &PreviewContext) -> Built {
    let value = signal(String::new());
    let input = Input::new(
        value,
        Lines::One,
        LayoutStyle::new().width(200.0).height(24.0),
        ink,
    )?
    .a11y_label(|| "Name");
    Ok(box_item(Container::new(
        LayoutStyle::new().flex_column().gap(8.0),
        vec![
            box_item(input),
            label(move || format!("Hello, {}", value.get())),
        ],
    )?))
}

fn failing(_: &PreviewContext) -> Built {
    Err(LayoutError::Engine(String::from("no tree today")))
}

fn entry(build: BuildFn) -> PreviewEntry {
    PreviewEntry::new("play--case--default", "case", "Default", build).layout(Layout::Centered)
}

#[test]
fn a_click_presses_the_control_a_reader_would_name() {
    let mut play = Play::mount(&entry(counter)).unwrap();
    play.click(by_role(Role::Button).named("Pressed 0"))
        .unwrap();
    play.expect_text("Pressed 1").unwrap();
    play.expect_action("on_press", 1).unwrap();

    let steps: Vec<(&str, bool)> = play
        .steps()
        .iter()
        .map(|step| (step.action.as_str(), step.outcome.is_ok()))
        .collect();
    assert_eq!(
        steps,
        [
            ("click button \"Pressed 0\"", true),
            ("expect text \"Pressed 1\"", true),
            ("expect 1 × on_press", true),
        ]
    );
    assert!(
        play.steps()[0]
            .frame
            .texts()
            .any(|text| text == "Pressed 1"),
        "each step keeps the frame it left behind"
    );
}

/// Rows named by their number, forty of them in a view that shows a few, under a header that stays at its top as they scroll; each logs what the pointer does to it.
fn scrolled_rows(p: &PreviewContext) -> Built {
    let mut rows = vec![box_item(
        StyledContainer::new(
            LayoutStyle::new().height(30.0).sticky().inset_top(0.0),
            |_| RectStyle::default(),
            vec![label(|| String::from("Header"))],
        )?
        .role(Role::Heading(crate::HeadingLevel::Two)),
    )];
    for at in 0..40 {
        let heard = |name: &'static str| {
            let actions = p.actions();
            move || actions.log(name, vec![at.to_string()])
        };
        let (pressed, asked, hovered, dragged) = (
            heard("on_press"),
            heard("on_context_menu"),
            heard("on_hover"),
            heard("on_drag"),
        );
        rows.push(box_item(
            StyledContainer::new(
                LayoutStyle::new().height(30.0).shrink(0.0),
                |_| RectStyle::default(),
                vec![label(move || format!("Row {at}"))],
            )?
            .stop(Role::Button)
            .on_press(move |_| pressed())
            .on_context_menu(move |_, _| asked())
            .on_hover(move |over| {
                if over {
                    hovered();
                }
            })
            .on_drag(move |_, _| dragged()),
        ));
    }
    let list = Container::new(LayoutStyle::new().flex_column(), rows)?;
    Ok(box_item(crate::LayoutScrollArea::new(
        LayoutStyle::new().width(200.0).height(150.0),
        box_item(list),
    )?))
}

fn row(at: u32) -> Query {
    by_role(Role::Button).named(format!("Row {at}"))
}

#[test]
fn whatever_the_pointer_does_to_a_node_it_does_once_the_node_is_in_view() {
    type Verb = fn(&mut Play, Query) -> PlayResult;
    let verbs: [(&str, Verb); 8] = [
        ("on_press", |play, row| play.click(row)),
        ("on_press", |play, row| play.click_with(row, "Shift")),
        ("on_press", |play, row| play.double_click(row)),
        ("on_context_menu", |play, row| play.secondary_click(row)),
        ("on_context_menu", |play, row| play.long_press(row)),
        ("on_hover", |play, row| play.hover(row)),
        ("on_drag", |play, row| play.drag(row, 0.0, 20.0)),
        ("on_drag", |play, row| play.fling(row, 0.0, 20.0)),
    ];
    for (at, (heard, verb)) in verbs.into_iter().enumerate() {
        let mut play = Play::mount(&entry(scrolled_rows)).unwrap();
        verb(&mut play, row(25)).unwrap();
        let calls = play.actions().calls();
        let rows: Vec<&str> = calls
            .iter()
            .filter(|call| call.name == heard)
            .map(|call| call.args[0].as_str())
            .collect();
        assert!(!rows.is_empty(), "verb {at}: {calls:?}");
        assert!(rows.iter().all(|row| *row == "25"), "verb {at}: {calls:?}");
    }
}

#[test]
fn a_node_the_pointer_already_reaches_is_not_scrolled() {
    let mut play = Play::mount(&entry(scrolled_rows)).unwrap();
    let before = play.find(&row(2)).unwrap().rect;
    play.click(row(2)).unwrap();
    assert_eq!(play.find(&row(2)).unwrap().rect, before);
}

/// The nearest a view scrolls back to a row leaves it at the top, under the header that stays there.
#[test]
fn a_row_under_a_header_that_stays_is_scrolled_clear_of_it() {
    let mut play = Play::mount(&entry(scrolled_rows)).unwrap();
    play.click(row(39)).unwrap();
    play.click(row(10)).unwrap();
    let calls = play.actions().calls();
    let pressed: Vec<&str> = calls
        .iter()
        .filter(|call| call.name == "on_press")
        .map(|call| call.args[0].as_str())
        .collect();
    assert_eq!(pressed, ["39", "10"]);
}

/// A button with a panel over it, and one past the edge of the canvas.
fn out_of_reach(p: &PreviewContext) -> Built {
    let actions = p.actions();
    let press = move || actions.log("on_press", Vec::new());
    let panel = StyledContainer::new(
        LayoutStyle::new().absolute_fill(),
        |_| RectStyle::default(),
        vec![label(|| String::from("Panel"))],
    )?
    .stop(Role::Button)
    .on_press(|_| {});
    let covered = Container::new(
        LayoutStyle::new(),
        vec![button(|| String::from("Covered"), press), box_item(panel)],
    )?;
    let past = Container::new(
        LayoutStyle::new()
            .absolute()
            .inset_top(700.0)
            .inset_start(0.0),
        vec![button(|| String::from("Past the edge"), press)],
    )?;
    Ok(box_item(Container::new(
        LayoutStyle::new(),
        vec![box_item(covered), box_item(past)],
    )?))
}

#[test]
fn a_box_no_reader_is_told_of_does_not_cover_what_it_is_drawn_over() {
    fn decorated(p: &PreviewContext) -> Built {
        let actions = p.actions();
        let field = button(
            || String::from("Code"),
            move || actions.log("on_press", Vec::new()),
        );
        let cells = StyledContainer::new(
            LayoutStyle::new().absolute_fill(),
            |_| RectStyle::default(),
            Vec::new(),
        )?;
        Ok(box_item(Container::new(
            LayoutStyle::new(),
            vec![field, box_item(cells)],
        )?))
    }
    let mut play = Play::mount(&entry(decorated)).unwrap();
    play.click(by_role(Role::Button).named("Code")).unwrap();
}

#[test]
fn a_node_the_pointer_cannot_reach_is_refused_with_why() {
    for (name, why) in [
        ("Covered", "covered by button \"Panel\""),
        ("Past the edge", "no scroll brings it"),
    ] {
        let mut play = Play::mount(&entry(out_of_reach)).unwrap();
        let refused = play
            .click(by_role(Role::Button).named(name))
            .expect_err(name);
        assert!(refused.message.contains(why), "{refused}");
        play.expect_action("on_press", 0).unwrap();
    }
}

fn asks_for_a_menu(p: &PreviewContext) -> Built {
    let (asked, pressed) = (p.actions(), p.actions());
    Ok(box_item(
        StyledContainer::new(
            LayoutStyle::new().pad(16.0),
            |_| RectStyle::default(),
            vec![button(
                || String::from("Inside"),
                move || pressed.log("on_press", Vec::new()),
            )],
        )?
        .on_context_menu(move |_, _| asked.log("on_context_menu", Vec::new())),
    ))
}

#[test]
fn a_long_press_asks_for_a_menu_and_activates_nothing_under_the_finger() {
    let mut play = Play::mount(&entry(asks_for_a_menu)).unwrap();
    let inside = by_role(Role::Button).named("Inside");
    play.long_press(inside.clone()).unwrap();
    play.expect_action("on_context_menu", 1).unwrap();
    play.expect_action("on_press", 0).unwrap();
    play.click(inside).unwrap();
    play.expect_action("on_press", 1).unwrap();
    play.expect_action("on_context_menu", 1).unwrap();
    assert_eq!(play.steps()[0].action, "long press button \"Inside\"");
}

fn doubled(p: &PreviewContext) -> Built {
    let actions = p.actions();
    Ok(box_item(
        StyledContainer::new(
            LayoutStyle::new().pad(8.0),
            |_| RectStyle::default(),
            vec![label(|| String::from("Open"))],
        )
        .unwrap()
        .stop(Role::Button)
        .on_press(|_| {})
        .on_double_press(move || actions.log("on_double_press", Vec::new())),
    ))
}

/// **A double click is a double press however the play is paced**, and two clicks are never one.
#[test]
fn a_double_click_is_a_double_press_and_two_clicks_are_not() {
    let mut play = Play::mount(&entry(doubled)).unwrap();
    let open = || by_role(Role::Button).named("Open");
    play.click(open()).unwrap();
    play.click(open()).unwrap();
    play.expect_action("on_double_press", 0).unwrap();
    play.double_click(open()).unwrap();
    play.expect_action("on_double_press", 1).unwrap();
    assert_eq!(
        play.steps()[3].action,
        "double click button \"Open\"",
        "the step says what it did"
    );
}

#[test]
fn a_failed_expectation_fails_its_step_and_says_what_was_there() {
    let mut play = Play::mount(&entry(counter)).unwrap();
    let error = play.expect_text("Pressed 9").unwrap_err();
    assert!(error.message.contains("Pressed 0"), "{error}");
    let error = play.expect_action("on_press", 1).unwrap_err();
    assert!(error.message.contains("saw 0"), "{error}");
    assert!(play.steps().iter().all(|step| step.outcome.is_err()));
}

#[test]
fn an_action_on_nothing_or_on_several_fails_with_what_the_canvas_reads() {
    let mut play = Play::mount(&entry(two_buttons)).unwrap();
    let missing = play
        .click(by_role(Role::Button).named("Three"))
        .unwrap_err();
    assert!(missing.message.contains("One, button"), "{missing}");
    let ambiguous = play.click(by_role(Role::Button)).unwrap_err();
    assert!(ambiguous.message.contains("matches 2 nodes"), "{ambiguous}");
    play.click(by_role(Role::Button).nth(1)).unwrap();
}

#[test]
fn tab_walks_the_canvas_in_order() {
    let mut play = Play::mount(&entry(two_buttons)).unwrap();
    play.tab().unwrap();
    play.expect_focused(by_text("One")).unwrap();
    play.tab().unwrap();
    play.expect_focused(by_text("Two")).unwrap();
    play.tab_back().unwrap();
    play.expect_focused(by_text("One")).unwrap();
    assert!(play.expect_focused(by_text("Two")).is_err());
}

/// A preview canvas is drawn inside a tree around it, headless as in the workshop, so a Tab past either end leaves it for the host. What it reaches there differs from host to host, so the step fails, the same in each.
#[test]
fn a_tab_that_leaves_the_canvas_fails_its_step() {
    let mut play = Play::mount(&entry(two_buttons)).unwrap();
    play.click(by_role(Role::Button).named("Two")).unwrap();
    let error = play.tab().unwrap_err();
    assert!(
        error
            .message
            .contains("tab left the canvas past its last control"),
        "{error}"
    );
    assert!(error.message.contains("`tab_back`"), "{error}");
    assert!(play.snapshot().iter().all(|node| !node.focused));
    play.tab().unwrap();
    play.expect_focused(by_text("One")).unwrap();
    let error = play.tab_back().unwrap_err();
    assert!(
        error
            .message
            .contains("shift+tab left the canvas past its first control"),
        "{error}"
    );
    assert!(
        play.steps()
            .last()
            .is_some_and(|step| step.outcome.is_err())
    );
}

#[test]
fn typing_reaches_the_field_a_reader_names() {
    let mut play = Play::mount(&entry(field)).unwrap();
    play.type_text(by_role(Role::TextInput).named("Name"), "Ada")
        .unwrap();
    play.expect_text("Hello, Ada").unwrap();
    play.press(Key::Named(NamedKey::Backspace)).unwrap();
    play.expect_text("Hello, Ad").unwrap();
}

#[test]
fn run_calls_the_entry_play_and_ends_the_log_on_its_own_error() {
    let passing = entry(counter).play(|canvas| {
        canvas.click(by_role(Role::Button).named("Pressed 0"))?;
        canvas.expect_action("on_press", 1)
    });
    let mut play = Play::mount(&passing).unwrap();
    assert_eq!(play.run(), Ok(()));
    assert_eq!(play.steps().len(), 2);

    let checking = entry(counter).play(|_| Err(PlayError::new("not today")));
    let mut play = Play::mount(&checking).unwrap();
    assert_eq!(play.run(), Err(PlayError::new("not today")));
    let last = play.steps().last().unwrap();
    assert_eq!(last.action, "play");
    assert!(last.outcome.is_err());
}

#[test]
fn a_play_is_set_on_a_const_entry() {
    const ENTRY: PreviewEntry =
        PreviewEntry::new("play--const--default", "const", "Default", counter)
            .play(|canvas| canvas.expect_text("Pressed 0"));
    let mut play = Play::mount(&ENTRY).unwrap();
    assert_eq!(play.run(), Ok(()));
}

#[test]
fn each_play_starts_from_the_args_defaults() {
    for _ in 0..2 {
        let mut play = Play::mount(&entry(counter)).unwrap();
        play.click(by_role(Role::Button).named("Pressed 0"))
            .unwrap();
    }
}

#[test]
fn a_preview_that_fails_to_build_does_not_mount() {
    let error = Play::mount(&entry(failing)).unwrap_err();
    assert!(error.message.contains("the preview failed"), "{error}");
}

fn ink_read_once(_: &PreviewContext) -> Built {
    let ink = format!("{:?}", crate::use_theme_tokens().ink());
    Ok(label(move || ink.clone()))
}

#[test]
fn a_token_read_once_at_build_is_read_in_the_canvas_environment() {
    let dusk = theme_core::register_mode("play-dusk", || {});
    theme_core::set_mode_scheme(&dusk, crate::ColorScheme::Dark);
    let host = format!("{:?}", crate::use_theme_tokens().ink());
    let play = Play::mount(&entry(ink_read_once).mode("play-dusk")).unwrap();
    let dark = play
        .canvas()
        .with_entered(|| format!("{:?}", crate::use_theme_tokens().ink()));
    assert_ne!(
        dark, host,
        "the canvas's mode is dark and the host's is not"
    );
    assert!(play.frame().texts().any(|text| text == dark));
}

fn notice(_: &PreviewContext) -> Built {
    let shown = signal(true);
    let timer = crate::run_after(Duration::from_secs(3), move || shown.set(false));
    Ok(label(move || {
        let _waiting = &timer;
        String::from(if shown.get() { "Saved" } else { "Gone" })
    }))
}

#[test]
fn advance_lets_a_wait_pass_and_runs_what_came_due() {
    let mut play = Play::mount(&entry(notice)).unwrap();
    play.settle().unwrap();
    play.expect_text("Saved").unwrap();
    play.advance(Duration::from_secs(2)).unwrap();
    play.expect_text("Saved").unwrap();
    play.advance(Duration::from_secs(1)).unwrap();
    play.expect_text("Gone").unwrap();
    let advanced: Vec<&str> = play
        .steps()
        .iter()
        .map(|step| step.action.as_str())
        .filter(|action| action.starts_with("advance"))
        .collect();
    assert_eq!(advanced, ["advance 2s", "advance 1s"]);
}

#[test]
fn a_check_replaying_the_play_leaves_the_canvas_clock_where_it_was() {
    let entry = entry(notice).play(|canvas| {
        canvas.advance(Duration::from_secs(2))?;
        canvas.expect_accessible()?;
        canvas.advance(Duration::from_millis(500))?;
        canvas.expect_text("Saved")?;
        canvas.advance(Duration::from_millis(500))?;
        canvas.expect_text("Gone")
    });
    let mut play = Play::mount(&entry).unwrap();
    play.run().unwrap();
}

fn volume(_: &PreviewContext) -> Built {
    let level = signal(0.5f64);
    let open = signal(false);
    let slider = StyledContainer::new(
        LayoutStyle::new().width(120.0).height(24.0),
        |_| RectStyle::default(),
        vec![label(|| String::from("Volume"))],
    )?
    .stop(Role::Slider)
    .valued(move || crate::NumericValue::new(0.0..=1.0, level.get()).ok())
    .on_press(move |_| level.set(0.75));
    let more = StyledContainer::new(
        LayoutStyle::new().pad(8.0),
        |_| RectStyle::default(),
        vec![label(|| String::from("More"))],
    )?
    .stop(Role::Button)
    .expanded(move || open.get())
    .on_press(move |_| open.update(|open| *open = !*open));
    Ok(box_item(Container::new(
        LayoutStyle::new().flex_column().gap(8.0),
        vec![box_item(slider), box_item(more)],
    )?))
}

#[test]
fn a_play_reads_the_value_and_the_expanded_state_a_reader_hears() {
    let mut play = Play::mount(&entry(volume)).unwrap();
    play.expect_value(by_role(Role::Slider), 0.5).unwrap();
    let error = play.expect_value(by_role(Role::Slider), 0.75).unwrap_err();
    assert!(error.message.contains("reads 0.5"), "{error}");
    play.click(by_role(Role::Slider)).unwrap();
    play.expect_value(by_role(Role::Slider), 0.75).unwrap();

    play.expect_expanded(by_role(Role::Button), false).unwrap();
    play.click(by_role(Role::Button)).unwrap();
    play.expect_expanded(by_role(Role::Button), true).unwrap();
    let error = play
        .expect_expanded(by_role(Role::Slider), true)
        .unwrap_err();
    assert!(error.message.contains("neither expands"), "{error}");
}

fn ticked_rows(_: &PreviewContext) -> Built {
    let ticked = signal(Toggled::Mixed);
    let row = StyledContainer::new(
        LayoutStyle::new().pad(8.0),
        |_| RectStyle::default(),
        vec![label(|| String::from("src"))],
    )?
    .stop(Role::TreeItem)
    .toggled(|| true)
    .checked(move || ticked.get())
    .on_press(move |_| ticked.set(Toggled::On));
    let all = StyledContainer::new(
        LayoutStyle::new().pad(8.0),
        |_| RectStyle::default(),
        vec![label(|| String::from("Select all"))],
    )?
    .stop(Role::CheckBox)
    .toggled(|| false);
    let plain = StyledContainer::new(
        LayoutStyle::new().pad(8.0),
        |_| RectStyle::default(),
        vec![label(|| String::from("README.md"))],
    )?
    .stop(Role::TreeItem)
    .toggled(|| false);
    Ok(box_item(Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(row), box_item(all), box_item(plain)],
    )?))
}

#[test]
fn a_play_reads_the_check_a_row_carries_beside_its_selection() {
    let mut play = Play::mount(&entry(ticked_rows)).unwrap();
    let row = by_role(Role::TreeItem).named("src");
    play.expect_toggled(row.clone(), true).unwrap();
    play.expect_checked(row.clone(), Toggled::Mixed).unwrap();
    let error = play.expect_checked(row.clone(), true).unwrap_err();
    assert!(error.message.contains("partially checked"), "{error}");
    play.click(row.clone()).unwrap();
    play.expect_checked(row, true).unwrap();

    play.expect_checked(by_role(Role::CheckBox), false).unwrap();
    let error = play
        .expect_checked(by_role(Role::TreeItem).named("README.md"), false)
        .unwrap_err();
    assert!(error.message.contains("carries no check"), "{error}");
}

fn licensed(_: &PreviewContext) -> Built {
    let accepted = signal(false);
    let license = StyledContainer::new(
        LayoutStyle::new().pad(8.0),
        |_| RectStyle::default(),
        vec![label(|| String::from("Accept the license"))],
    )?
    .stop(Role::CheckBox)
    .toggled(move || accepted.get())
    .on_press(move |_| accepted.update(|on| *on = !*on))
    .described(move || (!accepted.get()).then(|| String::from("Accept it to export")))
    .invalid(move || !accepted.get())
    .required(|| true);
    let locked = StyledContainer::new(
        LayoutStyle::new().pad(8.0),
        |_| RectStyle::default(),
        vec![label(|| String::from("Locked"))],
    )?
    .stop(Role::Button)
    .disabled(|| true);
    Ok(box_item(Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(license), box_item(locked)],
    )?))
}

#[test]
fn a_play_reads_what_describes_a_control_and_whether_it_is_invalid_required_or_disabled() {
    let mut play = Play::mount(&entry(licensed)).unwrap();
    let license = by_role(Role::CheckBox);
    play.expect_described(license.clone(), "Accept it to export")
        .unwrap();
    play.expect_invalid(license.clone(), true).unwrap();
    play.expect_required(license.clone(), true).unwrap();
    play.expect_disabled(license.clone(), false).unwrap();
    play.expect_disabled(by_role(Role::Button), true).unwrap();
    let error = play.expect_described(license.clone(), None).unwrap_err();
    assert!(error.message.contains("\"Accept it to export\""), "{error}");
    play.click(license.clone()).unwrap();
    play.expect_described(license.clone(), None).unwrap();
    let error = play.expect_invalid(license, true).unwrap_err();
    assert!(error.message.contains("it is not invalid"), "{error}");
}

fn grouped(_: &PreviewContext) -> Built {
    let logo = StyledContainer::new(
        LayoutStyle::new().pad(8.0),
        |_| RectStyle::default(),
        vec![label(|| String::from("Logo"))],
    )?
    .stop(Role::CheckBox)
    .toggled(|| false);
    let export = Container::new(LayoutStyle::new().flex_column(), vec![box_item(logo)])?
        .role(Role::NamedGroup)
        .a11y_label(|| "Export");
    let alone = StyledContainer::new(
        LayoutStyle::new().pad(8.0),
        |_| RectStyle::default(),
        vec![label(|| String::from("Alone"))],
    )?
    .stop(Role::CheckBox)
    .toggled(|| false);
    Ok(box_item(Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(export), box_item(alone)],
    )?))
}

#[test]
fn a_play_reads_which_node_holds_another() {
    let mut play = Play::mount(&entry(grouped)).unwrap();
    let export = by_role(Role::NamedGroup).named("Export");
    play.expect_inside(by_role(Role::CheckBox).named("Logo"), export.clone())
        .unwrap();
    let error = play
        .expect_inside(by_role(Role::CheckBox).named("Alone"), export)
        .unwrap_err();
    assert!(error.message.contains("nothing holds it"), "{error}");
}

fn grip(_: &PreviewContext) -> Built {
    let traveled = signal(None::<(f32, f32)>);
    let grip = StyledContainer::new(
        LayoutStyle::new().width(40.0).height(40.0),
        |_| RectStyle::default(),
        vec![label(|| String::from("Grip"))],
    )?
    .stop(Role::Button)
    .on_drag_end(move |x, y| traveled.set(Some((x, y))));
    Ok(box_item(Container::new(
        LayoutStyle::new().flex_column().gap(8.0),
        vec![
            box_item(grip),
            label(move || match traveled.get() {
                Some((x, _)) => format!("Let go at {x:.0}"),
                None => String::from("Resting"),
            }),
        ],
    )?))
}

#[test]
fn a_drag_carries_the_pointer_from_the_node_and_lets_go_there() {
    let let_go_at = |play: &Play| -> f32 {
        let frame = play.frame();
        let text = frame
            .texts()
            .find_map(|text| text.strip_prefix("Let go at "))
            .expect("the grip was let go");
        text.parse().unwrap()
    };
    let mut play = Play::mount(&entry(grip)).unwrap();
    play.expect_text("Resting").unwrap();
    play.click(by_role(Role::Button).named("Grip")).unwrap();
    let pressed = let_go_at(&play);
    play.drag(by_role(Role::Button).named("Grip"), 60.0, 0.0)
        .unwrap();
    assert_eq!(let_go_at(&play) - pressed, 60.0);
    assert_eq!(
        play.steps()[2].action,
        "drag button \"Grip\" by (60, 0)",
        "{:?}",
        play.steps()
    );
}

fn hosted(entry: PreviewEntry, failures: &CaughtFailures) -> (PreviewContext, Rc<NestedCanvas>) {
    crate::backend::init_default_text_metrics();
    let ctx = PreviewContext::for_entry_with(&entry, Args::in_memory_for(&entry)).unwrap();
    let (built, record) = (ctx.clone(), failures.clone());
    let size = Size::new(320.0, 240.0);
    let canvas = NestedCanvas::new(size, move || {
        mount_preview(
            &entry,
            built,
            move |failure| failed(&record, failure),
            None,
            None,
        )
    })
    .unwrap();
    canvas.resize(size);
    (ctx, Rc::new(canvas))
}

#[test]
fn an_attached_play_drives_the_canvas_its_host_mounted_wherever_it_shows_it() {
    let pressing = entry(counter).play(|canvas| {
        canvas.click(by_role(Role::Button).named("Pressed 0"))?;
        canvas.expect_text("Pressed 1")
    });
    let failures = CaughtFailures::default();
    let (ctx, canvas) = hosted(pressing, &failures);
    canvas.set_placement(
        crate::Transform::scale_around(0.5, 0.5, 0.0, 0.0)
            .then(crate::Transform::translate(500.0, 300.0)),
    );
    let mut play = Play::attach(&pressing, ctx, Rc::clone(&canvas), failures);
    assert_eq!(play.run(), Ok(()));
    assert_eq!(play.steps().len(), 2);
    drop(play);
    assert!(
        Frame::capture(&canvas)
            .texts()
            .any(|text| text == "Pressed 1"),
        "the host keeps the canvas as the play left it"
    );
}

#[test]
fn a_failure_the_host_caught_before_an_attached_run_fails_it() {
    let checking = entry(failing).play(|canvas| canvas.expect_text("anything"));
    let failures = CaughtFailures::default();
    let (ctx, canvas) = hosted(checking, &failures);
    let mut play = Play::attach(&checking, ctx, canvas, failures);
    let error = play.run().unwrap_err();
    assert!(error.message.contains("no tree today"), "{error}");
    assert_eq!(play.steps().len(), 1);
    assert_eq!(play.steps()[0].action, "play");
}

/// A tap outside a panel lands in the widest room left around it, and a panel that covers the canvas leaves none.
#[test]
fn the_room_outside_a_node_is_the_widest_strip_beside_it() {
    let canvas = Size::new(400.0, 300.0);
    let drawer = crate::Rect::new(0.0, 0.0, 120.0, 300.0);
    assert_eq!(
        room_outside(drawer, canvas),
        Some(crate::Rect::new(120.0, 0.0, 280.0, 300.0))
    );
    let sheet = crate::Rect::new(0.0, 200.0, 400.0, 100.0);
    assert_eq!(
        room_outside(sheet, canvas),
        Some(crate::Rect::new(0.0, 0.0, 400.0, 200.0))
    );
    assert_eq!(
        room_outside(crate::Rect::new(0.0, 0.0, 400.0, 300.0), canvas),
        None
    );
}

fn hover_reader(_: &PreviewContext) -> Built {
    let over = signal(false);
    let target = StyledContainer::new(
        LayoutStyle::new().pad(8.0),
        |_| RectStyle::default(),
        vec![label(|| String::from("Target"))],
    )?
    .stop(Role::Button)
    .on_hover(move |now| over.set(now));
    Ok(box_item(Container::new(
        LayoutStyle::new().flex_column(),
        vec![
            box_item(target),
            label(move || String::from(if over.get() { "over" } else { "away" })),
        ],
    )?))
}

#[test]
fn letting_go_takes_the_play_s_pointer_off_what_it_hovered() {
    let mut play = Play::mount(&entry(hover_reader)).unwrap();
    play.hover(by_role(Role::Button).named("Target")).unwrap();
    play.expect_text("over").unwrap();
    play.let_go();
    play.expect_text("away").unwrap();
}

#[test]
fn a_click_on_nothing_focusable_lets_the_field_go() {
    let mut play = Play::mount(&entry(field)).unwrap();
    play.click(by_role(Role::TextInput).named("Name")).unwrap();
    play.expect_focused(by_role(Role::TextInput).named("Name"))
        .unwrap();

    play.click(by_text("Hello, ")).unwrap();
    assert!(
        !play.canvas().holds_focus(),
        "a click on a run of text clears focus in the canvas"
    );
}

fn window(layout: Layout) -> PreviewEntry {
    entry(two_buttons)
        .layout(layout)
        .surface(PreviewSurface::new(960.0, 640.0))
}

#[test]
fn a_surface_preview_is_mounted_on_a_canvas_that_shows_the_surface_whole() {
    let centered = Play::mount(&window(Layout::Centered)).unwrap();
    assert_eq!(centered.frame().size, Size::new(960.0, 640.0));
    let padding = 2.0 * PAGE_PADDING;
    let padded = Play::mount(&window(Layout::Padded)).unwrap();
    assert_eq!(
        padded.frame().size,
        Size::new(960.0 + padding, 640.0 + padding),
        "the page's padding is room around the surface, not cut from it"
    );
}

#[test]
fn a_matrix_cell_of_a_surface_preview_is_mounted_at_the_surface_s_size() {
    let entry = window(Layout::Centered);
    let cell = Matrix::expand(
        &[Axis::Dir(&[crate::Direction::Rtl])],
        &entry,
        &Matrices::default(),
    )
    .unwrap()
    .remove(0);
    let ctx = cell.ctx(&entry, &[]).unwrap();
    let play = Play::mount_with(&entry, ctx, Play::DEFAULT_VIEWPORT).unwrap();
    assert_eq!(play.frame().size, Size::new(960.0, 640.0));
}

#[test]
fn a_viewport_the_preview_names_wins_over_its_surface() {
    let play = Play::mount(&window(Layout::Centered).viewport(400.0, 300.0)).unwrap();
    assert_eq!(play.frame().size, Size::new(400.0, 300.0));
}

#[test]
fn a_preview_that_declares_no_size_is_mounted_at_the_default() {
    let play = Play::mount(&entry(two_buttons)).unwrap();
    assert_eq!(play.frame().size, Play::DEFAULT_VIEWPORT);
}

fn link(name: &'static str, destination: crate::Destination) -> Box<dyn LayoutItem> {
    box_item(
        StyledContainer::new(
            LayoutStyle::new().pad(8.0),
            |_| RectStyle::default(),
            vec![label(move || name.to_string())],
        )
        .unwrap()
        .to(move || destination.clone())
        .a11y_label(move || name),
    )
}

fn links(_: &PreviewContext) -> Built {
    Ok(box_item(Container::new(
        LayoutStyle::new().flex_row().gap(16.0),
        vec![
            link("Guide", crate::Destination::Route(guide())),
            link(
                "Source",
                crate::external("https://example.com/play-source").unwrap(),
            ),
        ],
    )?))
}

fn guide() -> crate::Location {
    crate::Location::root().segment("guide")
}

fn a_link(name: &str) -> Query {
    by_role(Role::Link(crate::Link::default())).named(name)
}

#[derive(Default)]
struct Opened(std::sync::Mutex<Vec<String>>);

impl crate::UriOpener for Opened {
    fn open(&self, uri: &crate::Uri) -> bool {
        self.0.lock().unwrap().push(uri.to_string());
        true
    }

    fn open_beside(&self, address: &crate::RouteAddress) -> bool {
        self.0.lock().unwrap().push(address.to_string());
        true
    }
}

// The opener is one slot for the whole process, so every test that reads it shares one recorder.
fn opened() -> &'static std::sync::Arc<Opened> {
    static OPENED: std::sync::OnceLock<std::sync::Arc<Opened>> = std::sync::OnceLock::new();
    OPENED.get_or_init(|| {
        let opened = std::sync::Arc::new(Opened::default());
        crate::set_uri_opener(opened.clone());
        opened
    })
}

#[test]
fn a_link_followed_on_the_canvas_is_logged_where_it_went_and_leaves_nothing_outside() {
    let opened = opened();
    crate::backend::receive_location_history(vec![crate::Location::root()]);
    let mut play = Play::mount(&entry(links)).unwrap();

    play.click(a_link("Guide")).unwrap();
    play.expect_followed(guide()).unwrap();
    play.click(a_link("Source")).unwrap();
    play.expect_followed(crate::external("https://example.com/play-source"))
        .unwrap();

    let logged: Vec<(&str, Vec<String>)> = play
        .actions()
        .calls()
        .into_iter()
        .map(|call| (call.name, call.args))
        .collect();
    assert_eq!(
        logged,
        [
            ("followed", vec![String::from("/guide")]),
            (
                "followed",
                vec![String::from("https://example.com/play-source")]
            ),
        ]
    );
    assert!(
        !opened
            .0
            .lock()
            .unwrap()
            .iter()
            .any(|opened| opened.contains("play-source") || opened.ends_with("/guide")),
        "nothing was opened"
    );
    assert_eq!(crate::location_history(), [crate::Location::root()]);
}

#[test]
fn expecting_where_a_link_went_fails_when_the_last_one_went_elsewhere_or_none_was_followed() {
    let mut play = Play::mount(&entry(links)).unwrap();
    let error = play.expect_followed(guide()).unwrap_err();
    assert!(error.message.contains("none was"), "{error}");

    play.click(a_link("Source")).unwrap();
    let error = play.expect_followed(guide()).unwrap_err();
    assert!(
        error.message.contains("https://example.com/play-source"),
        "{error}"
    );
    let failed: Vec<&str> = play
        .steps()
        .iter()
        .filter(|step| step.outcome.is_err())
        .map(|step| step.action.as_str())
        .collect();
    assert_eq!(failed, ["expect followed /guide", "expect followed /guide"]);
}

fn modified(_: &PreviewContext) -> Built {
    let last = signal(String::from("Not pressed"));
    Ok(button(
        move || last.get(),
        move || {
            let held = crate::modifiers();
            last.set(String::from(
                match (held.is_shift, held.is_primary(crate::keyboard_convention())) {
                    (true, _) => "Shift press",
                    (false, true) => "Primary press",
                    (false, false) => "Plain press",
                },
            ));
        },
    ))
}

#[test]
fn a_press_or_a_click_holds_what_it_names_and_lets_it_go_after() {
    let mut play = Play::mount(&entry(modified)).unwrap();
    play.click_with(by_role(Role::Button), "Mod").unwrap();
    play.expect_text("Primary press").unwrap();
    play.click(by_role(Role::Button)).unwrap();
    play.expect_text("Plain press").unwrap();
    play.press_with(Key::Named(NamedKey::Enter), "Shift")
        .unwrap();
    play.expect_text("Shift press").unwrap();
    let error = play
        .press_with(Key::Named(NamedKey::Enter), "Hyper")
        .unwrap_err();
    assert!(
        error.message.contains("`Hyper` names no modifiers"),
        "{error}"
    );
    let held: Vec<&str> = play
        .steps()
        .iter()
        .map(|step| step.action.as_str())
        .filter(|action| action.starts_with("click") || action.starts_with("press"))
        .collect();
    assert_eq!(
        held,
        [
            "click button holding Mod",
            "click button",
            "press Shift+Enter",
            "press Hyper+Enter"
        ]
    );
}

/// A button that starts a fetch of a page count each press, saying the counts back in the order they arrive, and a fetch started as it is built.
fn fetching(_: &PreviewContext) -> Built {
    let said = signal(String::from("Fetch"));
    let arrived = move |count: i32| {
        move |_: ()| {
            said.update(|said| {
                if said.starts_with("Fetch") {
                    said.clear();
                }
                said.push_str(&format!("[{count}]"));
            })
        }
    };
    crate::spawn_task(|| (), arrived(0));
    let presses = signal(0);
    let row = button(
        move || said.get(),
        move || {
            presses.update(|n| *n += 1);
            said.set(String::from("Fetching"));
            crate::spawn_task(|| (), arrived(presses.peek()));
        },
    );
    Ok(box_item(
        Container::new(LayoutStyle::new().flex_column(), vec![row])?.a11y_label(|| "Pages"),
    ))
}

/// What a play's canvas starts in the background waits for the play, as it is built and after each step, and comes back in the order it was started once the play finishes it, with nothing waited out.
#[test]
fn background_work_comes_back_where_the_play_finishes_it_and_in_order() {
    let mut play = Play::mount(&entry(fetching)).unwrap();
    play.expect_text("Fetch").unwrap();
    play.click(by_role(Role::Button)).unwrap();
    play.click(by_role(Role::Button)).unwrap();
    play.settle().unwrap();
    play.expect_text("Fetching").unwrap();
    play.finish_tasks().unwrap();
    play.expect_text("[0][1][2]").unwrap();
    play.finish_tasks().unwrap();
    play.expect_text("[0][1][2]").unwrap();
}

/// A press that starts work whose result starts more, without end.
fn restless(_: &PreviewContext) -> Built {
    fn again() {
        crate::spawn_task(|| (), |()| again());
    }
    Ok(button(|| String::from("Poll"), again))
}

/// The same, with a future each time.
fn restless_futures(_: &PreviewContext) -> Built {
    fn again() {
        crate::spawn_future(crate::run_on_worker(|_| ()), |()| again());
    }
    Ok(button(|| String::from("Poll"), again))
}

#[test]
fn work_that_keeps_starting_more_fails_the_step_that_finishes_it() {
    for canvas in [entry(restless), entry(restless_futures)] {
        let mut play = Play::mount(&canvas).unwrap();
        play.click(by_role(Role::Button)).unwrap();
        let error = play.finish_tasks().unwrap_err();
        assert!(error.message.contains("kept starting more"), "{error}");
    }
}

/// A press that reads many pages one after another, rests, and says it is done.
fn paged(_: &PreviewContext) -> Built {
    let said = signal(String::from("Read"));
    let read = move || {
        let steps = async move {
            let mut pages = 0;
            for _ in 0..TASK_ROUNDS * 2 {
                pages += crate::run_on_worker(|_| 1).await;
            }
            said.set(format!("{pages} pages"));
            crate::wait(Duration::from_secs(1)).await;
        };
        crate::spawn_future(steps, move |()| said.set(String::from("Done")));
    };
    Ok(button(move || said.get(), read))
}

#[test]
fn a_future_goes_as_far_as_it_can_each_time_the_play_finishes_the_tasks() {
    let mut play = Play::mount(&entry(paged)).unwrap();
    play.click(by_role(Role::Button)).unwrap();
    play.expect_text("Read").unwrap();
    play.finish_tasks().unwrap();
    play.expect_text(&format!("{} pages", TASK_ROUNDS * 2))
        .unwrap();
    play.advance(Duration::from_secs(1)).unwrap();
    play.finish_tasks().unwrap();
    play.expect_text("Done").unwrap();
}

fn working(_: &PreviewContext) -> Built {
    let busy = StyledContainer::new(
        LayoutStyle::new().pad(8.0),
        |_| RectStyle::default(),
        vec![label(|| String::from("Export"))],
    )?
    .stop(Role::Button)
    .busy(|| true);
    Ok(box_item(busy))
}

#[test]
fn a_play_reads_a_control_at_work_as_busy() {
    let mut play = Play::mount(&entry(working)).unwrap();
    play.expect_busy(by_role(Role::Button).named("Export"), true)
        .unwrap();
    let error = play
        .expect_busy(by_role(Role::Button).named("Export"), false)
        .unwrap_err();
    assert!(error.message.contains("but it is busy"), "{error}");
}

fn chosen(_: &PreviewContext) -> Built {
    let chosen = StyledContainer::new(
        LayoutStyle::new().pad(8.0),
        |_| RectStyle::default(),
        vec![label(|| String::from("Brand refresh"))],
    )?
    .stop(Role::Button)
    .current(|| true);
    Ok(box_item(chosen))
}

#[test]
fn a_play_reads_a_button_marked_current() {
    let mut play = Play::mount(&entry(chosen)).unwrap();
    play.expect_current(by_role(Role::Button).named("Brand refresh"), true)
        .unwrap();
    let error = play
        .expect_current(by_role(Role::Button).named("Brand refresh"), false)
        .unwrap_err();
    assert!(error.message.contains("but it is current"), "{error}");
}

fn current_item(_: &PreviewContext) -> Built {
    let item = StyledContainer::new(
        LayoutStyle::new().pad(8.0),
        |_| RectStyle::default(),
        vec![label(|| String::from("Frame 1"))],
    )?
    .role(Role::ListItem)
    .current(|| true)
    .a11y_label(|| "Frame 1");
    Ok(box_item(item))
}

#[test]
fn a_play_reads_a_list_item_marked_current() {
    let mut play = Play::mount(&entry(current_item)).unwrap();
    play.expect_current(by_role(Role::ListItem).named("Frame 1"), true)
        .unwrap();
}

fn stacked(_: &PreviewContext) -> Built {
    let passed = signal(Vec::<&'static str>::new());
    let row = move |name: &'static str| -> Built {
        Ok(box_item(
            StyledContainer::new(
                LayoutStyle::new().pad(8.0),
                |_| RectStyle::default(),
                vec![label(move || String::from(name))],
            )?
            .stop(Role::Button)
            .on_hover(move |now| {
                if now {
                    passed.update(|passed| passed.push(name));
                }
            }),
        ))
    };
    Ok(box_item(Container::new(
        LayoutStyle::new().flex_column(),
        vec![
            row("Top")?,
            row("Middle")?,
            row("Bottom")?,
            label(move || format!("Passed {}", passed.get().join(", "))),
        ],
    )?))
}

#[test]
fn hovering_toward_a_node_crosses_what_lies_between_and_stops_where_it_says() {
    let named = |name: &str| by_role(Role::Button).named(name);
    let mut play = Play::mount(&entry(stacked)).unwrap();
    play.hover_toward(named("Top"), named("Bottom"), named("Bottom"))
        .unwrap();
    play.expect_text("Passed Top, Middle, Bottom").unwrap();
    play.hover_toward(named("Bottom"), named("Top"), named("Middle"))
        .unwrap();
    play.expect_text("Passed Top, Middle, Bottom, Middle")
        .unwrap();
    let error = play
        .hover_toward(named("Middle"), named("Bottom"), named("Top"))
        .unwrap_err();
    assert!(error.message.contains("never crosses"), "{error}");
}

#[test]
fn a_play_reads_the_canvas_direction_and_the_arrows_along_a_line_follow_it() {
    let ltr = Play::mount(&entry(two_buttons)).unwrap();
    assert_eq!(ltr.direction(), crate::Direction::Ltr);
    assert_eq!(
        ltr.line_arrows(),
        (NamedKey::ArrowRight, NamedKey::ArrowLeft)
    );
    drop(ltr);
    let rtl = Play::mount(&entry(two_buttons).dir(crate::Direction::Rtl)).unwrap();
    assert_eq!(rtl.direction(), crate::Direction::Rtl);
    assert_eq!(
        rtl.line_arrows(),
        (NamedKey::ArrowLeft, NamedKey::ArrowRight),
        "right to left the end of a line is to the left"
    );
}

/// A play reads what it names in the cell's own locale, not the host's, so it finds a component's words in the language they are shown in.
#[test]
fn a_play_reads_within_the_canvas_in_the_locale_it_shows() {
    let arabic = const { &crate::locale_tag!("ar") };
    let shown = Play::mount(&entry(two_buttons).locale(arabic)).unwrap();
    assert_eq!(shown.within(crate::peek_locale), Some(arabic.clone()));
    assert_ne!(crate::peek_locale().as_ref(), Some(arabic));
}
