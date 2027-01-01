# Navigation

The [`telar-navigate`](../plugins/telar-navigate) plugin holds two route stacks. A `Navigator` shown by `nav_host`
is one stack shown as a page; `TabStacks` shown by `tab_host` is one stack per tab, which is how a tab bar keeps a
tab you left several screens deep until you come back to it. How a stack follows the app's address is in
[docs/location.md](location.md).

Each host has a [panel in the devtools](plugins.md#a-panel-in-the-devtools), named by the type of its routes: its stack, or
one per tab, each page with its parameters, the sections it sits in and whether it is built; the pages kept off the
stack; where unsaved work is held; buttons to go back or back to a page of it, which ask as any other way back does; and
every move, with who asked for it (the app, a link, the platform, the guard) and how it ended: made, redirected and to
where, waiting, asked about unsaved work, stayed, or an address no route knows.

## One stack

<!-- rsx
[logic]
let nav = Navigator::new(Screen::Inbox);
-->
```rsx
nav_host navigator:nav transition:NavTransition::SlideHorizontal
    col slot:"page" with:page
        match page.route()
            Screen::Inbox
                inbox
            Screen::Message(id)
                message id:id
```

`navigator` is the stack, made in the caller's code with `Navigator::new(Screen::Inbox)` and pushed and popped from
anywhere that holds a copy. `Navigator::kept("mail", Screen::Inbox)` makes one whose stack survives a hot reload
under that key; one that follows the app's address needs none. It is moved through the navigator alone: `signal()`
is the stack to read. The `page` template is built on a page's first visit, handed its `PageEntry`, whose `route()`
is the route the page was opened with; every page fills the host. `policy` says how long a built page is kept: for
as long as its entries are on the stack and then among the ones [kept for coming back](#how-many-pages-are-kept)
(`PagePolicy::KeepAlive`, the default), or for as long as they are on the stack alone, released as the last is popped
(`PagePolicy::Transient`). `on_navigate` runs when the page on screen changes,
however the stack moved.

### Which routes are one page

A page is the path of its address, and the parameters are how it is shown. With a route type that implements
`Route`, `/products?page=1` and `/products?page=2` are one page: pushing the second over the first adds a history
entry and leaves the page as it is, with its scroll, its focus and what was typed in it, and no transition or
`on_navigate` runs. Back steps to `?page=1` on the same page. `/products/7` is another page, since its path is
another.

- **Reading what changed.** `page.route()` is a plain value and stays the route the page was opened with, so a
  template that matches on it is not built again. What follows the parameters reads them from
  [`page.params(…)`](#parameters).
- **A type with no address** writes one line, `impl PageIdentity for Screen {}`, and each of its values is a page.
  Override `is_same_page` where some of its values share one.
- **An address no page has** shows the route type's `#[not_found]` page; see
  [docs/location.md](location.md#a-route-type).
- **The same page twice.** Entries next to each other on the stack that show one page share it. At two separate
  depths, `/products` → `/products/7` → `/products`, `Transient` keeps two, each with its own state, and
  `KeepAlive` one shown in both places.
- **A link to a page** reads `current:(navigator.is_at(&route))`, which stays true while a parameter is set.

### Parameters

A page reads its parameters, and changes them, through `page.params(filters)`, where `filters` is what the matched
route holds. The handle is `Copy` and names no route type, so it is what a component of the page is handed:

<!-- rsx file:products.rsx -->
```rsx
[logic]
use crate::Filters;

pub struct Props {
    pub filters: PageParams<Filters>,
}

let filters = props.filters;

[view]
col gap:12
    text_input label:"Search" value:(filters.bind_update(|f| f.search.clone(), |f, to| f.search = to))
    text "Page {filters.with(|f| f.page)}"
    button label:"Next" on_press:(move |_| filters.visit(|f| f.page += 1))
```

<!-- rsx
[logic]
use crate::docs_navigation::products::{ProductsProps, products};

let nav = Navigator::new(Shop::Home);
-->
```rsx
nav_host navigator:nav
    col slot:"page" with:page
        match page.route()
            Shop::Home
                text "Home"
            Shop::Products(filters)
                products filters:(page.params(filters))
```

| Method | What it does |
| --- | --- |
| `get`, `with`, `peek` | The parameters now, following them or not. |
| `update(|f| …)` | Changes them in the page's own entry: back leaves the page. For a filter, a sort order, a value corrected. |
| `visit(|f| …)` | Opens an entry with them changed: back returns to what the page showed. For a page of results or a tab. |
| `bind_update(read, write)`, `bind_visit(read, write)` | One of them as the `value` of a control, writing the one way or the other. |
| `location_with(|f| …)` | The address with them changed, for a link. |

- **The entry is the page's own**, so a page beneath another reads and changes its own parameters. A page off the
  stack reads what it showed last and changes nothing.
- **What changes nothing moves nothing**: no entry, and no step of the platform's history.
- **A control that writes as it is typed in or dragged** takes `bind_update`. Through `bind_visit` each write would
  be an entry of its own.
- **A control that is a link as well**, a `pagination` with `to`, takes both from the same parameters. Its press is
  one entry:

```rsx
[logic]
use crate::Filters;

pub struct Props {
    pub filters: PageParams<Filters>,
}

let filters = props.filters;
let page = filters.bind_visit(|f| f.page, |f, page| f.page = page);
let to_page = move |page| LinkTarget::of(move || filters.location_with(|f| f.page = page));

[view]
pagination pages:12 value:page to:to_page
```

### How many pages are kept

Under `KeepAlive` a page that leaves the stack stays built, so coming back to it finds it as it was left. By default
the ten shown last are kept, `PagePolicy::KeepAlive(KeptPages::Last(10))`: as an eleventh is left, the one shown
longest ago is released, with its state and its effects, and is built anew if it is come back to. A page on the stack
is never released, however deep.

- `KeptPages::Last(n)` keeps another number, for an app with more destinations than ten to hold open.
- `KeptPages::All` keeps every one, right for a small fixed set of destinations and wrong where an address names an
  id, since a page for each id visited would never be freed.

## Guards

A guard says which pages open. It is asked about a route before its page is built, and answers with a `Passage`:

```rsx
[logic]
use crate::{Account, Next, Session};

pub struct Props {
    pub session: RwSignal<Session>,
}

let session = props.session;
let nav = Navigator::new(Account::Home)
    .guarded(move |route| match session.get() {
        Session::Restoring if route.is_private() => Passage::Wait,
        Session::Out if route.is_private() => {
            Passage::Redirect(Account::SignIn(Next { to: route.to_location() }))
        }
        _ => Passage::Open,
    })
    .follow_location();

[view]
nav_host navigator:nav
    text slot:"waiting" "One moment"
    col slot:"page" with:page
        match page.route()
            Account::Home
                text "Home"
            Account::Orders
                text "Your orders"
            Account::SignIn(_)
                text "Sign in"
```

| Passage | What happens |
| --- | --- |
| `Open` | The page is built and shown. |
| `Redirect(route)` | `route` stands in the page's place, on the stack and in the address, and is asked about in turn. |
| `Wait` | The entry and its address stay, and the host shows its `waiting` slot, empty by default. The page is built once the guard answers `Open`. |

- **However the page is reached.** Every entry of the stack is asked about at every move: a push, going back, the
  address the app was launched at, a link that arrives while it runs. A refused page's template never runs.
- **When the answer changes.** The guard is asked again as what it reads changes, so signing out moves everyone off
  the private pages, those beneath the page on screen included. It reads signals, as an effect does. Read the signal
  that was written rather than a `memo` made from it: a memo is brought up to date after the handler ends, and a
  handler that signs in and then pushes a page is asked about that page at once.
- **A page that is refused is released**, whatever the `policy`, so the next person to sign in does not find what the
  last one left in it. It may still run its effects once with the session gone, so a page reads its session as
  something that may not be there.
- **Entries sent to the same place** next to each other become one, so back does not stop at it twice.
- **Going back to what was asked for.** The route a redirect goes to can carry the address, as `Next` does. A guard
  that answers `Redirect` for the sign-in page as well while someone is signed in, with the page at that address,
  goes on to it by itself.
- **A chain of more than eight redirects** is taken for one that never ends: it is logged with its routes and the
  stack stays as it was.
- **With tabs**, each tab's navigator has its own guard, and the `waiting` slot of `tab_host` is handed the tab.

A guard decides what is shown, and protects no data: what a page would show has to be refused by whoever serves it.

## What a page reads

A page that asks for its data as it is built asks late where a part of it is built later still: a list that waits for
its page, a row that waits for its list. `prefetching` says what the page of each route will read, and the stack has it
asked for before the page is built:

```rust
let nav = Navigator::new(Shop::Home)
    .guarded(by_session(session))
    .prefetching(|route| {
        if let Shop::Product { id, .. } = route {
            remote_cache().prefetch(ProductById(*id));
        }
    })
    .follow_location();
```

- **When it runs.** For each entry a move adds, and for one whose parameters change, the entries beneath the page on
  screen included when an address opens several. Not for going back to an entry that stood already, nor for a tab
  nobody has visited.
- **Only for a page the guard opens.** One it refuses is never asked for, and one that waits is asked for as soon as
  the guard opens it, before it is built.
- **The page opens at once.** Nothing waits for an answer: the page reads the same key, finds the request on its way
  and shows that it is loading. Two that ask for one key make one request.
- **It names no cache.** The function returns nothing and the stack keeps nothing of it. It can start anything that is
  safe to start twice, as `prefetch` is: it does nothing for what is fresh or being asked for.

A link asks ahead of its press, of the stack that follows the address: once the mouse has rested on it for 50
milliseconds, as it takes the keyboard, and as a finger presses it. The function runs for the page the link opens, or
for the one the guard sends it to, and nothing is built. A link to a page that costs more than the head start is worth
says [`prefetch:false`](links.md#preparing-the-page-ahead).

A prerender and a test run it as the application does, so a page written ahead of time
[holds what it asked for](prerender.md#pages-with-remote-data).

A guard that signs people out moves them off the private pages, and leaves what those read in the cache. Let go of
it where the session ends, so that what is asked for next is asked for the next person:

```rust
effect(move || {
    if session.get() == Session::Out {
        remote_cache().clear();
    }
});
```

## Leaving

A page with work that closing it would throw away keeps the person there until they have said what to do with it:

<!-- rsx
[logic]
let name = signal(String::new());
let saved = signal(String::new());
-->
```rsx
[logic]
let leaving: RwSignal<Option<Leave>> = signal(None);
let asking = signal(false);
hold_leave(
    move || name.get() != saved.get(),
    move |leave| {
        leaving.set(Some(leave));
        asking.set(true);
    },
);
let discard = move || {
    asking.set(false);
    if let Some(leave) = leaving.peek() {
        leave.go();
    }
};

[view]
text_input label:"Name" value:name
dialog kind:DialogKind::Alert title:"Discard your changes?" open:asking
    button slot:"footer" label:"Keep editing" variant:outline on_press:(|_| asking.set(false))
    button slot:"footer" label:"Discard" tone:danger on_press:(|_| discard())
```

`telar-components` has that question ready made, with a Save where it is told how to:

<!-- rsx
[logic]
let name = signal(String::new());
let saved = signal(String::new());

[view]
-->
```rsx
leave_dialog dirty:(name.get() != saved.get()) on_save:(move |leave: Leave| {
    saved.set(name.get());
    leave.go();
})
```

`hold_leave` takes what says whether there is unsaved work, and what asks. While the first reads true, leaving hands
the second a `Leave` instead of happening: `leave.go()` leaves as the person had asked to, and dropping it stays.
`leave.cause()` tells a page from a window.

- **What asks.** Whatever takes the page off its stack: `pop`, `pop_to`, `back`, `replace` and `reset`, the platform's
  back button and a browser's own. `pop` and `back` then answer `true`, since the press was used, and nothing moves
  until `go`.
- **What does not.** What loses nothing: a page pushed over it, another tab, a changed parameter. Nor does a guard that
  refuses the page, which has already decided.
- **When it is read.** At the moment of leaving, so a handler that saves and then goes back is not asked. Read signals
  in it rather than a `memo`, which is brought up to date only after the handler ends.
- **Where it counts.** The hold is part of whatever made it, and goes with it. It holds the page around it however deep
  inside it stands, a host inside that page included. The `policy` changes nothing: a page that will be kept asks too,
  and is not asked about again while it is off the stack.
- **Asked once each time.** Another attempt while the question is up asks again with a new `Leave`, and the earlier one
  leaves nowhere. Work on several pages that leave at once is asked about one after the other, from the top.
- **Asked where it is seen.** The question is the page's own, so a page with work that is out of sight is shown again
  first: its tab is selected, and what stood over it, already answered for, goes.

A search or a filter form is changed with nothing to lose, so no form holds a page by itself: the page says so.

Closing is leaving too. `telar::window::close()`, which a title bar's own button and a Quit entry call, asks about
everything unsaved in that window, on the pages beneath the top and in the other tabs included, and so does whoever
closes it from outside:

| Target | Asks | Asks nothing |
| --- | --- | --- |
| Desktop | The window's close button and the shortcut the system closes a window by | Quit in a Mac's menu bar and Dock (⌘Q), the session ending, a process [asked to end](targets.md#when-the-process-is-asked-to-end) |
| Terminal | Ctrl+C, while [`quit_on_ctrl_c`](keyboard.md#ctrlc-in-a-terminal) leaves it to the app | The terminal closing, a process asked to end |
| Browser | Closing or reloading the tab, or following a link out of the app: the browser asks, in words of its own, and only once the person has touched the page | A phone's browser closed from the list of apps |
| Android | Back, on a page above the root | Back at the root, which leaves the app in the background as it is, and the app removed from the recent ones |

However often a person closes a window whose question is up, it stands and asks again. The question is up while the app
keeps the `Leave` it was handed last, so let go of it once they chose to stay.

There is always a way out. A question that was lost, its `Leave` dropped with nothing done in the window since, as by an
`ask` that failed, lets the next request close the window. In a terminal, Ctrl+C pressed twice in a row closes the app
whatever it says, and an app that hangs and answers neither is ended half a second later, with the terminal put back.
`cargo telar dev` reloads an app without asking.

A test closes a window as a person does with [`Visitor::request_close`](testing.md), and a scripted run with a step of
its seat, `WindowStep::Close`.

## Tabs

<!-- rsx
[logic]
let stacks = TabStacks::new(signal(Tab::Today), &[Tab::Today, Tab::Reading], |_| Navigator::new(Screen::Inbox));
-->
```rsx
tab_host stacks:stacks policy:PagePolicy::Transient
    col slot:"page" with:(tab, page)
        screen_for tab:tab page:(page.route())
```

`stacks` is `TabStacks::new(active, &[Tab::Today, Tab::Reading], |tab| Navigator::new(tab.root()))`, the state a
tab bar drives (`select`, `back`, `push`, `navigator_for`); `tab_host` shows the active tab. Each tab's pages are
built on its first visit and kept while another tab is on screen, collapsed out of the layout. `transition`
animates a page arriving inside a tab, `tab_transition` a tab arriving.

### Tabs and the address

With one more line the active tab's stack is the app's address, as a `Navigator`'s is (see
[docs/location.md](location.md)):

```rust
let stacks = TabStacks::new(signal(Tab::Today), &Tab::ALL, |tab| Navigator::new(tab.root()))
    .follow_location(|page| page.tab());
```

The closure says which tab a page belongs to, `Some(tab)`, or `None` for one any tab can open, which stays in the
tab on screen.

- **An address opens a tab.** The one the app is launched at, a link and a browser's back or forward each go to the tab
  of the page they name. The tab holds the pages the address has of it on top of its root, so there is somewhere to go
  back to in an app opened deep. A page of that tab this takes away with [unsaved work](#leaving) on it is asked about
  first. The other tabs stay as they were.
- **Selecting a tab is a visit.** It adds an entry for each page the tab is deep, so a browser's back walks out of the
  tab and into the one before it. Whether the app's own back does is `with_tab_history`'s to say: a tab bar keeps back
  inside the tab, and Android expects it to cross.
- **A link goes to its page's tab**, and one to the root of a tab to the top of it, whatever it had open. `push` on the
  stacks opens a page in the active tab, wherever it belongs.
- **Selecting the active tab goes to its root**, the page its navigator was made with.

A tab bar that writes `active_signal()` itself, as `tabs value:(stacks.active_signal())` does, visits the tab the same
way; only `select` returns to the root and keeps the tab history.

Each tab's navigator still answers for itself: its guard, the work a page holds, the title of the page on screen.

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
        screen_for tab:tab page:(page.route())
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

## Sections

Some areas of one stack show more than their page: a settings screen has a menu beside each of its pages. `sections`
says which ones the page of a route sits in, and the `section` slot what each shows around its pages:

```rust
impl App {
    pub fn sections(self) -> Vec<Section> {
        match self {
            App::Home => vec![],
            App::Profile | App::Security => vec![Section::Settings],
        }
    }
}
```

<!-- rsx
[logic]
use crate::{App, Section};

let nav = Navigator::new(App::Home);
-->
```rsx
nav_host navigator:nav sections:App::sections
    col slot:"page" with:page
        match page.route()
            App::Home
                text "Home"
            App::Profile
                text "Your profile"
            App::Security
                text "Passwords and devices"
    row slot:"section" with:(section, pages) grow:1 min_height:0
        if section == Section::Settings
            settings_menu
        col grow:1 min_height:0
            children pages
```

- **Built once, while there is something in it.** A section is built on the first visit to one of its pages and lives
  while the stack, or a page kept, has one. Moving between them changes only what is inside, so the menu keeps its scroll
  and what was typed in it; once the last one goes it is released, and the next visit builds it anew.
- **Any depth.** The list goes from the outermost section in: each one holds the next, and the last holds the page.
  What a section provides is there for what is inside it.
- **What enters is the outermost thing that changed.** `transition` plays on a section with its page as it arrives,
  and on the page alone inside one that was there. `on_navigate` runs for either.
- **The page says, not its parameters.** Two routes that show one page are in the same sections.
- **Work held in one** ([`hold_leave`](#leaving)) is asked about as its last page leaves the stack.
- **A page that waits** on the [guard](#guards) shows `waiting` and no section, which may be as private as the page.

`tab_host` takes both too: each tab has sections of its own, inside its `frame`.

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
