//! The pages of the Platform services area.

use crate::core::contents::{Page, concepts};

pub const SYSTEM_PREFERENCES: Page = Page {
    intro: "What the platform says the person prefers, read live: change it in the system settings and the page follows without a restart.",
    concepts: concepts![
        platform/system_preferences/reported(ReportedProps) "As the platform reports them" =>
            "use_color_scheme, use_system_reduced_motion, use_system_high_contrast and use_preferred_locales read what the system says; negotiate_locale picks the best of the languages the app ships.";
        platform/system_preferences/safe_area(SafeAreaProps) "The safe area" =>
            "use_safe_area_insets reads how much of each edge the system keeps for its bars, a notch or rounded corners: the window insets on Android, the page's safe-area insets when it draws to the edges, zero on a desktop window and in a terminal.";
        platform/system_preferences/chosen_scheme(ChosenSchemeProps) "A scheme the person chooses" =>
            "set_scheme_preference holds light or dark whatever the system does until it is changed again, and keeps the choice between runs, in a file in the app's config directory or in the page's local storage.";
    ],
};

pub const SURFACE_TITLE: Page = Page {
    intro: "The title a surface shows is derived, not set: the app's own title, then the title of the page the app's address stands on, in the active locale.",
    concepts: concepts![
        platform/surface_title/current_title(CurrentTitleProps) "What this surface is called" =>
            "use_surface_title reads the title shown; set_page_title names the page and window::set_title renames the app. It is the document title on the web, the title bar on a desktop, the label on Android's recents screen and the tab of a terminal.";
        platform/surface_title/title_format(TitleFormatProps) "A rule of your own" =>
            "set_title_format joins the app's and the page's titles by a rule of the app's, which runs inside the effect that derives the title, so one that translates follows the locale; compose_title is the default.";
    ],
};

pub const BACKGROUND_WORK: Page = Page {
    intro: "Signals stay on the UI thread, so a worker can never write one: spawn_task and spawn_stream send the work to a pool and bring its values back to a callback that runs on the UI thread.",
    concepts: concepts![
        platform/background_work/one_result(OneResultProps) "One result" =>
            "spawn_task runs Send work on a pooled thread, which may block freely, and hands its result to a callback on the UI thread in a later frame, so the spring keeps moving meanwhile.";
        platform/background_work/many_values(ManyValuesProps) "Many values, in order" =>
            "spawn_stream hands the worker an Emitter, and each value it emits reaches the callback in order; the Task it returns cancels the stream, which a long worker notices by polling is_canceled.";
    ],
};
