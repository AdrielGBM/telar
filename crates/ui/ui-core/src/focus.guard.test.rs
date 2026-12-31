use layout_core::{AvailableSpace, LayoutStyle};
use reactive_core::{RwSignal, signal};

use super::*;
use crate::context::{compute_layout, reset_layout_runtime, set_display};
use crate::test_support::hearing_warnings;
use crate::{LayoutItem, StyledContainer};

fn control(off: RwSignal<bool>) -> (StyledContainer, FocusId) {
    clear();
    let control = StyledContainer::new(
        LayoutStyle::new().width(50.0).height(20.0),
        |_| renderer_core::RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_focus(|_| {})
    .inert(move || off.get());
    compute_layout(
        control.layout_node(),
        AvailableSpace::Definite(50.0),
        AvailableSpace::Definite(20.0),
    )
    .unwrap();
    focus_next();
    let id = current().expect("the control takes the keyboard");
    (control, id)
}

#[test]
fn making_the_focused_control_inert_drops_the_keyboard_without_a_warning() {
    hearing_warnings(
        module_path!(),
        "making_the_focused_control_inert_drops_the_keyboard_without_a_warning",
        |warnings| {
            reset_layout_runtime();
            let off = signal(false);
            let (_control, id) = control(off);

            let said = warnings.during(|| off.set(true));

            assert_eq!(current(), None);
            assert_eq!(said, Vec::<String>::new());

            off.set(false);
            request(id);
            assert_eq!(current(), Some(id), "the guard still watches");
            off.set(true);
            assert_eq!(current(), None);
        },
    );
}

#[test]
fn hiding_the_focused_control_drops_the_keyboard_without_a_warning() {
    hearing_warnings(
        module_path!(),
        "hiding_the_focused_control_drops_the_keyboard_without_a_warning",
        |warnings| {
            reset_layout_runtime();
            let (control, _) = control(signal(false));
            let node = control.layout_node();

            let said = warnings.during(|| {
                set_display(node, false);
                compute_layout(
                    node,
                    AvailableSpace::Definite(50.0),
                    AvailableSpace::Definite(20.0),
                )
                .unwrap();
            });

            assert_eq!(current(), None);
            assert_eq!(said, Vec::<String>::new());
        },
    );
}

#[test]
fn dropping_the_focused_control_drops_the_keyboard_without_a_warning() {
    hearing_warnings(
        module_path!(),
        "dropping_the_focused_control_drops_the_keyboard_without_a_warning",
        |warnings| {
            reset_layout_runtime();
            let (control, _) = control(signal(false));

            let said = warnings.during(|| drop(control));

            assert_eq!(current(), None);
            assert_eq!(said, Vec::<String>::new());
        },
    );
}
