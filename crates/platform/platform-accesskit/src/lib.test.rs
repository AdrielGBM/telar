use geometry_core::{Rect, Size};
use platform_core::{AccessOrigin, AccessPart, FocusId, HeadingLevel, Link, SurfaceKey, Utterance};
use std::num::{NonZeroU32, NonZeroU64};

use super::*;

fn own(id: u64) -> AccessId {
    AccessId::own(FocusId(id))
}

/// A window showing `nodes` to a reader, and the tree it published.
fn shown(
    nodes: &[AccessNode],
    frame: WindowFrame,
    lang: Option<&LocaleTag>,
) -> (PublishedTree, TreeUpdate) {
    let mut tree = PublishedTree::default();
    let mut update = None;
    tree.publish(
        || (nodes.to_vec(), lang.cloned()),
        frame,
        |build| update = Some(build()),
    );
    (tree, update.expect("the reader takes the tree"))
}

fn tree_update(nodes: &[AccessNode], frame: WindowFrame, lang: Option<&LocaleTag>) -> TreeUpdate {
    shown(nodes, frame, lang).1
}

fn requested_action(
    request: &ActionRequest,
    nodes: &[AccessNode],
) -> Option<(AccessId, AccessAction)> {
    shown(nodes, window("Editor"), None)
        .0
        .requested_action(request)
}

/// The name each node of `update` is read by, as every AccessKit adapter reads it: a label's from its value, anything else's from its label.
fn names_read(update: &TreeUpdate) -> std::collections::HashMap<NodeId, String> {
    let tree = accesskit_consumer::Tree::new(update.clone(), true);
    let state = tree.state();
    update
        .nodes
        .iter()
        .filter_map(|(id, _)| {
            let node = state.node_by_tree_local_id(*id, TreeId::ROOT)?;
            let name = if node.label_comes_from_value() {
                node.value()
            } else {
                node.label()
            };
            Some((*id, name?))
        })
        .collect()
}

// A line of text is read by its words, which AccessKit's adapters take from a label's value rather than its label.
#[test]
fn a_label_is_read_by_its_words() {
    let update = tree_update(
        &[node(None, Role::Label, "Unsaved changes")],
        window("Editor"),
        None,
    );
    assert_eq!(
        names_read(&update)
            .get(&update.nodes[0].0)
            .map(String::as_str),
        Some("Unsaved changes")
    );
}

fn window(title: &str) -> WindowFrame<'_> {
    WindowFrame {
        title,
        size: Size::new(800.0, 600.0),
        scale_factor: 1.0,
    }
}

