[logic]
use telar::{RwSignal, effect};

#[derive(Clone, Copy, Debug, PartialEq, Eq, telar::PreviewArg)]
enum Tab {
    Home,
    Search,
    Profile,
}

/// Where a tab is: at its root, or on a draft pushed over it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, telar::PreviewArg)]
enum Screen {
    Root,
    Draft,
}

impl PageIdentity for Screen {}

/// The three tabs, each at its root, with `tab` the one on screen.
fn tabs(tab: RwSignal<Tab>) -> TabStacks<Tab, Screen> {
    TabStacks::new(tab, &[Tab::Home, Tab::Search, Tab::Profile], |_| {
        Navigator::new(Screen::Root)
    })
}

/// The tabs, with the Home tab's stack kept on `screen`: a draft pushed over its root, or popped back to it.
fn drafting(tab: RwSignal<Tab>, screen: RwSignal<Screen>) -> TabStacks<Tab, Screen> {
    let stacks = tabs(tab);
    let home = stacks.navigator_for(&Tab::Home).expect("Home is declared");
    effect(move || match screen.get() {
        Screen::Draft if home.peek_stack(|stack| stack.len()) == 1 => home.push(Screen::Draft),
        Screen::Draft => {}
        Screen::Root => home.pop_to_root(),
    });
    stacks
}

/// What a page says: its title and what it would hold.
fn words(tab: Tab, screen: Screen) -> (&'static str, &'static str) {
    match (tab, screen) {
        (Tab::Home, Screen::Root) => ("Home", "What changed since you were last here."),
        (Tab::Home, Screen::Draft) => ("Draft", "Notes for Friday's meeting."),
        (Tab::Search, _) => ("Search", "Find people, files and messages."),
        (Tab::Profile, _) => ("Profile", "Your name, photo and status."),
    }
}

[previews "Navigation/Tab host" layout:fullscreen props:(TabHostProps<Tab, Screen>)]

[preview "Default" signals(tab:Tab::Home) args(stacks:tabs(tab)) tags:[stateful] matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
tab_host stacks:stacks tab_transition:NavTransition::Fade
    col slot:"page" with:(tab, page) gap:8 pad:16
        text "{words(tab, page.route()).0}" font_size:1.4em
        text "{words(tab, page.route()).1}"

[preview "Framed tab" signals(tab:Tab::Home screen:Screen::Root) args(stacks:drafting(tab, screen)) tags:[stateful] matrix:themes]
tab_host stacks:stacks
    col slot:"page" with:(tab, page) gap:8 pad:16
        text "{words(tab, page.route()).0}" font_size:1.4em
        text "{words(tab, page.route()).1}"
    row slot:"frame" with:(tab, pages) grow:1
        if tab == Tab::Home
            col gap:8 pad:16 width:160 shrink:0
                text "Recent"
                text "Friday"
        children pages

[play]
canvas.expect_text("Recent")?;
canvas.expect_text("What changed since you were last here.")?;
canvas
    .ctx()
    .signal("screen", Screen::Root)
    .set(Screen::Draft);
canvas.settle()?;
canvas.expect_text("Notes for Friday's meeting.")?;
canvas.expect_text("Recent")?;
canvas.ctx().signal("tab", Tab::Home).set(Tab::Search);
canvas.settle()?;
canvas.expect_text("Find people, files and messages.")?;
canvas.expect_no_text("Recent")?;
canvas.ctx().signal("tab", Tab::Home).set(Tab::Home);
canvas.settle()?;
canvas.expect_text("Recent")?;
canvas.expect_text("Notes for Friday's meeting.")?;
