use telar::backend::{LocalTree, PanelAsk, PanelBlock, read_panels};
use telar::testing::{HeadlessPlatform, PlayResult, Query, Scoped, Visitor, by_role, mount, texts};
use telar::{AccessNode, ComponentList, CurrentKind, HeadingLevel, Insets, Link, Location, Role};

use crate::core::contents::Section;
use crate::core::section_page::{SectionPageProps, section_page};
use crate::core::theme::SandboxTheme;

const DESKTOP: (u32, u32) = (1200, 900);
const SMALL_WINDOW: (u32, u32) = (560, 700);
const PHONE: (u32, u32) = (393, 800);

/// Someone who has just opened the application in English, in a window of `size`. The address names the language, so it decides whatever another application in this process last stored.
fn visitor_at((width, height): (u32, u32)) -> Result<Visitor, telar::testing::PlayError> {
    let address = Location::root().with_locale(telar::locale_tag!("en"));
    Visitor::on(
        HeadlessPlatform::new(width, height).with_location([address]),
        crate::application(),
    )
}

fn read(tree: &ComponentList) -> Vec<AccessNode> {
    telar::inspect::snapshot(&tree.commands())
}

/// The link to the section titled `title`, which only the contents have.
fn section(title: &str) -> Query {
    by_role(Role::Link(Link::default())).named(title)
}

/// The title of the page on screen.
fn page_title(title: &str) -> Query {
    by_role(Role::Heading(HeadingLevel::One)).named(title)
}

/// What opens the contents where they are kept in a drawer.
fn contents() -> Query {
    by_role(Role::Button).named("Contents")
}

fn select(name: &str) -> Query {
    by_role(Role::ComboBox).named(name)
}

fn sections_offered(visitor: &Visitor) -> usize {
    let titles = visitor.within(|| {
        Section::all()
            .map(|section| section.title())
            .collect::<Vec<_>>()
    });
    titles
        .iter()
        .filter(|title| !visitor.find_all(&section(title)).is_empty())
        .count()
}

/// Looks a section up, reads its page and changes the theme, in a window narrow enough to keep its contents in a drawer.
#[test]
fn a_visitor_goes_through_the_whole_application() -> PlayResult {
    let mut visitor = visitor_at(SMALL_WINDOW)?;
    visitor.expect_inside(page_title("Rows and columns"), by_role(Role::Main))?;

    visitor.click(contents())?;
    visitor.type_text(by_role(Role::TextInput).named("Search"), "borders")?;
    visitor.expect_absent(section("Rows and columns"))?;
    visitor.click(section("Boxes and borders"))?;
    visitor.expect_inside(page_title("Boxes and borders"), by_role(Role::Main))?;
    visitor.expect_expanded(contents(), false)?;

    visitor.click(select("Theme"))?;
    visitor.click(by_role(Role::Option).named("Midnight"))?;
    visitor.expect_value(select("Theme"), "Midnight")?;
    visitor.expect(page_title("Boxes and borders"))
}

#[test]
fn choosing_a_section_in_the_contents_shows_its_page() -> PlayResult {
    let mut visitor = visitor_at(DESKTOP)?;
    visitor.expect(page_title("Rows and columns"))?;
    visitor.click(section("Boxes and borders"))?;
    visitor.expect(page_title("Boxes and borders"))?;
    let chosen = visitor.find(&section("Boxes and borders"))?;
    assert_eq!(chosen.current, Some(CurrentKind::Page));
    Ok(())
}

#[test]
fn searching_the_contents_offers_only_the_sections_it_finds() -> PlayResult {
    let mut visitor = visitor_at(DESKTOP)?;
    visitor.type_text(by_role(Role::TextInput).named("Search"), "furigana")?;
    visitor.expect(section("Ruby"))?;
    assert_eq!(sections_offered(&visitor), 1);
    Ok(())
}

#[test]
fn the_theme_and_the_language_are_chosen_in_the_top_bar() -> PlayResult {
    let mut visitor = visitor_at(DESKTOP)?;
    visitor.click(select("Theme"))?;
    visitor.click(by_role(Role::Option).named("Midnight"))?;
    visitor.expect_value(select("Theme"), "Midnight")?;

    visitor.click(select("Language"))?;
    visitor.click(by_role(Role::Option).named("Español"))?;
    visitor.expect(page_title("Filas y columnas"))?;
    visitor.expect(section("Cajas y bordes"))
}

