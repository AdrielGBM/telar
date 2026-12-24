use super::*;
use std::num::NonZeroU32;

#[test]
fn a_role_reads_back_as_the_name_it_was_written_with() {
    for name in [
        "banner",
        "navigation",
        "main",
        "complementary",
        "contentinfo",
        "article",
        "section",
        "form",
        "search",
        "list",
        "listitem",
        "dialog",
        "alertdialog",
        "button",
        "checkbox",
        "radiogroup",
        "radio",
        "switch",
        "tablist",
        "tab",
        "tabpanel",
        "menu",
        "menuitem",
        "menuitemcheckbox",
        "menuitemradio",
        "listbox",
        "option",
        "slider",
        "spinbutton",
        "combobox",
        "progressbar",
        "tree",
        "treeitem",
        "grid",
        "row",
        "gridcell",
        "columnheader",
        "toolbar",
        "menubar",
        "separator",
        "status",
        "log",
        "alert",
        "label",
        "group",
        "namedgroup",
        "splitter",
    ] {
        let role = Role::parse(name).unwrap_or_else(|| panic!("`{name}` should parse"));
        assert_eq!(role.as_str(), name, "`{name}` should round-trip");
    }
}

#[test]
fn the_words_an_author_reaches_for_first_point_at_the_role_they_mean() {
    assert_eq!(Role::parse("nav"), Some(Role::Navigation));
    assert_eq!(Role::parse("sidebar"), Some(Role::Complementary));
    assert_eq!(Role::parse("header"), Some(Role::Banner));
    assert_eq!(Role::parse("footer"), Some(Role::ContentInfo));
    assert_eq!(Role::parse("h2"), Some(Role::Heading(HeadingLevel::Two)));
}

#[test]
fn a_name_nothing_answers_to_is_not_guessed_at() {
    assert_eq!(Role::parse("aricle"), None);
    assert_eq!(Role::parse(""), None);
}

#[test]
fn a_region_is_not_a_control_and_neither_is_a_plain_box() {
    assert!(
        Role::Navigation.is_region(),
        "a navigation landmark is a region"
    );
    assert!(
        !Role::Navigation.is_control(),
        "and a region is not something you operate"
    );
    assert!(Role::Slider.is_control(), "a slider is a control");
    assert!(!Role::Slider.is_region(), "and a control is not a landmark");
    assert!(
        !Role::Group.is_region(),
        "a plain group is neither a region"
    );
    assert!(!Role::Group.is_control(), "nor a control");
}

#[test]
fn a_dialog_that_asks_for_an_answer_is_a_dialog_no_one_operates() {
    for role in [Role::Dialog, Role::AlertDialog] {
        assert!(role.is_dialog(), "{role:?}");
        assert!(!role.is_control(), "{role:?}");
    }
    assert!(!Role::Alert.is_dialog(), "an alert is a live region");
    assert!(!Role::Group.is_dialog());
}

#[test]
fn the_role_says_what_its_on_off_state_is() {
    for role in [
        Role::CheckBox,
        Role::Radio,
        Role::Switch,
        Role::MenuItemCheckBox,
        Role::MenuItemRadio,
    ] {
        assert_eq!(role.toggle_kind(), Some(ToggleKind::Checked), "{role:?}");
    }
    assert_eq!(
        Role::Button.toggle_kind(),
        Some(ToggleKind::Pressed),
        "a button with a state is a toggle button, pressed rather than checked"
    );
    assert_eq!(Role::Tab.toggle_kind(), Some(ToggleKind::Selected));
    assert_eq!(
        Role::TreeItem.toggle_kind(),
        Some(ToggleKind::Selected),
        "a tree row's on/off state is being the chosen one; whether it is open is a state of its own"
    );
    assert_eq!(
        Role::Option.toggle_kind(),
        Some(ToggleKind::Selected),
        "an option is the chosen one of its list box or not"
    );
    assert_eq!(Role::Disclosure.toggle_kind(), Some(ToggleKind::Expanded));
    for role in [
        Role::Link(Link::default()),
        Role::Slider,
        Role::Navigation,
        Role::Group,
        Role::MenuItem,
        Role::ListBox,
    ] {
        assert_eq!(role.toggle_kind(), None, "{role:?} has no on/off state");
    }
}

