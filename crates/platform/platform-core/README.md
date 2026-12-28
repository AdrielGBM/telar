# telar-platform-core

Platform abstraction for Telar: window, event and event-loop traits.

Part of [Telar](https://github.com/AdrielGBM/telar), a modular Rust UI framework with its own template
language, reactive signals and a self-contained renderer.

Besides windows and events it defines `SystemPreferences`: color scheme, reduced motion, high contrast,
ordered preferred locales, regional preferences (the first day of the week, the clock, the calendar and the digits a
person set apart from their language) and text scale. Each backend sends this whole snapshot as
`Event::SystemPreferencesChanged` before a surface first resumes and again whenever any field changes. Every
field but the text scale can be unknown (`None`, or an empty locale list), and a backend never fills an
unknown field with a guess; a text scale it cannot read is `TextScale::UNSCALED`. `locales_from_env` turns a POSIX
environment into ordered `LocaleTag`s, and `system_regional_preferences_from_env` reads the locale it sets times in. See
[docs/system-preferences.md](https://github.com/AdrielGBM/telar/blob/main/docs/system-preferences.md) for
where each target reads them.

It holds the app's address: `Location`, its text form `LocationFormat`, the per-target `LocationSource`, and
the history store a navigator follows. A location can carry the locale the app is shown in as its first
segment (`/es/projects`); `bind_location_locale` is the seam the facade's `follow_location_locale` keeps the
active locale in step through. See
[docs/location.md](https://github.com/AdrielGBM/telar/blob/main/docs/location.md#the-locale-in-the-location).

It re-exports what a keyboard says and how a shortcut is written (`KeyPress`, `Chord`, `ConsumedKeys` and the rest) from
`telar-semantics-core`, and adds what belongs to a surface: its keyboard convention (`keyboard_convention`), the keys it
keeps from the host it shares the keyboard with, the two attributes a document backend writes for its platform to read, and
`Event::BoxFocused`, sent when the surface moved focus to a box on its own. See
[docs/keyboard.md](https://github.com/AdrielGBM/telar/blob/main/docs/keyboard.md).

**Applications depend on the [`telar`](https://crates.io/crates/telar) facade, not on this crate.** Telar
is split into small crates so a build carries only the target and the capabilities it named, and every one
of them has to be published for the facade to be. The facade re-exports what an application needs behind
feature flags; reach for this crate directly only if you are writing a frontend or a tool against Telar's
internals.

- API documentation: <https://docs.rs/telar-platform-core>
- The framework, and where to start: <https://github.com/AdrielGBM/telar>