#[test]
fn a_right_to_left_language_puts_the_contents_on_the_right() -> PlayResult {
    let mut visitor = visitor_at(DESKTOP)?;
    let sides = |visitor: &Visitor| {
        let navigation = visitor.find(&by_role(Role::Navigation))?.rect.x;
        let main = visitor.find(&by_role(Role::Main))?.rect.x;
        Ok::<_, telar::testing::PlayError>((navigation, main))
    };
    let (navigation, main) = sides(&visitor)?;
    assert!(navigation < main, "the contents lead under LTR");

    visitor.click(select("Language"))?;
    visitor.click(by_role(Role::Option).named("العربية"))?;
    let (navigation, main) = sides(&visitor)?;
    assert!(navigation > main, "and stand on the right under RTL");
    Ok(())
}

/// On a phone the contents are a drawer: shut, a reader is told the page and the Contents button and nothing of the contents; open, the contents are offered and the page is not.
#[test]
fn a_phone_reads_the_contents_only_while_the_drawer_is_open() -> PlayResult {
    let mut visitor = visitor_at(PHONE)?;
    visitor.expect_expanded(contents(), false)?;
    assert_eq!(sections_offered(&visitor), 0);
    visitor.expect(by_role(Role::Main))?;

    visitor.click(contents())?;
    visitor.expect_absent(by_role(Role::Main))?;
    visitor.expect(section("Rows and columns"))
}

/// A reader activating a section in the open drawer sends no event the shell could act on, yet the next frame shows that section and the drawer shut, as a tap on it does.
#[test]
fn a_section_a_reader_activates_in_the_drawer_shows_and_shuts_the_drawer() -> PlayResult {
    let mut visitor = visitor_at(PHONE)?;
    visitor.click(contents())?;
    let sizing = visitor
        .find(&section("Sizing and grid"))?
        .id
        .expect("the section can be acted on");

    assert!(
        visitor.within(|| telar::focus::perform(sizing.id, telar::focus::AccessAction::Activate))
    );
    visitor.settle()?;

    visitor.expect(page_title("Sizing and grid"))?;
    visitor.expect_expanded(contents(), false)?;
    assert_eq!(sections_offered(&visitor), 0);
    Ok(())
}

/// On a phone the system draws its status bar over the top of the window; the top bar and the page start below it, and follow it when it changes.
#[test]
fn a_phone_keeps_the_shell_clear_of_the_system_bars() -> PlayResult {
    let bars = Insets::new(40.0, 0.0, 24.0, 0.0);
    let mut visitor = visitor_at(PHONE)?;
    visitor.within(|| telar::backend::set_safe_area_insets(bars));
    visitor.settle()?;

    let buttons = visitor.find_all(&by_role(Role::Button));
    assert!(!buttons.is_empty());
    assert!(
        buttons.iter().all(|button| button.rect.y >= bars.top),
        "{buttons:#?}"
    );
    Ok(())
}

/// The shell crosses from wide to narrow and back as its window is resized, showing the page at every size.
#[test]
fn the_shell_follows_its_window_across_every_breakpoint() -> PlayResult {
    let mut visitor = visitor_at(DESKTOP)?;
    for (width, is_wide) in [(380.0, false), (1000.0, true), (360.0, false)] {
        visitor.resize(width, 720.0)?;
        visitor.expect(page_title("Rows and columns"))?;
        assert_eq!(sections_offered(&visitor) > 0, is_wide, "at {width}");
    }
    Ok(())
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
    let button = read(tree)
        .into_iter()
        .find(|node| node.role == Role::Button && node.name == name)
        .and_then(|node| node.id)
        .expect("the page has the button");
    assert!(telar::focus::perform(
        button.id,
        telar::focus::AccessAction::Activate
    ));
    telar::relayout_if_dirty();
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

/// A page written in `.rsx` runs as the Rust generated from it, whose lines nobody wrote.
#[test]
fn work_a_page_starts_is_told_in_the_devtools_by_the_rsx_it_is_written_in() {
    let any_tree_of_an_application = LocalTree::new(|| {
        let empty = telar::Container::new(telar::LayoutStyle::new(), Vec::new());
        telar::box_item(empty.expect("an empty box builds"))
    });
    drop(any_tree_of_an_application);
    let tree = page_of(Section::BackgroundWork);
    press_button(&tree, "Compute");

    let listed = read_panels(&PanelAsk::default()).answer.panels;
    let tasks = listed
        .iter()
        .find(|panel| panel.title == "Background tasks");
    let read = read_panels(&PanelAsk {
        shown: Some(tasks.expect("the page started one").key),
        open_row: None,
    });
    let report = read.answer.shown.expect("it is registered");
    let Some(PanelBlock::Table(table)) = report.blocks.first() else {
        panic!("what runs comes first: {report:?}");
    };
    assert_eq!(
        table.rows[0].cells[0],
        "features/platform/background_work/one_result.rsx".into()
    );
}