#[test]
fn a_chosen_row_carries_a_check_apart_from_its_selection() {
    assert!(Role::TreeItem.checks_apart());
    assert!(Role::Option.checks_apart());
    for role in [Role::CheckBox, Role::Switch, Role::MenuItemCheckBox] {
        assert!(!role.checks_apart(), "{role:?} is checked by its own state");
    }
    for role in [Role::Button, Role::Tab, Role::Disclosure, Role::Group] {
        assert!(!role.checks_apart(), "{role:?} takes no check");
    }
    let row = Semantics {
        toggled: Some(Toggle::On),
        checked: Some(Toggle::Mixed),
        ..Semantics::of(Role::TreeItem)
    };
    assert_ne!(
        row,
        Semantics {
            checked: Some(Toggle::On),
            ..row.clone()
        },
        "ticking a row is a change a target has to act on"
    );
    assert_eq!(
        Semantics::default().checked,
        None,
        "a box says nothing about a check until it carries one"
    );
}

#[test]
fn a_box_is_a_group_until_it_says_otherwise() {
    assert_eq!(Semantics::default().role, Role::Group);
    assert_eq!(Semantics::of(Role::Main).role, Role::Main);
    assert!(
        Semantics::group().label.is_none(),
        "a group says nothing about itself until labeled"
    );
}

#[test]
fn an_annotation_names_a_box_over_what_the_widget_derived() {
    let derived = Semantics::drawing();
    assert!(derived.label.is_none(), "a picture has no name of its own");
    let annotation = Annotation {
        role_description: None,
        label: Some("Company logo".into()),
        role: None,
        lang: Some(crate::locale_tag!("es")),
        direction: None,
        direction_from_text: false,
        hidden: false,
        decorative: false,
        anchor: Some("logo".into()),
        modal: None,
        forced_colors: Default::default(),
        utterance: None,
    };
    let said = derived.annotated(&annotation);
    assert_eq!(said.role, Role::Drawing, "the role is still the widget's");
    assert_eq!(said.label.as_deref(), Some("Company logo"));
    assert_eq!(said.lang, Some(crate::locale_tag!("es")));
    assert_eq!(said.anchor.as_deref(), Some("logo"));
    assert!(!said.hidden);
}

#[test]
fn an_empty_annotation_changes_nothing_and_hiding_is_only_ever_added() {
    let derived = Semantics::of(Role::Button)
        .with_label("Close")
        .hidden_from_readers();
    assert!(Annotation::default().is_empty());
    assert_eq!(derived.clone().annotated(&Annotation::default()), derived);
    assert!(
        derived.annotated(&Annotation::default()).hidden,
        "an annotation that does not hide cannot unhide what the widget hid"
    );
}

#[test]
fn decoration_is_hidden_until_it_is_named() {
    let decoration = Annotation {
        decorative: true,
        ..Annotation::default()
    };
    assert!(!decoration.is_empty());
    assert!(Semantics::drawing().annotated(&decoration).hidden);

    let named = Annotation {
        label: Some("Home".into()),
        ..decoration
    };
    let said = Semantics::drawing().annotated(&named);
    assert!(!said.hidden);
    assert_eq!(said.label.as_deref(), Some("Home"));
}

#[test]
fn a_language_is_an_annotation_even_without_a_name() {
    let annotation = Annotation {
        lang: Some(crate::locale_tag!("ja")),
        ..Annotation::default()
    };
    assert!(!annotation.is_empty());
    let said = Semantics::group().annotated(&annotation);
    assert_eq!(said.lang, Some(crate::locale_tag!("ja")));
    assert!(said.label.is_none());
}

/// A direction said of a box is said to a reader on its own, as a language is.
#[test]
fn a_direction_is_an_annotation_a_reader_is_told() {
    let annotation = Annotation {
        direction: Some(crate::Direction::Ltr),
        ..Annotation::default()
    };
    assert!(!annotation.is_empty());
    let said = Semantics::group().annotated(&annotation);
    assert_eq!(said.direction, Some(crate::Direction::Ltr));
}

