//! The pages of the Platform services area.

use crate::core::contents::{Page, concepts};

pub const SYSTEM_PREFERENCES: Page = Page {
    intro: "What the platform says the person prefers, read live: change it in the system settings and the page follows without a restart.",
    concepts: concepts![
        platform/system_preferences/reported(ReportedProps) "As the platform reports them" =>
            "use_color_scheme, use_system_reduced_motion, use_system_high_contrast and use_preferred_locales read what the system says; negotiate_locale picks the best of the languages the app ships.";
        platform/system_preferences/safe_area(SafeAreaProps) "The safe area" =>
            "use_safe_area_insets reads how much of each edge the system keeps for its bars, a notch, rounded corners or the on-screen keyboard: the window insets on Android, the page's safe-area insets when it draws to the edges, zero on a desktop window and in a terminal.";
        platform/system_preferences/kept_choice(KeptChoiceProps) "A choice the application keeps" =>
            "Stored ties a key, a type and a version in one constant, and its signal starts from what the last run left. It is written once it rests, so dragging the slider writes once.";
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
    intro: "Signals stay on the UI thread, so a worker can never write one: spawn_task and spawn_stream send the work to a pool and bring its values back to a callback that runs on the UI thread. What waits rather than computes is a future, which spawn_future polls there. What a view shows from a server is remote data, which has an area of its own.",
    concepts: concepts![
        platform/background_work/one_result(OneResultProps) "One result" =>
            "spawn_task runs Send work on a pooled thread, which may block freely, and hands its result to a callback on the UI thread in a later frame, so the spring keeps moving meanwhile.";
        platform/background_work/many_values(ManyValuesProps) "Many values, in order" =>
            "spawn_stream hands the worker an Emitter, and each value it emits reaches the callback in order; the Task it returns cancels the stream, which a long worker notices by polling is_canceled.";
        platform/background_work/several_steps(SeveralStepsProps) "Several steps, one after another" =>
            "spawn_future polls a future on the UI thread, where it may write signals between its steps: wait lets time pass, run_on_worker computes on a thread, and answer waits for an API that replies through a callback. Canceling the task drops the future, and what it was waiting for with it.";
    ],
};

pub const FILES: Page = Page {
    intro: "Files come from the platform's own picker and go back through its own save, on every target: a native dialog on a desktop, the browser's file input and download, the system document picker on Android.",
    concepts: concepts![
        platform/files/pick(PickProps) "Pick and read" =>
            "file_input opens the picker through open_file or open_files and holds what was picked as PickedFiles: a name, a size where the platform knows it, and bytes read_file brings back to a callback on the UI thread, with no path assumed, since neither a browser nor Android gives one. A folder is all place and no bytes, so open_folder answers its path, on a desktop alone.";
        platform/files/save(SaveProps) "Save" =>
            "save_file asks where to put the bytes it is handed and writes them, answering whether it did: a save dialog on a desktop, a new document on Android, a download in a browser, which cannot tell whether the person kept it.";
    ],
};
