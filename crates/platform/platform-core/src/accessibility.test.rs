use crate::HeadingLevel;
use geometry_core::Rect;
use std::num::NonZeroU32;

use super::*;

/// A platform that names a node by one integer gets the control back as the same id, whichever surface holds it, and a nested surface's control never takes the id of the window's own control with the same focus id.
#[test]
fn an_access_id_round_trips_through_the_integer_a_platform_names_it_by() {
    let own = AccessId::own(FocusId(3));
    let nested = AccessId {
        surface: Some(SurfaceKey(NonZeroU64::new(7).unwrap())),
        id: FocusId(3),
    };
    for id in [own, nested] {
        assert_eq!(AccessId::from_bits(id.to_bits()), id);
        assert_eq!(id.to_bits() >> 63, 0, "the top bit is left to the platform");
    }
    assert_ne!(own.to_bits(), nested.to_bits());
}

fn node(role: Role, name: &str) -> AccessNode {
    AccessNode {
        role_description: None,
        id: None,
        origin: crate::AccessOrigin {
            surface: None,
            element: None,
            part: crate::AccessPart::Words,
            nth: 0,
        },
        parent: None,
        role,
        name: name.to_string(),
        rect: Rect::default(),
        focused: false,
        enabled: true,
        toggled: None,
        value: None,
        description: None,
        invalid: false,
        required: false,
        readonly: false,
        busy: false,
        lang: None,
        direction: None,
        orientation: None,
        expanded: None,
        checked: None,
        position: None,
        active_descendant: None,
        controls: None,
        has_popup: None,
        keyboard_shortcut: None,
        sort: None,
        multiselectable: false,
        current: None,
        modal: false,
        selection: None,
        line_starts: Vec::new(),
        supports: Default::default(),
        utterance: None,
        silent: false,
    }
}

/// Text reads as itself; anything else says what it is after its name, and a state it carries after that.
#[test]
fn a_transcript_reads_each_node_as_a_line() {
    let mut agree = node(Role::CheckBox, "I agree");
    agree.toggled = Some(Toggled::Off);
    let mut send = node(Role::Button, "Send");
    send.enabled = false;
    let nodes = [
        node(Role::Label, "Terms"),
        node(Role::Drawing, "Company logo"),
        agree,
        send,
    ];
    assert_eq!(
        transcript(&nodes),
        "Terms\nCompany logo, image\nI agree, checkbox, not checked\nSend, button, unavailable"
    );
}

#[test]
fn nothing_to_read_is_an_empty_transcript() {
    assert_eq!(transcript(&[]), "");
}

/// A reading with no ring to look at has to say where the keyboard is, or a terminal reader following it cannot tell which line Enter would press.
#[test]
fn the_focused_node_says_so_last() {
    let mut save = node(Role::Button, "Save");
    save.focused = true;
    assert_eq!(
        transcript(&[node(Role::Button, "Cancel"), save]),
        "Cancel, button\nSave, button, focused"
    );
}

/// A switch is checked, a toggle button pressed, a tab selected and a disclosure expanded: one flag, said the way its role says it.
#[test]
fn a_state_is_read_in_the_words_of_its_role() {
    let toggled = |role: Role, name: &str, on: bool| {
        let mut node = node(role, name);
        node.toggled = Some(Toggled::from(on));
        node
    };
    let nodes = [
        toggled(Role::Switch, "Reduce motion", true),
        toggled(Role::Button, "Bold", true),
        toggled(Role::Button, "Italic", false),
        toggled(Role::Tab, "General", true),
        toggled(Role::Tab, "Advanced", false),
        toggled(Role::Disclosure, "Details", false),
        toggled(Role::Slider, "Volume", true),
        toggled(Role::MenuItemCheckBox, "Word wrap", true),
        toggled(Role::MenuItemRadio, "Compact", false),
    ];
    assert_eq!(
        transcript(&nodes),
        "Reduce motion, switch, checked\nBold, button, pressed\nItalic, button, not pressed\nGeneral, tab, selected\nAdvanced, tab\nDetails, button, collapsed\nVolume, slider\nWord wrap, menuitemcheckbox, checked\nCompact, menuitemradio, not checked"
    );
}

/// A tree row says whether it is the chosen one and, apart from that, whether it is open; a leaf says neither.
#[test]
fn a_tree_row_is_read_as_selected_and_open_or_shut() {
    let row = |name: &str, selected: bool, expanded: Option<bool>| {
        let mut node = node(Role::TreeItem, name);
        node.toggled = Some(Toggled::from(selected));
        node.expanded = expanded;
        node
    };
    let nodes = [
        row("Inputs", false, Some(true)),
        row("Button", true, Some(false)),
        row("Primary", false, None),
    ];
    assert_eq!(
        transcript(&nodes),
        "Inputs, treeitem, expanded\nButton, treeitem, selected, collapsed\nPrimary, treeitem"
    );
}

