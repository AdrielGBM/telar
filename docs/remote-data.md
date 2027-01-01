# Remote data

What a component shows from a server arrives later, may not arrive, and stops being true while it is on screen. A
resource says once how it is fetched and for how long to believe it, and the components that read it say no more than
which one they want:

<!-- rsx
[logic]
use std::time::Duration;
use telar::remote::{Failure, Policy, Retry};

#[derive(Clone, PartialEq)]
struct Todo {
    id: u32,
    title: String,
}

async fn get_todos(page: u32) -> Result<Vec<Todo>, ApiError> {
    Ok(vec![Todo { id: page, title: String::from("Milk") }])
}
-->
```rsx
[logic]
#[derive(Clone, Debug, PartialEq)]
enum ApiError {
    Unreachable,
    NotFound,
}

impl Failure for ApiError {
    fn retry(&self) -> Retry {
        match self {
            Self::Unreachable => Retry::Backoff,
            Self::NotFound => Retry::Never,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Todos {
    page: u32,
}

impl Fetch for Todos {
    type Data = Vec<Todo>;
    type Error = ApiError;

    async fn fetch(self) -> Result<Vec<Todo>, ApiError> {
        get_todos(self.page).await
    }

    fn policy() -> Policy<Self> {
        Policy::new().fresh_for(Duration::from_secs(60))
    }
}

let page = signal(1);
let todos = remote(move || Todos { page: page.get() });

[view]
col gap:12
    match $todos
        RemoteState::Idle | RemoteState::Loading
            spinner label:"Loading"
        RemoteState::Failed(_)
            button label:"Try again" on_press:(move |_| todos.refresh())
        RemoteState::Ready(rows)
            for todo in $rows key todo.id
                text "{$todo.title}"
    button label:"Next page" on_press:(move |_| page.update(|page| *page += 1))
```

The type is the key. `fetch` is handed the key and nothing else, so whatever the request depends on is a field of it:
the page, the search, the project. Two components that read equal keys, in one window or in two, share one request
and one copy of what it brings, and when a signal the key reads changes, the component reads the new one.

