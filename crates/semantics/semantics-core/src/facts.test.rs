use super::*;

/// Every role a box can be made with, by the name it is written with.
fn roles() -> Vec<Role> {
    [
        "group",
        "banner",
        "navigation",
        "main",
        "complementary",
        "contentinfo",
        "article",
        "section",
        "form",
        "search",
        "namedgroup",
        "h2",
        "list",
        "listitem",
        "scrollarea",
        "drawing",
        "dialog",
        "alertdialog",
        "button",
        "link",
        "checkbox",
        "radiogroup",
        "radio",
        "switch",
        "tablist",
        "tab",
        "tabpanel",
        "menu",
        "menubar",
        "menuitem",
        "menuitemcheckbox",
        "menuitemradio",
        "listbox",
        "option",
        "slider",
        "spinbutton",
        "textbox",
        "multilinetextbox",
        "combobox",
        "disclosure",
        "progressbar",
        "meter",
        "tree",
        "treeitem",
        "treegrid",
        "grid",
        "table",
        "row",
        "rowgroup",
        "gridcell",
        "cell",
        "columnheader",
        "toolbar",
        "splitter",
        "status",
        "log",
        "alert",
        "separator",
        "label",
        "keyboardinput",
    ]
    .into_iter()
    .map(|name| Role::parse(name).unwrap_or_else(|| panic!("`{name}` is a role")))
    .chain([Role::EditableComboBox, Role::TreeRow])
    .collect()
}

#[test]
fn a_set_is_made_of_what_stands_in_it() {
    for set in roles() {
        for item in set.is_made_of().unwrap_or_default() {
            assert!(
                item.stands_in()
                    .is_none_or(|holders| holders.contains(&set)),
                "a {set:?} is made of {item:?}, which says it stands in {:?}",
                item.stands_in()
            );
        }
    }
    for item in roles() {
        for set in item.stands_in().unwrap_or_default() {
            assert!(
                set.is_made_of().is_none_or(|items| items.contains(&item)),
                "a {item:?} stands in {set:?}, which says it is made of {:?}",
                set.is_made_of()
            );
        }
    }
}

#[test]
fn a_box_and_text_say_none_of_what_only_a_role_takes() {
    for role in [
        Role::List,
        Role::Label,
        Role::Drawing,
        Role::Main,
        Role::Status,
    ] {
        for fact in Fact::ALL {
            assert!(!role.takes(fact), "{role:?} takes {fact:?}");
        }
    }
}

#[test]
fn a_control_that_has_to_say_where_it_stands_can_say_it() {
    for role in roles() {
        match role.has_to_say() {
            Some(Needed::Checked) => assert!(role.toggle_kind().is_some(), "{role:?}"),
            Some(Needed::Popup) => assert!(role.takes(Fact::Expanded), "{role:?}"),
            Some(Needed::Reading) => assert!(role.takes(Fact::Range), "{role:?}"),
            None => {}
        }
    }
}

#[test]
fn a_screen_inside_another_has_no_main_region_banner_or_closing_one() {
    for role in roles() {
        let inside = role.clone().inside_another_screen();
        match role {
            Role::Main | Role::Banner | Role::ContentInfo => assert_eq!(inside, Role::Section),
            role => assert_eq!(inside, role),
        }
    }
}