/// A tree row with a check says whether it is ticked apart from whether it is the chosen one, so a selected row that is partly ticked is said as both.
#[test]
fn a_tree_row_is_read_as_checked_beside_selected() {
    let row = |name: &str, selected: bool, checked: Toggled| AccessNode {
        toggled: Some(Toggled::from(selected)),
        checked: Some(checked),
        ..node(Role::TreeItem, name)
    };
    let nodes = [
        row("src", true, Toggled::Mixed),
        row("main.rs", false, Toggled::On),
        row("lib.rs", false, Toggled::Off),
    ];
    assert_eq!(
        transcript(&nodes),
        "src, treeitem, selected, partially checked\nmain.rs, treeitem, checked\nlib.rs, treeitem, not checked"
    );
}

/// A check is said only where a role takes one apart from its own state: a checkbox says its own, once.
#[test]
fn a_check_is_not_said_on_a_role_that_takes_none_apart() {
    let checkbox = AccessNode {
        toggled: Some(Toggled::On),
        checked: Some(Toggled::Off),
        ..node(Role::CheckBox, "Remember me")
    };
    let tab = AccessNode {
        checked: Some(Toggled::On),
        ..node(Role::Tab, "General")
    };
    assert_eq!(
        transcript(&[checkbox, tab]),
        "Remember me, checkbox, checked\nGeneral, tab"
    );
}

/// A control that opens something says what before whether it is open, as a reader warns of a menu before Enter drops it.
#[test]
fn a_control_that_opens_something_says_what() {
    let opening = |role: Role, name: &str, popup: HasPopup, open: bool| {
        let mut node = node(role, name);
        node.has_popup = Some(popup);
        node.expanded = Some(open);
        node
    };
    let nodes = [
        opening(Role::Button, "File", HasPopup::Menu, false),
        opening(Role::ComboBox, "Size", HasPopup::ListBox, true),
    ];
    assert_eq!(
        transcript(&nodes),
        "File, button, has menu, collapsed\nSize, combobox, has listbox, expanded"
    );
}

/// The link to where the reader is says so after its role, before whether it is focused, whatever it is the current one of.
#[test]
fn a_current_link_says_so() {
    let link = |name: &str, destination: crate::Destination, current: bool| AccessNode {
        current: current.then(|| destination.current_kind()),
        ..node(Role::Link(Link::to(destination)), name)
    };
    let mut page = link("Home", crate::Location::root().into(), true);
    page.focused = true;
    let nodes = [
        page,
        link("Desktop", crate::Destination::page_anchor("desktop"), true),
        link(
            "Simulation",
            crate::Destination::page_anchor("simulation"),
            false,
        ),
        link(
            "EN",
            crate::Destination::Locale(semantics_core::locale_tag!("en")),
            true,
        ),
    ];
    assert_eq!(
        transcript(&nodes),
        "Home, link, current, focused\nDesktop, link, current\nSimulation, link\nEN, link, current"
    );
}

/// A tree keeps focus while its cursor walks the rows, and a reader says the row the cursor is on rather than the tree around it.
#[test]
fn focus_is_read_on_the_row_a_focused_tree_s_cursor_rests_on() {
    let own = |id: u64| Some(crate::AccessId::own(crate::FocusId(id)));
    let row = |id: u64, name: &str| {
        let mut node = node(Role::TreeItem, name);
        node.id = own(id);
        node
    };
    let mut tree = node(Role::Tree, "Files");
    tree.id = own(1);
    tree.focused = true;
    tree.active_descendant = own(3);
    let nodes = [tree.clone(), row(2, "src"), row(3, "docs")];
    assert_eq!(
        transcript(&nodes),
        "Files, tree\nsrc, treeitem\ndocs, treeitem, focused"
    );

    tree.active_descendant = own(9);
    assert_eq!(
        transcript(&[tree, row(2, "src")]),
        "Files, tree, focused\nsrc, treeitem",
        "a cursor on a row that is not built leaves focus on the tree"
    );
}

/// A control with a key that runs its command says so after its role and what it opens.
#[test]
fn a_control_with_a_shortcut_says_it() {
    let mut undo = node(Role::MenuItem, "Undo");
    undo.keyboard_shortcut = Some("Control+Z".to_string());
    assert_eq!(
        transcript(&[undo, node(Role::MenuItem, "Close")]),
        "Undo, menuitem, shortcut Control+Z\nClose, menuitem"
    );
}

