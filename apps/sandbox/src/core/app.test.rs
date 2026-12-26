use platform_core::{Delivery, PointerButton, PointerSource};
use telar::testing::{Scoped, mount, texts};
use telar::{AccessNode, App, ComponentList, Event, HeadingLevel, Insets, Role};

use super::SandboxRoot;
use crate::core::contents::Section;
use crate::core::section_page::{SectionPageProps, section_page};
use crate::core::theme::SandboxTheme;
use crate::nav::{center, has_ancestor_with_role, section_center, section_link};

const DESKTOP: (u32, u32) = (1200, 900);
const PHONE: (u32, u32) = (393, 800);

/// Resizes the window as a runner does: the surface's size first, which the shell's breakpoint reads, then the event.
fn resize(tree: &mut ComponentList, (width, height): (u32, u32)) {
    telar::backend::set_surface_size(telar::Size::new(width as f32, height as f32));
    tree.on_event(&Event::WindowResized { width, height });
    telar::relayout_if_dirty();
}

fn shell_at((width, height): (u32, u32)) -> Scoped<ComponentList> {
    telar::set_theme(SandboxTheme::modern());
    mount(|| SandboxRoot.root(), width, height)
}

fn read(tree: &ComponentList) -> Vec<AccessNode> {
    telar::inspect::snapshot(&tree.commands())
}

fn tap(tree: &mut ComponentList, node: &AccessNode) {
    tap_at(tree, center(node));
}

fn tap_at(tree: &mut ComponentList, (x, y): (f64, f64)) {
    tree.on_event(&Event::PointerPressed {
        x,
        y,
        button: PointerButton::Primary,
        source: PointerSource::Touch { id: 0 },
        count: None,
    });
    tree.on_event(&Event::PointerReleased {
        x,
        y,
        button: PointerButton::Primary,
        source: PointerSource::Touch { id: 0 },
        delivery: Delivery::Direct,
    });
    telar::relayout_if_dirty();
}

/// Does to `node` what a reader's activation does: chooses a row, presses a button.
fn activate(node: &AccessNode) {
    let id = node.id.expect("the node can be acted on");
    assert!(telar::focus::perform(
        id.id,
        telar::focus::AccessAction::Activate
    ));
    telar::relayout_if_dirty();
}

fn named<'a>(nodes: &'a [AccessNode], role: Role, name: &str) -> Option<&'a AccessNode> {
    nodes
        .iter()
        .find(|node| node.role == role && node.name == name)
}

/// The title of the section on screen: the one level-one heading a reader finds in the main region.
fn page_title(nodes: &[AccessNode]) -> Option<String> {
    nodes
        .iter()
        .find(|node| {
            node.role == Role::Heading(HeadingLevel::One)
                && has_ancestor_with_role(nodes, node.parent, Role::Main)
        })
        .map(|node| node.name.clone())
}

fn sections_offered(nodes: &[AccessNode]) -> usize {
    Section::all()
        .filter(|section| section_link(nodes, &section.title()).is_some())
        .count()
}

fn menu_button(nodes: &[AccessNode]) -> &AccessNode {
    named(nodes, Role::Button, "Contents").expect("a phone shows a Contents button")
}

#[test]
fn choosing_a_section_in_the_contents_shows_its_page() {
    let mut tree = shell_at(DESKTOP);
    let before = read(&tree);
    assert_eq!(page_title(&before).as_deref(), Some("Rows and columns"));

    let boxes = section_center(&tree, "Boxes and borders");
    tap_at(&mut tree, boxes);

    let after = read(&tree);
    assert_eq!(page_title(&after).as_deref(), Some("Boxes and borders"));
    let chosen = section_link(&after, "Boxes and borders").expect("still offered");
    assert_eq!(chosen.current, Some(telar::CurrentKind::Page));
}

#[test]
fn searching_the_contents_offers_only_the_sections_it_finds() {
    let tree = shell_at(DESKTOP);
    let field = named(&read(&tree), Role::TextInput, "Search")
        .and_then(|node| node.id)
        .expect("the sidebar has a search field");
    assert!(telar::focus::perform(
        field.id,
        telar::focus::AccessAction::SetValue(telar::Value::Text("furigana".into()))
    ));
    telar::relayout_if_dirty();

    let found = read(&tree);
    assert!(section_link(&found, "Ruby").is_some(), "{found:#?}");
    assert_eq!(sections_offered(&found), 1, "{found:#?}");
}