#[test]
fn a_link_is_current_as_its_destination_says_and_only_with_somewhere_to_go() {
    let link = Semantics::of(Role::Link(Link::to(Destination::anchor("web"))));
    assert_eq!(link.current_kind(), None, "not marked");
    assert_eq!(
        Semantics {
            current: true,
            ..link
        }
        .current_kind(),
        Some(CurrentKind::Location)
    );
    assert_eq!(
        Semantics {
            current: true,
            ..Semantics::of(Role::Link(Link::default()))
        }
        .current_kind(),
        None,
        "a disabled link goes nowhere, so it is the current one of nothing"
    );
}

#[test]
fn a_control_or_a_row_marked_current_is_plainly_the_current_one_of_its_set() {
    let button = Semantics::of(Role::Button);
    assert_eq!(button.current_kind(), None, "not marked");
    for role in [
        Role::Button,
        Role::Option,
        Role::Row,
        Role::TreeRow,
        Role::ListItem,
    ] {
        let marked = Semantics {
            current: true,
            ..Semantics::of(role.clone())
        };
        assert_eq!(marked.current_kind(), Some(CurrentKind::Item), "{role:?}");
    }
}

#[test]
fn a_box_that_is_no_link_control_or_row_is_the_current_one_of_nothing() {
    for role in [
        Role::Group,
        Role::NamedGroup,
        Role::Section,
        Role::Grid,
        Role::RowGroup,
    ] {
        assert!(!role.takes_current(), "{role:?}");
        let marked = Semantics {
            current: true,
            ..Semantics::of(role.clone())
        };
        assert_eq!(marked.current_kind(), None, "{role:?}");
    }
}

#[test]
fn a_group_of_a_grid_s_rows_is_a_rowgroup() {
    assert_eq!(Role::parse("rowgroup"), Some(Role::RowGroup));
    assert_eq!(Role::RowGroup.as_str(), "rowgroup");
    assert_eq!(Role::RowGroup.positioning(), None);
    assert_eq!(Role::RowGroup.toggle_kind(), None);
    assert!(!Role::RowGroup.is_control());
}

#[test]
fn only_a_link_carries_a_destination() {
    let link = Role::Link(Link::to(Destination::anchor("web")));
    assert_eq!(
        link.link().and_then(|link| link.destination.clone()),
        Some(Destination::anchor("web"))
    );
    for role in [Role::Button, Role::Group, Role::Navigation, Role::Tab] {
        assert_eq!(role.link(), None, "{role:?}");
    }
}

#[test]
fn a_link_is_the_same_role_wherever_it_goes() {
    let to_web = Role::Link(Link::to(Destination::anchor("web")));
    assert!(to_web.is_same_role(&Role::Link(Link::default())));
    assert!(!to_web.is_same_role(&Role::Button));
    assert!(
        !Role::Heading(HeadingLevel::One).is_same_role(&Role::Heading(HeadingLevel::Two)),
        "a heading's level is part of what it is"
    );
}

#[test]
fn a_tree_row_carries_its_openness_and_its_place_beside_its_selection() {
    let row = Semantics {
        toggled: Some(Toggle::On),
        expanded: Some(false),
        position: Some(SetPosition {
            level: NonZeroU32::new(2).unwrap(),
            position: NonZeroU32::new(3).unwrap(),
            size: NonZeroU32::new(7).unwrap(),
        }),
        ..Semantics::of(Role::TreeItem)
    };
    assert_ne!(
        row,
        Semantics {
            expanded: Some(true),
            ..row.clone()
        },
        "opening a row is a change a target has to act on"
    );
    assert_eq!(
        Semantics::default().expanded,
        None,
        "a box says nothing about being open until it can be"
    );
    assert_eq!(Semantics::default().position, None);
}

#[test]
fn a_reading_is_compared_by_its_numbers() {
    let reading =
        |now: f64| NumericValue::new(0.0..=10.0, now).expect("a reading within its range");
    let with = |now: f64| Semantics {
        value: Some(Value::from(reading(now))),
        orientation: Some(Axis::Vertical),
        ..Semantics::of(Role::Splitter)
    };
    assert_eq!(with(4.0), with(4.0));
    assert_ne!(with(4.0), with(5.0));
    assert_ne!(with(4.0), Semantics::of(Role::Splitter));
    assert_eq!(Axis::Vertical.as_str(), "vertical");
    assert_eq!(Axis::Horizontal.as_str(), "horizontal");
}

