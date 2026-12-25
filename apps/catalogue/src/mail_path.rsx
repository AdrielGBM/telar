[logic]
use telar_navigate::Navigator;

/// A screen of a mail app, gone down into in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Screen {
    Inbox,
    Message,
    Reply,
}

fn title(screen: Screen) -> &'static str {
    match screen {
        Screen::Inbox => "Inbox",
        Screen::Message => "Lunch on Friday?",
        Screen::Reply => "Reply",
    }
}

/// The screen a press on the one shown goes down into, if any.
fn deeper(screen: Screen) -> Option<Screen> {
    match screen {
        Screen::Inbox => Some(Screen::Message),
        Screen::Message => Some(Screen::Reply),
        Screen::Reply => None,
    }
}

let nav = Navigator::new(Screen::Inbox);
let screens =
    move || nav.with_stack(|stack| stack.iter().copied().enumerate().collect::<Vec<_>>());
let open = move || deeper(nav.current());

[view]
col gap:16 pad:24 align:start
    breadcrumb label:"Mail"
        for (at, screen) in screens() key *screen
            breadcrumb_item label:(title($screen)) on_press:(move |_| { nav.pop_to(at.peek()); })
    if let Some(next) = open()
        button label:"Open {title(next)}" on_press:(move |_| nav.push(next))

[previews "Navigation/Breadcrumb from a navigator" layout:padded]
A `breadcrumb` whose crumbs are a `Navigator`'s stack, one per screen gone down into: a press on a crumb goes back to its screen with `pop_to`, leaving the ones after it. Write the crumbs by hand where the path is the place in a hierarchy rather than the way the person came.

[preview "Built from a navigator" matrix:themes]
mail_path

[play]
canvas.click(by_role(Role::Button).named("Open Lunch on Friday?"))?;
canvas.click(by_role(Role::Button).named("Open Reply"))?;
canvas.expect_current(by_role(Role::ListItem).named("Reply"), true)?;
canvas.click(by_role(Role::Button).named("Inbox"))?;
canvas.expect_current(by_role(Role::ListItem).named("Inbox"), true)?;
canvas.expect_absent(by_role(Role::Button).named("Lunch on Friday?"))?;
canvas.click(by_role(Role::Button).named("Open Lunch on Friday?"))?;
canvas.expect(by_role(Role::Button).named("Inbox"))?;
canvas.expect_current(by_role(Role::ListItem).named("Lunch on Friday?"), true)?;
canvas.expect_accessible()?;
