[logic]
use telar::preview::{by_role, by_text};
use telar::{Key, Link, Location, NamedKey, Role};

fn page(path: &[&str]) -> Location {
    path.iter().fold(Location::root(), |location, segment| {
        location.segment(*segment)
    })
}

fn link(name: &str) -> telar::preview::Query {
    by_role(Role::Link(Link::default())).named(name)
}

/// The projects the menu on the project's crumb moves to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, telar::PreviewArg)]
enum Project {
    BrandRefresh,
    Onboarding,
    Pricing,
}

fn named(project: Project) -> &'static str {
    match project {
        Project::BrandRefresh => "Brand refresh",
        Project::Onboarding => "Onboarding",
        Project::Pricing => "Pricing",
    }
}

[previews "Navigation/Breadcrumb" layout:centered]
The path to the page shown, a level of it per crumb: the levels above it link to their pages, and the last is the page shown, heard as the current page. When the crumbs do not all fit, the first and the last ones stay and a button in place of the others opens a menu of them. Use `tabs` or a `navigation_menu` to move between pages side by side instead: a breadcrumb only goes up.

[preview "Default" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
breadcrumb label:"Breadcrumb" size:regular
    breadcrumb_item label:"Home" to:(page(&[]))
    breadcrumb_item label:"Components" to:(page(&["components"]))
    breadcrumb_item label:"Breadcrumb"

[play]
canvas.expect(by_role(Role::Navigation).named("Breadcrumb"))?;
canvas.expect(by_role(Role::List))?;
canvas.expect_current(by_role(Role::ListItem).named("Breadcrumb"), true)?;
canvas.expect_absent(link("Breadcrumb"))?;
canvas.click(link("Components"))?;
canvas.expect_followed(page(&["components"]))?;
canvas.click_outside(link("Components"))?;
canvas.tab()?;
canvas.expect_focused(link("Home"))?;
canvas.tab()?;
canvas.expect_focused(link("Components"))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_followed(page(&["components"]))?;
canvas.expect_accessible()?;

[preview "Custom separator" matrix:themes]
breadcrumb label:"Asset path"
    text "/" slot:"separator"
    breadcrumb_item label:"Assets" to:(page(&["assets"]))
    breadcrumb_item label:"Icons" to:(page(&["assets", "icons"]))
    breadcrumb_item label:"arrow-left.svg"

[play]
canvas.expect(link("Icons"))?;
canvas.expect_current(by_role(Role::ListItem).named("arrow-left.svg"), true)?;
canvas.expect_absent(by_text("/"))?;
canvas.expect_accessible()?;

[preview "A crumb with a menu" signals(project:Project::BrandRefresh) tags:[stateful] matrix:themes]
breadcrumb label:"Breadcrumb"
    breadcrumb_item label:"Projects" to:(page(&["projects"]))
    menu
        breadcrumb_item slot:"trigger" label:(named($project))
        item label:"Brand refresh" selected:(project.is(Project::BrandRefresh)) toggle:ItemToggle::Radio
        item label:"Onboarding" selected:(project.is(Project::Onboarding)) toggle:ItemToggle::Radio
        item label:"Pricing" selected:(project.is(Project::Pricing)) toggle:ItemToggle::Radio
    breadcrumb_item label:"Frame 1"

[play]
let project = by_role(Role::Button).named("Brand refresh");
canvas.expect_expanded(project.clone(), false)?;
canvas.click(project.clone())?;
canvas.expect_expanded(project.clone(), true)?;
canvas.click(by_role(Role::MenuItemRadio).named("Onboarding"))?;
let project = by_role(Role::Button).named("Onboarding");
canvas.expect_focused(project.clone())?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_expanded(project.clone(), true)?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_focused(project)?;
canvas.expect_current(by_role(Role::ListItem).named("Frame 1"), true)?;
canvas.expect_accessible()?;

[preview "Collapsed" matrix:themes]
breadcrumb label:"Breadcrumb" max_items:3
    breadcrumb_item label:"Home" to:(page(&[]))
    breadcrumb_item label:"Projects" to:(page(&["projects"]))
    breadcrumb_item label:"Brand refresh" to:(page(&["projects", "brand-refresh"]))
    breadcrumb_item label:"Pages" to:(page(&["projects", "brand-refresh", "pages"]))
    breadcrumb_item label:"Landing" to:(page(&["projects", "brand-refresh", "pages", "landing"]))
    breadcrumb_item label:"Frame 1"

[play]
let more = by_role(Role::Button).named("Show path");
canvas.expect(link("Home"))?;
canvas.expect(link("Landing"))?;
canvas.expect_absent(link("Projects"))?;
canvas.expect_absent(link("Pages"))?;
canvas.click(more.clone())?;
canvas.expect(by_role(Role::MenuItem).named("Projects"))?;
canvas.expect(by_role(Role::MenuItem).named("Brand refresh"))?;
canvas.click(by_role(Role::MenuItem).named("Pages"))?;
canvas.expect_followed(page(&["projects", "brand-refresh", "pages"]))?;
canvas.expect_focused(more)?;
canvas.expect_accessible()?;

[preview "On a narrow window" viewport:360x640 matrix:themes]
breadcrumb label:"Breadcrumb"
    breadcrumb_item label:"Home" to:(page(&[]))
    breadcrumb_item label:"Projects" to:(page(&["projects"]))
    breadcrumb_item label:"Brand refresh" to:(page(&["projects", "brand-refresh"]))
    breadcrumb_item label:"Version history" to:(page(&["projects", "brand-refresh", "history"]))
    breadcrumb_item label:"Frame 1"

[play]
canvas.expect(link("Home"))?;
canvas.expect(by_role(Role::Button).named("Show path"))?;
canvas.expect_absent(link("Projects"))?;
canvas.expect_current(by_role(Role::ListItem).named("Frame 1"), true)?;
canvas.click(by_role(Role::Button).named("Show path"))?;
canvas.expect(by_role(Role::MenuItem).named("Projects"))?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_accessible()?;

[preview "A long last crumb" viewport:420x240 matrix:themes]
breadcrumb label:"Breadcrumb"
    breadcrumb_item label:"Assets" to:(page(&["assets"]))
    breadcrumb_item label:"Exported frames for the spring campaign, final review copy"

[play]
let words = "Exported frames for the spring campaign, final review copy";
let crumb = by_role(Role::ListItem).named(words);
canvas.expect_current(crumb.clone(), true)?;
canvas.expect_absent(by_role(Role::Label).named(words))?;
canvas.hover(crumb)?;
canvas.advance(std::time::Duration::from_secs(1))?;
canvas.expect(by_role(Role::Label).named(words))?;
canvas.expect_accessible()?;

[preview "Right to left" dir:rtl matrix:themes]
breadcrumb label:"Breadcrumb"
    breadcrumb_item label:"Projects" to:(page(&["projects"]))
    breadcrumb_item label:"Brand refresh" to:(page(&["projects", "brand-refresh"]))
    breadcrumb_item label:"Frame 1"

[play]
canvas.tab()?;
canvas.expect_focused(link("Projects"))?;
canvas.tab()?;
canvas.expect_focused(link("Brand refresh"))?;
canvas.expect_current(by_role(Role::ListItem).named("Frame 1"), true)?;
canvas.expect_accessible()?;