#[test]
fn the_box_a_cursor_rests_on_is_part_of_what_a_container_says() {
    let on = |row: Option<u64>| Semantics {
        active_descendant: row.map(ElementId),
        ..Semantics::of(Role::Tree)
    };
    assert_eq!(Semantics::default().active_descendant, None);
    assert_ne!(
        on(Some(4)),
        on(Some(5)),
        "a cursor moving to another row is a change a target has to act on"
    );
    assert_ne!(on(Some(4)), on(None));
    assert_eq!(
        on(Some(4))
            .annotated(&Annotation {
                label: Some("Files".into()),
                ..Annotation::default()
            })
            .active_descendant,
        Some(ElementId(4)),
        "naming the container keeps where its cursor is"
    );
}

#[test]
fn what_a_control_opens_is_part_of_what_it_says_and_reads_as_the_aria_word() {
    let opening = |popup: Option<HasPopup>| Semantics {
        has_popup: popup,
        ..Semantics::of(Role::Button)
    };
    assert_eq!(
        Semantics::default().has_popup,
        None,
        "a box opens nothing until it says it does"
    );
    assert_ne!(opening(Some(HasPopup::Menu)), opening(None));
    assert_ne!(
        opening(Some(HasPopup::Menu)),
        opening(Some(HasPopup::ListBox))
    );
    assert_eq!(HasPopup::Menu.as_str(), "menu");
    assert_eq!(HasPopup::ListBox.as_str(), "listbox");
    assert_eq!(HasPopup::Dialog.as_str(), "dialog");
}

#[test]
fn the_shortcut_of_a_control_is_part_of_what_it_says() {
    let bound = |keys: Option<&str>| Semantics {
        keyboard_shortcut: keys.map(Into::into),
        ..Semantics::of(Role::MenuItem)
    };
    assert_eq!(
        Semantics::default().keyboard_shortcut,
        None,
        "a box has no shortcut until it says it does"
    );
    assert_ne!(bound(Some("Control+Z")), bound(None));
    assert_ne!(bound(Some("Control+Z")), bound(Some("Meta+Z")));
}

#[test]
fn a_grid_s_rows_and_cells_are_chosen_and_its_headers_say_the_sort() {
    assert_eq!(Role::Row.toggle_kind(), Some(ToggleKind::Selected));
    assert_eq!(Role::GridCell.toggle_kind(), Some(ToggleKind::Selected));
    assert_eq!(Role::Grid.toggle_kind(), None);
    assert_eq!(Role::ColumnHeader.toggle_kind(), None);
    assert_eq!(Role::parse("grid"), Some(Role::Grid));
    assert_eq!(Role::parse("gridcell"), Some(Role::GridCell));
    assert_eq!(Role::parse("treegrid"), Some(Role::TreeGrid));
    assert_eq!(Role::TreeRow.toggle_kind(), Some(ToggleKind::Selected));
    assert_eq!(Role::TreeRow.as_str(), "row");
    let header = |sort: Option<SortDirection>| Semantics {
        sort,
        ..Semantics::of(Role::ColumnHeader)
    };
    assert_eq!(Semantics::default().sort, None);
    assert_ne!(header(Some(SortDirection::Ascending)), header(None));
    assert_ne!(
        header(Some(SortDirection::Ascending)),
        header(Some(SortDirection::Descending))
    );
    assert_eq!(SortDirection::Ascending.as_str(), "ascending");
    assert_eq!(SortDirection::Descending.as_str(), "descending");
    assert_eq!(
        SortDirection::Ascending.reversed(),
        SortDirection::Descending
    );
}

#[test]
fn a_box_lets_several_of_its_items_be_chosen_only_when_it_says_so() {
    assert!(!Semantics::default().multiselectable);
    let list = Semantics {
        multiselectable: true,
        ..Semantics::of(Role::ListBox)
    };
    assert_ne!(list, Semantics::of(Role::ListBox));
}

