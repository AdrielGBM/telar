# Prerendering

`cargo telar build --target web --prerender` writes every page of a browser build ahead of time: the
document the browser would first show at each location, in each locale, readable before the module has
loaded — by a person on a slow connection, a reader with scripts off, and a crawler. It is one file for
everybody, and its stylesheet [fits it](#one-page-every-reader) to the color scheme and the width of whoever
opens it. Each page also carries the inputs it was built from, so a client can start from the same ones.

Prerendering is web packaging, so it lives in the CLI and in `[telar.web.prerender]`, never in `.rsx`. The
one thing an application says about it is which pages it has, and that is a property of its routes that
means the same on every target.

## Using it

```sh
cargo telar build --target web --renderer dom --prerender
```

```toml
[telar.web.prerender]
widths = [1280, 320, 360, 390, 430, 768, 1024, 1536, 1920]  # the surfaces a page fits, in CSS pixels, its own first; default shown
height = 800                # how tall each of them is; default shown
color_schemes = ["light", "dark"]  # the schemes a page fits, its own first; default shown
reduced_motion = false      # left out, unknown
high_contrast = false       # left out, unknown
locales = ["en"]            # the system locales assumed, most preferred first; left out, none
regional = "fw-mon-hc-h23"  # what the reader set apart from their language; left out, the page's locale decides
dead_links = "warn"         # "deny" fails the build on a link that leads nowhere; default shown
wait = 10                   # how long a page waits for the data it is to have, in seconds; default shown
```

Every key is optional. A preference left out is one the page is built not knowing, which is what a browser that
has not answered yet reports too. The table is inherited from a workspace `telar.toml` key by key, a list as a
whole.

The first width and the first scheme are the page's own: what its markup says, what a crawler that applies no
stylesheet reads, and the [inputs](#the-determinism-contract) the client starts from. Every other is somebody the page
[is fitted to](#one-page-every-reader). A list of one writes the page for that one alone, as an app with a single
scheme wants: `color_schemes = ["dark"]`. Put first the width whose elements most readers should be served where the
app builds other ones on another width, since those are what a stylesheet cannot bring.

The pages an app has are the ones its route type lists in `Route::pages`, while a navigator built on it
follows the app's address:

```rust
#[derive(Clone, Route)]
enum Page {
    #[route("/")]
    Home,
    #[route("/projects/:slug", pages = every_project)]
    Project { slug: String },
    #[route("/search", unlisted)]
    Search(#[params] Query),
}

fn every_project() -> Vec<Page> {
    projects::ALL.iter().map(|project| Page::Project { slug: project.slug.to_owned() }).collect()
}
```

A derived route lists every page whose pattern names no field, with default parameters. One that names a field is
listed by the function `pages = …` names, and `unlisted` leaves out a page that needs something only the running
app has — a search result, a record fetched at run time. It is still opened by its address; it is just not
written ahead. An app whose routes name no pages, or
that follows no address, gets its root page alone.

A page whose address the app leaves for another as it opens, as a [guard](navigation.md#guards) does with a page only
someone signed in may see, is not written: its file would show at that address what the app never shows there. The
build names the page and where the app went, and leaves it out of `sitemap.xml`. Mark such a route `unlisted`. Where it
is the root page itself, the root is left as the plain build writes it. A guard that answers `Passage::Wait` moves
nowhere, so its page is written as the `waiting` slot; mark that route `unlisted` as well.

### Pages with remote data

A build asks nobody for anything unless a resource says so, so it needs no network and gives the same pages every time.
A page that reads [remote data](remote-data.md) is written showing it loading, and the browser asks for it as the
application starts. What everybody is served the same, a list of articles or a price, is written into the page by a
resource kept in pages:

```rust
fn policy() -> Policy<Self> {
    Policy::new().keep(Keep::named("articles", 1).in_pages())
}
```

The build then asks for it and waits up to `wait` seconds a page, retries included, and the page shows it before the
module has loaded. The application starts from it, so the page is taken over as it was written, and asks for it again
once it runs. Several pages are written at once, so the server hears from several of them at a time.

One that does not arrive fails the build, naming the page, the resource and why: written as it stood, the page would show
an error to everybody until the next build. Nothing is followed while a page is written, and no mutation is sent.

### Links that lead nowhere

Each page says where its links go, those among the words of a text included, and the build checks the ones that stay
in the app:

- a link to an address the route type has no page for, which would open the `#[not_found]` page;
- a link to a named place, on its own page or on another the build wrote, where no `page_anchor` has that name.

It names the page, the link and the address, once per address with how many more pages have it, and goes on. Under
`dead_links = "deny"` it names them all and then fails, for a build that runs unattended. A link to a page that is only
not written ahead, such as an `unlisted` one, is not dead, and neither is a link to a place on it, or on a page opened
with parameters, whose places nobody has seen. An app that follows no address has no pages to check against, so only the places of its page are.

## What the build writes

| File | What it is |
| --- | --- |
| `index.html` | The app at its root. Under an address that carries a locale, the page that sends a reader to the root of their locale instead; see [the root of a site in several locales](web-packaging.md#the-root-of-a-site-in-several-locales). |
| `<locale>/<segments…>/index.html` | Every page in every locale the address carries (`en/index.html`, `es/projects/index.html`); `<segments…>/index.html` when it carries none. |
| `404.html` | What the app shows at an address it has no page for: the route's `#[not_found]` page, or the page the navigator starts on. It is written once for every such address, so what draws the address itself shows it only as the app runs. Its URLs are written from the site's root, since a host serves it at any depth. |

Each is the page template expanded as for a plain build, with:

- `%telar.prerendered%`: the content of the element the app fills, as the elements the document renderer
  would create, each carrying `data-telar-id`;
- `%telar.host%`: the attributes of that element — `data-telar`, the surface's background and color scheme,
  and the document-scroll overrides when the page's root scrolls as the document;
- `%telar.state%`: the inputs, as `<script type="application/json" id="telar-state">`;
- `%telar.meta%`: the tags that describe the page (its description, canonical and alternate-language links,
  link-preview tags; see [Describing the site](web-packaging.md#describing-the-site)), followed by the
  stylesheet that [fits the page to its readers](#one-page-every-reader) and the one the boxes need to look as they
  will once the app runs;
- `%telar.lang%`, `%telar.dir%` and `%telar.title%` from the page itself: its locale and the surface title the
  app derived for it (see [docs/surface-title.md](surface-title.md)).

Every URL a page writes for an output file starts with the site's base path (`/app-….js`, `/docs/app-….js`
under `base = "/docs/"`), and so do the links and pictures inside it: the app is prerendered with that base as
the path its addresses and its files live under, the same one it reads from the page once it runs. With
`--prerender` the build also writes `sitemap.xml` when the site has an `origin`.

## How a page is written

The build compiles the app once more, for the machine running it, with the frontend the web build names
and `telar/prerender`, then starts that binary once per page with `TELAR_PRERENDER` holding the request, and once
more per page and width to see what everybody else is shown. The binary's `run()` sees the request and, instead of
opening a window, builds the tree the way every runner does, lets it settle and writes back what it drew. One process
each, because one browser tab is one fresh start, and so is the client that will take the page over.

A page is written from the frame the app **settled** on: frames are run on the runner's own clock until two
in a row compose the same commands and nothing animates, ten seconds of motion at most. An entrance animation
has finished, so content that fades in is written visible. A page still changing after that is written as it
stands, with a warning naming it.

As many pages are written at once as the machine has threads, and come out as they would one after another: the files
are the same, and what the build says of them is in the order of the pages.

Text is measured with the glyph shaper and the app's own fonts, where the browser measures with its own
canvas. The elements carry what each box *declared* (its flex and grid intent), not the rects measured here,
so the browser lays the page out itself and a difference in measuring moves nothing — except where the app
itself branches on a measured size.

## One document, two writers

What a frame says the document is — which elements, in which order, with which attributes, CSS and SVG — is
worked out once, in `telar-renderer-dom`'s `document.rs`. The browser's reconcile brings the live document in
line with it; the prerender writes it out as markup (`html.rs`). Both read the same description, built by the
same functions, so a page written ahead of time and the page the app then draws are the same elements with
the same attributes. `src/prerender_parity.test.rs` checks it in a real browser: one frame, reconciled into one
host and written as markup into another, read back as the same document.

## One page, every reader

A page is written for one reader: its own width and scheme. What another is shown is asked of the app too, and the page
is fitted to them by a stylesheet, so nobody waits for the module to see their own colors or a page as wide as their
phone.

**What they are shown** is what the client will draw for them. The app starts from the page's own inputs, as the client
does, and is then told of the other reader: their size, then their preferences. A box both trees have has one id in
both, so it is known in the page by its `data-telar-id`. The remote data the page was written with is restored, and
nobody is asked for it again. Each width is a process, which shows its schemes one after the other.

**What differs becomes a rule.** Each element of the page is compared with the one of its id, tag and parent, or with the
one the app built again in its place, the same but for how it looks: its inline style, the attributes that say how a shape is drawn, and the host's background and color scheme. Only a difference is
written, in one `<style id="telar-readers">` ahead of the page's other styles, over the inline ones:

```html
<style id="telar-readers">
@media (width<1024px){[data-telar-id="12"]{width:768px!important}}
@media (width<768px){[data-telar-id="12"]{width:430px!important}}
@media (prefers-color-scheme:dark){[data-telar]{background-color:#101112!important}}
</style>
```

- **A width serves from itself up to the next.** What is sized by the surface is then never wider than it: a phone of
  412 pixels shows the page written at 390, a little narrow rather than cut. Widths above the page's own take over from
  themselves up, and the narrowest serves whatever is under it. The widths by default are the narrowest phone in use,
  the sizes most phones come in, a large phone, a tablet upright and on its side, and the two sizes most larger screens
  come in.
- **A scheme and a width are told apart.** The page's own scheme is fitted at every width, then the other scheme at the
  page's own width, and each further pair is compared with what the rules before it already make of the page. Only what
  neither explains, such as a color used on a phone alone, is written under both conditions.
- **An element a reader is not shown** is taken out of sight, unless another stands in its place.

**What a stylesheet cannot say** stays the page's own until the app runs: other words, another address or label, another
order, an element the page lacks, a drawing with other shapes. The build names each, with the page and the widths it is
so at:

```text
[cargo-telar] until the app runs, some readers see what is written for another:
[cargo-telar]   the page at /: <button> "Menu" is not there, at 320, 360, 390, 430 px (and on 3 more page(s))
```

An element the page has and the reader's own has not is left in sight where something stands in its place, since a menu
taken away with nothing to open it is worse than a wide one. The way out is to build the same elements at every width and
let the style decide, which is a rule: `max_width:`, `flex_wrap:`, a size worked out from the surface. The page does not
carry both forms with one out of sight: each box would then be there twice under ids the client never gives, for it to
take one away as it starts, and a crawler or a reader mode would read the page twice.

## The determinism contract

A prerendered page names every element by its `data-telar-id`, which is the layout node the widget was built
with. Layout nodes are numbered in the order they are created, so the same tree built in the same order from
the same inputs carries the same ids — on the host that wrote the page and in the browser that loads it.

**The inputs** are what the page carries in `telar-state`:

| Field | What it is |
| --- | --- |
| `version` | The format; a client reading another builds from nothing. |
| `location` | The address the app settled on, with no base path (`/es/projects`). `null` on `404.html`. |
| `locale` | The locale the app was in. |
| `preferences` | The system preferences of the page's own reader (`[telar.web.prerender]`). |
| `surface` | The size the page's own reader sees it at. |
| `signals` | The value of every keyed signal the tree read (`hot_signal`), and the theme's mode and scheme preference, as JSON by key, with the remote data kept in pages. |

**The order** is the runner's. Before the tree is built: the assumed preferences are reported, the surface
size, the location, and the surface title the window was opened with. Then the app's `root()` is mounted and
told the surface's size. A client that does the same, from the same inputs, builds the same nodes.
`crates/telar/src/prerender_flow.test.rs` holds the two to it: the runner on a headless platform and the
prerender, given the same inputs, open the same element ids in the same order, and two prerenders of one page
are identical.

**What the app owes it:** a tree built from those inputs alone. Anything else the first build reads — the
clock, a random number, the machine's environment, a file, a preference the app kept for itself — gives the
client a different tree. State that does not come from the source has to be keyed (`hot_signal("…", init)`)
to travel in the page; a `.rsx` signal starts from its declared value on both sides, so it needs nothing.

## Taking the page over

Under the document renderer the client **adopts** the page it was served instead of building it again: the
elements the reader is already looking at, scrolling and maybe focused on are the ones the app goes on
drawing into. A web canvas does not: it replaces the page once it has drawn its first frame.

### Starting from the page's inputs

Before the tree is built, the runner reads `telar-state` and starts from what the page was written from:

1. the **assumed preferences** are reported as the system's, the **surface** is the size the page was laid
   out at, the **locale** is the page's, and every **keyed signal** and the theme's mode and scheme preference
   are restored, so `hot_signal("…", init)` starts from the page's value rather than from `init`;
2. the location is the address the page is served at, which is the one it was written for, and the tree is
   mounted;
3. then the browser catches up, the way any later change arrives: the preferences it really reports, the real
   surface size, the scheme the reader chose (`telar.scheme` in the preference store), the keys they gave the
   commands of an app that [keeps them](keyboard.md#giving-commands-other-keys) and what the page's remote data
   has become since;
4. every animation the build started is run to its end, because the page was written once the app had
   settled: an entrance has already played for the reader, and playing it again would hide what they are
   reading.

Ids are handed out by a counter, so the order matters more than it looks. A tree built straight from this
browser's preferences shifts the id of every node after the first one that differs; built from the page's
inputs and then updated, only the subtree that really changes is new. A state of another `version`, or one
that cannot be read, is ignored, and the app builds from nothing as it does without a page.

### The first frame

The document renderer indexes the host's elements by `data-telar-id` when it is created, and its first frame
takes each box's element from there instead of creating one:

- **Matched by id, checked by tag and parent.** An element whose tag is the box's, and whose parent is the
  element the box belongs in, is kept. Its style, attributes, text and drawing are read once and compared with
  what the frame says, and what differs is **patched in place**: an attribute set or removed, text rewritten in
  its own text node, a shape's attributes changed. A selection inside a paragraph survives a translated word.
- **Rebuilt only where it no longer fits.** An element served with another tag, or under another parent, is
  not that box any more. Its subtree is built from the frame, with a warning in a debug build and a `tracing`
  event in release, since it means the page was written from inputs the client does not share. Its parent and
  siblings are still adopted: the host is never rebuilt whole.
- **Paint that is not a box** (the host's own panels, the presentation pieces inside a box) is adopted in
  order, the same way.
- **The rules for readers go with it.** `telar-readers` is over every inline style, so the frame takes it out as it
  starts, before anything is measured, and says the reader's own values itself. Both happen before the browser paints.
  A frame that could not be drawn leaves the page with its rules.
- **Swept once its parent is in order.** Nothing served is removed while the frame may still claim it: what an
  element held and the frame did not claim goes once every box under it has been brought in line, since only
  those could have claimed it.
- **The text entry**, the `<input>` or `<textarea>` the document renderer types through, is not part of the
  page. It is appended after the served content, which moves nothing, or taken over if the host already holds
  one.

A drawing over pixels the app makes at run time is written without them: the `<image>` is in the page with no
address, and the first frame gives it one, which is an attribute rather than a new element. The files a page
links (a picture's `src` and `srcset`) are addressed by the running app from the site's root whenever they
are on the page's own origin, the way a page writes them, so an adopted `<img>` keeps the address it was
served with.

### Continuity

What the reader did before the module loaded stays theirs:

- **Scroll.** The document keeps its scroll; the primary scroll reports where it arrived, and the arrival is
  kept through the first frame. A box that scrolls itself keeps its offset, and the app is told it.
- **Focus.** A reader who tabbed to a link keeps it: the platform does not take focus for the app when
  something on the page already holds it, and the first frame tells the app which box that is.
- **Selection and media.** The text nodes and the `<img>` elements are the served ones, so a selection and a
  picture already decoded stay as they are.
- **What happens before the app runs.** Links are real `<a href>` and the page scrolls as the document, so both
  work with no module at all; the app takes the clicks back once it runs.

When the primary scroll stops being the document's, the host is given back without the overrides the page was
served with (`height`, `touch-action`, `overflow-x`), as if the app had set them itself.

`crates/renderer/renderer-dom/src/hydration.test.rs` checks the first frame in a real browser: the same nodes
before and after, no structural mutation on a clean take-over (`MutationObserver`), a page written for another width and
scheme that shows the browser's own before the frame and the same after it, attributes and text patched
where they stand, a subtree rebuilt alone, `to:` and the keyboard on adopted elements, and scroll and focus
kept. `crates/telar/src/runner/hydration.test.rs` checks the order: a tree whose shape depends on the scheme is
built under the page's and opens the page's ids, then shows this browser's scheme, the page's keyed signal and
its entrance at its end in the first frame, and what the build writes for another reader is that reader's first frame.
`crates/tools/cargo-telar/src/prerendered_site.test.rs` opens every page of a built site on a phone and a desktop in each
scheme, with scripts off and then with the app.

## Every target

Prerendering means something only to a browser, and a page is written once whatever renders it later:

| Target | What happens |
| --- | --- |
| web-dom | The page is the document the reconcile would build, fitted to whoever opens it, and the client takes it over in place from the inputs it carries. |
| web canvas | The page, fitted the same way, is readable until the canvas draws its first frame, which then replaces it and its rules. On a browser that cannot draw, it stays. |
| desktop, TUI, Android, headless | Not applicable: there is no page to serve. `Route::pages` means the same there — the places an app has — for any tool that visits them. |

## Limits

- A page fits the widths and the schemes it was written for, as far as a stylesheet can. Where the app builds other
  elements or says other words for a reader, they arrive with the first frame; the build
  [says which](#one-page-every-reader).
- Between two widths a page shows the narrower one's sizes, and under the narrowest, that one's: what the app draws at
  the surface's edge, such as the thumb of a scrollbar, stands at the narrower one's edge. A width of the project's own
  readers can be added to `widths`. What is sized by the surface's height is the one `height`'s on every screen.
- A media query counts a scrollbar that takes room as part of the width, and the app does not. On a desktop with one, a
  page sized by the surface is wider than it by the scrollbar at exactly one of its widths, until the first frame.
- The scheme is the browser's. Only the app knows a scheme the reader chose in it, or a theme of the app's own it keeps
  for them, so either arrives with the first frame. A theme worked out from the scheme, for the whole app or for a box
  with `theme:`, is fitted like everything else.
- A page is written for one answer about reduced motion and high contrast. Settled, a page with less motion is the same
  page; one with more contrast arrives with the first frame.
- A drawing whose outline differs, such as a rounded panel as wide as the surface, is redrawn through the `d` property.
  A browser without it shows the page's own outline in the reader's colors.
- A page assumes no date: it is written once and read on any day, so `use_today()` is `None` while it is built,
  and the reader's date arrives with the browser's first snapshot, like any other preference that differs.
- A page served at an address other than the one it was written for (`404.html` at any path, a host that
  rewrites unknown paths to a page) is built for the address it is at, and whatever differs is patched or
  rebuilt as above.
