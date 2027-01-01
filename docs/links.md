# Links

A box that takes the person somewhere is a link, whatever it looks like. Telar says where it goes once, as a
`Destination`, and each target goes there in its own way.

<!-- rsx
[logic]
let slug = String::from("telar");
-->
```rsx
// A typed route, or a Location.
box to:(Page::Project { slug: slug.clone() })
// A named place on the page being shown.
box to:page_anchor("contact")
// Something outside the app.
box to:external("https://github.com")
```

```rust
StyledContainer::new(style, paint, children)?.to(move || Page::Project { slug: slug.clone() })
```

`to:` takes any expression; one that reads `$state` is re-read when that state changes. `external("…")` only
accepts text that is a `Uri`, and the link goes there only on a surface whose [URI schemes](#which-uris-open)
allow its scheme. A runtime string it refuses, or a scheme the surface does not allow, leaves the box a link
but a disabled one that goes nowhere, and a warning names the address and why.

A component that goes somewhere only when its caller says where takes a `LinkTarget`, what a destination becomes
through `into` (or `LinkTarget::of(|| …)` for one that follows a signal), and hands it on bare: `to:props.to`, a
binding or a `props` place with no `$`. A plain `LinkTarget` handle always makes the box a link, and an
`Option<LinkTarget>` that holds `None` leaves it what it was, decided when the box is built
(`StyledContainer::maybe_to`, through `IntoLinkTarget`). So `role:button to:props.to` is a button unless it is
handed a target, and a link when it is: the link wins over the role. Every other destination, a `$` read, a call,
a method, a path or an operator expression, is read as it changes.

<!-- rsx
[logic]
pub struct Props {
    #[props(into)]
    pub label: Reactive<String>,
    #[props(default, into)]
    pub to: Option<LinkTarget>,
}
fn pressed() {}
-->
```rsx
box role:button to:props.to on_press:(move |_| pressed())
    text "{$props.label}"
```

`telar-components`' `button` takes `to` this way, for a call to action that goes somewhere: drawn as the same
button, announced and followed as a link, its `on_press` run first, and in a `toolbar` one of the toolbar's items
followed on Enter. It cannot be set with `selected`, `on_toggle` or `loading`.

## Which URIs open

Every external address is a `Uri`. A `Uri` names no scheme any app is refused and holds nothing that could
pass for something else; which of the remaining schemes an app goes to is a `UriSchemes` value the app states,
never something read from the thread or the process. It is judged where an address leaves the app:

- **A link** is judged on the surface it is built on, against the schemes the surface was handed: a runner
  hands each surface the `AppConfig::uri_schemes` of the app it shows, a hot-reload host hands the guest's
  surface its own, an embedding host hands a guest the schemes of the surface it is drawn inside, and a canvas
  takes `SurfaceEnv::uri_schemes`. A link to a scheme they refuse has no destination, so a document's `href`, a
  terminal's OSC 8 hyperlink and an accessibility URL never carry it, and a tap follows nothing.
- **An open** is judged by the schemes its caller hands `open_uri(&uri, &schemes)`: a link followed on a
  surface hands that surface's (`surface_uri_schemes()`), and a thread of the app's own hands the ones it was
  given, so a URI opened from any thread is judged alike. A guest's request crosses to its host already judged.

A URI decoded off the wire is parsed again and refused only for what no app may open, so it reads the same on
whichever thread reads it.

- **Allowed by default:** `http`, `https`, `mailto`, `tel`, `sms` (`DEFAULT_URI_SCHEMES`), the schemes of
  `UriSchemes::default()`.
- **Allowed by the app:** `UriSchemes::default().allowing("myapp")` adds `myapp:`. An app states it in its
  configuration, which `telar::app!` hands to every runner and to both sides of a hot reload:

  ```rust
  telar::AppConfig {
      uri_schemes: telar::UriSchemes::default().allowing("myapp").expect("a scheme an app may allow"),
      ..telar::AppConfig::default()
  }
  ```

  A plugin that opens a scheme of its own states it where it opens one: the workshop opens its "open in editor"
  `vscode:` URIs under schemes that add `vscode`, so an app that uses the workshop needs nothing of its own.
  Schemes compare ignoring case; adding one twice is harmless.
- **Never allowed:** `javascript`, `vbscript`, `data`, `file` (`DENIED_URI_SCHEMES`) and any single-letter
  scheme, which is a drive path (`C:\x.exe`). `Uri::parse` refuses them and `UriSchemes::allowing` will not add
  them, so nothing re-enables them.
- **Never allowed anywhere in the text:** whitespace and control characters, which a browser drops from a
  scheme (`java\tscript:`) and a launcher or a terminal reads as something else. Leading and trailing
  whitespace is refused, not trimmed.
- **ASCII only:** as RFC 3986 asks, a `Uri` holds no non-ASCII character; percent-encode it. Invisible and
  bidirectional characters (U+202E, U+200B) would otherwise spoof the address in a terminal hyperlink, an
  accessibility URL or a log.

`Uri::parse` and `Destination::external` return a `UriError` saying which rule refused the text, and
`UriSchemes::check` says when a scheme is not one the schemes allow. A literal in `.rsx` meets the same rules
when the transpiler reads it: `to:external("javascript:…")`, a drive path, a denied scheme or a stray space is a
build error on the attribute. A literal in a scheme that is not a default one (`myapp:`) builds, and goes there
on a surface whose app allows it.

## What a link is

| Item | What it is |
| --- | --- |
| `Destination` | `Route(Location)`, `PageAnchor(name)`, `Locale(tag)` (the place being shown, in another language) or `External(Uri)`. Lives in `semantics-core`, beside `Location`, because a renderer and a platform both read it. |
| `Role::Link(Link)` | A box that is a link carries where it goes in its role: `Link::destination` (`None` while it has nowhere to go). Nothing but a link can carry a destination; whether a box is the current one of its set is `Semantics::current`, which any box carries. |
| `Uri`, `UriError` | An external address that names no scheme any app is refused, and why text is not one. |
| `UriSchemes` | The [schemes an app goes to](#which-uris-open), as a value: `AppConfig::uri_schemes`, `SurfaceEnv::uri_schemes`, `set_surface_uri_schemes` and `surface_uri_schemes` for a surface, and the second argument of `open_uri`. |
| `RouteAddress` | A route's address, as `UriOpener::open_beside` takes it: parsed from the text `address_of` writes, and refused when it names a scheme or another host, so a custom `LocationFormat` cannot turn the second view into a way around the URI schemes. |
| `LinkTarget`, `IntoLinkTarget` | A destination a component takes and hands on, re-read whenever what it reads changes (`LinkTarget::read`, and `LinkTarget::leaves` for one outside the app), and what `maybe_to` accepts: a `LinkTarget`, or an `Option` of one whose `None` leaves the box no link. |
| `IntoDestination` | What `to` accepts: a `Destination`, a `Location`, or any `Route`, and an `Option` of one or the `Result` of `external`. `Route` lives in `platform-core` and is re-exported by `telar` (and by the `telar-navigate` plugin, as the same item), so this works without a navigator. |
| `page_anchor`, `in_locale`, `external` | The constructors `.rsx` names. `in_locale(locale_tag!("en"))` is a language switch that keeps the page and the anchor; see [docs/location.md](location.md#the-locale-in-the-location). |
| `address_of` | A destination as the text a target writes where an address goes: a route in the app's `location_format()` and in the locale its address carries (`/en/projects`), an anchor as the current location with that fragment, an external URI as itself. |
| `absolute_address_of` | The same as an address that works outside the app, or `None` where the app's `location_format()` says no origin: what a link in a copy is written with. |
| `follow_link`, `follow_link_beside`, `follow_pressed` | Going there from app code: push the route, reveal the anchor, open the URI, or, on a surface that [catches its links](#a-surface-that-keeps-its-links), hand the link to its catcher. `follow_pressed` reads Ctrl, Cmd or Shift, or the middle button, as a request for a view beside this one (`LinkOpening::pressed`). |
| `LinkFollowing`, `LinkCatcher`, `FollowedLink`, `Opening` | Where the links followed on a surface go, as `SurfaceEnv::links` states it: `Out` of the surface, or `Caught` by a `LinkCatcher`, handed each `FollowedLink` (its `Destination` and whether it was asked to open `InPlace` or `Beside`). A surface's frame says which (`DrawCommand::PushSurface`'s `links`), for a document to know which links it may leave to the browser. |
| `open_uri`, `UriOpener`, `set_uri_opener` | The `services-core` service that hands a `&Uri` to the system once the `UriSchemes` it is given allow it. Every runner installs its platform's; headless installs none, and a test installs its own. |
| `page_anchor:`, `PageAnchor::page_anchor` on a box, `VirtualRows::page_anchors` on the rows of a long list | Names a place on the page; see [Anchors](#anchors). |
| `register_page_anchor`, `PageAnchorRegistration::moved`, `reveal_page_anchor`, `has_page_anchor` | The lookup an anchor resolves through, which both fill: a registration made after the address named it is still arrived at, and `moved` keeps an arrival up with its place. |
| `Event::BoxActivated`, `Event::RunActivated`, `FollowedBy`, `ActivatedBy` | A document reporting an activation of a link's `<a>` back to the app, which runs the box's `on_press`, telling it what activated it (`ActivatedBy`: a pointer with the press of a run the browser counted, a key, or a reader), and then follows it as asked, unless the browser already went there (`FollowedBy::Surface`). |

Following a link to a route adds an entry to the app's history, so back returns to where the reader was. A link to
the place already shown, the same path with the same parameters, adds none, as in a browser. That is what lets a
control move a parameter of the page and be a link to it at once, a pagination whose `value` and `to` are the same
one: the press moves the page, the link finds it there, and the history holds one entry (see
[Parameters](navigation.md#parameters)).

A link is a control: it joins the tab order with the `link` role, follows on a tap and on **Enter** (not Space,
which scrolls the page a link sits on), and on a middle press, which opens it beside; it keeps no keys from a host
page, and is announced with its address. An `on_press` on the same box runs once on every activation, a tap, a
key, a reader's or one a document reports back, before the link is followed, handed a `Press` whose `opens` says
how the link then opens, `InPlace` or `Beside`: what moves with the view the link leaves, such as the page a
pagination shows, moves only where it opens in place, since a view opened beside leaves this one as it was. Its `count` says which press of a run on the box it is, `Some(PressCount::TWO)` for the second
of a double press, or `None` where a key, a reader or the app activated the box. A disabled link goes nowhere. Only `box` is a
link host in Rust (`StyledContainer::to`); a `col`, `row` or `grid` with `to:` is built as one, since a link has
to be focusable and show a focus ring. An item its owner presents (`reached_by:`, `StyledContainer::presented`)
can be a link too: it stays no Tab stop of its own, is walked to with the owner's keys, and is announced and
followed as a link.

What holds links hears one followed through a `LinkWatch`, a context it builds what it holds with: every link
under it, a box or a run of text, tells the watch as it is activated, after the box's `on_press` and before it
opens, and says whether it opens `InPlace` or `Beside`, whatever component draws the link. A `navigation_menu`'s
panel and a `sidebar` in its drawer go that way once a page is picked from them. A watch made under another
tells that one too.

## A surface that keeps its links

Where a followed link goes is the surface's to say, as its URI schemes are. A window's surface, and a canvas that
names nothing else, follow links out (`LinkFollowing::Out`): the route is pushed onto the app's history, the locale
switched, the URI handed to the system. A canvas that shows something on its own states
`SurfaceEnv::links: LinkFollowing::Caught(catcher)`, and every link followed on it, by a tap, Enter, assistive
activation or `follow_link`, `follow_link_beside` and `follow_pressed` called while it is the active surface, is handed to the
catcher instead, with whether it was asked to open beside. Nothing leaves the surface: no history entry, no locale
switch, no `open_uri` and no `open_beside`. An anchor a box on the same surface answers to is still revealed there,
and kept up with as its place moves, as an address's anchor is; one on another surface is left alone. A URI its
schemes refuse goes nowhere, as everywhere else.

In a document this holds for every way a browser activates a link: a click with or without Ctrl, Cmd or Shift, a
middle click, Enter and a reader's activation of an `<a>` on a surface that keeps its links are all taken back from
the browser and handed to the catcher; see [the document target](#the-document-target).

A canvas never takes this from the surface it is drawn in: whatever makes the canvas states it. A preview's canvas
does, through `PreviewContext::canvas`, which logs each link in its action log; see
[docs/previews.md](previews.md#play).

## Anchors

```rsx
// This box is the place called "contact".
col page_anchor:"contact"
    text "Write to us"
// A link to it.
box to:page_anchor("contact")
```

`page_anchor:` works on any built-in tag and takes a literal, `t!(…)` or an expression reading `$state`, so a name
can follow the locale (`#simulacion`, `#simulation`). When it does, the history follows the rename: an entry naming the old name names the new one, so a language switch keeps the reader's anchor in the address. In Rust it is `.page_anchor(|| "contact")`, which every
widget with a layout node takes through `PageAnchor`. A name belongs to one box: a second box registered under
it takes it over and a warning names it.

Following an anchor:

- **Reveals it at the start.** The box is brought to the top of the innermost scroll it sits in, and that scroll
  to the top of the next one out, up to the page. The top is where each scroll's arrival margin leaves it, so under a bar
  fixed over the page the box lands just below the bar (see
  [docs/primary-scroll.md](primary-scroll.md#arrival-margin)). Nearest-edge scrolling is `ScrollViewport::reveal`, for
  keyboard selection; an anchor is a place, so it goes to the top the way a web fragment does. The scrolls are
  found from the box itself (`scroll_viewports_of`), so the order the tree was built in does not matter. A box
  too near the end of its scroll to reach the top leaves that scroll at its end, never past it, as a browser
  does.
- **Adds a history entry.** The current page with that fragment (`/es/#contact`) is pushed, so back returns to
  where the reader was and the address can be shared. Following the anchor already shown adds nothing.
- **Keeps up with the page on arrival.** An address that names an anchor (a page loaded at `/es/#contact`, a
  deep link, a hand-edited hash) is revealed once its box is laid out, and again whenever that box moves (a face
  arriving, an image taking its size) or the arrival margin changes (a bar fixed over the page laid out), until the reader presses, scrolls or types.

A fragment names a place on a page, never a page: the navigator following the location sees the page, and the
history keeps the anchor entries around it (see [docs/location.md](location.md)).

| Target | An anchor is |
| --- | --- |
| Web, document | The element's `id`, so `#name` is a native fragment. A plain click on its `<a>` is taken back and followed by Telar, which pushes the entry and reveals the box through the document's scroll. A [row anchor](#anchors-on-the-rows-of-a-long-list) is no element's `id`, since its row may not be built: the browser's own fragment scrolling does not find it, and Telar reveals it on arrival and when its link is followed, as on every other target. |
| Web, canvas, desktop, Android, terminal, headless | Revealed by Telar in its scroll areas. A desktop or terminal `--location /page#name` and an Android link with a fragment open there. |

### Anchors on the rows of a long list

A list that builds only the rows on screen cannot put `page_anchor:` on a row it has not built, so its rows are
anchors of its `VirtualRows` handle instead, named by the key the list gives each row (its index, in a list keyed
by place):

```rust
let rows = VirtualRows::measured(viewport, 48.0);
rows.page_anchors(move || {
    lines.with(|lines| {
        lines
            .iter()
            .filter_map(|line| line.section().map(|id| (line.clone(), section_anchor(id))))
            .collect()
    })
});
```

Each row it names answers to its anchor whether it is built or not, and is followed and arrived at as a box is: a
link or an address naming it brings the row to the top of the view, below a header held over the rows and the
arrival margin, then the view to the top of every scroll around it, and keeps it there while the rows around it
are measured, until the reader presses, scrolls or types. The names are read again when what they read changes,
so a row that leaves the list takes its anchor with it. Call it where the list is built: the anchors are withdrawn
with the owner that made them. `use_page_anchor_at` reads the boxes that are places, so a list says which of its rows is
under a line from its own handle (`rows.row_at(offset)`), built or not.

Every anchor is a `register_page_anchor` registration underneath: one made after the address named it is arrived at
once it settles, and `PageAnchorRegistration::moved` reveals it again while the arrival lasts, which is what `page_anchor:`
calls when its box moves and the rows' anchors call when a row is measured.

## The current link

```rsx
[logic]
let here = memo(|| use_page_anchor_at(48.0));

[view]
box to:page_anchor("web") current:($here.as_deref() == Some("web"))
    text "Web"
```

`current:` marks a link as the current one of its set while it reads true, and is re-read whenever what it
reads changes. What it is the current one of is its destination's to say (`Semantics::current_kind`, through `Destination::current_kind`): a
route is the current **page**, an anchor the current **location** on the page, and a language or an outside
address plainly the current one. A link with nowhere to go right now (a disabled one) is the current one of
nothing. In Rust it is `StyledContainer::current(|| …)`. A box that is no link is marked current the same way,
plainly the current one of its set (`aria-current="true"`), as the chosen row of a `list` in a menu's trigger
is. A `span` takes no `current:`: a link the reader is shown as current belongs on a box.

The place under a bar comes from `use_page_anchor_at(line)`, which reads the anchor spanning a line of the primary
scroll's view (see [docs/primary-scroll.md](primary-scroll.md#the-place-under-a-line)); a link to a route
reads `navigator.is_at(&route)`, true on the page that route shows whatever its parameters.

| Target | A current link is |
| --- | --- |
| Web, document | `aria-current="page"` for a route, `"location"` for an anchor, `"true"` for a language or an outside address, on its `<a>`; removed when it stops being current. |
| Desktop | AccessKit's `aria_current` (`Page`, `Location`, `True`) on its `Link` node. The Windows adapter hands it to UI Automation; the AT-SPI (Linux) and macOS adapters of this AccessKit release do not pass it on yet, so a reader there announces the link without it. |
| Terminal | `, current` after its role in the plain-text reading (`Web, link, current`). |
| Web canvas, headless | Carried in the snapshot for tests; there is no reader to hand it to. |
| Android | In the tree as on the desktop, and not passed on: the Android adapter of this AccessKit release carries a link's address but not that it is current, so a reader announces the link without it. |

## Preparing the page ahead

A link to a route has the data of its page asked for while a person is about to follow it, where the route stack says
[what its pages read](navigation.md#what-a-page-reads): the page opens with less left to wait for. It happens

- once the mouse has rested on the link for 50 milliseconds, so crossing a row of links asks for nothing;
- as the link takes the keyboard;
- as a finger presses it, before it lifts.

Nothing is opened or built, and a press after that asks for nothing more. It is the box that does it, so every
component that takes a `to:` does too, and so does a `span`. A link whose page costs more than the head start is worth
says so:

```rsx
box to:(Page::Project { slug: String::from("telar") }) prefetch:false
    text "The whole project"
```

`prefetch:` takes an expression as well, read each time a person comes to the link. In Rust it is
`StyledContainer::prefetch(|| …)` and `TextRun::prefetch(|| …)`, and `LinkTarget::prefetch(|| …)` for a link handed to
a component. An anchor, a URI outside the app and a link to the page being shown prepare nothing, and neither does a
link on a [surface that keeps its links](#a-surface-that-keeps-its-links).

A route stack of an application's own takes part through `HistoryFollower::prepare`, which is handed the location.

## Links inside a paragraph

```rsx
text font_size:14
    span "Read "
    span "the repository" to:external("https://github.com/AdrielGBM/telar") color:$theme.accent
    span " or go "
    span "to the credits" to:page_anchor("creditos")
```

A `text` whose children are `span`s is one paragraph written as runs: shaped, wrapped and measured as one
text, each run restyled by the text properties it names (`color`, `font_weight`, `font_variation`…) and made a
link by `to:`, which takes the same destinations a box does. The text's own quoted content, if any, is the first
run. A `span` belongs inside a `text`, which is a build error elsewhere; any other element among a `text`'s
`span`s is a box set among its words (see [inline-boxes.md](inline-boxes.md)). In Rust it is `Text::runs(vec![TextRun::new(...).declaring(...).to(...)], ...)`, or
`Span::linking_to` on the spans of `Text::spanned_declaring` (or `Text::spanned`, which takes a whole style
rather than inheriting one) when the spans are found by scanning the text and their number moves with it.

| Target | A link run is |
| --- | --- |
| Web, document | An `<a href>` inside the paragraph's element, the other runs `<span>`s with only what they declare. The browser activates it like any link, and the activation is taken back and reported as `Event::RunActivated { box_id, run, opening }`, which the app follows, as a box's is (see [the document target](#the-document-target)). |
| Web canvas, desktop, Android, headless | Followed on a tap on its glyphs, found with `TextMetrics::index_at`, and on Enter while the keyboard is on it; the mouse pointer takes the link shape over it. Ctrl, Cmd or Shift, or the middle button, ask for a view beside this one, as on a box. |
| Terminal | Its style on its cells, and an OSC 8 hyperlink over them when it links outside the app. |
| Accessibility (AccessKit) | A `Link` node after its paragraph, named by its words and carrying its URL, which a reader focuses and follows as it does a link on a box. |

Runs that touch and go to the same destination are one link, as a link with a word in bold is written: one stop, one
link a reader is told of, one `<a>` around its words, and a press on one run released on another follows it. Another
destination, or anything between the two, a space or a box, makes two. Two links written side by side to one place,
with nothing between them, read as one.

Each link is a stop of its own on every target, where it stands among the words: Tab goes through the links of a
paragraph and the boxes set among them in the order they are read. The keyboard's ring goes around its words, one on
each line they are broken over, and a link reached by the keyboard is brought into view, not the whole paragraph. The
document leaves the ring to the browser, whose `<a>` holds its focus. A link stays the one the keyboard is on by its
place among the paragraph's links, so words and links added after it, as an answer is written, never move the keyboard;
one that no longer links lets it go.

## Per target

| Target | Route | Anchor | External | Modified press |
| --- | --- | --- | --- | --- |
| Web, document | `<a href>` with the serialized location; a click is taken back from the browser and pushed | `<a href="/current#name">`, taken back and revealed | `<a href target="_blank" rel="noopener">` for a web page, which the browser opens in a new tab; other schemes (`mailto:`) are written in place, still `rel="noopener"`, and taken back and opened by the app | Left to the browser on a surface whose links go out: Ctrl/Cmd/Shift and middle click open a tab or window; taken back and caught as asked beside on one that keeps them |
| Web, document, a press in a link's [grown target](accessibility.md#the-smallest-pointer-target) around its `<a>` | `push_location` | Revealed | As on a web canvas | As on a web canvas |
| Web, canvas | `push_location` | Revealed | `window.open(uri, "_blank", "noopener")` for a web page, in place otherwise | Ctrl/Cmd/Shift and middle click open the route in a new tab |
| Desktop | `push_location` | Revealed | The `OpenURI` portal on Linux (with `system-theme`), and `xdg-open` only where there is no portal to ask; a portal that refuses the URI is reported, not routed around; `ShellExecuteW` on Windows; `NSWorkspace` on macOS | Followed in place |
| Android | `push_location` | Revealed | An `ACTION_VIEW` intent | — |
| Terminal | `push_location` (saved like any location) | Revealed | Enter opens it with the system launcher; its glyphs are an OSC 8 hyperlink the terminal can open itself | Followed in place |
| Headless | `push_location` | Revealed | Whatever opener a test installed with `set_uri_opener`; none by default | Followed in place |

Assistive technology activates a link the way it activates any control: on the desktop, AccessKit's `Click`
focuses it and runs its activation, which follows it as a tap does, and the node carries `Role::Link` with its
destination, which the desktop publishes as the node's URL. On a document the `<a>` is what a
reader activates, and the browser reports it like a click.

### The document target

The `<a>` is the link: it carries its address, so the browser announces it, offers it in its context menu
("open in new tab", "copy link") and activates it on a click, on Enter and for a screen reader. A press or Enter that
reached the app through the document says so (`Delivery::Document` on `Event::PointerReleased` and
`Event::KeyPressed`), and Telar's own activation of a link's `<a>` stands aside for it; listeners on the host
report each activation instead: a `click` (the primary button, Enter, a reader) and an `auxclick` (the
middle button) on an `<a>` are reported as `Event::BoxActivated`, or `Event::RunActivated` for a link inside a
paragraph, and the app activates the box as any other activation does: its `on_press` once, then its destination,
followed as the link's surface follows links through the same `follow_link` every target goes through (pushed, revealed,
opened by the system, or handed to a catcher), opening as the activation asked (`LinkOpening::pressed` of the click's
modifiers and button). The report says who follows it (`FollowedBy`): the app, with the activation's default
prevented, or the browser, which already went there. Input that reaches the app without passing through the document
says that instead (`Delivery::Direct`): a preview's play dispatches its taps and keys straight into the canvas, where
no `<a>` sees them, so Telar activates the link itself, as on every other target.

Which surface a link is on is in the frame: each surface nested in it is marked with where its links go
(`DrawCommand::PushSurface`'s `links`), and the `<a>` of a link on a surface that keeps its links carries
`data-telar-caught`. Only on a surface whose links go out does the browser follow an activation, reported as
`FollowedBy::Surface`, and only one it opens beside the page: a click with Ctrl, Cmd or Shift held, a middle click,
and a plain click on a web page outside the app, whose `<a>` opens in a new tab. The app could only open those with
a script, which brings a tab to the front rather than opening it behind the page or in a window of its own, and
which some browsers refuse once the click is over, which is when the app follows it. On a surface that keeps its
links, as a preview's canvas does, none is left to the browser.

The runtime grows a link's pointer target to `MIN_TARGET` without growing its `<a>` (see
[docs/accessibility.md](accessibility.md#the-smallest-pointer-target)). A press there, which the `<a>` never sees,
is the runtime's: a tap pressed and released on the link's laid-out box is the `<a>`'s to activate, and one that
begins or ends in the grown area around it is activated by Telar, with its modifiers and button, as on a canvas. A
link an owner presents, which never holds focus, is activated by Telar when its owner activates it.

The platform captures the pointer so a drag that leaves the host keeps arriving, but only once a press travels
past the tap slop (`platform_core::TAP_SLOP`, 8 logical pixels), which is also the distance past which a press
stops being a tap for Telar: a captured pointer's `click` goes to the host rather than to what was pressed, so
capturing on every press would keep every native `<a>` from activating.

## Limits

- An `href` does not carry the `?telar-*` page settings a push carries, so a link opened in a new tab starts
  without them.
- A route opened beside the app exists only on the web; elsewhere a modified press follows it in place.
- Windows and macOS openers are compiled only on those systems and have not been exercised on a device.
- A synthetic pointer event is untrusted, so the browser test checks that a press does not capture the
  pointer and that a click is taken back, not that a real drag is captured past the slop.
- The browser's context menu still opens a link where the browser takes it, on every surface: "open in new tab" on
  a link of a surface that keeps its links leaves it, as the menu is the browser's and reports nothing to the page.
- On a surface whose links go out, Alt with a click is no request the app reads: the click is taken back and followed
  in place, where a browser left to itself might download the link.