#[test]
fn an_item_says_only_the_numbers_its_role_takes() {
    assert_eq!(Role::TreeItem.positioning(), Some(Positioning::Nested));
    assert_eq!(Role::ListItem.positioning(), Some(Positioning::Nested));
    assert_eq!(Role::TreeRow.positioning(), Some(Positioning::Nested));
    for role in [
        Role::Option,
        Role::MenuItem,
        Role::MenuItemCheckBox,
        Role::MenuItemRadio,
        Role::Radio,
        Role::Tab,
    ] {
        assert_eq!(role.positioning(), Some(Positioning::InSet), "{role:?}");
    }
    assert_eq!(Role::Row.positioning(), Some(Positioning::GridRow));
    for role in [
        Role::Heading(HeadingLevel::Two),
        Role::Button,
        Role::Grid,
        Role::TreeGrid,
        Role::GridCell,
    ] {
        assert_eq!(role.positioning(), None, "{role:?}");
    }
}

#[test]
fn a_modal_layer_is_said_by_an_annotation_and_is_part_of_what_the_box_is() {
    let layer = Annotation {
        modal: Some(Modal {
            layer: ElementId(3),
            opened_from: Some(ElementId(7)),
        }),
        ..Annotation::default()
    };
    assert!(!layer.is_empty());
    let said = Semantics::group().annotated(&layer);
    assert_eq!(said.modal, layer.modal);
    assert_ne!(said, Semantics::group());
    assert_eq!(
        said.clone().annotated(&Annotation::default()).modal,
        said.modal,
        "an annotation that says nothing of it leaves it"
    );
}

#[test]
fn only_the_roles_that_describe_a_box_can_be_said_from_outside_it() {
    for role in [
        Role::Group,
        Role::Banner,
        Role::Navigation,
        Role::Main,
        Role::Complementary,
        Role::ContentInfo,
        Role::Article,
        Role::Section,
        Role::Form,
        Role::Search,
        Role::Heading(HeadingLevel::Two),
        Role::ListItem,
        Role::Status,
        Role::Log,
        Role::Alert,
    ] {
        assert!(role.is_annotatable(), "{role:?}");
    }
    for role in [
        Role::Button,
        Role::Link(Link::default()),
        Role::Switch,
        Role::Option,
        Role::List,
        Role::Grid,
        Role::TreeGrid,
        Role::TreeRow,
        Role::Row,
        Role::Menu,
        Role::TabList,
        Role::TabPanel,
        Role::Toolbar,
        Role::Dialog,
        Role::ScrollArea,
        Role::Drawing,
        Role::Label,
        Role::ProgressBar,
    ] {
        assert!(!role.is_annotatable(), "{role:?}");
    }
}

#[test]
fn a_said_role_replaces_only_a_group_or_a_region() {
    let navigation = Some(Role::Navigation);
    assert_eq!(Role::Group.annotated(navigation.clone()), Role::Navigation);
    assert_eq!(
        Role::Section.annotated(navigation.clone()),
        Role::Navigation
    );
    assert_eq!(
        Role::Group.annotated(Some(Role::Heading(HeadingLevel::Three))),
        Role::Heading(HeadingLevel::Three)
    );
    for made in [
        Role::Button,
        Role::Heading(HeadingLevel::One),
        Role::List,
        Role::ScrollArea,
        Role::Drawing,
    ] {
        assert_eq!(made.clone().annotated(navigation.clone()), made, "{made:?}");
    }
    assert_eq!(
        Role::Group.annotated(Some(Role::Button)),
        Role::Group,
        "a role a person operates is never laid over a box from outside"
    );
    assert_eq!(Role::Main.annotated(None), Role::Main);
}

#[test]
fn a_box_the_keyboard_reaches_keeps_the_role_it_was_made_with() {
    let said = Annotation {
        role: Some(Role::Navigation),
        ..Annotation::default()
    };
    assert!(!said.is_empty());
    assert_eq!(Semantics::group().annotated(&said).role, Role::Navigation);
    let reached = Semantics::group().focusable(Focusable::default());
    assert_eq!(reached.annotated(&said).role, Role::Group);
    assert_eq!(
        Semantics::of(Role::Button).annotated(&said).role,
        Role::Button
    );
}