`get_todos` is the application's own, over whichever client it uses. What `fetch` returns is polled on the UI thread,
as [work that waits](background-work.md#work-that-waits) is, so nothing in it has to be `Send`; a client that blocks
goes inside `run_on_worker`.

## What a component reads

`remote` answers a `Remote`, a `Copy` handle any closure may capture:

| | Reads |
| --- | --- |
| `get()`, or `$todos` in a view | the `RemoteState`: `Idle`, `Loading`, `Ready(data)` or `Failed(error)`. `peek()` is the same without following it |
| `data()` | the data alone, `None` until it arrives |
| `activity()` | what is being done about it: `Idle`, `Fetching`, `Retrying { failures }`, or `Waiting` for a network |
| `refresh_error()` | why the last refresh failed, while the data from before it is still shown |

What arrived is shared, an `Rc` of it, and a loop takes its rows from that `Rc`: neither a plain `for` nor a `virtual`
one copies the list.

The state says what there is to show and nothing of the request, so a list is not built again because it is being
refreshed, nor when the refresh brings the same rows. Once there is data it stays `Ready`: a refresh that fails is told
by `refresh_error()`, and takes nothing off the screen.

`remote_when` is for what may have nothing to ask for yet. Its key is an `Option`, and while that is `None` it asks for
nothing and reads `Idle`, which is how one resource waits for another:

<!-- rsx
[logic]
use std::convert::Infallible;

#[derive(Clone, PartialEq, Eq, Hash)]
struct Me;

impl Fetch for Me {
    type Data = u32;
    type Error = Infallible;

    async fn fetch(self) -> Result<u32, Infallible> {
        Ok(7)
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Projects {
    owner: u32,
}

impl Fetch for Projects {
    type Data = Vec<String>;
    type Error = Infallible;

    async fn fetch(self) -> Result<Vec<String>, Infallible> {
        Ok(Vec::new())
    }
}
-->
```rsx
[logic]
let me = remote(|| Me);
let projects = remote_when(move || me.data().map(|id| Projects { owner: *id }));

[view]
if let RemoteState::Ready(names) = $projects
    text "{$names.len()} projects"
```

### Moving between keys

A key that changes, a table moving to its next page, reads `Loading` until the new one arrives. `keep_previous` shows
what was there meanwhile, and `is_previous()` says that it is what is shown:

```rust
let page = signal(1);
let todos = remote(move || Todos { page: page.get() }).keep_previous();
let faded = move || todos.is_previous();
```

It is off unless asked for: where the key says whose data it is, one person would be shown under another's name. What a
`clear()` let go of is not shown again.

A part of the data is a `memo` over it, `memo(move || todos.data().map(|todos| todos.len()))`, which wakes nothing while
it stays the same.

## A list that arrives a page at a time

An endless list is a `FetchPages`, declared as a `Fetch` is. A page is its rows and what the ones beside it are asked for
with, `None` where there are no more:

```rust
impl FetchPages for Messages {
    type Item = Message;
    type Cursor = MessageId;
    type Error = ApiError;

    async fn fetch_page(self, at: Option<MessageId>) -> Result<Page<Message, MessageId>, ApiError> {
        api::messages(self.chat, at).await
    }
}
```

`remote_pages` reads it, and answers every row that has arrived as one list:

```rust
let messages = remote_pages(move || Messages { chat: chat.get() });
```

| | |
| --- | --- |
| `get()`, `peek()`, `data()` | the rows, as a `Remote` reads its data |
| `load_next()`, `load_previous()` | asks for the page after the last row, or before the first |
| `has_next()`, `has_previous()` | whether there is one |
| `is_loading_next()`, `is_loading_previous()` | whether it is being asked for |
| `activity()`, `refresh()`, `refresh_error()`, `keep_previous()` | as a `Remote`'s |

A list calls `load_next` whenever its end comes near, as often as it likes: a page being asked for is not asked for twice.
One that fails is told by `refresh_error()` with the rows left in place, and calling for it again asks for that page
alone.

A refresh asks for the pages that are held one after another, from the first of them and each with what the one before it
names *now*, since rows come and go between two. They are shown together once all have arrived, so no row is shown twice
or missing, and if one fails the old ones stay.

`Policy::new().at_most(pages)` holds so many pages: loading one more at an end lets go of one at the other, which is asked
for again as it is scrolled back to. It needs a server that names the page before as well as the one after.

The data of such a resource is a `Pages`. It is what `prefetch`, `changes` and the rest of the cache know, and what a
draft edits, with `iter_mut`, `retain`, `push_front` and `push_back`.

## When it is asked for again

What arrived is believed for as long as the policy says, 30 seconds by default. Past that it is still shown, and asked
for again when:

- something starts to read it;
- somebody comes back to the application;
- the network returns.

`refresh()` asks for it whatever its age. A request that is already on its way is joined, never repeated.

| `Policy::new()` and | |
| --- | --- |
| `fresh_for(time)` | how long it is believed. Zero asks each of those times |
| `fresh_until_invalidated()` | it does not age: it is asked for again only once the application says it changed |
| `every(time)` | it is asked for by the clock too, while something reads it and somebody can see the application |
| `retries(times)` | how many times in a row it is tried again, 3 by default |
| `unused_for(time)` | how long it is kept once nothing reads it, 5 minutes by default |
| `answers_offline()` | it is asked for with no network as well, as a file or a server on the same machine is |

**Every error says whether to try again.** `Retry::Never` is for what would answer the same, `Retry::Backoff` for what
may pass, tried again after 1 s and then after twice as long each time, up to 30 s, and `Retry::After(time)` for a
server that says when. The state stays as it was while it is retried, and the error is shown once it no longer is.

**With no network nothing is sent.** What is asked for waits, reads as `Activity::Waiting`, and goes out as the network
returns. A machine that cannot tell whether it has one is taken to have it.

**A request ends with whoever wanted it.** When nothing reads a key any more, its component gone or its page changed,
the future is dropped where it stands, and what had already arrived is kept for `unused_for`. Whether that aborts the
request is the client's to say: [Background work](background-work.md#work-that-waits) tells what each kind does. A view that is built again in the same turn keeps its request.

## Data that arrives by itself

A server that says what changes, over a socket or a stream of events, is heard by `follow`, beside `fetch`:

```rust
fn follow(self, feed: Feed<Self>) -> Option<LocalFuture<Result<(), ApiError>>> {
    Some(Box::pin(async move {
        let mut events = api::events(self.chat).await?;
        loop {
            match events.next().await? {
                ChatEvent::New(message) => feed.edit(move |messages| {
                    if messages.iter().all(|known| known.id != message.id) {
                        messages.push(message.clone());
                    }
                }),
                ChatEvent::ManyThings => feed.refresh(),
            }
        }
    }))
}
```

It runs while a component reads the key, once however many do, and is dropped with the last of them, which is what closes
the connection. It starts before `fetch` does, and starting always asks for the data, fresh or not: nobody was listening
until then.

- **What is heard while the data is on its way is made again to what arrives**, which may hold it already or not. So an
  edit comes to the same made once or twice: it looks for the row by its id before it puts one in.
- **What is heard while a write shows its own** waits for what the server answers after it, so the row somebody just wrote
  does not show twice.
- **A connection that ends with an error is made again** by what the error says of trying again, for as long as something
  reads the key, and the data is asked for whole then, for what was missed. One that ends with `Ok`, or with an error that
  says `Retry::Never`, waits for a `refresh()`.

## Writing

A write is a type as well: what it is given, how it is sent, and what it leaves out of date.

<!-- rsx
[logic]
use std::convert::Infallible;
use telar::remote::{Changed, Lane, RunId};

#[derive(Clone, PartialEq, Eq, Hash)]
struct Todos {
    page: u32,
}

impl Fetch for Todos {
    type Data = Vec<String>;
    type Error = Infallible;

    async fn fetch(self) -> Result<Vec<String>, Infallible> {
        Ok(Vec::new())
    }
}

async fn put_title(_id: u32, _title: String, _run: RunId) -> Result<(), Infallible> {
    Ok(())
}
-->
```rsx
[logic]
#[derive(Clone)]
struct RenameTodo {
    id: u32,
    title: String,
}

impl Mutate for RenameTodo {
    type Output = ();
    type Error = Infallible;

    async fn send(self, run: RunId) -> Result<(), Infallible> {
        put_title(self.id, self.title, run).await
    }

    fn changes(&self, _: Result<&(), &Infallible>, changed: &mut Changed) {
        changed.all::<Todos>();
    }

    fn lane(&self) -> Option<Lane> {
        Some(Lane::of(self.id))
    }
}

let title = signal(String::new());
let rename = mutation::<RenameTodo>();

[view]
row gap:8
    text_input label:"Title" value:title
    button label:"Rename" on_press:(move |_| rename.run(RenameTodo { id: 1, title: title.peek() }))
    if !rename.pending().is_empty()
        spinner label:"Saving"
```

`changes` is told how it ended and says what is no longer true. It is always written, since a write that leaves the
screen as it was is the usual mistake, and it is called for a write that failed too, which the server may have applied
before its answer was lost. An empty body says that nothing changed.

| `Changed` | |
| --- | --- |
| `all::<Todos>()`, `one(key)`, `matching(\|todos: &Todos\| …)` | may no longer be true, and is asked for again |
| `set(key, data)` | is what the server just answered, so nothing is asked for |
| `forget(key)` | is no longer there |

`mutation::<RenameTodo>()` answers a `Mutation`, a `Copy` handle that tells of what was run through it and of nothing
else:

| | |
| --- | --- |
| `run(input)` | sends it |
| `pending()` | what was run and has yet to end, for a view that shows it as on its way |
| `outcome()` | how the last run ended, `None` until it does and while another is under way. The error is the one the type declares |
| `activity()` | what is being done about the last run that has yet to end: `Fetching`, `Retrying`, or `Waiting` for a network |
| `on_settled(\|outcome\| …)` | called with how each run ends. It goes with the component that registered it |

**A write is seen through.** It belongs to the application and not to the page it was sent from, so leaving the page
does not lose it. There is no canceling one: once it is sent, nobody can say whether the server applied it. A write
that panics leaves `pending` with no outcome, and `remote_cache().clear()` gives up on every one.

**It is sent once.** A repeat may not be safe, so one that fails is not sent again unless its `policy` says
`MutationPolicy::new().retries(times)`. The `RunId` that `send` is handed is the same for every try of a run, which is
what a server recognizes a repeat by. With no network a write waits, and goes as it returns, unless its policy says
`answers_offline()`.

**Lanes keep an order.** Those with an equal `Lane` go one at a time, in the order they were run, whatever types they
are of; the others do not wait for each other. A lane is made of a value, and an id of a type of its own keeps it apart
from every other number.

### Showing it before it lands

`draft` edits what is held, so that a write is seen at once:

```rust
fn draft(&self, drafts: &mut Drafts) {
    let RenameTodo { id, title } = self.clone();
    drafts.edit_where(|_: &Todos| true, move |todos| {
        if let Some(todo) = todos.iter_mut().find(|todo| todo.id == id) {
            todo.title.clone_from(&title);
        }
    });
}
```

`edit(key, …)` edits one key and `edit_where` those it picks. What they are of has to be `Clone`; nothing else does.

Nothing is put back from a copy. The cache keeps what the server last said and, over it, the edits of the writes that
have yet to end, and shows the first with the rest made to it. A write that is refused takes away its own edit and
leaves the others, however they overlap; one that is accepted leaves it there until what the server holds arrives, so
nothing flickers. That is why an edit is a closure that runs many times: it finds its row by an id, never by its place,
and says what to do rather than what to end up with. A row the server has yet to name carries an id the application
makes.

What is edited is not asked for until the last write that edits it has ended, and is then asked for once, whether or
not `changes` names it. What had not arrived is not edited.

### A write that outlives the application

A write that waits for a network is lost if the application closes first, unless its policy has an `Outbox`. It is then
written down before it is sent, and sent by the next run if this one ends before the server answers:

```rust
#[derive(Clone, Serialize, Deserialize)]
struct RenameTodo {
    id: u32,
    title: String,
}

impl Mutate for RenameTodo {
    // …
    fn policy() -> MutationPolicy<Self> {
        MutationPolicy::new().outbox(Outbox::named("rename-todo", 1))
    }
}

// As the application starts:
remote_cache().resume::<RenameTodo>();
```

It takes `telar`'s `remote-storage`. [Where it goes](#where-it-is-kept) depends on the target.

- **It is the same run to the server.** An application may end after the server applied a write and before it heard so, and
  the write is then sent again. `send` is handed the `RunId` it was handed before: the server has to recognize it, or the
  write come to the same done twice.
- **What it drafts comes back with it**, over what the last run left or what is asked for meanwhile.
- **It is sent until it is answered.** An error that may pass is tried again for as long as it takes, however few
  `retries` the policy says.
- **What was left goes first**, in the order it was run and before what is run since, each in its lane.
- **Two windows of a browser, or two processes, send each their own**, and one takes over what another that is gone left.
- What no type resumes is kept, and named in the log.

One the server refuses ends as any other, with its error in `outcome()`, and is kept for somebody to decide:

```rust
for refused in remote_cache().refused_runs() {
    if let Some(rename) = refused.input::<RenameTodo>() {
        // Say so, with a button for `refused.retry()` and another for `refused.discard()`.
    }
}
```

`retry()` runs it anew, as another run to the server. The version works as a [stored choice](user-preferences.md)'s does:
raise it when what is given changes shape and read the one before with
`Outbox::named("rename-todo", 2).migrate(|version, json| …)`. What nothing can read is not sent, and is listed among those
refused rather than lost. `remote_cache().clear()` lets go of all of it, sent or not.

## Saying what changed

What changed for another reason, a message from the server or somebody signing out, is said to `remote_cache()`, which
is what the application holds:

| | |
| --- | --- |
| `invalidate(&key)`, `invalidate_all::<Todos>()`, `invalidate_where(\|todos: &Todos\| …)` | what is held may no longer be true: it is asked for again at once if something reads it, and otherwise when something next does |
| `set(key, data)` | puts data in place of what is held, as fresh as if it had just arrived |
| `peek(&key)` | what is held, however old, asking for nothing |
| `prefetch(key)` | asks for it ahead of whatever will read it, as a route stack does [for its pages](navigation.md#what-a-page-reads) |
| `load(key).await` | what is held if it is fresh, or what the request answers, for code that waits for it |
| `clear()` | lets go of everything, the writes that have yet to end and what was left for the next run included, as when somebody signs out |

## Keeping it across a hot reload

Under `cargo telar dev` the application is built again and takes the place of the one before, and the data starts over
with it: every reload asks for everything. A policy that says `keep` has it carried over instead, as old as it was, so
it is shown at once and asked for only if it was due:

```rust
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
struct Todos {
    page: u32,
}

impl Fetch for Todos {
    // …
    fn policy() -> Policy<Self> {
        Policy::new().keep(Keep::named("todos", 1))
    }
}
```

The key and the data are written with `serde`, and one that cannot be does not compile. A resource that is not kept needs
none of it. The number is a version: raise it when either is written as something else, and what the build before wrote
is asked for again. Two types under one name stop the application as the second is first used.

### From one run to the next

`across_runs(max_age)` leaves it for the next time the application runs too. It is shown before anybody is asked, as old
as it is, and asked for if that is more than it is fresh for; with no network it is what there is to show:

```rust
const WEEK: Duration = Duration::from_secs(7 * 24 * 60 * 60);

Policy::new().keep(Keep::named("todos", 1).across_runs(WEEK))
```

It takes `telar`'s `remote-storage`. [Where it goes](#where-it-is-kept) depends on the target. What is older than `max_age`, or of another version, is removed as it is found. What a write or an `invalidate` put out of
date is out of date for the next run as well, whether or not this one held it.

**Those are files that can be read.** Leave it out for what somebody else at the same machine is not to find, and call
`remote_cache().clear()` as somebody signs out, which removes all of it. Nothing says it will still be there: a system
short of room empties a cache, and a private window forgets it.

An embedded guest leaves its own in the files of its host, under the names it gives, so two guests of one host name
theirs apart.

### Where it is kept

| Target | What was read | What is to be sent |
| --- | --- | --- |
| Desktop, terminal, Android | `remote` in the application's cache directory (`paths::cache()`), 64 MiB at most, what was read longest ago going first | `outbox` in its data directory (`paths::data()`), which no system empties |
| Browser | a database of the site's own, with the same limit | another. A browser may empty either when it is short of room, unless the site is granted persistent storage |
| Headless, a test | memory: the next application [a visitor](testing.md) opens on the thread finds it | the same |
| A preview | nowhere: it goes with the canvas | nowhere |

A page served without encryption has no locks to tell its tabs apart by, so two tabs of one may send the same write
twice, as the same run. Serve it over HTTPS, or from `localhost` as it is built.

### In a page written ahead of time

`in_pages()` has the pages that [`cargo telar build --prerender`](prerender.md#pages-with-remote-data) writes hold it, for what
everybody who opens one is to see before the application has loaded:

```rust
Policy::new().keep(Keep::named("articles", 1).in_pages())
```

Without it a page is written showing it loading, and the build asks nobody for it.

## Pictures, icons and other files

What arrives as bytes and is shown as something else, a photograph, an icon, a font, goes through an `AssetLoader`,
with `telar`'s `async-assets`. It is three things, each the application's to choose: a transport that gets the bytes, a
store that keeps them, if any, and a decoder that makes something of them.
[`telar-dynamic`](../plugins/telar-dynamic) brings the first and the last:

```rust
let icons: AssetLoader<Arc<SvgData>> = AssetLoader::new(
    Rc::new(HttpTransport::new("https://icons.example.com/{name}.svg")),
    Some(Rc::new(DiskCache::new(cache_dir.join("icons")))),
    Arc::new(SvgDecoder),
)
.with_max_in_flight(4);

match icons.get("mdi/home") {
    RemoteState::Ready(svg) => { /* draw it */ }
    RemoteState::Failed(error) => { /* say so */ }
    RemoteState::Idle | RemoteState::Loading => { /* leave its place */ }
}
```

`get` answers the same `RemoteState` a resource reads, and following it is reading it. An asset does not age: it is
asked for once and, when its error may pass, again for as long as something shows it, unless `with_retries` says how many
times. One that nothing shows any more leaves the line before its turn, and `invalidate(id)` says that one changed.

A transport is a future. It is polled on the UI thread, so one that blocks does it inside `run_on_worker`, and dropping
it gives up on the request:

```rust
impl AssetTransport for Bundle {
    fn load(&self, key: AssetKey) -> LocalFuture<Result<Vec<u8>, AssetError>> {
        let bundle = self.path.clone();
        Box::pin(async move { run_on_worker(move |_| read_entry(&bundle, &key.id)).await })
    }

    fn needs_network(&self) -> bool {
        false
    }
}
```

A text written in Markdown can name pictures too, and its author chose their addresses: see
[its pictures](../plugins/telar-markdown/README.md#pictures) before fetching them.

## Keeping bytes

A `ByteStore` is where bytes are kept, under a `StoreKey` that says what kind of thing they are and which one. An
asset loader is handed one, and an application may read and write the same one itself. With `telar`'s
`remote-storage`, three are at hand in `telar::remote`:

| | |
| --- | --- |
| `MemoryCache::new(bytes)` | in memory, on every target, until the application closes |
| `DiskCache::new(directory)` | in a directory, everywhere but in a browser |
| `BrowserCache::new(name)` | in the browser's own database |

Each has a budget and lets go of what was read longest ago once it is over it. `MemoryCache::new(bytes).over(store)` puts
one in front of another, so what was read lately is not read from the disk again. None of them is the only copy of
anything: a full disk or a private window reads as a store with nothing in it, and says so once in the log.

## Seeing it while it runs

The [devtools](plugins.md#a-panel-in-the-devtools) have a **Remote data** panel for each cache something was asked
through: every resource with its state, its age, how many places read it and how many writes edit it, and every write
with where it stands, those that were refused among them. A row opens to its data and its last error, and the history
tells how each load and each try of a write went and how long it took. A resource is loaded again, marked stale or let
go of from its row, and **No network** has the application go on without one, to see how it copes.

A key and its data are shown as their `Keep` writes them. Without one a key is told by its type and the values it is
made of, and of the data only that there is some.

## In a test and in a preview

`answer_with` puts another answer in place of a type's `fetch`. Everything around it stays, retries and ages included,
so what runs is what ships:

```rust
remote_cache().answer_with(|todos: Todos| async move {
    match todos.page {
        1 => Ok(vec![Todo { id: 1, title: String::from("Milk") }]),
        _ => Err(ApiError::NotFound),
    }
});
```

`answer_mutation_with(|rename: RenameTodo, run| async move { … })` does the same for a mutation's `send`, and
`answer_pages_with(|messages: Messages, at| async move { … })` for one page of a list. A type
that is answered for is no longer followed, unless `follow_with(|todos: Todos, feed| async move { … })` says what it hears.

Each canvas of a preview and each application [a visitor](testing.md) opens has a cache of its own, so what one of them
holds or answers never reaches another. A preview calls it in its `fixture`, and a test of a whole application inside
`visitor.within(|| …)`, before its first `finish_tasks`. The requests are background work, so both hold them until they
are told to finish them, and the clock they are retried and refreshed by is the one the test moves.
