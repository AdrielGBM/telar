use telar::focus::Role;
use telar::preview::{Play, PreviewContext, PreviewEntry, Query, by_role};
use telar::{Children, LayoutError, LayoutItem, Reactive, RwSignal, signal};

use crate::test_support::fresh_layout_runtime;
use crate::{
    ButtonProps, DateInputProps, FieldGroupProps, FieldProps, FormProps, TextInputProps, button,
    date_input, field, field_group, form, text_input,
};

const TAKEN: &str = "That name is taken.";
const FILL_IN: &str = "Fill in this field.";

fn played(build: fn(&PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError>) -> Play {
    fresh_layout_runtime();
    let entry = PreviewEntry::new("test--form--behavior", "form", "behavior", build)
        .locale(const { &telar::locale_tag!("en") });
    Play::mount(&entry).unwrap_or_else(|error| panic!("the form mounts: {error}"))
}

fn name() -> Query {
    by_role(Role::TextInput).named("Name")
}

fn submit() -> Query {
    by_role(Role::Button).named("Submit")
}

fn said_by(error: RwSignal<Option<&'static str>>) -> Reactive<Vec<String>> {
    Reactive::of(move || error.get().map(String::from).into_iter().collect())
}

/// A required field asking for a name held in `value`, which says `error` while it holds one.
fn asking(value: RwSignal<String>, error: RwSignal<Option<&'static str>>) -> FieldProps {
    FieldProps::props()
        .required(true)
        .error(said_by(error))
        .children(Children::one(move || {
            text_input(TextInputProps::props().label("Name").value(value).build())
        }))
        .build()
}

/// A form holding `content` over the button that submits it.
fn sent_with(
    on_submit: impl Fn() + 'static,
    content: impl Fn() -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    form(
        FormProps::props()
            .label("Rename")
            .on_submit(on_submit)
            .children(Children::new(move || {
                [
                    content(),
                    button(ButtonProps::props().label("Submit").submit(true).build()),
                ]
                .into_iter()
                .collect()
            }))
            .build(),
    )
}

fn refused_at_once(_: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let (value, error) = (signal(String::from("Ada")), signal(None));
    sent_with(
        move || error.set(Some(TAKEN)),
        move || field(asking(value, error)),
    )
}

#[test]
fn an_error_the_handler_hands_a_field_shows_at_once() {
    let mut play = played(refused_at_once);
    play.expect_no_text(TAKEN).unwrap();
    play.click(submit()).unwrap();
    play.expect_text(TAKEN).unwrap();
    play.expect_invalid(name(), true).unwrap();
    play.expect_described(name(), TAKEN).unwrap();
}

fn refused_later(_: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let (value, error) = (signal(String::from("Ada")), signal(None));
    sent_with(
        move || {
            telar::spawn_task(|| (), move |()| error.set(Some(TAKEN)));
        },
        move || field(asking(value, error)),
    )
}

#[test]
fn an_error_that_comes_back_after_the_handler_shows_as_it_arrives() {
    let mut play = played(refused_later);
    play.click(submit()).unwrap();
    play.expect_invalid(name(), false).unwrap();
    play.finish_tasks().unwrap();
    play.expect_described(name(), TAKEN).unwrap();
}

#[test]
fn an_answer_that_comes_after_the_field_was_edited_waits_for_the_person_to_leave_it() {
    let mut play = played(refused_later);
    play.click(submit()).unwrap();
    play.type_text(name(), "h").unwrap();
    play.finish_tasks().unwrap();
    play.expect_invalid(name(), false).unwrap();
    play.tab().unwrap();
    play.expect_invalid(name(), true).unwrap();
}

fn emptied_once_sent(_: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let (value, error) = (signal(String::from("Ada")), signal(None));
    sent_with(
        move || value.set(String::new()),
        move || field(asking(value, error)),
    )
}

#[test]
fn a_required_field_the_handler_empties_starts_over_in_silence() {
    let mut play = played(emptied_once_sent);
    play.click(submit()).unwrap();
    play.expect_no_text(FILL_IN).unwrap();
    play.expect_invalid(name(), false).unwrap();
    play.click(submit()).unwrap();
    play.expect_described(name(), FILL_IN).unwrap();
}

fn an_optional_date(_: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    sent_with(
        || {},
        || {
            field(
                FieldProps::props()
                    .children(Children::one(|| {
                        date_input(DateInputProps::props().label("Due").build())
                    }))
                    .build(),
            )
        },
    )
}

#[test]
fn a_date_begun_after_a_submission_is_not_told_unfinished_while_it_is_typed() {
    let mut play = played(an_optional_date);
    play.click(submit()).unwrap();
    let month = by_role(Role::SpinButton).named("Month");
    play.type_text(month.clone(), "1").unwrap();
    play.expect_invalid(month, false).unwrap();
}

fn a_group_refused(ctx: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let (value, error) = (signal(String::from("Ada")), signal(None));
    let empties = ctx.signal("empties", false);
    sent_with(
        move || {
            if empties.get() {
                value.set(String::new());
            }
            error.set(Some(TAKEN));
        },
        move || {
            field_group(
                FieldGroupProps::props()
                    .label("Person")
                    .error(said_by(error))
                    .children(Children::one(move || {
                        text_input(TextInputProps::props().label("Name").value(value).build())
                    }))
                    .build(),
            )
        },
    )
}

#[test]
fn an_error_handed_to_a_group_shows_unless_one_of_its_controls_changed() {
    let person = by_role(Role::NamedGroup).named("Person");
    let mut play = played(a_group_refused);
    play.click(submit()).unwrap();
    play.expect_invalid(person.clone(), true).unwrap();

    let mut play = played(a_group_refused);
    play.ctx().signal("empties", false).set(true);
    play.click(submit()).unwrap();
    play.expect_invalid(person, false).unwrap();
}

/// A form holding `content` that counts in its preview's `sent` each time it is sent.
fn counted(
    ctx: &PreviewContext,
    content: impl Fn() -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let sent = ctx.signal("sent", 0u32);
    sent_with(move || sent.update(|sent| *sent += 1), content)
}

fn sent(play: &Play) -> u32 {
    play.ctx().signal("sent", 0u32).peek()
}

fn a_field_that_may_be_disabled(ctx: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let disabled = ctx.signal("disabled", true);
    counted(ctx, move || {
        field(
            FieldProps::props()
                .required(true)
                .children(Children::one(move || {
                    text_input(
                        TextInputProps::props()
                            .label("Name")
                            .disabled(disabled)
                            .build(),
                    )
                }))
                .build(),
        )
    })
}

#[test]
fn a_disabled_required_field_neither_shows_an_error_nor_holds_the_form_until_it_is_enabled() {
    let mut play = played(a_field_that_may_be_disabled);
    play.click(submit()).unwrap();
    assert_eq!(sent(&play), 1);
    play.expect_no_text(FILL_IN).unwrap();

    play.ctx().signal("disabled", true).set(false);
    play.click(submit()).unwrap();
    assert_eq!(sent(&play), 1);
    play.expect_described(name(), FILL_IN).unwrap();

    play.ctx().signal("disabled", true).set(true);
    play.expect_no_text(FILL_IN).unwrap();
}

fn a_disabled_group_refused(ctx: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let disabled = ctx.signal("disabled", true);
    counted(ctx, move || {
        field_group(
            FieldGroupProps::props()
                .label("Person")
                .disabled(disabled)
                .error(TAKEN)
                .children(Children::one(|| {
                    text_input(TextInputProps::props().label("Name").build())
                }))
                .build(),
        )
    })
}

#[test]
fn a_disabled_group_s_own_error_neither_shows_nor_holds_the_form_until_it_is_enabled() {
    let mut play = played(a_disabled_group_refused);
    play.click(submit()).unwrap();
    assert_eq!(sent(&play), 1);
    play.expect_no_text(TAKEN).unwrap();

    play.ctx().signal("disabled", true).set(false);
    play.click(submit()).unwrap();
    assert_eq!(sent(&play), 1);
    play.expect_text(TAKEN).unwrap();
}