fn node(id: Option<u64>, role: Role, name: &str) -> AccessNode {
    AccessNode {
        role_description: None,
        id: id.map(own),
        origin: AccessOrigin {
            surface: None,
            element: None,
            part: AccessPart::Words,
            nth: 0,
        },
        parent: None,
        role,
        name: name.to_string(),
        rect: Rect::new(0.0, 0.0, 10.0, 10.0),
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

/// The shape a screen reader is handed: one window, every control and every piece of text under it, and each control addressable so focus and activation can come back.
#[test]
fn the_window_is_the_root_and_everything_hangs_from_it() {
    let nodes = vec![
        node(Some(7), Role::Button, "Save"),
        node(None, Role::Label, "Unsaved changes"),
    ];
    let update = tree_update(&nodes, window("Editor"), None);

    assert_eq!(update.nodes.len(), 3, "two nodes plus the window");
    let (root_id, root) = update.nodes.last().unwrap();
    assert_eq!(*root_id, ROOT);
    assert_eq!(root.role(), AkRole::Window);
    assert_eq!(root.children().len(), 2);
    assert_eq!(update.nodes[0].1.role(), AkRole::Button);
    assert_eq!(update.nodes[1].1.role(), AkRole::Label);
}

/// A control keeps its identity across frames, so a reader is not told the button appeared anew every time anything else on screen moved.
#[test]
fn a_control_keeps_the_same_node_id_between_updates() {
    let first = tree_update(
        &[node(Some(7), Role::Button, "Save")],
        window("Editor"),
        None,
    );
    let with_extra = tree_update(
        &[
            node(None, Role::Label, "Heading"),
            node(Some(7), Role::Button, "Save"),
        ],
        window("Editor"),
        None,
    );
    let button = |u: &TreeUpdate| {
        u.nodes
            .iter()
            .find(|(_, n)| n.role() == AkRole::Button)
            .unwrap()
            .0
    };
    assert_eq!(button(&first), button(&with_extra));
}

/// The focused control is what the reader is told about first, and the window stands in when nothing is.
#[test]
fn focus_points_at_the_focused_control_or_at_the_window() {
    assert_eq!(tree_update(&[], window("Editor"), None).focus, ROOT);

    let mut focused = node(Some(7), Role::Button, "Save");
    focused.focused = true;
    let update = tree_update(&[focused], window("Editor"), None);
    assert_ne!(update.focus, ROOT);
    assert_eq!(update.focus, update.nodes[0].0);
}

/// A request coming back names a node; only a control has a focus id behind it, and one that has gone from the tree since the reader last looked names nothing.
#[test]
fn a_request_maps_back_to_the_control_that_claimed_it() {
    let nodes = vec![node(Some(7), Role::Button, "Save")];
    let update = tree_update(&nodes, window("Editor"), None);
    let target = update.nodes[0].0;

    let request = ActionRequest {
        action: Action::Click,
        target_tree: TreeId::ROOT,
        target_node: target,
        data: None,
    };
    assert_eq!(
        requested_action(&request, &nodes),
        Some((own(7), AccessAction::Activate))
    );

    let stale = ActionRequest {
        action: Action::Focus,
        target_tree: TreeId::ROOT,
        target_node: NodeId(target.0 + 1),
        data: None,
    };
    assert_eq!(requested_action(&stale, &nodes), None);
    assert_eq!(
        requested_action(
            &ActionRequest {
                action: Action::Focus,
                target_tree: TreeId::ROOT,
                target_node: ROOT,
                data: None
            },
            &nodes
        ),
        None,
        "the window itself is not a control"
    );
}

/// A control of the window and one of a surface nested in it with the same focus id, read before a label: each is a node of its own, apart from the label and the window, and a request for either comes back to the id the snapshot gave it.
#[test]
fn a_nested_surfaces_control_and_the_windows_own_never_share_a_node() {
    let window_own = own(5);
    let nested = AccessId {
        surface: Some(SurfaceKey(NonZeroU64::MIN)),
        id: FocusId(5),
    };
    let nodes = vec![
        node(None, Role::Label, "Above"),
        node(Some(5), Role::Button, "Own"),
        AccessNode {
            id: Some(nested),
            ..node(None, Role::Button, "Nested")
        },
    ];
    let update = tree_update(&nodes, window("Editor"), None);
    let ids: Vec<NodeId> = update.nodes.iter().map(|(id, _)| *id).collect();
    let distinct: std::collections::HashSet<NodeId> = ids.iter().copied().collect();
    assert_eq!(
        distinct.len(),
        ids.len(),
        "every node has its own id: {ids:?}"
    );
    assert!(distinct.contains(&ROOT));

    for (index, id) in [(1, window_own), (2, nested)] {
        let request = ActionRequest {
            action: Action::Focus,
            target_tree: TreeId::ROOT,
            target_node: update.nodes[index].0,
            data: None,
        };
        assert_eq!(
            requested_action(&request, &nodes),
            Some((id, AccessAction::Focus))
        );
    }
    let label = ActionRequest {
        action: Action::Focus,
        target_tree: TreeId::ROOT,
        target_node: update.nodes[0].0,
        data: None,
    };
    assert_eq!(
        requested_action(&label, &nodes),
        None,
        "a label is no control"
    );
}

/// A quotation in another language is read in that language's voice, and a node the application said nothing about inherits the window's.
#[test]
fn a_node_in_another_language_says_which() {
    let mut quote = node(None, Role::Label, "Bonjour");
    quote.lang = Some(platform_core::locale_tag!("fr"));
    let update = tree_update(
        &[quote, node(None, Role::Label, "Hello")],
        window("Editor"),
        None,
    );
    assert_eq!(update.nodes[0].1.language(), Some("fr"));
    assert_eq!(update.nodes[1].1.language(), None);
}

/// A node the application said a reader calls by a word of its own carries it as its role description, and one that said none carries none.
#[test]
fn a_node_with_a_word_for_its_kind_says_it() {
    let mut carousel = node(None, Role::Section, "Templates");
    carousel.role_description = Some(String::from("carousel"));
    let update = tree_update(
        &[carousel, node(None, Role::Section, "Assets")],
        window("Editor"),
        None,
    );
    assert_eq!(update.nodes[0].1.role_description(), Some("carousel"));
    assert_eq!(update.nodes[1].1.role_description(), None);
}

/// A node in a box that said its own direction tells a reader which way it reads, and one that said nothing leaves it to the window.
#[test]
fn a_node_in_a_box_with_its_own_direction_says_which() {
    let mut code = node(None, Role::Label, "let x = 1;");
    code.direction = Some(Direction::Ltr);
    let update = tree_update(
        &[code, node(None, Role::Label, "مرحبا")],
        window("Editor"),
        None,
    );
    assert_eq!(
        update.nodes[0].1.text_direction(),
        Some(TextDirection::LeftToRight)
    );
    assert_eq!(update.nodes[1].1.text_direction(), None);
}

/// The root carries the surface's own language, and a node saying nothing about its own inherits it —
/// the nearest one wins, so a quotation still overrides it for its own subtree.
#[test]
fn the_root_language_is_the_surfaces_own_and_a_node_can_still_override_it() {
    let mut quote = node(None, Role::Label, "Bonjour");
    quote.lang = Some(platform_core::locale_tag!("fr"));
    let update = tree_update(
        &[quote, node(None, Role::Label, "Hello")],
        window("Editor"),
        Some(&platform_core::locale_tag!("es")),
    );
    let (root_id, root) = update.nodes.last().unwrap();
    assert_eq!(*root_id, ROOT);
    assert_eq!(root.language(), Some("es"));
    assert_eq!(update.nodes[0].1.language(), Some("fr"));
    assert_eq!(update.nodes[1].1.language(), None);
}

/// A named picture is an image to the reader, which is what AccessKit calls it.
#[test]
fn a_named_drawing_is_an_image() {
    let update = tree_update(
        &[node(None, Role::Drawing, "Company logo")],
        window("Editor"),
        None,
    );
    assert_eq!(update.nodes[0].1.role(), AkRole::Image);
    assert_eq!(update.nodes[0].1.label(), Some("Company logo"));
}

#[test]
fn a_link_is_announced_with_where_it_goes() {
    let link = node(
        Some(3),
        Role::Link(Link::to(
            platform_core::Destination::external("https://example.com").unwrap(),
        )),
        "Example",
    );
    let update = tree_update(&[link], window("Links"), None);
    let ak = &update.nodes[0].1;
    assert_eq!(ak.role(), AkRole::Link);
    assert_eq!(ak.url(), Some("https://example.com"));
}

/// The current page, the current location on it, or plainly the current one: AccessKit's `aria_current` carries each, and a link not marked carries none.
#[test]
fn a_current_link_says_what_it_is_the_current_one_of() {
    let published = |destination: platform_core::Destination, current: bool| {
        let marked = current.then(|| destination.current_kind());
        let link = AccessNode {
            current: marked,
            ..node(Some(3), Role::Link(Link::to(destination)), "Web")
        };
        tree_update(&[link], window("Links"), None).nodes[0]
            .1
            .aria_current()
    };
    let page = || platform_core::Location::root().segment("web").into();
    assert_eq!(published(page(), true), Some(AriaCurrent::Page));
    assert_eq!(
        published(platform_core::Destination::page_anchor("web"), true),
        Some(AriaCurrent::Location)
    );
    assert_eq!(
        published(
            platform_core::Destination::Locale(platform_core::locale_tag!("en")),
            true
        ),
        Some(AriaCurrent::True)
    );
    assert_eq!(published(page(), false), None);
}

/// One flag, carried in the property AccessKit reads for the role: a switch's and a toggle button's `toggled`, a tab's `selected`, a disclosure's `expanded`.
#[test]
fn a_state_lands_where_its_role_is_read_from() {
    let toggled = |role: Role, on: bool| AccessNode {
        toggled: Some(Toggled::from(on)),
        ..node(Some(1), role, "Control")
    };
    let published = |node: AccessNode| {
        tree_update(&[node], window("States"), None).nodes[0]
            .1
            .clone()
    };

    let switch = published(toggled(Role::Switch, true));
    assert_eq!(switch.role(), AkRole::Switch);
    assert_eq!(switch.toggled(), Some(AkToggled::True));

    let pressed = published(toggled(Role::Button, false));
    assert_eq!(pressed.role(), AkRole::Button);
    assert_eq!(
        pressed.toggled(),
        Some(AkToggled::False),
        "a button with a state is a toggle button"
    );

    let tab = published(toggled(Role::Tab, true));
    assert_eq!(tab.is_selected(), Some(true));
    assert_eq!(tab.toggled(), None, "a tab is selected, not checked");

    let disclosure = published(toggled(Role::Disclosure, false));
    assert_eq!(disclosure.is_expanded(), Some(false));
    assert_eq!(disclosure.toggled(), None);

    let ticked = published(toggled(Role::MenuItemCheckBox, true));
    assert_eq!(ticked.role(), AkRole::MenuItemCheckBox);
    assert_eq!(ticked.toggled(), Some(AkToggled::True));
    let choice = published(toggled(Role::MenuItemRadio, false));
    assert_eq!(choice.role(), AkRole::MenuItemRadio);
    assert_eq!(choice.toggled(), Some(AkToggled::False));

    let slider = published(toggled(Role::Slider, true));
    assert_eq!(
        slider.toggled(),
        None,
        "a slider has no on/off state to say"
    );
    assert_eq!(slider.is_selected(), None);
}

/// A tree row is selected and expanded at once, and says how deep it is and where among its siblings, counted from zero as AccessKit counts.
#[test]
fn a_tree_row_says_it_is_chosen_open_and_where_it_sits() {
    let row = AccessNode {
        toggled: Some(Toggled::On),
        expanded: Some(true),
        position: Some(platform_core::SetPosition {
            level: NonZeroU32::new(2).unwrap(),
            position: NonZeroU32::new(3).unwrap(),
            size: NonZeroU32::new(5),
        }),
        ..node(Some(4), Role::TreeItem, "Buttons")
    };
    let update = tree_update(&[row], window("Explorer"), None);
    let ak = &update.nodes[0].1;
    assert_eq!(ak.role(), AkRole::TreeItem);
    assert_eq!(ak.is_selected(), Some(true));
    assert_eq!(ak.is_expanded(), Some(true));
    assert_eq!(ak.level(), Some(1));
    assert_eq!(ak.position_in_set(), Some(2));

    let leaf = AccessNode {
        toggled: Some(Toggled::Off),
        ..node(Some(5), Role::TreeItem, "Primary")
    };
    let update = tree_update(&[leaf], window("Explorer"), None);
    let ak = &update.nodes[0].1;
    assert_eq!(ak.is_expanded(), None, "a leaf is neither open nor shut");
    assert_eq!(ak.is_selected(), Some(false));
}

/// A tree row with a check publishes it as its toggled state beside its selection, so a row selected and partly ticked says both; a row without one publishes no toggled state.
#[test]
fn a_tree_row_publishes_its_check_beside_its_selection() {
    let row = AccessNode {
        toggled: Some(Toggled::On),
        checked: Some(Toggled::Mixed),
        ..node(Some(4), Role::TreeItem, "src")
    };
    let plain = AccessNode {
        toggled: Some(Toggled::Off),
        ..node(Some(5), Role::TreeItem, "README.md")
    };
    let update = tree_update(&[row, plain], window("Explorer"), None);
    let checked = &update.nodes[0].1;
    assert_eq!(checked.is_selected(), Some(true));
    assert_eq!(checked.toggled(), Some(AkToggled::Mixed));
    let plain = &update.nodes[1].1;
    assert_eq!(plain.is_selected(), Some(false));
    assert_eq!(plain.toggled(), None);
}

/// A role whose own state is the check, or that takes none apart, publishes no second one over it.
#[test]
fn a_check_apart_is_published_only_on_a_role_that_takes_one() {
    let switch = published_alone(AccessNode {
        toggled: Some(Toggled::On),
        checked: Some(Toggled::Off),
        ..node(Some(1), Role::Switch, "Snapping")
    });
    assert_eq!(switch.toggled(), Some(AkToggled::True));
    let bold = published_alone(AccessNode {
        toggled: Some(Toggled::Off),
        checked: Some(Toggled::On),
        ..node(Some(2), Role::Button, "Bold")
    });
    assert_eq!(bold.toggled(), Some(AkToggled::False));
    let tab = published_alone(AccessNode {
        checked: Some(Toggled::On),
        ..node(Some(3), Role::Tab, "General")
    });
    assert_eq!(tab.toggled(), None);
}

/// A menu button and a select's combobox publish what they open beside whether it is open; a control that opens nothing publishes no popup.
#[test]
fn a_control_publishes_what_it_opens() {
    let opening = |id: u64, role: Role, popup: HasPopup| AccessNode {
        has_popup: Some(popup),
        expanded: Some(false),
        ..node(Some(id), role, "Opens")
    };
    let nodes = [
        opening(1, Role::Button, HasPopup::Menu),
        opening(2, Role::ComboBox, HasPopup::ListBox),
        node(Some(3), Role::Button, "Save"),
    ];
    let update = tree_update(&nodes, window("Editor"), None);
    assert_eq!(update.nodes[0].1.has_popup(), Some(AkHasPopup::Menu));
    assert_eq!(update.nodes[0].1.is_expanded(), Some(false));
    assert_eq!(update.nodes[1].1.has_popup(), Some(AkHasPopup::Listbox));
    assert_eq!(update.nodes[2].1.has_popup(), None);
}

/// A tree keeps focus while its cursor walks the rows, so the row the cursor is on is named to the reader as the tree's active descendant; one that names a row the update does not carry names nothing.
#[test]
fn a_focused_tree_names_the_row_its_cursor_is_on() {
    let tree = AccessNode {
        focused: true,
        active_descendant: Some(own(5)),
        ..node(Some(3), Role::Tree, "Files")
    };
    let row = node(Some(5), Role::TreeItem, "docs");
    let update = tree_update(&[tree.clone(), row], window("Explorer"), None);
    assert_eq!(
        update.nodes[0].1.active_descendant(),
        Some(control_id(own(5)))
    );
    assert_eq!(update.focus, control_id(own(3)), "focus stays on the tree");

    let update = tree_update(&[tree], window("Explorer"), None);
    assert_eq!(update.nodes[0].1.active_descendant(), None);
}

/// An open combobox names the list it opened as what it controls, and its cursor rests on a row of that list; one naming a list the update does not carry names nothing.
#[test]
fn an_open_combobox_names_the_list_it_controls() {
    let combobox = AccessNode {
        focused: true,
        controls: Some(own(7)),
        active_descendant: Some(own(8)),
        ..node(Some(3), Role::ComboBox, "Size")
    };
    let list = node(Some(7), Role::ListBox, "Size");
    let row = AccessNode {
        toggled: Some(Toggled::On),
        ..node(Some(8), Role::Option, "Large")
    };
    let update = tree_update(&[combobox.clone(), list, row], window("Form"), None);
    assert_eq!(update.nodes[0].1.controls(), [control_id(own(7))]);
    assert_eq!(
        update.nodes[0].1.active_descendant(),
        Some(control_id(own(8)))
    );
    assert_eq!(update.nodes[1].1.role(), AkRole::ListBox);
    assert_eq!(update.nodes[2].1.role(), AkRole::ListBoxOption);
    assert_eq!(
        update.nodes[2].1.is_selected(),
        Some(true),
        "the chosen option is selected"
    );

    let update = tree_update(&[combobox], window("Form"), None);
    assert!(update.nodes[0].1.controls().is_empty());
}

/// The chosen tab names the panel it shows as what it controls, and the panel is published as a tab panel under its tab's name.
#[test]
fn a_chosen_tab_names_the_panel_it_controls() {
    let tab = AccessNode {
        toggled: Some(Toggled::On),
        controls: Some(own(9)),
        ..node(Some(4), Role::Tab, "Pricing")
    };
    let panel = node(Some(9), Role::TabPanel, "Pricing");
    let update = tree_update(&[tab, panel], window("Settings"), None);
    assert_eq!(update.nodes[0].1.controls(), [control_id(own(9))]);
    assert_eq!(update.nodes[1].1.role(), AkRole::TabPanel);
    assert_eq!(update.nodes[1].1.label(), Some("Pricing"));
}

#[test]
fn a_radio_group_is_published_around_its_radios() {
    let group = node(None, Role::RadioGroup, "Size");
    let radio = AccessNode {
        parent: Some(0),
        toggled: Some(Toggled::On),
        ..node(Some(5), Role::Radio, "Large")
    };
    let update = tree_update(&[group, radio], window("Form"), None);
    assert_eq!(update.nodes[0].1.role(), AkRole::RadioGroup);
    assert_eq!(update.nodes[0].1.children(), [control_id(own(5))]);
    assert_eq!(update.nodes[1].1.role(), AkRole::RadioButton);
}

#[test]
fn a_rule_is_published_as_a_separator_with_its_orientation_and_no_actions() {
    let rule = AccessNode {
        orientation: Some(Axis::Vertical),
        ..node(None, Role::Separator, "")
    };
    let update = tree_update(&[rule], window("Inspector"), None);
    let rule = &update.nodes[0].1;
    assert_eq!(rule.role(), AkRole::Splitter);
    assert_eq!(rule.orientation(), Some(accesskit::Orientation::Vertical));
    assert!(!rule.supports_action(Action::Click));
}

#[test]
fn a_field_group_is_published_as_a_group_around_its_controls_with_what_describes_it() {
    let group = AccessNode {
        description: Some(String::from("Choose at least one")),
        invalid: true,
        ..node(None, Role::NamedGroup, "Export")
    };
    let checkbox = AccessNode {
        parent: Some(0),
        ..node(Some(5), Role::CheckBox, "Logo")
    };
    let update = tree_update(&[group, checkbox], window("Export"), None);
    let group = &update.nodes[0].1;
    assert_eq!(group.role(), AkRole::Group);
    assert_eq!(group.label(), Some("Export"));
    assert_eq!(group.description(), Some("Choose at least one"));
    assert_eq!(group.invalid(), Some(Invalid::True));
    assert_eq!(group.children(), [control_id(own(5))]);
}

mod from_a_screen {
    use std::cell::Cell;
    use std::rc::Rc;

    use accesskit::{Action, AriaCurrent, Node, Role as AkRole, Toggled as AkToggled};
    use geometry_core::Size;
    use layout_core::{LayoutError, LayoutStyle};
    use platform_core::{Event, Key, KeyPress, Location, NamedKey, external, page_anchor};
    use reactive_core::signal;
    use renderer_core::{Color, RectStyle, TextStyle};
    use ui_core::{
        Accessible, ComponentList, Container, FixedLayer, Input, LayoutItem, Lines, PageAnchor,
        ReactiveList, ScrollPage, ScrollViewport, StyledContainer, Text, TextRun, WindowRoot,
        box_item, focus, use_page_anchor_at,
    };

    use super::*;

    const WIDTH: u32 = 640;
    const HEIGHT: u32 = 900;

    fn ink() -> TextStyle {
        TextStyle::new(16.0, Color::BLACK)
    }

    fn words(content: &'static str) -> Result<Text, LayoutError> {
        Text::new(move || content.to_string(), LayoutStyle::new(), ink)
    }

    fn link<D: platform_core::IntoDestination + 'static>(
        content: &'static str,
        to: impl Fn() -> D + 'static,
    ) -> Result<Box<dyn LayoutItem>, LayoutError> {
        let label = words(content)?;
        let link = StyledContainer::new(
            LayoutStyle::new().pad_x(4.0),
            |_| RectStyle::default(),
            vec![box_item(label)],
        )?
        .to(to);
        Ok(box_item(link))
    }

    /// What `box role:<role> toggled:$on a11y_label:"…" on_press:(…)` builds in `.rsx`: a box drawing a glyph that is a control with an on/off state, flipped by its own press.
    fn stateful_control(
        role: platform_core::Role,
        name: &'static str,
        glyph: &'static str,
        on: bool,
    ) -> Result<Box<dyn LayoutItem>, LayoutError> {
        let state = Rc::new(Cell::new(on));
        let read = state.clone();
        let control = StyledContainer::new(
            LayoutStyle::new().flex_row(),
            |_| RectStyle::default(),
            vec![box_item(words(glyph)?)],
        )?
        .on_press(move |_| state.set(!state.get()))
        .stop(role)
        .toggled(move || read.get())
        .a11y_label(move || name);
        Ok(box_item(control))
    }

    /// What the catalog's `button` is to a reader: a box around its words that is a button and presses.
    fn button(label: &'static str) -> Result<Box<dyn LayoutItem>, LayoutError> {
        let control = StyledContainer::new(
            LayoutStyle::new().pad(8.0),
            |_| RectStyle::default(),
            vec![box_item(words(label)?)],
        )?
        .stop(platform_core::Role::Button)
        .on_press(|_| {});
        Ok(box_item(control))
    }

    /// What the catalog's `text_input` is to a reader: a caption over a framed `Input` that carries the caption as its name.
    fn text_input(
        caption: &'static str,
        placeholder: &'static str,
    ) -> Result<Box<dyn LayoutItem>, LayoutError> {
        let input = Input::new(signal(String::new()), Lines::One, LayoutStyle::new(), ink)?
            .placeholder(placeholder)
            .a11y_label(move || caption);
        let line = input.focus_id();
        let frame = StyledContainer::new(
            LayoutStyle::new().pad(8.0),
            |_| RectStyle::default(),
            vec![box_item(input)],
        )?
        .frames_focus_of(move || Some(line));
        let column = Container::new(
            LayoutStyle::new().flex_column().gap(4.0),
            vec![box_item(words(caption)?), box_item(frame)],
        )?;
        Ok(box_item(column))
    }

    /// What the catalog's `checkbox` is to a reader: a row of a box and its words that is one checkbox, flipped by its own press.
    fn checkbox(label: &'static str) -> Result<Box<dyn LayoutItem>, LayoutError> {
        let checked = Rc::new(Cell::new(false));
        let read = checked.clone();
        let mark = StyledContainer::new(
            LayoutStyle::new().width(18.0).height(18.0),
            |_| RectStyle::default(),
            vec![],
        )?;
        let row = StyledContainer::new(
            LayoutStyle::new().flex_row().gap(10.0),
            |_| RectStyle::default(),
            vec![box_item(mark), box_item(words(label)?)],
        )?
        .stop(platform_core::Role::CheckBox)
        .toggled(move || read.get())
        .on_press(move |_| checked.set(!checked.get()));
        Ok(box_item(row))
    }

    /// The same screen the document's axe audit runs over (`plugins/telar-components/src/audit.test.rs`), with `ui-core` primitives standing in for the catalog's button, field and checkbox, so the two targets are held to one fixture.
    fn screen() -> Result<Box<dyn LayoutItem>, LayoutError> {
        let heading = StyledContainer::new(
            LayoutStyle::new(),
            |_| RectStyle::default(),
            vec![box_item(words("Settings")?)],
        )?
        .role(platform_core::Role::Heading(HeadingLevel::One));
        let save = button("Save")?;
        let source = link("Source code", || external("https://example.com/telar"))?;
        let about = link("About", || Location::root().segment("about"))?;
        let name = text_input("Name", "Ada Lovelace")?;
        let subscribe = checkbox("Send me the newsletter")?;
        let calm = stateful_control(platform_core::Role::Switch, "Reduce motion", "≈", true)?;
        let bold = stateful_control(platform_core::Role::Button, "Bold", "B", false)?;
        let paragraph = Text::runs(
            vec![
                TextRun::new(|| "Read ".to_string()),
                TextRun::new(|| "the guide".to_string()).to(|| Location::root().segment("guide")),
                TextRun::new(|| " before you start.".to_string()),
            ],
            LayoutStyle::new(),
            |_| ink(),
        )?;
        let letters: Vec<Box<dyn LayoutItem>> = ["T", "e", "l", "a", "r"]
            .into_iter()
            .map(|letter| words(letter).map(|text| box_item(text.a11y_hidden())))
            .collect::<Result<_, _>>()?;
        let word = Container::new(LayoutStyle::new().flex_row(), letters)?.a11y_label(|| "Telar");
        let greeting = words("Bonjour tout le monde")?.lang(|| platform_core::locale_tag!("fr"));
        let hidden =
            Container::new(LayoutStyle::new(), vec![box_item(words("Decoration")?)])?.a11y_hidden();
        let column = Container::new(
            LayoutStyle::new().flex_column().gap(12.0).pad(16.0),
            vec![
                box_item(heading),
                save,
                source,
                about,
                name,
                subscribe,
                calm,
                bold,
                box_item(paragraph),
                box_item(word),
                box_item(greeting),
                box_item(hidden),
            ],
        )?;
        Ok(box_item(column))
    }

    fn mount() -> ComponentList {
        mount_with(screen)
    }

    fn mount_with(
        build: impl FnOnce() -> Result<Box<dyn LayoutItem>, LayoutError>,
    ) -> ComponentList {
        renderer_text::fonts::install_test_face()
            .expect("nothing in this binary measured text before the test face was installed");
        ui_core::reset_layout_runtime();
        ui_core::init_surface_text_metrics(std::sync::Arc::new(renderer_text::ShaperMetrics));
        focus::clear();
        ui_core::set_surface_size(Size::new(WIDTH as f32, HEIGHT as f32));
        let mut tree = ComponentList::new(WindowRoot::new(build().expect("the screen builds")));
        tree.on_event(&Event::WindowResized {
            width: WIDTH,
            height: HEIGHT,
        });
        tree
    }

    fn published(tree: &ComponentList) -> TreeUpdate {
        ui_core::relayout_if_dirty();
        let nodes = ui_core::accessibility::snapshot(&tree.commands());
        tree_update(
            &nodes,
            window("Settings"),
            Some(&platform_core::locale_tag!("en")),
        )
    }

    fn named<'a>(update: &'a TreeUpdate, name: &str) -> &'a Node {
        let names = names_read(update);
        update
            .nodes
            .iter()
            .find(|(id, _)| names.get(id).map(String::as_str) == Some(name))
            .map(|(_, node)| node)
            .unwrap_or_else(|| panic!("{name:?} is in the tree: {:#?}", labels(update)))
    }

    /// The control called `name`, where a caption beside it may carry the same words.
    fn control<'a>(update: &'a TreeUpdate, name: &str) -> &'a Node {
        let names = names_read(update);
        update
            .nodes
            .iter()
            .find(|(id, node)| names.get(id).map(String::as_str) == Some(name) && focusable(node))
            .map(|(_, node)| node)
            .unwrap_or_else(|| {
                panic!(
                    "a control called {name:?} is in the tree: {:#?}",
                    labels(update)
                )
            })
    }

    fn labels(update: &TreeUpdate) -> Vec<(AkRole, String)> {
        let names = names_read(update);
        update
            .nodes
            .iter()
            .map(|(id, node)| (node.role(), names.get(id).cloned().unwrap_or_default()))
            .collect()
    }

    fn focusable(node: &Node) -> bool {
        node.supports_action(Action::Focus) && node.supports_action(Action::Click)
    }

    #[test]
    fn each_control_is_its_role_and_its_name_and_can_be_focused() {
        let tree = mount();
        let update = published(&tree);
        for (name, role) in [
            ("Save", AkRole::Button),
            ("Source code", AkRole::Link),
            ("About", AkRole::Link),
            ("Name", AkRole::TextInput),
            ("Send me the newsletter", AkRole::CheckBox),
            ("Reduce motion", AkRole::Switch),
            ("Bold", AkRole::Button),
        ] {
            assert_eq!(control(&update, name).role(), role, "{name}");
        }
        assert_eq!(
            control(&update, "Send me the newsletter").toggled(),
            Some(AkToggled::False)
        );
    }

    #[test]
    fn a_heading_given_no_name_is_a_heading_named_by_its_text_at_its_level() {
        let tree = mount();
        let update = published(&tree);
        let heading = named(&update, "Settings");
        assert_eq!(heading.role(), AkRole::Heading);
        assert_eq!(heading.level(), Some(0), "level 1, counted from zero");
        assert!(
            !labels(&update).contains(&(AkRole::Label, "Settings".to_string())),
            "its text is its name rather than a label of its own: {:#?}",
            labels(&update)
        );
    }

    #[test]
    fn a_role_said_from_outside_reaches_the_reader_and_a_control_keeps_its_own() {
        let tree = mount_with(|| {
            let places = Container::new(
                LayoutStyle::new().flex_column(),
                vec![link("About", || Location::root().segment("about"))?],
            )?
            .a11y_role(platform_core::Role::Navigation)
            .a11y_label(|| "Places");
            let title =
                words("Recent")?.a11y_role(platform_core::Role::Heading(HeadingLevel::Three));
            let save = button("Save")?.a11y_role(platform_core::Role::Navigation);
            let column = Container::new(
                LayoutStyle::new().flex_column().gap(12.0),
                vec![box_item(places), box_item(title), save],
            )?;
            Ok(box_item(column))
        });
        let update = published(&tree);
        assert_eq!(named(&update, "Places").role(), AkRole::Navigation);
        let title = named(&update, "Recent");
        assert_eq!(title.role(), AkRole::Heading);
        assert_eq!(title.level(), Some(2));
        assert_eq!(control(&update, "Save").role(), AkRole::Button);
    }

    #[test]
    fn a_list_item_a_section_and_a_status_said_from_outside_are_nodes_around_what_they_hold() {
        let tree = mount_with(|| {
            let said = |role, text| -> Result<Box<dyn LayoutItem>, LayoutError> {
                Ok(box_item(
                    Container::new(LayoutStyle::new(), vec![box_item(words(text)?)])?
                        .a11y_role(role),
                ))
            };
            let column = Container::new(
                LayoutStyle::new().flex_column().gap(12.0),
                vec![
                    said(platform_core::Role::ListItem, "First")?,
                    said(platform_core::Role::Section, "Middle")?,
                    said(platform_core::Role::Status, "Saved")?,
                ],
            )?;
            Ok(box_item(column))
        });
        let update = published(&tree);
        let names = names_read(&update);
        for (role, text) in [
            (AkRole::ListItem, "First"),
            (AkRole::Section, "Middle"),
            (AkRole::Status, "Saved"),
        ] {
            let (_, holder) = update
                .nodes
                .iter()
                .find(|(_, node)| node.role() == role)
                .unwrap_or_else(|| panic!("a {role:?} is in the tree: {:#?}", labels(&update)));
            let held: Vec<NodeId> = holder.children().to_vec();
            assert!(
                update
                    .nodes
                    .iter()
                    .any(|(id, _)| held.contains(id)
                        && names.get(id).map(String::as_str) == Some(text)),
                "{role:?} holds {text:?}"
            );
        }
    }

    fn key(named: NamedKey) -> Event {
        Event::KeyPressed(KeyPress::typed(Key::Named(named)))
    }

    fn focus_on(tree: &ComponentList, name: &str) {
        let node = ui_core::accessibility::snapshot(&tree.commands())
            .into_iter()
            .find(|node| node.name == name && node.id.is_some())
            .unwrap_or_else(|| panic!("{name:?} is a control"));
        focus::request(node.id.expect("a control has an id").id);
    }

    /// A switch and a toggle button written as a box with a role: each says its state, and Space or Enter on it presses it the way a tap does, which the next tree reports.
    #[test]
    fn a_box_with_a_role_and_a_state_is_pressed_from_the_keyboard() {
        let mut tree = mount();
        let update = published(&tree);
        assert_eq!(
            control(&update, "Reduce motion").toggled(),
            Some(AkToggled::True)
        );
        assert_eq!(control(&update, "Bold").toggled(), Some(AkToggled::False));

        focus_on(&tree, "Reduce motion");
        tree.on_event(&key(NamedKey::Space));
        assert_eq!(
            control(&published(&tree), "Reduce motion").toggled(),
            Some(AkToggled::False)
        );

        focus_on(&tree, "Bold");
        tree.on_event(&key(NamedKey::Enter));
        assert_eq!(
            control(&published(&tree), "Bold").toggled(),
            Some(AkToggled::True),
            "a toggle button is pressed by Enter and stays pressed"
        );
        focus::clear();
    }

    /// What `box to:page_anchor("…") current:(…)` builds in `.rsx` for a bar over the page: a link current while its section is the place under the bar.
    fn section_link(name: &'static str, section: &'static str) -> StyledContainer {
        StyledContainer::new(
            LayoutStyle::new().pad_x(4.0),
            |_| RectStyle::default(),
            vec![box_item(words(name).expect("a link's words"))],
        )
        .expect("a link builds")
        .to(move || page_anchor(section))
        .current(move || use_page_anchor_at(BAR).as_deref() == Some(section))
    }

    const BAR: f32 = 48.0;

    /// A bar fixed over a page of two sections, each taller than the window, with a link to each; `viewport` is the page's scroll.
    fn sections() -> (ComponentList, ScrollViewport) {
        renderer_text::fonts::install_test_face()
            .expect("nothing in this binary measured text before the test face was installed");
        ui_core::reset_layout_runtime();
        ui_core::init_surface_text_metrics(std::sync::Arc::new(renderer_text::ShaperMetrics));
        focus::clear();
        ui_core::set_surface_size(Size::new(WIDTH as f32, HEIGHT as f32));
        let bar = Container::new(
            LayoutStyle::new().flex_row().gap(8.0).height(BAR),
            vec![
                box_item(section_link("Intro", "intro")),
                box_item(section_link("Usage", "usage")),
            ],
        )
        .expect("the bar builds");
        let layer = FixedLayer::new(LayoutStyle::new().flex_column(), || Ok(vec![box_item(bar)]))
            .expect("a layer");
        let section = |name: &'static str| {
            box_item(
                Container::new(LayoutStyle::new().height(HEIGHT as f32 * 1.5), vec![])
                    .expect("a section builds")
                    .page_anchor(move || name),
            )
        };
        let content = Container::column(vec![box_item(layer), section("intro"), section("usage")])
            .expect("the content builds");
        let mut page = ScrollPage::new(Box::new(content)).expect("the page builds");
        page.relayout(WIDTH as f32, HEIGHT as f32);
        let viewport = page.viewport();
        let mut tree = ComponentList::new(page);
        tree.on_event(&Event::WindowResized {
            width: WIDTH,
            height: HEIGHT,
        });
        (tree, viewport)
    }

    /// The link to the section under the bar is the current location, and only that one; scrolling the next section under the bar moves the mark to its link.
    #[test]
    fn the_link_to_the_section_under_a_bar_is_the_current_location() {
        let (tree, viewport) = sections();
        let update = published(&tree);
        assert_eq!(
            control(&update, "Intro").aria_current(),
            Some(AriaCurrent::Location)
        );
        assert_eq!(control(&update, "Usage").aria_current(), None);

        viewport.scroll_to(0.0, HEIGHT as f32 * 1.5 - BAR);
        let update = published(&tree);
        assert_eq!(control(&update, "Intro").aria_current(), None);
        assert_eq!(
            control(&update, "Usage").aria_current(),
            Some(AriaCurrent::Location)
        );
        assert_eq!(control(&update, "Usage").url(), Some("/#usage"));
    }

    #[test]
    fn a_link_is_announced_with_where_it_goes_and_a_link_run_is_one_too() {
        let tree = mount();
        let update = published(&tree);
        assert_eq!(
            control(&update, "Source code").url(),
            Some("https://example.com/telar")
        );
        assert_eq!(control(&update, "About").url(), Some("/about"));
        let run = named(&update, "the guide");
        assert_eq!(run.role(), AkRole::Link);
        assert_eq!(run.url(), Some("/guide"));
        assert!(
            focusable(run),
            "Tab reaches it where it stands in the words"
        );
    }

    #[test]
    fn a_name_a_language_and_a_hidden_box_reach_the_reader_as_written() {
        let tree = mount();
        let update = published(&tree);
        assert_eq!(named(&update, "Telar").role(), AkRole::Label);
        assert_eq!(
            named(&update, "Bonjour tout le monde").language(),
            Some("fr")
        );
        let read: Vec<String> = labels(&update).into_iter().map(|(_, name)| name).collect();
        for gone in ["T", "e", "Decoration"] {
            assert!(
                !read.iter().any(|name| name == gone),
                "{gone:?} is hidden: {read:?}"
            );
        }
        let (_, root) = update.nodes.last().expect("the window");
        assert_eq!(root.language(), Some("en"));
    }

    /// What is announced as a log of the paragraphs `before` comes to hold the paragraphs `after`, each paragraph the one it was wherever it now stands.
    fn heard_in_a_log(before: &[&'static str], after: &[&'static str]) -> Vec<String> {
        let said = signal(before.to_vec());
        let tree = mount_with(move || {
            let paragraphs = ReactiveList::new(
                LayoutStyle::new().flex_column(),
                move || said.get(),
                |words: &&'static str| *words,
                |line| Ok(box_item(words(line.peek())?)),
            )?;
            let log = Container::new(LayoutStyle::new().flex_column(), vec![box_item(paragraphs)])?
                .a11y_role(platform_core::Role::Log);
            Ok(box_item(log))
        });
        let mut published = PublishedTree::default();
        let mut updates = Vec::new();
        let mut show = || {
            ui_core::relayout_if_dirty();
            let nodes = ui_core::accessibility::snapshot(&tree.commands());
            published.publish(
                || (nodes, None),
                window("Conversation"),
                |build| updates.push(build()),
            );
        };
        show();
        said.set(after.to_vec());
        show();
        announced(updates)
    }

    #[test]
    fn a_paragraph_arriving_above_others_in_a_log_is_announced_alone() {
        let heard = heard_in_a_log(&["Second", "Third"], &["First", "Second", "Third"]);
        assert_eq!(heard, ["First"]);
    }

    #[test]
    fn a_paragraph_arriving_between_two_in_a_log_is_announced_alone() {
        let heard = heard_in_a_log(&["First", "Third"], &["First", "Second", "Third"]);
        assert_eq!(heard, ["Second"]);
    }

    #[test]
    fn a_paragraph_leaving_a_log_has_none_of_the_others_announced() {
        let heard = heard_in_a_log(&["First", "Second", "Third"], &["Second", "Third"]);
        assert!(heard.is_empty(), "announced {heard:?}");
    }

    #[test]
    fn paragraphs_changing_places_in_a_log_are_not_announced() {
        let heard = heard_in_a_log(&["First", "Second"], &["Second", "First"]);
        assert!(heard.is_empty(), "announced {heard:?}");
    }

    /// Tab walks the controls in the order they were built, and the tree's focus follows each step, so a reader announces the control the keyboard is on.
    #[test]
    fn the_tree_s_focus_follows_the_tab_order() {
        let tree = mount();
        assert_eq!(
            published(&tree).focus,
            ROOT,
            "nothing focused is the window"
        );
        let mut walked = Vec::new();
        for _ in 0..9 {
            focus::focus_next();
            let update = published(&tree);
            walked.push(
                names_read(&update)
                    .remove(&update.focus)
                    .expect("the focus names a node in the tree"),
            );
        }
        assert_eq!(
            walked,
            [
                "Save",
                "Source code",
                "About",
                "Name",
                "Send me the newsletter",
                "Reduce motion",
                "Bold",
                "the guide",
                "Save"
            ]
        );
    }
}

