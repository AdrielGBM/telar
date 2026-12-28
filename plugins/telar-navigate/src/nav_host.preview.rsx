[logic]
use telar::{RwSignal, effect};

/// A screen of a mail app, pushed in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, telar::PreviewArg)]
enum Screen {
    Inbox,
    Message,
    Reply,
}

impl PageIdentity for Screen {}

/// What a screen says: its title and what it would hold.
fn words(screen: Screen) -> (&'static str, &'static str) {
    match screen {
        Screen::Inbox => ("Inbox", "Three unread messages."),
        Screen::Message => ("Message", "Lunch on Friday?"),
        Screen::Reply => ("Reply", "Friday works for me."),
    }
}

/// A stack kept on `screen`: pushed to it when it is not on the stack, popped back to it when it is.
fn following(screen: RwSignal<Screen>) -> Navigator<Screen> {
    let nav = Navigator::new(Screen::Inbox);
    effect(move || {
        let target = screen.get();
        match nav.peek_stack(|stack| stack.iter().position(|route| *route == target)) {
            Some(index) => {
                while nav.peek_stack(|stack| stack.len()) > index + 1 {
                    nav.pop();
                }
            }
            None => nav.push(target),
        }
    });
    nav
}

[previews "Navigation/Nav host" layout:fullscreen props:(NavHostProps<Screen>)]

[preview "Default" signals(screen:Screen::Inbox) args(nav:following(screen)) tags:[stateful] matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
nav_host navigator:nav transition:NavTransition::SlideHorizontal
    col slot:"page" with:page gap:8 pad:16
        text "{words(page.route()).0}" font_size:1.4em
        text "{words(page.route()).1}"

[play]
canvas.expect_text("Inbox")?;
canvas
    .ctx()
    .signal("screen", Screen::Inbox)
    .set(Screen::Reply);
canvas.settle()?;
canvas.expect_text("Friday works for me.")?;
canvas.expect_no_text("Three unread messages.")?;
