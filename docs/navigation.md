# Navigation

The [`telar-navigate`](../plugins/telar-navigate) plugin holds two route stacks. A `Navigator` shown by `nav_host`
is one stack shown as a page; `TabStacks` shown by `tab_host` is one stack per tab, which is how a tab bar keeps a
tab you left several screens deep until you come back to it. How a stack follows the app's address is in
[docs/location.md](location.md).

## One stack

<!-- rsx
[logic]
let nav = Navigator::new(Screen::Inbox);
-->
```rsx
nav_host navigator:nav transition:NavTransition::SlideHorizontal
    col slot:"page" with:screen
        match screen
            Screen::Inbox
                inbox
            Screen::Message(id)
                message id:id
```

`navigator` is the stack, made in the caller's code with `Navigator::new(Screen::Inbox)` and pushed and popped from
anywhere that holds a copy. `Navigator::kept("mail", Screen::Inbox)` makes one whose stack survives a hot reload
under that key; one that follows the app's address needs none. It is moved through the navigator alone: `signal()`
is the stack to read. The `page` template is built from a route on its first visit; every page fills the
host. `policy` says how long a built page is kept: one per route for the host's life (`PagePolicy::KeepAlive`, the
default), or one per stack entry, released when it is popped (`PagePolicy::Transient`). `on_navigate` runs when
the page on screen changes, however the stack moved.

## Tabs

<!-- rsx
[logic]
let stacks = TabStacks::new(signal(Tab::Today), &[Tab::Today, Tab::Reading], |_| Navigator::new(Screen::Inbox));
-->
```rsx
tab_host stacks:stacks policy:PagePolicy::Transient
    col slot:"page" with:(tab, page)
        screen_for tab:tab page:page
```

`stacks` is `TabStacks::new(active, &[Tab::Today, Tab::Reading], |tab| Navigator::new(tab.root()))`, the state a
tab bar drives (`select`, `back`, `push`, `navigator_for`); `tab_host` shows the active tab. Each tab's pages are
built on its first visit and kept while another tab is on screen, collapsed out of the layout. `transition`
animates a page arriving inside a tab, `tab_transition` a tab arriving.

## A frame around a tab's pages

Some tabs show more than their page stack: an explorer beside a reader's pages, a toolbar over a list's. That UI
belongs to the tab rather than to any one page, so it is built once, beside the stack, and stays as the reader
navigates inside the tab. The `frame` template is handed the tab and its pages, and places them with `children`:

<!-- rsx
[logic]
let stacks = TabStacks::new(signal(Tab::Today), &[Tab::Today, Tab::Reading], |_| Navigator::new(Screen::Inbox));
-->
```rsx
tab_host stacks:stacks policy:PagePolicy::Transient
    col slot:"page" with:(tab, page)
        screen_for tab:tab page:page
    row slot:"frame" with:(tab, pages) grow:1 min_height:0
        if tab == Tab::Reading
            explorer
        col grow:1 min_height:0
            children pages
```

- **Built once, for the tab's life.** The frame is built on the tab's first visit, under an owner that lives as
  long as the tab, so its state (a selection, a width, a scroll) is kept across every navigation inside the tab
  and while another tab is on screen. With no `frame`, every tab shows its pages alone; with one, it decides per
  tab, as the `if` above does.
- **The pages are built once too.** A frame that places its pages again, as one that rearranges itself across a
  breakpoint does (`if $docked` a split pane, `else` a drawer), moves them to the newest placement still
  standing rather than building them again: the page on top, its scroll and its fields stay as they were.
- **Every target.** The frame is ordinary UI in the tab's place, so it lays out, draws, takes events and is read
  by a reader the same way on every target.

## Asking before an overlay closes

A `dialog`, a `drawer` or a `popover` closes as the person asks it to. One that holds something closing would throw
away takes `on_closing`, which hears of it first and keeps the overlay open with `request.hold()`:

<!-- rsx
[logic]
let editing = signal(false);
let asking = signal(false);
let name = signal(String::new());
let changed = move || name.with(|name| !name.is_empty());
-->
```rsx
dialog title:"Edit profile" open:editing on_closing:(|request| if changed() { request.hold(); asking.set(true) })
    button slot:"trigger" label:"Edit profile"
    text_input label:"Name" value:name
dialog kind:DialogKind::Alert title:"Discard changes?" open:asking
    button slot:"footer" label:"Keep editing" variant:outline on_press:(|_| asking.set(false))
    button slot:"footer" label:"Discard" tone:danger on_press:(|_| { asking.set(false); editing.set(false) })
```

- **What asks.** Whatever a person does to close it, which `request.cause()` names: `CloseCause::Escape`, `Back` (the
  platform's button or gesture, `navigate_back()` and a navigator's `back`), `PressAway`, `CloseButton`, `Swipe` and
  `Trigger`. It is asked once each time, and a press or a gesture that was held still counts as answered, so Back
  neither turns the page behind the dialog nor leaves the app.
- **What does not.** Writing its `open`, `close_overlay` for one opened by its name, and the page it stands on going
  away. So `Discard` above closes the dialog without being asked again, and so does a "Save" of its own.
- **Held.** The overlay stays as it was: what was typed in it, the keyboard inside it, and a panel a swipe had moved
  settles back where it rested. The answer is taken as the handler returns; one that needs time, or a question, holds
  the overlay and writes its `open` once it knows.
- **One over another.** Only the overlay on top is asked. The alert above is closed first, by its own answer or by
  Escape, which leaves the dialog under it open with the keyboard back where it was.
- **In a browser**, the browser's own Back moves through the page's history rather than asking what is open over it.

An `overlay` of your own asks through `on_dismiss:`, whose closure takes the same `CloseRequest` and closes what it shows
or holds it.