#[test]
fn the_workbench_roles_are_published_as_the_roles_a_reader_knows_them_by() {
    for (role, expected) in [
        (Role::Tree, AkRole::Tree),
        (Role::TreeItem, AkRole::TreeItem),
        (Role::TabList, AkRole::TabList),
        (Role::Toolbar, AkRole::Toolbar),
        (Role::Splitter, AkRole::Splitter),
        (Role::Status, AkRole::Status),
        (Role::Log, AkRole::Log),
        (Role::Menu, AkRole::Menu),
        (Role::MenuItem, AkRole::MenuItem),
        (Role::MenuItemCheckBox, AkRole::MenuItemCheckBox),
        (Role::MenuItemRadio, AkRole::MenuItemRadio),
        (Role::ListBox, AkRole::ListBox),
        (Role::Option, AkRole::ListBoxOption),
    ] {
        let update = tree_update(
            &[node(Some(1), role.clone(), "Item")],
            window("Workbench"),
            None,
        );
        assert_eq!(update.nodes[0].1.role(), expected, "{role:?}");
    }
}

#[test]
fn a_splitter_publishes_its_value_and_its_orientation() {
    let splitter = AccessNode {
        value: Some(Value::from(
            platform_core::NumericValue::new(180.0..=400.0, 240.0)
                .expect("a reading within its range"),
        )),
        orientation: Some(Axis::Vertical),
        ..node(Some(1), Role::Splitter, "Sidebar")
    };
    let published = tree_update(&[splitter], window("Splitter"), None).nodes[0]
        .1
        .clone();
    assert_eq!(published.role(), AkRole::Splitter);
    assert_eq!(published.numeric_value(), Some(240.0));
    assert_eq!(published.min_numeric_value(), Some(180.0));
    assert_eq!(published.max_numeric_value(), Some(400.0));
    assert_eq!(
        published.orientation(),
        Some(accesskit::Orientation::Vertical)
    );

    let bar = AccessNode {
        orientation: Some(Axis::Horizontal),
        ..node(Some(2), Role::Splitter, "Panels")
    };
    let published = tree_update(&[bar], window("Splitter"), None).nodes[0]
        .1
        .clone();
    assert_eq!(
        published.orientation(),
        Some(accesskit::Orientation::Horizontal)
    );
}

