use super::*;

#[test]
fn a_description_and_an_error_are_said_in_the_order_they_are_drawn() {
    let said = |description: Option<&str>, error: Option<&str>| {
        said_together([description.map(String::from), error.map(String::from)])
    };
    assert_eq!(said(None, None), None);
    assert_eq!(
        said(Some("Snaps to the grid."), None).as_deref(),
        Some("Snaps to the grid.")
    );
    assert_eq!(said(None, Some("Required.")).as_deref(), Some("Required."));
    assert_eq!(
        said(Some("Snaps to the grid."), Some("Required.")).as_deref(),
        Some("Snaps to the grid. Required.")
    );
}

#[test]
fn the_texts_start_where_the_control_says_its_label_does_until_it_is_cleaned_up() {
    crate::test_support::fresh_layout_runtime();
    let field = FieldContext::new(
        Reactive::default(),
        Reactive::default(),
        Reactive::default(),
        signal(None),
    );
    assert_eq!(field.label_start(), 0.0);
    let inset = signal(24.0);
    let control = {
        let scope = telar::owner_scope();
        field.label_starts_at(move || inset.get());
        scope.id()
    };
    assert_eq!(field.label_start(), 24.0);
    inset.set(28.0);
    assert_eq!(field.label_start(), 28.0);
    telar::dispose_owner(control);
    assert_eq!(field.label_start(), 0.0);
}

#[test]
fn outside_a_form_holding_nothing_is_no_error_and_the_control_s_limits_come_first() {
    crate::test_support::fresh_layout_runtime();
    let (long, error) = (signal(false), signal(Vec::<String>::new()));
    let field = FieldContext::new(
        Reactive::constant(None),
        Reactive::of(move || error.get()),
        Reactive::constant(true),
        signal(None),
    );
    field.missing_when(MissingValue::Text, || true);
    field.rejects(move || {
        long.get()
            .then(|| String::from("Use at most 40 characters."))
    });
    assert!(field.errors().is_empty());
    error.set(vec![String::from("Use a name no other preset has.")]);
    long.set(true);
    assert_eq!(
        field.errors(),
        [
            "Use at most 40 characters.",
            "Use a name no other preset has."
        ]
    );
}

#[test]
fn outside_a_form_errors_make_the_control_invalid_at_once_and_are_said_after_the_description() {
    crate::test_support::fresh_layout_runtime();
    let error = signal(Vec::<String>::new());
    let field = FieldContext::new(
        Reactive::constant(Some(String::from("Exports every layer."))),
        Reactive::of(move || error.get()),
        Reactive::constant(true),
        signal(None),
    );
    assert!(!field.invalid());
    assert!(field.required());
    assert_eq!(field.description().as_deref(), Some("Exports every layer."));
    error.set(vec![
        String::from("Accept the license first."),
        String::from("Pick a folder to export to."),
    ]);
    assert!(field.invalid());
    assert_eq!(
        field.description().as_deref(),
        Some("Exports every layer. Accept the license first. Pick a folder to export to.")
    );
    error.set(Vec::new());
    assert!(!field.invalid());
}
