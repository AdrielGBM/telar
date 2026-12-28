use super::*;
use KeyboardConvention::{Mac, Pc};

/// Each surface keeps the convention of the platform showing it, so a window and a terminal beside it on one thread each read their own.
#[test]
fn each_surface_keeps_the_convention_it_was_given() {
    let terminal = KeyboardConventionContext::new();
    terminal.with_entered(|| set_keyboard_convention(Pc));
    set_keyboard_convention(Mac);
    assert_eq!(keyboard_convention(), Mac);
    assert_eq!(terminal.with_entered(keyboard_convention), Pc);
    let fresh = KeyboardConventionContext::new();
    assert_eq!(
        fresh.with_entered(keyboard_convention),
        KeyboardConvention::native()
    );
}
