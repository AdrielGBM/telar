use super::*;
use crate::{reset_runtime, signal};

#[test]
fn a_derived_value_follows_its_source() {
    reset_runtime();
    let source = signal(2i32);
    let doubled = derive(source, |n| n * 2);
    assert_eq!(doubled.get(), 4, "seeded from the source, not a default");
    source.set(5);
    assert_eq!(doubled.get(), 10);
}

#[test]
fn a_pair_recomputes_when_either_half_moves() {
    reset_runtime();
    let level = signal(10i32);
    let charging = signal(false);
    let label = derive_pair(
        level.read_only(),
        charging.read_only(),
        |level, charging| format!("{level}{}", if charging { "+" } else { "" }),
    );
    assert_eq!(label.get(), "10");
    charging.set(true);
    assert_eq!(label.get(), "10+");
    level.set(11);
    assert_eq!(label.get(), "11+");
}

/// The regression this exists for: deriving through a signal written by an effect seeded correctly and then went dead once the call that made it returned.
#[test]
fn a_derivation_outlives_the_call_that_made_it() {
    reset_runtime();
    let source = signal(1i32);
    let derived = derive(source, |n| n * 10);
    let read: Box<dyn Fn() -> i32> = Box::new(move || derived.get());
    source.set(7);
    assert_eq!(read(), 70, "whatever holds the derivation keeps it alive");
}

/// A constant is a source too, so widening a widget's parameter does not cost every caller a signal.
#[test]
fn a_plain_value_reads_as_itself() {
    assert_eq!(Source::read(&0.5f32), 0.5);
    assert!(Source::read(&true), "a plain value reads as itself");
}

/// A derivation is a source, which is what lets one feed a widget that used to insist on a signal.
#[test]
fn a_derivation_is_itself_a_source() {
    reset_runtime();
    let source = signal(3i32);
    let once = derive(source, |n| n + 1);
    let twice = derive(once, |n| n * 2);
    assert_eq!(twice.get(), 8);
    source.set(4);
    assert_eq!(twice.get(), 10);
}

#[derive(Clone, Default, PartialEq)]
struct Settings {
    grid: bool,
    contrast: Option<bool>,
}

/// A field bound out of a signal reads as the field does now and writes into the signal, so whatever reads the signal runs again.
#[test]
fn a_bound_field_reads_the_field_and_writes_the_source() {
    reset_runtime();
    let settings = signal(Settings::default());
    let grid = settings.bind(|s| s.grid, |s, on| s.grid = on);
    assert!(!grid.get());
    settings.update(|s| s.grid = true);
    assert!(grid.get(), "the read follows the field");
    grid.set(false);
    assert!(!settings.get().grid, "the write lands in the source");
}

/// Something that read a binding runs again when the source moves, from the binding or from anywhere else.
#[test]
fn what_reads_a_binding_runs_again_when_its_source_moves() {
    reset_runtime();
    let settings = signal(Settings::default());
    let grid = settings.bind(|s| s.grid, |s, on| s.grid = on);
    let seen = derive(grid.clone(), |on| on);
    assert!(!seen.get());
    grid.set(true);
    assert!(seen.get(), "a write through the binding");
    settings.update(|s| s.grid = false);
    assert!(!seen.get(), "a write to the source");
}

/// A binding may map: an `Option<bool>` that is on only as `Some(true)` reads and writes as a plain flag.
#[test]
fn a_binding_may_map_the_part_it_binds() {
    reset_runtime();
    let settings = signal(Settings::default());
    let contrast = settings.bind(
        |s| s.contrast == Some(true),
        |s, on| s.contrast = on.then_some(true),
    );
    contrast.set(true);
    assert_eq!(settings.get().contrast, Some(true));
    contrast.set(false);
    assert_eq!(settings.get().contrast, None);
    assert!(!contrast.get());
}

/// A signal is a binding of the whole of itself.
#[test]
fn a_signal_binds_as_itself() {
    reset_runtime();
    let on = signal(false);
    let bound = Binding::from(on);
    bound.set(true);
    assert!(on.get());
    assert!(bound.peek());
}

#[test]
fn a_list_holds_a_value_while_its_binding_is_on() {
    reset_runtime();
    let layers = signal(vec!["frame"]);
    let (frame, logo) = (layers.holds("frame"), layers.holds("logo"));
    assert!(frame.get());
    assert!(!logo.get());
    logo.set(true);
    logo.set(true);
    assert_eq!(
        layers.get(),
        vec!["frame", "logo"],
        "added once, at the end"
    );
    frame.set(false);
    assert_eq!(layers.get(), vec!["logo"]);
    assert!(!frame.get());
}

#[test]
fn a_value_is_one_of_its_choices_until_another_is_chosen() {
    reset_runtime();
    let theme = signal("system");
    let (system, dark) = (theme.is("system"), theme.is("dark"));
    assert!(system.get());
    assert!(!dark.get());
    dark.set(true);
    assert_eq!(theme.get(), "dark");
    assert!(!system.get(), "choosing one turns the other off");
    dark.set(false);
    assert_eq!(
        theme.get(),
        "dark",
        "turning the chosen one off leaves it chosen"
    );
}
