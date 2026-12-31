# Preferences a person chose

What a person picks inside an app — a color scheme, a language, a setting the app declares — is kept between
runs in a store each target provides. Keys are text and values are text.

```rust
use telar::{store_preference, stored_preference};

store_preference("reader.font", Some("serif"));
let font = stored_preference("reader.font");   // Some("serif") on the next run too
store_preference("reader.font", None);          // forgotten
```

| Target | The store |
| --- | --- |
| Desktop, terminal, Android | `preferences` in the app's config directory (`paths::config()`), a line per key. Written whole through a file renamed over it, so a run that dies mid-write keeps the previous one. |
| Web (DOM and canvas) | The page's `localStorage`, each key prefixed with the app's name. |
| Headless, a test, a preview | Memory: a preference holds for the run. |

A store that cannot keep something — a private window, storage turned off, a quota reached, a directory that
cannot be written — keeps it for the run and does not fail: a preference that does not survive is a lesser app,
not a broken one. An application or an embedding can install its own with `set_preference_store`.

The store and the app's directories are in place before the setup block of `app!` runs, so the block can read what the
last run kept. A `main` written by hand puts them there with
[`telar::backend::install_application`](targets.md#desktop) before a setup of its own. What Telar keeps for itself comes back
as the surface opens, and on a prerendered page once the page was taken over (see [docs/prerender.md](prerender.md)).

## What Telar keeps

| Key | What |
| --- | --- |
| `telar.scheme` | The `SchemePreference` a person chose (`system`, `light`, `dark`), restored when the app starts and kept as it changes. See [docs/system-preferences.md](system-preferences.md#choosing-a-scheme). |
| `telar.locale` | The locale a person last read the app in, kept by an app whose address carries it (`follow_location_locale`). Opens an address that names no locale in it. See [docs/location.md](location.md#the-locale-in-the-location). |
| `telar.reduced_motion` | The reduced-motion override a person chose (`true`, `false`), restored when the app starts and kept as it changes; absent while the app follows the system. See [docs/system-preferences.md](system-preferences.md#choosing-reduced-motion). |
| `telar.regional` | The regional preferences the app set for itself, as `RegionalPreferences` writes them (`fw-mon-hc-c24`), restored when the app starts and kept as they change; absent while it sets none. See [docs/system-preferences.md](system-preferences.md#choosing-regional-preferences). |
| `<key>`, `<key>.characters` | The keys a person gave the commands of an application that calls `keep_rebound_keys("<key>")`, and `false` while the shortcuts of a character alone are off; absent while both are as declared. See [docs/keyboard.md](keyboard.md#giving-commands-other-keys). |
| `<key>.open`, `<key>.width` | Whether a `sidebar` given `preference_key:"<key>"` is open beside the page (`true`, `false`), and how wide it is, in px. What is kept wins over what the application binds as the sidebar is built. |

Under `cargo telar dev` the library that reloads carries the scheme, the reduced-motion override and the app's
regional preferences across each reload, and reads and keeps preferences in the store of the program that hosts it.
