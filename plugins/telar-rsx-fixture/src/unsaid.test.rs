use telar::testing::{Scoped, mount, reset_runtime};
use telar::{ComponentList, Role, RwSignal, reset_layout_runtime, signal};

use super::{UnsaidProps, unsaid};

fn name_of(tree: &ComponentList, role: Role) -> String {
    telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.role == role)
        .map(|node| node.name)
        .unwrap_or_else(|| panic!("a {role:?} is told to a reader"))
}

fn mounted(said: RwSignal<Option<String>>, held: RwSignal<String>) -> Scoped<ComponentList> {
    let props = UnsaidProps::props().said(said).held(held).build();
    mount(|| unsaid(props).expect("the component builds"), 400, 400)
}

#[test]
fn a_control_is_named_while_its_key_holds_words_and_by_what_it_shows_while_it_is_none() {
    reset_runtime();
    reset_layout_runtime();
    let (said, held) = (signal(None), signal(String::new()));
    let tree = mounted(said, held);
    assert_eq!(name_of(&tree, Role::Button), "Send");
    assert_eq!(name_of(&tree, Role::ListBox), "");

    said.set(Some("Send it".to_string()));
    assert_eq!(name_of(&tree, Role::Button), "Send it");
    assert_eq!(name_of(&tree, Role::ListBox), "Send it");

    said.set(None);
    assert_eq!(name_of(&tree, Role::Button), "Send");
}
