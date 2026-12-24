# Navigation

The [`telar-navigate`](../plugins/telar-navigate) plugin holds two route stacks. A `Navigator` shown by `nav_host`
is one stack shown as a page; `TabStacks` shown by `tab_host` is one stack per tab, which is how a tab bar keeps a
tab you left several screens deep until you come back to it. How a stack follows the app's address is in
[docs/location.md](location.md).

## One stack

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
anywhere that holds a copy. The `page` template is built from a route on its first visit; every page fills the
host. `policy` says how long a built page is kept: one per route for the host's life (`PagePolicy::KeepAlive`, the
default), or one per stack entry, released when it is popped (`PagePolicy::Transient`). `on_navigate` runs when
the page on screen changes, however the stack moved.

## Tabs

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
