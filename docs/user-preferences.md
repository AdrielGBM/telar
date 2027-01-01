# Preferences a person chose

What a person picks inside an app — a text size, an open panel, the last folder — is kept between runs by a signal
declared once, as a constant that ties together its key, its type and a version:

```rust
use telar::Stored;

pub const FONT_SIZE: Stored<f32> = Stored::new("reader.font_size", 1);

let size = FONT_SIZE.signal(16.0); // what the last run left, or 16 the first time
size.set(18.0);
```

It is the same signal wherever it is asked for, and belongs to no component. Any type with `serde`'s `Serialize` and
`Deserialize` can be kept, a struct of your own included.

A token, a password or a key does not belong here: a preference is a line of a plain file, or an entry any script of the
page can read. [Keep it where the system keeps secrets](secrets.md) instead.

- **It is written once it has rested** for half a second, so a slider being dragged is written once, and at once as the
  application may not run again (see [Timing](timing.md)).
- **A default is not written**, so a later version of the application may choose another.
- **It survives a hot reload**, with what was not written yet.
- **In a test** a `Visitor` that opens the application again finds what the last one left, as another run does. Each
  preview that `cargo telar test` checks starts with nothing kept.
- **A prerendered page** is written with the default, and the browser that takes it over shows that first and what it
  keeps right after.

A component that holds something a person arranges takes the signal like any other. A sidebar found as it was left:

```rsx
[logic]
use telar::Stored;

const FILES_OPEN: Stored<bool> = Stored::new("files.open", 1);
const FILES_WIDTH: Stored<f32> = Stored::new("files.width", 1);

let open = FILES_OPEN.signal(true);
let width = FILES_WIDTH.signal(260.0);

[view]
sidebar label:"Files" open:open panel_width:width
    text "Drafts"
```

## When what is kept changes shape

Raise the version when the type is written as something else, or when the same value no longer means the same. What an
earlier version kept is then read by the function handed to `migrate`, or gives way to the default, with a warning:

```rust
use telar::Stored;

/// Kept in points until version 2, and in pixels since.
pub const FONT_SIZE: Stored<f32> =
    Stored::new("reader.font_size", 2).migrate(|version, text| match version {
        Some(1) => text.parse::<f32>().ok().map(|points| points * 4.0 / 3.0),
        _ => None,
    });
```

The function is handed the version the value was written as and its JSON, or `None` and the text as it is where something
else than a `Stored` wrote it.

## Where it is kept

| Target | The store |
| --- | --- |
| Desktop, terminal, Android | `preferences` in the app's config directory (`paths::config()`), a line per key. Written whole through a file renamed over it, so a run that dies mid-write keeps the previous one. |
| Web (DOM and canvas) | The page's `localStorage`, each key prefixed with the app's name. |
| Headless, a test, a preview | Memory: a preference holds for the run, and in a test for its thread, so two of them share nothing. |

A store that cannot keep something — a private window, storage turned off, a quota reached, a directory that
cannot be written — keeps it for the run and does not fail: a preference that does not survive is a lesser app,
not a broken one. An application or an embedding can install its own with
`set_preference_store`, before anything asks for what is kept.

An embedded guest keeps what it keeps in the store of its host, under the same keys. A guest is
served the store installed as it is loaded, so a host with several guests, or with keys one of them may share,
installs a store for each before loading it.

The store and the app's directories are in place before the setup block of `app!` runs, so the block can read what the
last run kept. A `main` written by hand puts them there with
[`telar::backend::install_application`](targets.md#desktop) before a setup of its own. What Telar keeps for itself comes back
as the surface opens, and on a prerendered page once the page was taken over (see [docs/prerender.md](prerender.md)).

## What Telar keeps

Keys that start with `telar.` are Telar's own, and a `Stored` under one of them does not compile.

| Key | What |
| --- | --- |
| `telar.scheme` | The `SchemePreference` a person chose (`system`, `light`, `dark`), restored when the app starts and kept as it changes. See [docs/system-preferences.md](system-preferences.md#choosing-a-scheme). |
| `telar.locale` | The locale a person last read the app in, kept by an app whose address carries it (`follow_location_locale`). Opens an address that names no locale in it. See [docs/location.md](location.md#the-locale-in-the-location). |
| `telar.reduced_motion` | The reduced-motion override a person chose (`true`, `false`), restored when the app starts and kept as it changes; absent while the app follows the system. See [docs/system-preferences.md](system-preferences.md#choosing-reduced-motion). |
| `telar.regional` | The regional preferences the app set for itself, as `RegionalPreferences` writes them (`fw-mon-hc-c24`), restored when the app starts and kept as they change; absent while it sets none. See [docs/system-preferences.md](system-preferences.md#choosing-regional-preferences). |

An application that calls `keep_rebound_keys("<key>")` has the keys a person gave its commands kept as two `Stored` of its
own, under `<key>` and `<key>.characters`. See [docs/keyboard.md](keyboard.md#giving-commands-other-keys).

Under `cargo telar dev` the library that reloads carries the scheme, the reduced-motion override and the app's
regional preferences across each reload, and reads and keeps preferences in the store of the program that hosts it.
