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

/// The part of the mail app a screen sits in: a thread's own bar stands over the message and its reply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Thread,
}

impl Screen {
    fn parts(self) -> Vec<Part> {
        match self {
            Screen::Inbox => vec![],
            Screen::Message | Screen::Reply => vec![Part::Thread],
        }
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

/// The same stack at its message, which waits on a guard until `is_ready`.
fn guarded(is_ready: RwSignal<bool>) -> Navigator<Screen> {
    let nav = Navigator::new(Screen::Inbox).guarded(move |screen| match screen {
        Screen::Message if !is_ready.get() => Passage::Wait,
        _ => Passage::Open,
    });
    nav.push(Screen::Message);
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

[preview "Sections" signals(screen:Screen::Message) args(nav:following(screen)) tags:[stateful] matrix:themes]
nav_host navigator:nav sections:Screen::parts
    col slot:"page" with:page gap:8 pad:16
        text "{words(page.route()).0}" font_size:1.4em
        text "{words(page.route()).1}"
    row slot:"section" with:(part, pages) grow:1
        if part == Part::Thread
            col gap:8 pad:16 width:160 shrink:0
                text "Thread"
                text "Two messages"
        children pages

[play]
canvas.expect_text("Two messages")?;
canvas.expect_text("Lunch on Friday?")?;
canvas
    .ctx()
    .signal("screen", Screen::Message)
    .set(Screen::Reply);
canvas.settle()?;
canvas.expect_text("Two messages")?;
canvas.expect_text("Friday works for me.")?;
canvas
    .ctx()
    .signal("screen", Screen::Message)
    .set(Screen::Inbox);
canvas.settle()?;
canvas.expect_text("Three unread messages.")?;
canvas.expect_no_text("Two messages")?;
canvas
    .ctx()
    .signal("screen", Screen::Message)
    .set(Screen::Message);
canvas.settle()?;
canvas.expect_text("Two messages")?;
canvas.expect_text("Lunch on Friday?")?;

[preview "Waiting" signals(is_ready:false) args(nav:guarded(is_ready)) tags:[stateful] matrix:themes]
nav_host navigator:nav
    col slot:"waiting" pad:16
        text "One moment"
    col slot:"page" with:page gap:8 pad:16
        text "{words(page.route()).0}" font_size:1.4em
        text "{words(page.route()).1}"

[play]
canvas.expect_text("One moment")?;
canvas.expect_no_text("Lunch on Friday?")?;
canvas.ctx().signal("is_ready", false).set(true);
canvas.settle()?;
canvas.expect_text("Lunch on Friday?")?;
canvas.expect_no_text("One moment")?;
canvas.ctx().signal("is_ready", false).set(false);
canvas.settle()?;
canvas.expect_text("One moment")?;
canvas.expect_no_text("Lunch on Friday?")?;