#[test]
fn the_theme_and_the_language_are_chosen_in_the_top_bar() {
    crate::core::theme::register_modes();
    telar::set_locale(telar::locale_tag!("en"));
    let mut tree = shell_at(DESKTOP);
    let banner = |nodes: &[AccessNode], name: &str| {
        named(nodes, Role::ComboBox, name)
            .cloned()
            .unwrap_or_else(|| panic!("the top bar has a {name} select"))
    };

    let theme = banner(&read(&tree), "Theme");
    tap(&mut tree, &theme);
    let midnight = named(&read(&tree), Role::Option, "Midnight")
        .expect("the theme select offers every mode")
        .clone();
    activate(&midnight);
    assert_eq!(
        banner(&read(&tree), "Theme").value,
        Some(telar::Value::Text("Midnight".into()))
    );

    let language = banner(&read(&tree), "Language");
    tap(&mut tree, &language);
    let spanish = named(&read(&tree), Role::Option, "Español")
        .expect("the language select offers every locale")
        .clone();
    activate(&spanish);
    let after = read(&tree);
    telar::set_locale(telar::locale_tag!("en"));
    assert_eq!(page_title(&after).as_deref(), Some("Filas y columnas"));
    assert!(section_link(&after, "Cajas y bordes").is_some());
}

#[test]
fn a_right_to_left_language_puts_the_contents_on_the_right() {
    telar::follow_locale_direction();
    telar::set_locale(telar::locale_tag!("en"));
    let mut tree = shell_at(DESKTOP);
    let sides = |tree: &ComponentList| {
        let nodes = read(tree);
        let navigation = nodes
            .iter()
            .find(|node| node.role == Role::Navigation)
            .expect("the sidebar is a navigation region")
            .rect;
        let main = nodes
            .iter()
            .find(|node| node.role == Role::Main)
            .expect("the page is the main region")
            .rect;
        (navigation.x, main.x)
    };
    let (navigation, main) = sides(&tree);
    assert!(navigation < main, "the contents lead under LTR");

    telar::set_locale(telar::locale_tag!("ar"));
    resize(&mut tree, DESKTOP);
    let (navigation, main) = sides(&tree);
    telar::set_locale(telar::locale_tag!("en"));
    assert!(navigation > main, "and stand on the right under RTL");
}

/// On a phone the contents are a drawer: shut, a reader is told the page and the Contents button and nothing of the contents; open, the contents are offered and the page is not.
#[test]
fn a_phone_reads_the_contents_only_while_the_drawer_is_open() {
    let mut tree = shell_at(PHONE);
    let shut = read(&tree);
    assert_eq!(menu_button(&shut).expanded, Some(false));
    assert_eq!(sections_offered(&shut), 0, "{shut:#?}");
    assert!(shut.iter().any(|node| node.role == Role::Main));

    tap(&mut tree, menu_button(&shut));
    let open = read(&tree);
    assert!(!open.iter().any(|node| node.role == Role::Main));
    assert!(sections_offered(&open) > 0, "{open:#?}");
    assert!(section_link(&open, "Rows and columns").is_some());
}

/// A reader activating a section in the open drawer sends no event the shell could act on, yet the next frame shows that section and the drawer shut, as a tap on it does.
#[test]
fn a_section_a_reader_activates_in_the_drawer_shows_and_shuts_the_drawer() {
    let mut tree = shell_at(PHONE);
    let menu = menu_button(&read(&tree)).clone();
    tap(&mut tree, &menu);
    let open = read(&tree);
    let sizing = section_link(&open, "Sizing and grid")
        .and_then(|node| node.id)
        .expect("the drawer offers the section");

    assert!(telar::focus::perform(
        sizing.id,
        telar::focus::AccessAction::Activate
    ));
    telar::relayout_if_dirty();

    let after = read(&tree);
    assert_eq!(page_title(&after).as_deref(), Some("Sizing and grid"));
    assert_eq!(menu_button(&after).expanded, Some(false));
    assert_eq!(sections_offered(&after), 0, "{after:#?}");
}

fn every_button_is_below(nodes: &[AccessNode], top: f32) -> bool {
    nodes
        .iter()
        .filter(|node| node.role == Role::Button)
        .all(|node| node.rect.y >= top)
}

