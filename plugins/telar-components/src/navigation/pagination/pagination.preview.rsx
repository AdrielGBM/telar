[logic]
use std::rc::Rc;

use crate::{PaginationParts, strings};
use telar::preview::by_role;
use telar::{Key, Link, Location, NamedKey, Role};

fn version_page(page: usize) -> Location {
    Location::root()
        .segment("versions")
        .with_param("page", page.to_string())
}

fn versions() -> Handler<fn(usize) -> LinkTarget> {
    Handler::from(|page| version_page(page).into())
}

fn page(canvas: &telar::preview::Play, number: usize) -> telar::preview::Query {
    let name =
        canvas.within(|| strings::text_with(strings::PAGE, &[("page", &number.to_string())]));
    by_role(Role::Button).named(name)
}

[previews "Navigation/Pagination" layout:centered]
The way through results a page at a time: Previous, the numbers of the pages and Next, worked out from the page shown and how many there are. Under search results, a list a server sends a page at a time, or a table's rows. With `to`, each page is a link to its own route.

[preview "Default" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
pagination label:"Pagination" pages:10 around:1 parts:PaginationParts::All size:regular on_change:(|_| {})

[play]
let previous =
    by_role(Role::Button).named(canvas.within(|| strings::text(strings::GO_TO_PREVIOUS_PAGE)));
let next =
    by_role(Role::Button).named(canvas.within(|| strings::text(strings::GO_TO_NEXT_PAGE)));
canvas.expect(by_role(Role::Navigation).named("Pagination"))?;
canvas.expect_current(page(canvas, 1), true)?;
canvas.expect_disabled(previous.clone(), true)?;
canvas.expect_absent(page(canvas, 6))?;
canvas.click(page(canvas, 5))?;
canvas.expect_current(page(canvas, 5), true)?;
canvas.expect_current(page(canvas, 1), false)?;
canvas.expect(page(canvas, 4))?;
canvas.expect(page(canvas, 6))?;
canvas.expect_absent(page(canvas, 2))?;
canvas.expect_disabled(previous.clone(), false)?;
canvas.click(previous.clone())?;
canvas.expect_current(page(canvas, 4), true)?;
canvas.click(page(canvas, 10))?;
canvas.expect_disabled(next.clone(), true)?;
canvas.expect_action("on_change", 3)?;
canvas.click(page(canvas, 10))?;
canvas.expect_action("on_change", 3)?;
canvas.tab_back()?;
canvas.expect_focused(page(canvas, 9))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_current(page(canvas, 9), true)?;
canvas.expect_focused(page(canvas, 9))?;
canvas.tab()?;
canvas.tab()?;
canvas.expect_focused(next.clone())?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_current(page(canvas, 10), true)?;
canvas.expect_disabled(next, true)?;
canvas.expect_focused(page(canvas, 10))?;
canvas.expect_accessible()?;

[preview "Numbers only" matrix:themes]
pagination pages:5 value:(signal(3usize)) parts:PaginationParts::Numbers label:"Assets pages"

[play]
canvas.expect_absent(by_role(Role::Button).named("Go to previous page"))?;
canvas.expect_absent(by_role(Role::Button).named("Go to next page"))?;
canvas.expect_current(page(canvas, 3), true)?;
canvas.click(page(canvas, 4))?;
canvas.expect_current(page(canvas, 4), true)?;
canvas.expect_accessible()?;

[preview "Arrows only" signals(shown:2usize) matrix:themes]
row align:center gap:16
    select label:"Versions per page" label_hidden value:(signal(Some(10usize)))
        option value:10usize label:"10 per page"
        option value:25usize label:"25 per page"
        option value:50usize label:"50 per page"
    text "Versions {($shown - 1) * 10 + 1}–{($shown * 10).min(48)} of 48" color:$theme.muted
    pagination pages:5 value:shown parts:PaginationParts::Arrows label:"Version history pages"

[play]
let next = by_role(Role::Button).named("Go to next page");
canvas.expect_text("Versions 11–20 of 48")?;
canvas.click(next.clone())?;
canvas.expect_text("Versions 21–30 of 48")?;
canvas.click(next.clone())?;
canvas.click(next.clone())?;
canvas.expect_text("Versions 41–48 of 48")?;
canvas.expect_disabled(next, true)?;
canvas.click(by_role(Role::Button).named("Go to previous page"))?;
canvas.expect_text("Versions 31–40 of 48")?;
canvas.expect_accessible()?;

[preview "Routed links" signals(shown:4usize) matrix:themes]
pagination pages:12 value:shown to:(versions()) label:"Version history pages"

[play]
let link = |name: &str| by_role(Role::Link(Link::default())).named(name);
canvas.expect_current(link("Page 4"), true)?;
canvas.click(link("Page 5"))?;
canvas.expect_followed(version_page(5))?;
canvas.expect_current(link("Page 5"), true)?;
canvas.click(link("Go to next page"))?;
canvas.expect_followed(version_page(6))?;
canvas.click(link("Go to previous page"))?;
canvas.expect_followed(version_page(5))?;
canvas.click(link("Page 12"))?;
canvas.expect_followed(version_page(12))?;
canvas.expect_disabled(link("Go to next page"), true)?;
canvas.click_outside(link("Page 12"))?;
canvas.expect_accessible()?;

[preview "Unknown total" signals(shown:1usize) matrix:themes]
col align:center text_align:center gap:12
    text "Versions {($shown - 1) * 20 + 1}–{$shown * 20}" color:$theme.muted
    pagination value:shown has_more:($shown < 3) label:"Version history pages"

[play]
let previous = by_role(Role::Button).named("Go to previous page");
let next = by_role(Role::Button).named("Go to next page");
canvas.expect_absent(page(canvas, 1))?;
canvas.expect_disabled(previous.clone(), true)?;
canvas.click(next.clone())?;
canvas.click(next.clone())?;
canvas.expect_text("Versions 41–60")?;
canvas.expect_disabled(next, true)?;
canvas.expect_disabled(previous, false)?;
canvas.expect_accessible()?;

[preview "On a narrow window" viewport:360x640 matrix:themes]
pagination pages:20 value:(signal(8usize)) label:"Assets pages"

[play]
canvas.expect(by_role(Role::Button).named("Go to previous page"))?;
canvas.expect(by_role(Role::Button).named("Go to next page"))?;
canvas.expect_no_text("Previous")?;
canvas.expect_no_text("Next")?;
canvas.expect_current(page(canvas, 8), true)?;
canvas.expect_accessible()?;

[preview "Right to left" dir:rtl matrix:themes]
pagination pages:10 value:(signal(5usize)) label:"Version history pages"

[play]
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Go to previous page"))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_current(page(canvas, 4), true)?;
canvas.expect_accessible()?;
