use telar::focus::Role;
use telar::preview::{Play, PreviewContext, PreviewEntry, Query, by_role};
use telar::{
    Binding, Children, HeadingLevel, Key, LayoutError, LayoutItem, LayoutStyle, NamedKey, Reactive,
    RwSignal, Text, signal,
};

use crate::test_support::fresh_layout_runtime;
use crate::{
    ButtonProps, FieldProps, StepProps, StepStatus, StepsProgress, StepsProps, TextInputProps,
    button, field, step, steps, text_input,
};

fn played(build: fn(&PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError>) -> Play {
    fresh_layout_runtime();
    let entry = PreviewEntry::new("test--steps--behavior", "steps", "behavior", build)
        .locale(const { &telar::locale_tag!("en") });
    Play::mount(&entry).unwrap_or_else(|error| panic!("the steps mount: {error}"))
}

fn group(title: &str) -> Query {
    by_role(Role::NamedGroup).named(title)
}

fn action(label: &str) -> Query {
    by_role(Role::Button).named(label)
}

fn input(label: &str) -> Query {
    by_role(Role::TextInput).named(label)
}

/// A step titled `title` holding one button named after it.
fn acting(title: &'static str) -> StepProps {
    StepProps::props()
        .title(title)
        .children(Children::one(move || {
            button(
                ButtonProps::props()
                    .label(format!("Act on {title}"))
                    .build(),
            )
        }))
        .build()
}

/// What a step titled `title` asks: a one-line text input called `label`, bound to `value`, in a field that requires it while `required` and says `error` while it holds one.
struct Asked {
    title: &'static str,
    label: &'static str,
    value: RwSignal<String>,
    required: bool,
    error: RwSignal<Option<String>>,
}

impl Asked {
    fn new(title: &'static str, label: &'static str, value: RwSignal<String>) -> Self {
        Self {
            title,
            label,
            value,
            required: true,
            error: signal(None),
        }
    }

    fn content(&self) -> Children {
        let (label, value, required, error) = (self.label, self.value, self.required, self.error);
        Children::one(move || {
            field(
                FieldProps::props()
                    .required(required)
                    .error(Reactive::of(move || error.get().into_iter().collect()))
                    .children(Children::one(move || {
                        text_input(TextInputProps::props().label(label).value(value).build())
                    }))
                    .build(),
            )
        })
    }

    fn step(&self) -> StepProps {
        StepProps::props()
            .title(self.title)
            .children(self.content())
            .build()
    }
}

/// What a caller drawing a progress of its own shows: each step's status, then the number of the one in view and the count.
fn told(progress: &StepsProgress) -> String {
    let statuses: Vec<&str> = progress
        .steps
        .iter()
        .map(|status| match status {
            StepStatus::NotReached => "not reached",
            StepStatus::Answered => "answered",
            StepStatus::Skipped => "skipped",
            StepStatus::Invalid => "invalid",
            StepStatus::LeftOut => "left out",
        })
        .collect();
    format!(
        "{} · {} of {}",
        statuses.join(", "),
        progress.number,
        progress.total
    )
}

/// How the steps under test are set up besides their steps.
#[derive(Default)]
struct Setup {
    value: Option<RwSignal<usize>>,
    next_disabled: Option<Reactive<bool>>,
    on_reset: Option<telar::Handler>,
}

/// The steps called "Sign up" over `children`, with what their `track_progress` holds drawn under them, and `on_submit` and `on_change` logged.
fn sign_up(
    ctx: &PreviewContext,
    setup: Setup,
    children: Children,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let (submitted, changed) = (ctx.actions(), ctx.actions());
    let progress = signal(StepsProgress::default());
    let steps = steps(
        StepsProps::props()
            .label("Sign up")
            .track_progress(progress)
            .on_submit(move || submitted.log("on_submit", Vec::new()))
            .on_change(move |to: usize| changed.log("on_change", vec![to.to_string()]))
            .maybe_value(setup.value.map(Binding::from))
            .next_disabled(setup.next_disabled.unwrap_or_default())
            .maybe_on_reset(setup.on_reset)
            .children(children)
            .build(),
    )?;
    let told = Text::declaring(move || told(&progress.get()), LayoutStyle::new(), |t| t)?;
    let column = telar::Container::new(
        LayoutStyle::new().flex_column(),
        vec![steps, telar::box_item(told)],
    )?;
    Ok(telar::box_item(column))
}

fn three_acting(ctx: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    sign_up(
        ctx,
        Setup::default(),
        Children::new(|| {
            ["One", "Two", "Three"]
                .into_iter()
                .map(|title| step(acting(title)))
                .collect()
        }),
    )
}

#[test]
fn only_the_step_in_view_is_reached_by_tab_and_heard() {
    let mut play = played(three_acting);
    play.expect(by_role(Role::Form).named("Sign up")).unwrap();
    play.expect_inside(
        by_role(Role::Heading(HeadingLevel::Three)).named("One"),
        group("One"),
    )
    .unwrap();
    play.expect_absent(group("Two")).unwrap();
    assert!(
        play.snapshot().iter().all(|node| node.name != "Two"),
        "a reader hears nothing of a step out of view"
    );
    play.expect_absent(action("Act on Two")).unwrap();
    play.tab().unwrap();
    play.expect_focused(action("Act on One")).unwrap();
    play.tab().unwrap();
    play.expect_focused(action("Next")).unwrap();
}

#[test]
fn next_brings_the_next_step_into_view_with_the_keyboard_on_it() {
    let mut play = played(three_acting);
    play.expect(by_role(Role::ProgressBar).named("Step 1 of 3"))
        .unwrap();
    play.click(action("Next")).unwrap();
    play.expect_focused(group("Two")).unwrap();
    play.expect_absent(group("One")).unwrap();
    play.expect(by_role(Role::ProgressBar).named("Step 2 of 3"))
        .unwrap();
    play.expect_action("on_change", 1).unwrap();
    play.tab().unwrap();
    play.expect_focused(action("Act on Two")).unwrap();
}

#[test]
fn previous_goes_back_and_submit_ends_the_last_step() {
    let mut play = played(three_acting);
    play.expect_absent(action("Previous")).unwrap();
    play.click(action("Next")).unwrap();
    play.click(action("Previous")).unwrap();
    play.expect_focused(group("One")).unwrap();
    play.click(action("Next")).unwrap();
    play.click(action("Next")).unwrap();
    play.expect_focused(group("Three")).unwrap();
    play.expect_absent(action("Next")).unwrap();
    play.click(action("Submit")).unwrap();
    play.expect_action("on_submit", 1).unwrap();
}

fn name_then_email(ctx: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let name = Asked::new("Your name", "Name", ctx.signal("name", String::new()));
    let email = Asked::new("Your email", "Email", ctx.signal("email", String::new()));
    sign_up(
        ctx,
        Setup::default(),
        Children::new(move || {
            [step(name.step()), step(email.step())]
                .into_iter()
                .collect()
        }),
    )
}

#[test]
fn next_checks_the_step_in_view_alone_and_moves_onto_its_first_control_in_error() {
    let mut play = played(name_then_email);
    play.expect_text("answered, not reached · 1 of 2").unwrap();
    play.expect_invalid(input("Name"), false).unwrap();
    play.click(action("Next")).unwrap();
    play.expect_focused(input("Name")).unwrap();
    play.expect_invalid(input("Name"), true).unwrap();
    play.expect_described(input("Name"), "Fill in this field.")
        .unwrap();
    play.expect_invalid(group("Your name"), true).unwrap();
    play.expect_text("invalid, not reached · 1 of 2").unwrap();
    play.type_text(input("Name"), "Ada").unwrap();
    play.expect_text("answered, not reached · 1 of 2").unwrap();
    play.press(Key::Named(NamedKey::Enter)).unwrap();
    play.expect_focused(group("Your email")).unwrap();
    play.expect_invalid(input("Email"), false).unwrap();
    play.expect_text("answered, answered · 2 of 2").unwrap();
}

#[test]
fn the_step_in_view_is_invalid_once_its_errors_show_as_its_controls_are() {
    let mut play = played(name_then_email);
    play.click(input("Name")).unwrap();
    play.expect_text("answered, not reached · 1 of 2").unwrap();
    play.expect_invalid(group("Your name"), false).unwrap();
    play.tab().unwrap();
    play.expect_invalid(input("Name"), true).unwrap();
    play.expect_invalid(group("Your name"), true).unwrap();
    play.expect_text("invalid, not reached · 1 of 2").unwrap();
}

fn resumed_at_the_end(ctx: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let name = Asked::new("Your name", "Name", ctx.signal("name", String::new()));
    let email = Asked::new(
        "Your email",
        "Email",
        ctx.signal("email", String::from("ada@example.com")),
    );
    sign_up(
        ctx,
        Setup {
            value: Some(ctx.signal("at", 1usize)),
            ..Setup::default()
        },
        Children::new(move || {
            [step(name.step()), step(email.step())]
                .into_iter()
                .collect()
        }),
    )
}

#[test]
fn submit_returns_to_a_step_still_wrong_with_its_errors_shown() {
    let mut play = played(resumed_at_the_end);
    play.expect(group("Your email")).unwrap();
    play.expect_text("invalid, answered · 2 of 2").unwrap();
    play.click(action("Submit")).unwrap();
    play.expect_action("on_submit", 0).unwrap();
    play.expect(group("Your name")).unwrap();
    play.expect_focused(input("Name")).unwrap();
    play.expect_described(input("Name"), "Fill in this field.")
        .unwrap();
    play.expect_action("on_change", 1).unwrap();
}

fn taken_on_sending(ctx: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let name = Asked::new("Your name", "Name", ctx.signal("name", String::from("ada")));
    let email = Asked::new(
        "Your email",
        "Email",
        ctx.signal("email", String::from("ada@example.com")),
    );
    let error = name.error;
    let progress = signal(StepsProgress::default());
    let steps = steps(
        StepsProps::props()
            .label("Sign up")
            .value(ctx.signal("at", 1usize))
            .track_progress(progress)
            .on_submit(move || error.set(Some(String::from("That name is taken"))))
            .children(Children::new(move || {
                [step(name.step()), step(email.step())]
                    .into_iter()
                    .collect()
            }))
            .build(),
    )?;
    Ok(steps)
}

#[test]
fn an_error_found_once_sent_returns_to_its_step() {
    let mut play = played(taken_on_sending);
    play.click(action("Submit")).unwrap();
    play.expect(group("Your name")).unwrap();
    play.expect_focused(input("Name")).unwrap();
    play.expect_invalid(input("Name"), true).unwrap();
    play.expect_described(input("Name"), "That name is taken")
        .unwrap();
}

fn an_optional_middle(ctx: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let mut notes = Asked::new("Notes", "Notes", ctx.signal("notes", String::new()));
    notes.required = true;
    sign_up(
        ctx,
        Setup::default(),
        Children::new(move || {
            [
                step(acting("One")),
                step(
                    StepProps::props()
                        .title(notes.title)
                        .optional(true)
                        .children(notes.content())
                        .build(),
                ),
                step(acting("Three")),
            ]
            .into_iter()
            .collect()
        }),
    )
}

#[test]
fn skip_leaves_an_optional_step_unanswered_and_unchecked() {
    let mut play = played(an_optional_middle);
    play.expect_absent(action("Skip")).unwrap();
    play.click(action("Next")).unwrap();
    play.expect_text("answered, answered, not reached · 2 of 3")
        .unwrap();
    play.click(action("Skip")).unwrap();
    play.expect_focused(group("Three")).unwrap();
    play.expect_text("answered, skipped, answered · 3 of 3")
        .unwrap();
    play.click(action("Submit")).unwrap();
    play.expect_action("on_submit", 1).unwrap();
}

fn with_a_team_step(ctx: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let team = ctx.signal("team", false);
    sign_up(
        ctx,
        Setup::default(),
        Children::new(move || {
            [
                step(
                    StepProps::props()
                        .title("Plan")
                        .children(Children::one(move || {
                            button(
                                ButtonProps::props()
                                    .label("Team plan")
                                    .selected(team)
                                    .build(),
                            )
                        }))
                        .build(),
                ),
                step(
                    StepProps::props()
                        .title("Team")
                        .applies(team)
                        .children(Children::one(|| {
                            button(ButtonProps::props().label("Invite").build())
                        }))
                        .build(),
                ),
                step(acting("Done")),
            ]
            .into_iter()
            .collect()
        }),
    )
}

#[test]
fn a_step_that_does_not_apply_is_left_out_of_the_order_and_the_count() {
    let mut play = played(with_a_team_step);
    play.expect_text("answered, left out, not reached · 1 of 2")
        .unwrap();
    play.expect(by_role(Role::ProgressBar).named("Step 1 of 2"))
        .unwrap();
    play.click(action("Next")).unwrap();
    play.expect_focused(group("Done")).unwrap();
    play.click(action("Previous")).unwrap();
    play.click(action("Team plan")).unwrap();
    play.expect(by_role(Role::ProgressBar).named("Step 1 of 3"))
        .unwrap();
    play.click(action("Next")).unwrap();
    play.expect_focused(group("Team")).unwrap();
}

fn held_until_answered(ctx: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let name = Asked::new("Your name", "Name", ctx.signal("name", String::new()));
    let value = name.value;
    sign_up(
        ctx,
        Setup {
            next_disabled: Some(Reactive::of(move || value.get().is_empty())),
            ..Setup::default()
        },
        Children::new(move || {
            [step(name.step()), step(acting("Done"))]
                .into_iter()
                .collect()
        }),
    )
}

#[test]
fn next_held_by_the_caller_takes_no_press_and_no_enter() {
    let mut play = played(held_until_answered);
    play.expect_disabled(action("Next"), true).unwrap();
    play.click(input("Name")).unwrap();
    play.press(Key::Named(NamedKey::Enter)).unwrap();
    play.expect(group("Your name")).unwrap();
    play.type_text(input("Name"), "Ada").unwrap();
    play.expect_disabled(action("Next"), false).unwrap();
    play.press(Key::Named(NamedKey::Enter)).unwrap();
    play.expect_focused(group("Done")).unwrap();
}

fn held_from_outside(ctx: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let at = ctx.signal("at", 0usize);
    let steps = sign_up(
        ctx,
        Setup {
            value: Some(at),
            ..Setup::default()
        },
        Children::new(|| {
            [
                step(acting("One")),
                step(acting("Two")),
                step(acting("Three")),
            ]
            .into_iter()
            .collect()
        }),
    )?;
    let jump = button(
        ButtonProps::props()
            .label("Go to the last")
            .on_press(move |_| at.set(2))
            .build(),
    )?;
    let column = telar::Container::new(LayoutStyle::new().flex_column(), vec![jump, steps])?;
    Ok(telar::box_item(column))
}

#[test]
fn the_step_in_view_follows_the_value_the_caller_holds() {
    let mut play = played(held_from_outside);
    play.click(action("Go to the last")).unwrap();
    play.expect(group("Three")).unwrap();
    play.expect(by_role(Role::ProgressBar).named("Step 3 of 3"))
        .unwrap();
    play.expect_action("on_change", 0).unwrap();
    play.expect_text("answered, answered, answered · 3 of 3")
        .unwrap();
    play.click(action("Previous")).unwrap();
    play.expect_focused(group("Two")).unwrap();
    play.expect_action("on_change", 1).unwrap();
}

fn resumed_with_saved_answers(ctx: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let name = Asked::new("Your name", "Name", ctx.signal("name", String::from("Ada")));
    let saved = name.value;
    let actions = ctx.actions();
    sign_up(
        ctx,
        Setup {
            value: Some(ctx.signal("at", 1usize)),
            on_reset: Some(telar::Handler::from(move || {
                saved.set(String::from("Ada"));
                actions.log("on_reset", Vec::new());
            })),
            ..Setup::default()
        },
        Children::new(move || {
            [
                step(acting("Start")),
                step(name.step()),
                step(acting("Done")),
            ]
            .into_iter()
            .collect()
        }),
    )
}

#[test]
fn reset_returns_to_where_the_steps_opened_with_the_answers_put_back() {
    let mut play = played(resumed_with_saved_answers);
    play.expect_text("answered, answered, not reached · 2 of 3")
        .unwrap();
    play.click(action("Next")).unwrap();
    play.click(action("Previous")).unwrap();
    play.type_text(input("Name"), " Lovelace").unwrap();
    play.expect_value(input("Name"), "Ada Lovelace").unwrap();
    play.click(action("Reset")).unwrap();
    play.expect_action("on_reset", 1).unwrap();
    play.expect_focused(group("Your name")).unwrap();
    play.expect_value(input("Name"), "Ada").unwrap();
    play.expect_text("answered, answered, not reached · 2 of 3")
        .unwrap();
}

#[test]
fn its_words_are_the_locale_s() {
    fresh_layout_runtime();
    let entry = PreviewEntry::new("test--steps--words", "steps", "words", an_optional_middle)
        .locale(const { &telar::locale_tag!("es") });
    let mut play = Play::mount(&entry).unwrap();
    play.expect(by_role(Role::ProgressBar).named("Paso 1 de 3"))
        .unwrap();
    play.click(action("Siguiente")).unwrap();
    play.expect(action("Anterior")).unwrap();
    play.expect(action("Omitir")).unwrap();
}
