use telar::focus::{self, Exposed};
use telar::testing::{Scoped, reset_runtime, scoped, texts};
use telar::{ComponentList, HasPopup, Role, reset_layout_runtime, signal};

use super::{PickersProps, pickers};

fn exposed(role: Role) -> Exposed {
    focus::exposed()
        .into_iter()
        .find(|exposed| exposed.role == role)
        .unwrap_or_else(|| panic!("a {role:?} is exposed"))
}

fn mounted(several: bool) -> Scoped<ComponentList> {
    reset_runtime();
    reset_layout_runtime();
    let (cursor, open) = (signal(0), signal(true));
    scoped(|| {
        ComponentList::new(
            pickers(
                PickersProps::props()
                    .fruit(vec!["Apple".to_string(), "Fig".to_string()])
                    .cursor(cursor)
                    .open(open)
                    .several(several)
                    .readonly(several)
                    .build(),
            )
            .expect("the component builds"),
        )
    })
}

#[test]
fn a_control_says_what_its_keys_were_handed() {
    let tree = mounted(true);
    assert!(texts(&tree).contains(&"Apple".to_string()));
    let trigger = exposed(Role::Button);
    assert_eq!(trigger.has_popup, Some(HasPopup::ListBox));
    assert_eq!(trigger.expanded, Some(true));
    assert!(exposed(Role::Slider).readonly);
    assert!(exposed(Role::ListBox).multiselectable);
}

#[test]
fn a_control_says_nothing_for_a_key_handed_none_or_a_condition_that_does_not_hold() {
    let _tree = mounted(false);
    assert_eq!(exposed(Role::Button).has_popup, None);
    assert!(!exposed(Role::Slider).readonly);
    assert!(!exposed(Role::ListBox).multiselectable);
}