#[test]
fn a_live_region_says_how_urgently_it_is_announced_through_its_role() {
    assert_eq!(Role::Status.live(), Some(Live::Polite));
    assert_eq!(Role::Log.live(), Some(Live::Polite));
    assert_eq!(Role::Alert.live(), Some(Live::Assertive));
    assert_eq!(Role::Button.live(), None);
    assert_eq!(Role::Label.live(), None);
    assert_eq!(Live::Polite.as_str(), "polite");
    assert_eq!(Live::Assertive.as_str(), "assertive");
}

#[test]
fn a_flag_is_an_on_or_off_toggle_and_mixed_is_a_state_of_its_own() {
    assert_eq!(Toggle::from(true), Toggle::On);
    assert_eq!(Toggle::from(false), Toggle::Off);
    let checkbox =
        |state: Toggle| Semantics::of(Role::CheckBox).in_state(false, Some(state), false);
    assert_ne!(checkbox(Toggle::Mixed), checkbox(Toggle::On));
    assert_ne!(checkbox(Toggle::Mixed), checkbox(Toggle::Off));
}

#[test]
fn a_value_is_a_number_with_or_without_words_or_text() {
    let reading = NumericValue::new(1.0..=3.0, 2.0).expect("a reading within its range");
    let bare = Value::from(reading);
    assert_eq!(bare.reading(), Some(reading));
    assert_eq!(bare.text(), None);
    let worded = Value::Number {
        reading,
        text: Some(Arc::from("Medium")),
    };
    assert_eq!(worded.reading(), Some(reading));
    assert_eq!(worded.text(), Some("Medium"));
    let text = Value::Text(Arc::from("hello@example.com"));
    assert_eq!(text.reading(), None);
    assert_eq!(text.text(), Some("hello@example.com"));
}

#[test]
fn a_field_says_its_description_and_validity_apart_from_its_name() {
    let field = Semantics {
        description: Some(Arc::from("At least 8 characters")),
        invalid: true,
        required: true,
        readonly: false,
        busy: false,
        ..Semantics::of(Role::TextInput).with_label("Password")
    };
    assert_eq!(field.label.as_deref(), Some("Password"));
    assert_ne!(
        field,
        Semantics {
            invalid: false,
            ..field.clone()
        },
        "becoming valid is a change a target has to act on"
    );
    let plain = Semantics::of(Role::TextInput);
    assert_eq!(plain.description, None);
    assert!(!plain.invalid && !plain.required && !plain.readonly);
}

#[test]
fn a_table_is_read_rather_than_operated_and_its_cells_are_never_chosen() {
    assert_eq!(Role::parse("table"), Some(Role::Table));
    assert_eq!(Role::parse("cell"), Some(Role::Cell));
    assert_eq!(Role::Table.toggle_kind(), None);
    assert_eq!(Role::Cell.toggle_kind(), None);
    assert!(Role::Table.consumed_keys() == ConsumedKeys::EMPTY);
    assert!(Role::Cell.consumed_keys() == ConsumedKeys::EMPTY);
}

/// A saying is taken by a live region, where a reader is told of it, and by no other box, where it would mean nothing.
#[test]
fn an_annotations_utterance_is_taken_by_a_live_region_alone() {
    let annotation = Annotation {
        label: Some("Position 4 of 4".into()),
        utterance: Some(Utterance::FIRST.next()),
        ..Annotation::default()
    };
    let live = |role: Role| Semantics {
        role,
        ..Semantics::default()
    };

    for role in [Role::Status, Role::Log, Role::Alert] {
        assert_eq!(
            live(role).annotated(&annotation).utterance,
            annotation.utterance
        );
    }
    assert_eq!(live(Role::Group).annotated(&annotation).utterance, None);
}

/// Each saying is one apart from the one before it, even past the last a count holds.
#[test]
fn every_saying_differs_from_the_one_before_it() {
    let last = Utterance::from_count(u32::MAX);
    assert_ne!(last.next(), last);
    assert_ne!(Utterance::FIRST.next(), Utterance::FIRST);
}