fn published_alone(node: AccessNode) -> Node {
    tree_update(&[node], window("Window"), None).nodes[0]
        .1
        .clone()
}

/// A checkbox standing for a set some of which are ticked, and a toggle button partly pressed, publish `mixed`; a selection is there or not, so a mixed one is published as not selected.
#[test]
fn a_mixed_state_is_published_as_mixed_where_its_role_can_say_it() {
    let mixed = |role: Role| AccessNode {
        toggled: Some(Toggled::Mixed),
        ..node(Some(1), role, "Control")
    };
    assert_eq!(
        published_alone(mixed(Role::CheckBox)).toggled(),
        Some(AkToggled::Mixed)
    );
    assert_eq!(
        published_alone(mixed(Role::Button)).toggled(),
        Some(AkToggled::Mixed)
    );
    assert_eq!(
        published_alone(mixed(Role::Option)).is_selected(),
        Some(false)
    );
}

/// A field publishes the text it holds as its value, and a slider with words for its number publishes both.
#[test]
fn a_value_is_published_as_its_text_and_its_number() {
    let field = published_alone(AccessNode {
        value: Some(Value::Text("ada@example.com".into())),
        ..node(Some(1), Role::TextInput, "Email")
    });
    assert_eq!(field.value(), Some("ada@example.com"));
    assert_eq!(field.numeric_value(), None);

    let slider = published_alone(AccessNode {
        value: Some(Value::Number {
            reading: platform_core::NumericValue::new(1.0..=3.0, 2.0)
                .expect("a reading within its range"),
            text: Some("Medium".into()),
        }),
        ..node(Some(2), Role::Slider, "Quality")
    });
    assert_eq!(slider.value(), Some("Medium"));
    assert_eq!(slider.numeric_value(), Some(2.0));
    assert_eq!(slider.min_numeric_value(), Some(1.0));
    assert_eq!(slider.max_numeric_value(), Some(3.0));
}