/// A list that lets several of its options be chosen says so after its role, and its options say which are chosen.
#[test]
fn a_list_of_several_choices_says_so() {
    let mut list = node(Role::ListBox, "Recipients");
    list.multiselectable = true;
    let mut ada = node(Role::Option, "Ada");
    ada.toggled = Some(Toggled::On);
    let mut alan = node(Role::Option, "Alan");
    alan.toggled = Some(Toggled::Off);
    assert_eq!(
        transcript(&[list, ada, alan, node(Role::ListBox, "Sender")]),
        "Recipients, listbox, multiselectable\nAda, option, selected\nAlan, option\nSender, listbox"
    );
}

/// An item that says where it sits is read with the numbers its role takes, and a row with no name of its own, such as a grid's header row, reads as its role and its place.
#[test]
fn an_item_says_where_it_sits() {
    let place = |position, size| {
        Some(SetPosition {
            level: NonZeroU32::new(2).unwrap(),
            position: NonZeroU32::new(position).unwrap(),
            size: NonZeroU32::new(size),
        })
    };
    let mut header = node(Role::Row, "");
    header.position = place(1, 501);
    let mut src = node(Role::TreeItem, "src");
    src.position = place(3, 4);
    let mut ada = node(Role::Option, "Ada");
    ada.position = place(1, 2);
    let mut save = node(Role::Button, "Save");
    save.position = place(1, 1);
    assert_eq!(
        transcript(&[header, src, ada, save]),
        "row, 1 of 501\nsrc, treeitem, level 2, 3 of 4\nAda, option, 1 of 2\nSave, button"
    );
}

#[test]
fn an_item_of_a_set_nobody_counted_says_only_which_it_is() {
    let mut row = node(Role::Row, "notes.txt");
    row.position = Some(SetPosition {
        level: NonZeroU32::MIN,
        position: NonZeroU32::new(42).unwrap(),
        size: None,
    });
    assert_eq!(transcript(&[row]), "notes.txt, row, 42");
}

/// A node is written under the node it sits in, two spaces further in for every level, so a flat reading keeps the nesting a reader steps through.
#[test]
fn a_transcript_indents_each_node_under_the_one_it_sits_in() {
    let inside = |parent: usize, node: AccessNode| AccessNode {
        parent: Some(parent),
        ..node
    };
    let nodes = [
        node(Role::Dialog, "Confirm"),
        inside(0, node(Role::Label, "Delete it?")),
        inside(0, node(Role::List, "")),
        inside(2, node(Role::ListItem, "notes.txt")),
        inside(0, node(Role::Button, "OK")),
        node(Role::Label, "After"),
    ];
    assert_eq!(
        transcript(&nodes),
        "Confirm, dialog\n  Delete it?\n  list\n    notes.txt, listitem\n  OK, button\nAfter"
    );
    assert_eq!(depths(&nodes), [0, 1, 1, 2, 1, 0]);
    assert_eq!(children_of(&nodes, Some(0)).collect::<Vec<_>>(), [1, 2, 4]);
    assert_eq!(children_of(&nodes, None).collect::<Vec<_>>(), [0, 5]);
}

/// A heading says how deep it is, as a reader announces "heading, level 2".
#[test]
fn a_heading_is_read_with_its_level() {
    assert_eq!(
        transcript(&[
            node(Role::Heading(HeadingLevel::One), "Settings"),
            node(Role::Heading(HeadingLevel::Three), "Privacy")
        ]),
        "Settings, heading, level 1\nPrivacy, heading, level 3"
    );
}

#[test]
fn every_heading_is_read_at_the_level_it_counts() {
    for level in HeadingLevel::ALL {
        assert_eq!(
            transcript(&[node(Role::Heading(level), "Title")]),
            format!("Title, heading, level {}", level.get())
        );
    }
}

/// A mixed checkbox and a mixed toggle button say so; a selection cannot be partial, so a mixed one is said as not selected.
#[test]
fn a_mixed_state_is_read_as_partial_where_its_role_can_be() {
    let mixed = |role: Role, name: &str| {
        let mut node = node(role, name);
        node.toggled = Some(Toggled::Mixed);
        node
    };
    assert_eq!(
        transcript(&[
            mixed(Role::CheckBox, "Select all"),
            mixed(Role::Button, "Bold"),
            mixed(Role::Tab, "General"),
        ]),
        "Select all, checkbox, partially checked\nBold, button, partially pressed\nGeneral, tab"
    );
}

