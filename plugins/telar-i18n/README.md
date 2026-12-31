# telar-i18n

Locale data for Telar from ICU4X: CLDR plural rules for catalogs, and number and date formatting that follows
the active locale.

Part of [Telar](https://github.com/AdrielGBM/telar), a modular Rust UI framework with its own template
language, reactive signals and a self-contained renderer.

**An application depends on this crate directly**, alongside the [`telar`](https://crates.io/crates/telar)
facade. The facade selects a catalog's plural forms with a small built-in table and formats no numbers or
dates; this crate replaces the table with CLDR's rules for every locale and adds the formatting, written
against the same public API an application's own code uses.

```toml
# Cargo.toml
telar-i18n = "0.2.6"
```

## Plural rules

`telar_i18n::install()` makes every catalog plural select by CLDR's cardinal rules from ICU4X, through
`telar::i18n::set_plural_rules`. Call it once, from the setup block of `telar::app!`:

```rust
telar::app!(
    core::theme::MyTheme,
    {
        telar_i18n::install();
    },
    telar::AppConfig::default(),
    core::app::MyRoot
);
```

Not from `main`. A hot-reload build (`cargo telar dev`) loads the application as a dylib with its own copy of the
catalog runtime, and the setup block runs again on every load of it, so the dylib's widgets select by the same
rules. An application that starts its own runner calls it before running.

The built-in table covers integer counts for the language families that differ structurally and treats
everything else like English. With this crate installed, a count of `21` is `one` in Russian, `22` is `few` in
Polish, `11` is `many` in Arabic, and a fractional count such as `1.5` (`one` in French, `other` in Russian) is
read as CLDR defines it, trailing zeros included: English says "1 file" but "1.0 files".

## The order of words

`install_collation()`, called in the same place, puts words in the order of every language, as a table does that sorts
its rows by a name. Without it they follow the order built into `telar`, which is right where an accented letter is
taken as the plain one, as in English, Spanish, French or Arabic, and not where it is a letter of its own, as in Swedish
or Czech, nor for Chinese. It is a call of its own for its weight: some 330 KB of a compressed browser build.

## Formatting

```rust
use telar_i18n::{Date, Decimal, FloatPrecision, Length, format_date, format_number};

format_number(1_234_567); // "1,234,567", "1.234.567", "12,34,567"
format_number(Decimal::try_from_f64(0.5, FloatPrecision::RoundTrip).unwrap());
format_date(Date::try_new_iso(2024, 3, 15).unwrap(), Length::Long); // "March 15, 2024", "15. März 2024"
```

Both read the active locale with `use_locale()`, so text built from them inside a widget's content closure
re-renders on a language switch. With no locale set, they use the installed catalog's default locale, or English
where none is installed, as a translated string does.

Dates are formatted in the calendar the locale prefers, as [`Calendar`](#calendars) lays them out: Persian for `fa`,
Buddhist for `th`, or the one the [regional preferences](#regional-preferences) set.

Relative time ("3 days ago") is not offered: ICU4X ships it only in `icu_experimental`, whose API is unstable
across minor releases.

## Calendars

```rust
use telar_i18n::{Calendar, Date, DateStep};

let calendar = Calendar::current(None);
let march = Date::try_new_iso(2024, 3, 15).unwrap();
calendar.month_title(march); // "March 2024", "marzo de 2024", "۱۴۰۲ اسفند"
calendar.step(march, DateStep::Months(1)); // the same day a month on, or the last of a shorter month
calendar.weekdays(); // from the first day of the week where the user is
```

`Calendar` lays dates out and names them the way the active locale does: in the calendar it prefers (Persian for
`fa`, Buddhist for `th`), from its first day of the week, in its digits, each of the three as the
[regional preferences](#regional-preferences) say where they set it. `Calendar::current(Some(algorithm))` names the
calendar whatever the locale and the preferences say. Every date in and out is a `Date<Iso>`, so what an application
keeps never depends on the calendar it is shown in. Week
numbers are the ISO week holding most of a row's days, since CLDR's week rules beyond the first day are not in the
data this crate links.

## Regional preferences

A locale names a language, and keeps nothing of a tag's `-u-` extension. What a person sets apart from it — the first
day of the week, a clock of twelve hours or twenty-four, the calendar, the digits — is
`telar::use_regional_preferences()`: what the application set, else what the system reports, else nothing, which leaves
it to the locale. Every format, `Calendar` and `Clock` here follow it, live.

```rust
use telar::{CalendarAlgorithm, FirstDay, HourCycle, RegionalPreferences, set_regional_preferences_override};

set_regional_preferences_override(RegionalPreferences {
    first_day: Some(FirstDay::Mon),
    hour_cycle: Some(HourCycle::Clock24),
    calendar: Some(CalendarAlgorithm::Gregory),
    digits: None, // the system's, or the locale's
});
```

What each system reports is in
[docs/system-preferences.md](https://github.com/AdrielGBM/telar/blob/main/docs/system-preferences.md#choosing-regional-preferences).
`Calendar::current(Some(..))` and `Clock::current(Some(..))` are for one calendar or clock that stays the same whatever
anybody prefers.

## Binary size

Each ICU4X component is a separate dependency with only `compiled_data` enabled, and each formatter takes a static
field set, so the linker keeps the plural rules, number symbols and year-month-day patterns, of every calendar
a locale may prefer, and drops the rest of ICU4X's data. Only what an application calls is linked: an
application that installs the plural rules and never formats a date carries no date data.

Measured on a `wasm32-unknown-unknown` release build (`opt-level = "z"`, fat LTO, stripped, before `wasm-opt`),
the plural rules add about 50 KB, number formatting about 50 KB, and date formatting about 690 KB, most of it
month names for every calendar and every locale CLDR covers.

Keep it on the same version as `telar` — the same lockstep `telar` and `telar-macros` already have, and for the
same reason.

- API documentation: <https://docs.rs/telar-i18n>
- The framework, and where to start: <https://github.com/AdrielGBM/telar>

## License

Licensed under either of [Apache License, Version 2.0](../../LICENSE-APACHE) or [MIT license](../../LICENSE-MIT) at your option.

The CLDR data compiled into ICU4X is under the [Unicode License v3](https://www.unicode.org/license.txt).
