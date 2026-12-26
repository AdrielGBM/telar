//! The pages of the Location and locale area.

use crate::core::contents::{Page, concepts};

pub const LINKS: Page = Page {
    intro: "to: makes a box a link: somewhere in the app, somewhere on the page, or somewhere outside it. It joins the Tab order, follows on a tap or Enter, and is announced with where it goes; each target goes there its own way.",
    concepts: concepts![
        location/links/app_route(AppRouteProps) "A route in the app" =>
            "to: takes any typed Route or a Location. A plain press pushes it onto the app's history; Ctrl, Cmd or Shift open it beside this one where there is a beside, such as a browser tab.";
        location/links/outside_the_app(OutsideTheAppProps) "Outside the app" =>
            "to:external(…) hands the address to the system: a new tab from a page, the default browser or mail client on the desktop.";
        location/links/in_a_paragraph(InAParagraphProps) "Inside a paragraph" =>
            "A span can link too: the paragraph is shaped and wrapped as one, a tap on the run's glyphs follows it, and a reader hears it as a link.";
        location/links/on_this_page(OnThisPageProps) "A place on this page" =>
            "A box named with page_anchor: is a place; to:page_anchor(…) brings it into view in every scroll it sits in and adds a history entry, so Back returns to where you were.";
    ],
};

pub const ADDRESS: Page = Page {
    intro: "A page stack can be the app's address: the browser's Back and Forward, a --location argument and a link from the system all land on one of its pages.",
    concepts: concepts![
        location/address/follow_location(FollowLocationProps) "A stack that follows the address" =>
            "A Route says where each page lives; Navigator::new(…).follow_location() makes the stack the app's history. This guide is one, a page for each section, so pushing a section changes the address and navigate_back walks it back.";
    ],
};

pub const CURRENT_PLACE: Page = Page {
    intro: "Which place is under a line across a scroll's view: the anchor whose box spans that distance from the view's top edge, worked out from layout and the scroll's offset on every target.",
    concepts: concepts![
        location/current_place/place_under_bar(PlaceUnderBarProps) "The place under a bar" =>
            "use_scroll_viewport().page_anchor_at(44.0) names the place under a bar 44 tall; marking the link to it current: tells a reader which place they are reading.";
        location/current_place/page_place(PagePlaceProps) "The page's own scroll" =>
            "use_page_anchor_at reads the same from anywhere on the surface, against the page's primary scroll; the guide scrolls each section itself, so here there is none.";
    ],
};

pub const TRANSLATIONS: Page = Page {
    intro: "t! looks a message up in the app's catalog, the locales folder: the key and its arguments are checked when the app is built, and the text follows the language as it changes.",
    concepts: concepts![
        location/translations/lookup(LookupProps) "A message is a value" =>
            "t!(\"greeting\", name = …) is an ordinary Rust value, so it goes where any value goes: a button's label, an interpolation in a text.";
        location/translations/plurals(PluralsProps) "Plural forms" =>
            "A message with a count argument picks the plural form the language asks for: one and other in English, six forms in Arabic.";
    ],
};

pub const LOCALE_ADDRESS: Page = Page {
    intro: "follow_location_locale makes the language part of where the reader is: a prefix such as /es/ on the web, the location argument and saved history on a desktop or a terminal. An address that names none opens in the last language chosen, or the one the system prefers.",
    concepts: concepts![
        location/locale_address/switch_language(SwitchLanguageProps) "Switch the language, keep the place" =>
            "set_locale rewrites the entry shown in the new language: the page and the anchor stay, and no entry is added. The choice is kept for the next run.";
        location/locale_address/link_in_language(LinkInLanguageProps) "A link in another language" =>
            "in_locale names the place being shown in another language. A document writes it as a link with the language's prefix; elsewhere a tap switches in place. This example is an anchor named by t!, so its name in the address follows the language too.";
    ],
};
