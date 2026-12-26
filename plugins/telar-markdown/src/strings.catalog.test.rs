use telar::LocaleTag;

use super::*;

#[test]
fn the_entries_are_sorted_so_every_one_is_found() {
    CATALOG.assert_sorted();
}

#[test]
fn every_entry_speaks_every_locale_the_catalog_ships() {
    for entry in CATALOG.entries {
        let locales: Vec<&LocaleTag> = entry.messages.iter().map(|(locale, _)| locale).collect();
        let shipped: Vec<&LocaleTag> = CATALOG.locales.iter().collect();
        assert_eq!(locales, shipped, "`{}`", entry.key);
    }
}