/// A field publishes its description, whether it must be filled in, whether what it holds is wrong and whether it can be changed; a plain field publishes none of them.
#[test]
fn a_field_publishes_its_description_and_its_validity() {
    let field = published_alone(AccessNode {
        description: Some("At least 8 characters".to_string()),
        invalid: true,
        required: true,
        readonly: true,
        busy: true,
        ..node(Some(1), Role::TextInput, "Password")
    });
    assert_eq!(field.description(), Some("At least 8 characters"));
    assert_eq!(field.invalid(), Some(Invalid::True));
    assert!(field.is_required());
    assert!(field.is_read_only());

    let plain = published_alone(node(Some(2), Role::TextInput, "Name"));
    assert_eq!(plain.description(), None);
    assert_eq!(plain.invalid(), None);
    assert!(!plain.is_required());
    assert!(!plain.is_read_only());
}

/// A control that runs the same command as a key publishes it as the node's keyboard shortcut; one with no such key publishes none.
#[test]
fn a_control_publishes_the_keys_that_run_its_command() {
    let nodes = [
        AccessNode {
            keyboard_shortcut: Some("Control+Z".to_string()),
            ..node(Some(1), Role::MenuItem, "Undo")
        },
        node(Some(2), Role::MenuItem, "Close"),
    ];
    let update = tree_update(&nodes, window("Edit"), None);
    assert_eq!(update.nodes[0].1.keyboard_shortcut(), Some("Control+Z"));
    assert_eq!(update.nodes[1].1.keyboard_shortcut(), None);
}

/// A data table reaches a reader as a grid of rows and cells, its chosen row selected, and the header of the column it is sorted by says which way.
#[test]
fn a_grid_says_its_rows_its_cells_and_how_it_is_sorted() {
    let header = AccessNode {
        sort: Some(SortDirection::Descending),
        ..node(Some(2), Role::ColumnHeader, "Name")
    };
    let unsorted = node(Some(3), Role::ColumnHeader, "Size");
    let row = AccessNode {
        toggled: Some(Toggled::On),
        ..node(Some(4), Role::Row, "")
    };
    let nodes = [
        node(Some(1), Role::Grid, "Files"),
        header,
        unsorted,
        row,
        node(Some(5), Role::RowHeader, "notes.txt"),
        node(Some(6), Role::GridCell, "4 KB"),
    ];
    let update = tree_update(&nodes, window("Explorer"), None);
    let roles: Vec<AkRole> = update.nodes[..6].iter().map(|(_, ak)| ak.role()).collect();
    assert_eq!(
        roles,
        [
            AkRole::Grid,
            AkRole::ColumnHeader,
            AkRole::ColumnHeader,
            AkRole::Row,
            AkRole::RowHeader,
            AkRole::GridCell
        ]
    );
    assert_eq!(
        update.nodes[1].1.sort_direction(),
        Some(AkSortDirection::Descending)
    );
    assert_eq!(update.nodes[2].1.sort_direction(), None);
    assert_eq!(update.nodes[3].1.is_selected(), Some(true));
}

/// A list box that lets several of its options be chosen says so, and one that lets one be chosen does not.
#[test]
fn a_list_of_several_choices_publishes_that_it_is_multiselectable() {
    let nodes = [
        AccessNode {
            multiselectable: true,
            ..node(Some(1), Role::ListBox, "Recipients")
        },
        node(Some(2), Role::ListBox, "Sender"),
    ];
    let update = tree_update(&nodes, window("Mail"), None);
    assert!(update.nodes[0].1.is_multiselectable());
    assert!(!update.nodes[1].1.is_multiselectable());
}