/// On a phone the system draws its status bar over the top of the window; the top bar and the page start below it, and follow it when it changes.
#[test]
fn a_phone_keeps_the_shell_clear_of_the_system_bars() {
    let bars = Insets::new(40.0, 0.0, 24.0, 0.0);
    telar::backend::set_safe_area_insets(Insets::default());
    let tree = shell_at(PHONE);
    telar::backend::set_safe_area_insets(bars);
    telar::relayout_if_dirty();

    let shown = read(&tree);
    telar::backend::set_safe_area_insets(Insets::default());
    assert!(every_button_is_below(&shown, bars.top), "{shown:#?}");
}

fn page_of(section: Section) -> Scoped<ComponentList> {
    telar::reset_layout_runtime();
    telar::set_theme(SandboxTheme::modern());
    mount(
        || {
            section_page(SectionPageProps::props().section(section).build())
                .expect("the section builds")
        },
        900,
        700,
    )
}

/// Every control a section shows has a name for a reader to say, so none is announced as a bare "slider" or "edit box".
#[test]
fn every_control_of_every_section_is_named() {
    for section in Section::all() {
        let tree = page_of(section);
        let unnamed: Vec<_> = read(&tree)
            .into_iter()
            .filter(|node| node.id.is_some() && node.name.is_empty())
            .map(|node| node.role)
            .collect();
        assert!(unnamed.is_empty(), "{section:?}: {unnamed:?}");
    }
}

/// A section draws every line it draws when shown first, whatever section was shown before it: a page left running past its replacement writes onto the next page's nodes, which reuse its node ids.
#[test]
fn a_section_draws_the_same_whichever_section_was_shown_before_it() {
    let shown_first = std::thread::spawn(|| texts(&page_of(Section::Gradients)))
        .join()
        .expect("the section draws on a thread of its own");

    drop(page_of(Section::Boxes));
    let shown_after_another = texts(&page_of(Section::Gradients));

    assert_eq!(shown_after_another, shown_first);
}

/// The links in the bar marked current, by where they go.
fn current_links(tree: &ComponentList) -> Vec<telar::Destination> {
    tree.commands()
        .iter()
        .filter_map(|command| match command {
            telar::DrawCommand::PushElement { element } => element
                .semantics
                .role
                .link()
                .filter(|_| element.semantics.current)
                .and_then(|link| link.destination.clone()),
            _ => None,
        })
        .collect()
}

/// The example is built inside the scroll its page is shown in, so its bar reads that scroll: following the link to a place brings it under the bar, and the link to it becomes the current one.
#[test]
fn the_current_place_example_marks_the_link_to_the_place_under_its_bar() {
    telar::backend::receive_location_history(vec![telar::Location::root()]);
    let tree = page_of(Section::CurrentPlace);
    assert_eq!(
        current_links(&tree),
        [],
        "the page's heading is under the bar"
    );

    assert!(telar::follow_link(&telar::page_anchor("place-usage")));
    telar::relayout_if_dirty();
    assert_eq!(current_links(&tree), [telar::page_anchor("place-usage")]);
}

/// Lets whatever the page started on other threads come back, as the frames of a window would.
fn finish_background_work() {
    while !telar::running_tasks().is_empty() {
        std::thread::sleep(std::time::Duration::from_millis(5));
        telar::backend::drain_tasks();
    }
    telar::relayout_if_dirty();
}

fn press_button(tree: &ComponentList, name: &str) {
    let nodes = read(tree);
    activate(named(&nodes, Role::Button, name).expect("the page has the button"));
}

fn is_announced(tree: &ComponentList, name: &str) -> bool {
    read(tree).iter().any(|node| node.name == name)
}

#[test]
fn a_scan_started_again_counts_only_what_the_new_one_finds() {
    let tree = page_of(Section::BackgroundWork);
    press_button(&tree, "Scan");
    press_button(&tree, "Scan");
    assert!(is_announced(&tree, "Scanning"));
    finish_background_work();

    assert!(telar::testing::find_text(&tree, "18 crates"));
    assert!(!is_announced(&tree, "Scanning"));
}

#[test]
fn a_computation_started_again_is_busy_until_the_new_one_answers() {
    let tree = page_of(Section::BackgroundWork);
    press_button(&tree, "Compute");
    press_button(&tree, "Compute");
    assert!(is_announced(&tree, "Computing"));
    assert_eq!(telar::running_tasks().len(), 1);
    finish_background_work();

    assert!(telar::testing::find_text(&tree, "2000001000000"));
    assert!(!is_announced(&tree, "Computing"));
}