/// A value is read after the role: a number's own words where it has them, the bare number otherwise, and a field's text as it is.
#[test]
fn a_value_is_read_after_the_role() {
    let valued = |role: Role, name: &str, value: Value| {
        let mut node = node(role, name);
        node.value = Some(value);
        node
    };
    let reading = NumericValue::new(1.0..=3.0, 2.0).expect("a reading within its range");
    assert_eq!(
        transcript(&[
            valued(Role::Slider, "Volume", Value::from(reading)),
            valued(
                Role::Slider,
                "Quality",
                Value::Number {
                    reading,
                    text: Some("Medium".into()),
                },
            ),
            valued(
                Role::TextInput,
                "Email",
                Value::Text("ada@example.com".into())
            ),
        ]),
        "Volume, slider, 2\nQuality, slider, Medium\nEmail, textbox, ada@example.com"
    );
}

/// An empty field says nothing after its role rather than an empty word.
#[test]
fn an_empty_field_reads_no_value() {
    let mut empty = node(Role::TextInput, "Search");
    empty.value = Some(Value::Text("".into()));
    assert_eq!(transcript(&[empty]), "Search, textbox");
}

/// A field says it must be filled in, that what it holds is wrong, or that it cannot be changed, and then what it describes itself as.
#[test]
fn a_field_is_read_with_its_validity_and_its_description() {
    let mut email = node(Role::TextInput, "Email");
    email.required = true;
    email.invalid = true;
    email.description = Some("Enter an address with an @".to_string());
    let mut id = node(Role::TextInput, "Account id");
    id.readonly = true;
    assert_eq!(
        transcript(&[email, id]),
        "Email, textbox, required, invalid, Enter an address with an @\nAccount id, textbox, read only"
    );
}

/// A control at work on its last press says so after its role, so a person who pressed it knows why another press does nothing.
#[test]
fn a_busy_control_is_read_as_busy() {
    let mut export = node(Role::Button, "Export");
    export.busy = true;
    assert_eq!(transcript(&[export]), "Export, button, busy");
}

/// A set of controls under one name is read as a group, with whether it is invalid and what describes it, and its controls inside it.
#[test]
fn a_field_group_is_read_as_a_group_around_its_controls() {
    let mut group = node(Role::NamedGroup, "Export");
    group.invalid = true;
    group.description = Some(String::from("Required. Choose at least one"));
    let mut logo = node(Role::CheckBox, "Logo");
    logo.parent = Some(0);
    logo.toggled = Some(Toggled::Off);
    assert_eq!(
        transcript(&[group, logo]),
        "Export, group, invalid, Required. Choose at least one\n  Logo, checkbox, not checked"
    );
}

/// A rule is read as a separator.
#[test]
fn a_rule_is_read_as_a_separator() {
    assert_eq!(transcript(&[node(Role::Separator, "")]), "separator");
}

#[test]
fn a_node_is_expanded_however_its_role_carries_it() {
    let disclosure = AccessNode {
        toggled: Some(Toggled::On),
        ..node(Role::Disclosure, "Fill")
    };
    let row = AccessNode {
        expanded: Some(false),
        ..node(Role::TreeItem, "Frame 1")
    };
    let switch = AccessNode {
        toggled: Some(Toggled::On),
        ..node(Role::Switch, "Snapping")
    };
    assert_eq!(disclosure.is_expanded(), Some(true));
    assert_eq!(row.is_expanded(), Some(false));
    assert_eq!(switch.is_expanded(), None, "a switch is on, not expanded");
}

#[test]
fn a_node_is_checked_however_its_role_carries_it() {
    let checkbox = AccessNode {
        toggled: Some(Toggled::Mixed),
        ..node(Role::CheckBox, "Select all")
    };
    let row = AccessNode {
        toggled: Some(Toggled::On),
        checked: Some(Toggled::Off),
        ..node(Role::TreeItem, "Frame 1")
    };
    let pressed = AccessNode {
        toggled: Some(Toggled::On),
        ..node(Role::Button, "Bold")
    };
    let tab = AccessNode {
        checked: Some(Toggled::On),
        ..node(Role::Tab, "General")
    };
    assert_eq!(checkbox.is_checked(), Some(Toggled::Mixed));
    assert_eq!(
        row.is_checked(),
        Some(Toggled::Off),
        "a selected row is checked apart from being selected"
    );
    assert_eq!(
        pressed.is_checked(),
        None,
        "a toggle button is pressed, not checked"
    );
    assert_eq!(tab.is_checked(), None, "a tab takes no check");
}