/// An option or a menu's row says its place and no level, a grid's row its index among the grid's rows, and a role that is no item of a set neither.
#[test]
fn an_item_publishes_only_the_numbers_its_role_takes() {
    let placed = |role: Role| {
        let item = AccessNode {
            position: Some(platform_core::SetPosition {
                level: NonZeroU32::MIN,
                position: NonZeroU32::new(3).unwrap(),
                size: NonZeroU32::new(40),
            }),
            ..node(Some(4), role, "Item")
        };
        let update = tree_update(&[item], window("Window"), None);
        let ak = &update.nodes[0].1;
        (ak.level(), ak.position_in_set(), ak.row_index())
    };
    assert_eq!(placed(Role::TreeItem), (Some(0), Some(2), None));
    assert_eq!(placed(Role::Option), (None, Some(2), None));
    assert_eq!(placed(Role::MenuItem), (None, Some(2), None));
    assert_eq!(placed(Role::Row), (None, None, Some(2)));
    assert_eq!(placed(Role::Button), (None, None, None));
}

/// A dialog inside the modal layer that is up says so, which is what keeps a reader inside it; any other dialog does not. One that asks for an answer is published as an alert dialog.
#[test]
fn a_dialog_in_a_modal_layer_is_published_modal() {
    for (role, published) in [
        (Role::Dialog, AkRole::Dialog),
        (Role::AlertDialog, AkRole::AlertDialog),
    ] {
        let dialog = |modal: bool| {
            let node = AccessNode {
                modal,
                ..node(None, role.clone(), "Terms")
            };
            let update = tree_update(&[node], window("Window"), None);
            (update.nodes[0].1.role(), update.nodes[0].1.is_modal())
        };
        assert_eq!(dialog(true), (published, true), "{role:?}");
        assert_eq!(dialog(false), (published, false), "{role:?}");
    }
}

/// A grid's header row is no control and has no name, and still reaches a reader as a row with its index, ahead of the headers it holds and with nothing to focus or press.
#[test]
fn a_header_row_with_no_name_is_a_row_with_its_index() {
    let header_row = AccessNode {
        position: Some(platform_core::SetPosition {
            level: NonZeroU32::MIN,
            position: NonZeroU32::MIN,
            size: NonZeroU32::new(501),
        }),
        ..node(None, Role::Row, "")
    };
    let nodes = [
        node(Some(1), Role::Grid, "Files"),
        header_row,
        node(Some(2), Role::ColumnHeader, "Name"),
    ];
    let update = tree_update(&nodes, window("Explorer"), None);
    let row = &update.nodes[1].1;
    assert_eq!(row.role(), AkRole::Row);
    assert_eq!(row.row_index(), Some(0));
    assert!(!row.supports_action(Action::Focus) && !row.supports_action(Action::Click));
    assert_eq!(update.nodes[2].1.role(), AkRole::ColumnHeader);
}

fn inside(parent: usize, node: AccessNode) -> AccessNode {
    AccessNode {
        parent: Some(parent),
        ..node
    }
}

fn row_at(id: u64, position: u32, size: u32) -> AccessNode {
    AccessNode {
        position: Some(platform_core::SetPosition {
            level: NonZeroU32::MIN,
            position: NonZeroU32::new(position).unwrap(),
            size: NonZeroU32::new(size),
        }),
        ..node(Some(id), Role::Row, "")
    }
}

fn update_of(update: &TreeUpdate, id: NodeId) -> &Node {
    &update
        .nodes
        .iter()
        .find(|(at, _)| *at == id)
        .unwrap_or_else(|| panic!("{id:?} is in the update"))
        .1
}

/// The window holds only the nodes nothing else holds, and every other node is a child of the one it sits in, in the order the snapshot reads them.
#[test]
fn each_node_is_a_child_of_the_one_it_sits_in() {
    let nodes = [
        node(None, Role::Label, "Above"),
        node(Some(1), Role::Grid, "Files"),
        inside(1, row_at(2, 1, 3)),
        inside(2, node(Some(3), Role::ColumnHeader, "Name")),
        inside(2, node(Some(4), Role::ColumnHeader, "Size")),
        inside(1, row_at(5, 2, 3)),
        inside(5, node(Some(6), Role::GridCell, "notes.txt")),
        inside(5, node(Some(7), Role::GridCell, "4 KB")),
    ];
    let update = tree_update(&nodes, window("Explorer"), None);
    let window = update_of(&update, ROOT);
    assert_eq!(window.children(), [update.nodes[0].0, control_id(own(1))]);
    assert_eq!(
        update_of(&update, control_id(own(1))).children(),
        [control_id(own(2)), control_id(own(5))]
    );
    assert_eq!(
        update_of(&update, control_id(own(2))).children(),
        [control_id(own(3)), control_id(own(4))]
    );
    assert_eq!(
        update_of(&update, control_id(own(5))).children(),
        [control_id(own(6)), control_id(own(7))]
    );
    assert!(update_of(&update, control_id(own(6))).children().is_empty());
}

/// The rows of a page a server sent and did not count say where they stand and leave out of how many, which counting those built would get wrong.
#[test]
fn a_grid_whose_rows_nobody_counted_says_no_count() {
    let uncounted = |id: u64, position: u32| {
        let mut row = row_at(id, position, 1);
        row.position.as_mut().unwrap().size = None;
        row
    };
    let nodes = [
        node(Some(1), Role::Grid, "Files"),
        inside(0, uncounted(2, 42)),
        inside(1, node(Some(3), Role::GridCell, "notes.txt")),
    ];
    let update = tree_update(&nodes, window("Explorer"), None);
    let grid = update_of(&update, control_id(own(1)));
    assert_eq!(grid.row_count(), None);
    assert_eq!(update_of(&update, control_id(own(2))).row_index(), Some(41));
}

/// A grid says how many rows it has from what its rows say, though only some are built, and how many columns from its widest row; each cell says its column and its row's place.
#[test]
fn a_grid_says_its_counts_and_each_cell_its_place() {
    let nodes = [
        node(Some(1), Role::Grid, "Files"),
        inside(0, row_at(2, 1, 501)),
        inside(1, node(Some(3), Role::ColumnHeader, "Name")),
        inside(1, node(Some(4), Role::ColumnHeader, "Size")),
        inside(0, row_at(5, 40, 501)),
        inside(4, node(Some(6), Role::GridCell, "notes.txt")),
        inside(4, node(Some(7), Role::GridCell, "4 KB")),
    ];
    let update = tree_update(&nodes, window("Explorer"), None);
    let grid = update_of(&update, control_id(own(1)));
    assert_eq!(grid.row_count(), Some(501));
    assert_eq!(grid.column_count(), Some(2));
    assert_eq!(update_of(&update, control_id(own(5))).row_index(), Some(39));
    let size = update_of(&update, control_id(own(7)));
    assert_eq!(size.column_index(), Some(1));
    assert_eq!(size.row_index(), Some(39));
    assert_eq!(
        update_of(&update, control_id(own(3))).column_index(),
        Some(0)
    );
    assert_eq!(update_of(&update, control_id(own(3))).row_index(), Some(0));
}

/// A grid whose rows say no place counts the rows it holds, and each row's place is its place among them.
#[test]
fn a_grid_of_rows_that_say_no_place_counts_them() {
    let nodes = [
        node(Some(1), Role::Grid, "Scores"),
        inside(0, node(Some(2), Role::Row, "")),
        inside(1, node(Some(3), Role::GridCell, "Ada")),
        inside(0, node(Some(4), Role::Row, "")),
        inside(3, node(Some(5), Role::GridCell, "Alan")),
    ];
    let update = tree_update(&nodes, window("Scores"), None);
    assert_eq!(update_of(&update, control_id(own(1))).row_count(), Some(2));
    assert_eq!(update_of(&update, control_id(own(4))).row_index(), Some(1));
    assert_eq!(update_of(&update, control_id(own(5))).row_index(), Some(1));
}

/// A grid whose rows stand in groups of rows counts and columns the rows inside them, which keep their places among all the grid's; each group is published as a row group named by its heading.
#[test]
fn a_grid_counts_the_rows_inside_its_groups_of_rows() {
    let nodes = [
        node(Some(1), Role::Grid, "Libraries"),
        inside(0, node(Some(2), Role::RowGroup, "Brushes")),
        inside(1, node(Some(3), Role::Row, "")),
        inside(2, node(Some(4), Role::GridCell, "Pencils")),
        inside(2, node(Some(5), Role::GridCell, "Remove Pencils")),
        inside(0, node(Some(6), Role::RowGroup, "Type")),
        inside(5, node(Some(7), Role::Row, "")),
        inside(6, node(Some(8), Role::GridCell, "Serif")),
    ];
    let update = tree_update(&nodes, window("Libraries"), None);
    let grid = update_of(&update, control_id(own(1)));
    assert_eq!(grid.row_count(), Some(2));
    assert_eq!(grid.column_count(), Some(2));
    let group = update_of(&update, control_id(own(6)));
    assert_eq!(group.role(), AkRole::RowGroup);
    assert_eq!(group.label(), Some("Type"));
    assert_eq!(update_of(&update, control_id(own(7))).row_index(), Some(1));
    assert_eq!(update_of(&update, control_id(own(8))).row_index(), Some(1));
}

/// A group of a list box's options under its heading is published as a group of that name around them, which says the size of their set, counted among the group's options alone.
#[test]
fn a_group_of_options_says_the_size_of_its_own_set() {
    let option = |id: u64, position: u32| AccessNode {
        position: Some(platform_core::SetPosition {
            level: NonZeroU32::MIN,
            position: NonZeroU32::new(position).unwrap(),
            size: NonZeroU32::new(2),
        }),
        ..node(Some(id), Role::Option, "Item")
    };
    let nodes = [
        node(Some(1), Role::ListBox, "Blend mode"),
        inside(0, node(None, Role::NamedGroup, "Darken")),
        inside(1, option(2, 1)),
        inside(1, option(3, 2)),
    ];
    let update = tree_update(&nodes, window("Window"), None);
    let group = update
        .nodes
        .iter()
        .map(|(_, node)| node)
        .find(|node| node.role() == AkRole::Group)
        .expect("the group is published");
    assert_eq!(group.label(), Some("Darken"));
    assert_eq!(group.size_of_set(), Some(2));
    assert_eq!(group.children(), [control_id(own(2)), control_id(own(3))]);
    assert_eq!(
        update_of(&update, control_id(own(1))).children().len(),
        1,
        "the list box holds the group, not the options"
    );
}

/// A list box says how many options it has from what its options say, which a virtualized list builds only some of; a tree whose rows sit at different levels in sets of different sizes leaves each row's set to its level.
#[test]
fn a_set_says_its_size_where_its_items_agree_on_it() {
    let item = |id: u64, role: Role, level: u32, position: u32, size: u32| AccessNode {
        position: Some(platform_core::SetPosition {
            level: NonZeroU32::new(level).unwrap(),
            position: NonZeroU32::new(position).unwrap(),
            size: NonZeroU32::new(size),
        }),
        ..node(Some(id), role, "Item")
    };
    let nodes = [
        node(Some(1), Role::ListBox, "Fruit"),
        inside(0, item(2, Role::Option, 1, 7, 300)),
        inside(0, item(3, Role::Option, 1, 8, 300)),
        node(Some(4), Role::Tree, "Files"),
        inside(3, item(5, Role::TreeItem, 1, 1, 2)),
        inside(3, item(6, Role::TreeItem, 2, 1, 5)),
    ];
    let update = tree_update(&nodes, window("Window"), None);
    assert_eq!(
        update_of(&update, control_id(own(1))).size_of_set(),
        Some(300)
    );
    assert_eq!(update_of(&update, control_id(own(4))).size_of_set(), None);
    assert_eq!(
        update_of(&update, control_id(own(3))).position_in_set(),
        Some(7)
    );
}

/// A node grafted from a nested tree keeps the focus id it is addressed by, wherever it now sits, and its active descendant still names it.
#[test]
fn a_nested_node_keeps_its_id_and_its_active_descendant() {
    let nodes = [
        AccessNode {
            focused: true,
            active_descendant: Some(own(3)),
            ..node(Some(1), Role::Tree, "Files")
        },
        inside(0, node(Some(3), Role::TreeItem, "src")),
    ];
    let update = tree_update(&nodes, window("Window"), None);
    assert_eq!(update.focus, control_id(own(1)));
    let tree = update_of(&update, control_id(own(1)));
    assert_eq!(tree.active_descendant(), Some(control_id(own(3))));
    assert_eq!(tree.children(), [control_id(own(3))]);
}

#[test]
fn every_role_said_from_outside_is_published_as_the_role_a_reader_knows() {
    for (role, expected) in [
        (Role::Group, AkRole::GenericContainer),
        (Role::Banner, AkRole::Banner),
        (Role::Navigation, AkRole::Navigation),
        (Role::Main, AkRole::Main),
        (Role::Complementary, AkRole::Complementary),
        (Role::ContentInfo, AkRole::ContentInfo),
        (Role::Article, AkRole::Article),
        (Role::Section, AkRole::Section),
        (Role::Form, AkRole::Form),
        (Role::Search, AkRole::Search),
        (Role::Heading(HeadingLevel::Four), AkRole::Heading),
        (Role::ListItem, AkRole::ListItem),
        (Role::Status, AkRole::Status),
        (Role::Log, AkRole::Log),
        (Role::Alert, AkRole::Alert),
    ] {
        assert!(role.is_annotatable(), "{role:?}");
        let update = tree_update(&[node(None, role.clone(), "Item")], window("Window"), None);
        let published = &update.nodes[0].1;
        assert_eq!(published.role(), expected, "{role:?}");
        let level = matches!(role, Role::Heading(_)).then_some(3);
        assert_eq!(published.level(), level, "{role:?}");
        let live = match role {
            Role::Status | Role::Log => Some(accesskit::Live::Polite),
            Role::Alert => Some(accesskit::Live::Assertive),
            _ => None,
        };
        assert_eq!(published.live(), live, "{role:?}");
    }
}

fn request(target: NodeId, action: Action, data: Option<ActionData>) -> ActionRequest {
    ActionRequest {
        action,
        target_tree: TreeId::ROOT,
        target_node: target,
        data,
    }
}

/// A slider claims the steps it answers, and a reader's step, or a number it writes, comes back as that action on the slider, within the bounds the slider reads between.
#[test]
fn a_slider_that_steps_claims_and_receives_its_steps() {
    let slider = AccessNode {
        value: Some(Value::from(
            NumericValue::new(0.0..=1.0, 0.5).expect("a reading within its range"),
        )),
        supports: ActionSupport {
            step: true,
            set_value: true,
            set_selection: false,
        },
        ..node(Some(9), Role::Slider, "Volume")
    };
    let still = node(Some(10), Role::Slider, "Balance");
    let nodes = [slider, still];
    let update = tree_update(&nodes, window("Mixer"), None);
    let (stepping, fixed) = (&update.nodes[0], &update.nodes[1]);
    assert!(stepping.1.supports_action(Action::Increment));
    assert!(stepping.1.supports_action(Action::Decrement));
    assert!(stepping.1.supports_action(Action::SetValue));
    assert!(!stepping.1.supports_action(Action::SetTextSelection));
    assert!(!fixed.1.supports_action(Action::Increment));
    assert!(fixed.1.supports_action(Action::ScrollIntoView));

    assert_eq!(
        requested_action(&request(stepping.0, Action::Increment, None), &nodes),
        Some((own(9), AccessAction::Increment))
    );
    assert_eq!(
        requested_action(&request(stepping.0, Action::Decrement, None), &nodes),
        Some((own(9), AccessAction::Decrement))
    );
    assert_eq!(
        requested_action(
            &request(
                stepping.0,
                Action::SetValue,
                Some(ActionData::NumericValue(0.75))
            ),
            &nodes
        ),
        Some((
            own(9),
            AccessAction::SetValue(Value::from(
                NumericValue::new(0.0..=1.0, 0.75).expect("a reading within its range")
            ))
        ))
    );
    assert_eq!(
        requested_action(&request(stepping.0, Action::SetValue, None), &nodes),
        None,
        "a value to set is part of the request"
    );
}

/// A field's text is read as a run a laid-out line, and the caret of the field holding the keyboard is placed in those runs: on the line break that ends a line, at the start of the next line once past it.
#[test]
fn a_field_publishes_its_text_as_runs_and_its_caret_in_them() {
    let field = AccessNode {
        value: Some(Value::Text("añil\nazul".into())),
        line_starts: vec![5],
        selection: Some(TextSelection {
            anchor: 4,
            focus: 6,
        }),
        supports: ActionSupport {
            step: false,
            set_value: true,
            set_selection: true,
        },
        ..node(Some(3), Role::MultilineTextInput, "Notes")
    };
    let update = tree_update(&[field], window("Form"), None);
    let ak = &update.nodes[0].1;
    assert_eq!(ak.value(), Some("añil\nazul"));
    assert!(ak.supports_action(Action::SetValue));
    assert!(ak.supports_action(Action::SetTextSelection));
    let runs: Vec<&Node> = ak
        .children()
        .iter()
        .map(|id| update_of(&update, *id))
        .collect();
    assert_eq!(
        runs.iter().map(|run| run.value()).collect::<Vec<_>>(),
        [Some("añil\n"), Some("azul")]
    );
    assert!(runs.iter().all(|run| run.role() == AkRole::TextRun));
    assert_eq!(runs[0].character_lengths(), [1, 2, 1, 1, 1]);

    let selection = ak.text_selection().expect("the caret is published");
    assert_eq!(selection.anchor.node, ak.children()[0]);
    assert_eq!(selection.anchor.character_index, 4);
    assert_eq!(selection.focus.node, ak.children()[1]);
    assert_eq!(selection.focus.character_index, 1);
}

/// A reader placing the caret names a run and a place in it; it comes back as the place in the whole text, and a reader writing the text hands it whole.
#[test]
fn a_reader_placing_a_fields_caret_names_a_place_in_its_text() {
    let field = AccessNode {
        value: Some(Value::Text("añil\nazul".into())),
        line_starts: vec![5],
        supports: ActionSupport {
            step: false,
            set_value: true,
            set_selection: true,
        },
        ..node(Some(3), Role::MultilineTextInput, "Notes")
    };
    let nodes = [field];
    let update = tree_update(&nodes, window("Form"), None);
    let (id, ak) = &update.nodes[0];
    let at = |run: usize, character_index: usize| TextPosition {
        node: ak.children()[run],
        character_index,
    };
    let placed = request(
        *id,
        Action::SetTextSelection,
        Some(ActionData::SetTextSelection(AkTextSelection {
            anchor: at(0, 1),
            focus: at(1, 2),
        })),
    );
    assert_eq!(
        requested_action(&placed, &nodes),
        Some((
            own(3),
            AccessAction::SetSelection(TextSelection {
                anchor: 1,
                focus: 7,
            })
        ))
    );
    let written = request(
        *id,
        Action::SetValue,
        Some(ActionData::Value("verde".into())),
    );
    assert_eq!(
        requested_action(&written, &nodes),
        Some((own(3), AccessAction::SetValue(Value::Text("verde".into()))))
    );
}

/// A line the width wrapped is a run of its own, as a line break makes one: a reader moves through the field line by line as it is drawn.
#[test]
fn a_soft_wrapped_field_publishes_a_run_per_line_it_is_drawn_in() {
    let field = AccessNode {
        value: Some(Value::Text("one two three".into())),
        line_starts: vec![4, 8],
        selection: Some(TextSelection {
            anchor: 8,
            focus: 8,
        }),
        ..node(Some(3), Role::MultilineTextInput, "Notes")
    };
    let update = tree_update(&[field], window("Form"), None);
    let ak = &update.nodes[0].1;
    let runs: Vec<Option<&str>> = ak
        .children()
        .iter()
        .map(|id| update_of(&update, *id).value())
        .collect();
    assert_eq!(runs, [Some("one "), Some("two "), Some("three")]);
    let caret = ak.text_selection().expect("the caret is published").focus;
    assert_eq!(
        caret.node,
        ak.children()[2],
        "past a wrap, on the next line"
    );
    assert_eq!(caret.character_index, 0);
}

/// An empty field is still a run a reader can put the caret in.
#[test]
fn an_empty_field_has_one_empty_run() {
    let field = AccessNode {
        value: Some(Value::Text("".into())),
        selection: Some(TextSelection {
            anchor: 0,
            focus: 0,
        }),
        ..node(Some(3), Role::TextInput, "Search")
    };
    let update = tree_update(&[field], window("Form"), None);
    let ak = &update.nodes[0].1;
    assert_eq!(ak.children().len(), 1);
    assert_eq!(update_of(&update, ak.children()[0]).value(), Some(""));
    assert_eq!(
        ak.text_selection()
            .map(|selection| selection.focus.character_index),
        Some(0)
    );
}

/// AccessKit counts a heading's level from zero and a reader from one, so the level published is the one the terminal reading says, one lower.
#[test]
fn every_heading_is_published_at_the_level_a_reader_says() {
    for level in HeadingLevel::ALL {
        let heading = node(None, Role::Heading(level), "Title");
        let update = tree_update(std::slice::from_ref(&heading), window("Window"), None);
        let published = update.nodes[0].1.level().map(|level| level + 1);
        assert_eq!(
            platform_core::accessibility::transcript(&[heading]),
            format!("Title, heading, level {}", published.unwrap_or_default()),
            "{level:?}"
        );
        assert_eq!(published, Some(usize::from(level.get())), "{level:?}");
    }
}

/// A touch to explore, and the highlight a reader draws, are in the screen's own pixels: on a dense screen the control under a finger is the one drawn there, not the one its logical position would name at one pixel per point.
#[test]
fn a_touch_lands_on_the_control_drawn_under_it_at_the_windows_scale() {
    let mut back = node(Some(1), Role::Button, "Back");
    back.rect = Rect::new(0.0, 0.0, 100.0, 40.0);
    let mut next = node(Some(2), Role::Button, "Next");
    next.rect = Rect::new(100.0, 0.0, 100.0, 40.0);
    let touched = |scale_factor: f64, x: f64, y: f64| {
        let tree = accesskit_consumer::Tree::new(
            tree_update(
                &[back.clone(), next.clone()],
                WindowFrame {
                    scale_factor,
                    ..window("Steps")
                },
                None,
            ),
            true,
        );
        let window = tree.state().root();
        window
            .node_at_point(
                window.transform().inverse() * accesskit::Point::new(x, y),
                &accesskit_consumer::common_filter,
            )
            .and_then(|node| node.label())
    };

    assert_eq!(touched(3.0, 150.0, 60.0).as_deref(), Some("Back"));
    assert_eq!(touched(3.0, 450.0, 60.0).as_deref(), Some("Next"));
    assert_eq!(touched(1.0, 150.0, 20.0).as_deref(), Some("Next"));
}

/// A touch between the controls is on the window, which a reader names, and one past the window's edge is on nothing of it.
#[test]
fn the_window_spans_the_screen_it_is_shown_on() {
    let mut save = node(Some(1), Role::Button, "Save");
    save.rect = Rect::new(0.0, 0.0, 100.0, 40.0);
    let tree = accesskit_consumer::Tree::new(
        tree_update(
            &[save],
            WindowFrame {
                title: "Editor",
                size: Size::new(400.0, 800.0),
                scale_factor: 2.5,
            },
            None,
        ),
        true,
    );
    let window = tree.state().root();
    let touched = |x: f64, y: f64| {
        window
            .node_at_point(
                window.transform().inverse() * accesskit::Point::new(x, y),
                &accesskit_consumer::common_filter,
            )
            .and_then(|node| node.label())
    };

    assert_eq!(touched(50.0, 50.0).as_deref(), Some("Save"));
    assert_eq!(touched(900.0, 1900.0).as_deref(), Some("Editor"));
    assert_eq!(touched(1100.0, 1900.0), None);
}

/// With no reader attached the adapter never asks for the tree, and the window must not have assembled it.
#[test]
fn a_window_no_reader_is_attached_to_builds_no_snapshot() {
    let mut tree = PublishedTree::default();
    let mut built = 0;
    tree.publish(
        || {
            built += 1;
            (vec![node(Some(7), Role::Button, "Save")], None)
        },
        window("Editor"),
        |_build| {},
    );

    assert_eq!(built, 0);
}

/// Once a reader is attached each frame's tree is published, and a request naming a control reaches it.
#[test]
fn a_window_a_reader_is_attached_to_publishes_after_each_frame() {
    let mut tree = PublishedTree::default();
    let mut published = Vec::new();
    for label in ["Save", "Saved"] {
        tree.publish(
            || (vec![node(Some(7), Role::Button, label)], None),
            window("Editor"),
            |build| published.push(build()),
        );
    }

    let names: Vec<_> = published
        .iter()
        .map(|update| update.nodes[0].1.label().unwrap().to_owned())
        .collect();
    assert_eq!(names, ["Save", "Saved"]);
    let press = ActionRequest {
        action: Action::Click,
        target_tree: TreeId::ROOT,
        target_node: NodeId(7),
        data: None,
    };
    assert_eq!(
        tree.requested_action(&press).map(|(id, _)| id),
        Some(own(7))
    );
}

/// What the AccessKit adapters announce as `updates` are applied one after another: the words of each live node added with some, and of each live node whose words changed or whose region starts to announce, which all of them but one take for a change.
fn announced(updates: Vec<TreeUpdate>) -> Vec<String> {
    fn words(node: &accesskit_consumer::NodeRef) -> Option<String> {
        match node.label_comes_from_value() {
            true => node.value(),
            false => node.label(),
        }
    }
    struct Heard(Vec<String>);
    impl accesskit_consumer::TreeChangeHandler for Heard {
        fn node_added(&mut self, node: &accesskit_consumer::NodeRef) {
            if node.live() != AkLive::Off
                && let Some(name) = words(node)
            {
                self.0.push(name);
            }
        }
        fn node_updated(
            &mut self,
            old: &accesskit_consumer::NodeRef,
            new: &accesskit_consumer::NodeRef,
        ) {
            if new.live() != AkLive::Off
                && (words(new) != words(old) || new.live() != old.live())
                && let Some(name) = words(new)
            {
                self.0.push(name);
            }
        }
        fn focus_moved(
            &mut self,
            _: Option<&accesskit_consumer::NodeRef>,
            _: Option<&accesskit_consumer::NodeRef>,
        ) {
        }
        fn node_removed(&mut self, _: &accesskit_consumer::NodeRef) {}
    }
    let mut updates = updates.into_iter();
    let mut tree = accesskit_consumer::Tree::new(updates.next().expect("a first tree"), true);
    let mut heard = Heard(Vec::new());
    for update in updates {
        tree.update_and_process_changes(update, &mut heard);
    }
    heard.0
}

fn status_at(words: &str, utterance: Option<Utterance>) -> Vec<AccessNode> {
    let list = node(None, Role::List, "Folders");
    let status = AccessNode {
        utterance,
        ..node(None, Role::Status, words)
    };
    vec![list, status]
}

/// A step refused at the end of a list says "Position 4 of 4" again, as a saying of its own: every adapter announces it, though the words are the ones the status held.
#[test]
fn a_live_region_saying_the_same_words_again_is_announced_again() {
    let first = Utterance::FIRST;
    let heard = announced_showing(vec![
        status_at("Position 3 of 4", Some(first)),
        status_at("Position 4 of 4", Some(first.next())),
        status_at("Position 4 of 4", Some(first.next().next())),
    ]);

    assert_eq!(heard, ["Position 4 of 4", "Position 4 of 4"]);
}

/// A frame drawn again with nothing said anew announces nothing: only a new saying is heard.
#[test]
fn a_live_region_drawn_again_at_the_same_saying_is_not_announced() {
    let said = Some(Utterance::FIRST.next());
    let heard = announced_showing(vec![
        status_at("Position 4 of 4", said),
        status_at("Position 4 of 4", said),
    ]);

    assert!(heard.is_empty(), "announced {heard:?}");
}

/// A region that counts no sayings is announced as its words change, and only then.
#[test]
fn a_live_region_counting_no_sayings_is_announced_as_its_words_change() {
    let heard = announced_showing(vec![
        status_at("Saving", None),
        status_at("Saved", None),
        status_at("Saved", None),
    ]);

    assert_eq!(heard, ["Saved"]);
}

/// What is announced as a window shows each of `frames` in turn.
fn announced_showing(frames: Vec<Vec<AccessNode>>) -> Vec<String> {
    let mut tree = PublishedTree::default();
    let mut updates = Vec::new();
    for nodes in frames {
        tree.publish(
            || (nodes, None),
            window("Conversation"),
            |build| updates.push(build()),
        );
    }
    announced(updates)
}

/// A log holding a reply of `paragraphs`, silent or not.
fn reply(paragraphs: &[&str], silent: bool) -> Vec<AccessNode> {
    let within = |parent, silent, node| AccessNode {
        parent: Some(parent),
        silent,
        ..node
    };
    let mut nodes = vec![
        node(None, Role::Log, "Conversation"),
        within(0, silent, node(None, Role::Article, "Reply")),
    ];
    nodes.extend(
        paragraphs
            .iter()
            .map(|words| within(1, silent, node(None, Role::Label, words))),
    );
    nodes
}

/// An answer that arrives in a log is read again with each word it gains, unless the reply says it is still being written.
#[test]
fn text_growing_in_a_log_is_announced_unless_it_is_silent() {
    let grows = |silent| {
        announced_showing(vec![
            reply(&["The"], silent),
            reply(&["The answer"], silent),
            reply(&["The answer", "And why"], silent),
        ])
    };
    assert_eq!(grows(false), ["The answer", "And why"]);
    assert!(grows(true).is_empty());
}

/// The end of the silence says nothing of what was written in it, on any platform; what changes or arrives from then on is announced.
#[test]
fn what_was_written_in_silence_is_not_announced_as_the_silence_ends() {
    let written = ["The answer", "And why"];
    let ended = vec![
        reply(&["The"], true),
        reply(&written, true),
        reply(&written, false),
        reply(&written, false),
    ];
    assert!(announced_showing(ended.clone()).is_empty());

    let mut amended = ended;
    amended.push(reply(&["The answer", "And why, in short"], false));
    amended.push(reply(
        &["The answer", "And why, in short", "Sources"],
        false,
    ));
    assert_eq!(announced_showing(amended), ["And why, in short", "Sources"]);
}
