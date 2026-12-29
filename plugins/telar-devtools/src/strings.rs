//! The text the overlay draws, and the one way it asks for it.

use telar::i18n::{
    Catalog, Entry, Message, Part, PluralCategory, english, locale_tag, translate_with_override,
};

const NAMESPACE: &str = "telar_devtools";

pub(crate) const ACCESSIBILITY: &str = "accessibility";
pub(crate) const APP_PANICKED: &str = "app_panicked";
pub(crate) const APP_PANICKED_HINT: &str = "app_panicked_hint";
pub(crate) const APP_UNREADABLE: &str = "app_unreadable";
pub(crate) const APP_UNREADABLE_HINT: &str = "app_unreadable_hint";
pub(crate) const AUDIT_CLEAN: &str = "audit_clean";
pub(crate) const AUDIT_UNAVAILABLE: &str = "audit_unavailable";
pub(crate) const BORDER: &str = "border";
pub(crate) const BUILD_ERRORS: &str = "build_errors";
pub(crate) const BUILD_FAILED: &str = "build_failed";
pub(crate) const BUILD_FAILED_HINT: &str = "build_failed_hint";
pub(crate) const BUILDING: &str = "building";
pub(crate) const BYTES_LEFT_OUT: &str = "bytes_left_out";
pub(crate) const CLOSE: &str = "close";
pub(crate) const COLLAPSE: &str = "collapse";
pub(crate) const COLLAPSE_ALL: &str = "collapse_all";
pub(crate) const COMPONENTS: &str = "components";
pub(crate) const COPIED: &str = "copied";
pub(crate) const COPY_REPORT: &str = "copy_report";
pub(crate) const CORNER_BOTTOM_LEFT: &str = "corner_bottom_left";
pub(crate) const CORNER_BOTTOM_RIGHT: &str = "corner_bottom_right";
pub(crate) const CORNER_TOP_LEFT: &str = "corner_top_left";
pub(crate) const CORNER_TOP_RIGHT: &str = "corner_top_right";
pub(crate) const DEPTH: &str = "depth";
pub(crate) const DETAILS: &str = "details";
pub(crate) const DEV: &str = "dev";
pub(crate) const DEVTOOLS: &str = "devtools";
pub(crate) const EARLIER_DROPPED: &str = "earlier_dropped";
pub(crate) const ERROR_POSITION: &str = "error_position";
pub(crate) const ERROR_SOURCE: &str = "error_source";
pub(crate) const ERRORS: &str = "errors";
pub(crate) const EXPAND: &str = "expand";
pub(crate) const EXPAND_ALL: &str = "expand_all";
pub(crate) const FLAG_OFF: &str = "flag_off";
pub(crate) const FLAG_ON: &str = "flag_on";
pub(crate) const FOCUSED: &str = "focused";
pub(crate) const FOLD: &str = "fold";
pub(crate) const FPS: &str = "fps";
pub(crate) const FRAME_TIME: &str = "frame_time";
pub(crate) const GAP: &str = "gap";
pub(crate) const HELP: &str = "help";
pub(crate) const HISTORY: &str = "history";
pub(crate) const INSPECTOR: &str = "inspector";
pub(crate) const LASTED: &str = "lasted";
pub(crate) const MARGIN: &str = "margin";
pub(crate) const MEASURE: &str = "measure";
pub(crate) const MILLISECONDS: &str = "milliseconds";
pub(crate) const MOVES_WITH_ALT: &str = "moves_with_alt";
pub(crate) const NEXT_ERROR: &str = "next_error";
pub(crate) const NO_PANELS: &str = "no_panels";
pub(crate) const NO_PANELS_HINT: &str = "no_panels_hint";
pub(crate) const NO_ROWS: &str = "no_rows";
pub(crate) const NODES: &str = "nodes";
pub(crate) const NOT_RUNNING: &str = "not_running";
pub(crate) const NOT_RUNNING_HINT: &str = "not_running_hint";
pub(crate) const NOT_THERE_NOW: &str = "not_there_now";
pub(crate) const NOTE: &str = "note";
pub(crate) const NOTHING_FOUND: &str = "nothing_found";
pub(crate) const NOTHING_HAPPENED: &str = "nothing_happened";
pub(crate) const NOTHING_OPENED: &str = "nothing_opened";
pub(crate) const NOTHING_SELECTED: &str = "nothing_selected";
pub(crate) const OUTLINE: &str = "outline";
pub(crate) const PADDING: &str = "padding";
pub(crate) const PANEL: &str = "panel";
pub(crate) const PANELS_UNREADABLE: &str = "panels_unreadable";
pub(crate) const PANELS_UNREADABLE_HINT: &str = "panels_unreadable_hint";
pub(crate) const PARTS_LEFT_OUT: &str = "parts_left_out";
pub(crate) const POSITION: &str = "position";
pub(crate) const PREVIOUS_ERROR: &str = "previous_error";
pub(crate) const PROBLEMS: &str = "problems";
pub(crate) const RAW_OUTPUT: &str = "raw_output";
pub(crate) const READER: &str = "reader";
pub(crate) const RELOAD_REFUSED: &str = "reload_refused";
pub(crate) const RELOAD_REFUSED_HINT: &str = "reload_refused_hint";
pub(crate) const RELOADED: &str = "reloaded";
pub(crate) const RENDERER: &str = "renderer";
pub(crate) const RENDERER_STARTING: &str = "renderer_starting";
pub(crate) const RESIZE_DETAILS: &str = "resize_details";
pub(crate) const RESIZE_INSPECTOR: &str = "resize_inspector";
pub(crate) const ROWS_LEFT_OUT: &str = "rows_left_out";
pub(crate) const SEARCH: &str = "search";
pub(crate) const SECONDS: &str = "seconds";
pub(crate) const SHOW_INSPECTOR: &str = "show_inspector";
pub(crate) const SHOW_ITS_ROW: &str = "show_its_row";
pub(crate) const SHOW_PANEL: &str = "show_panel";
pub(crate) const SIZE: &str = "size";
pub(crate) const STATE: &str = "state";
pub(crate) const SWITCH_RENDERER: &str = "switch_renderer";
pub(crate) const TOGGLE_PANEL: &str = "toggle_panel";
pub(crate) const UNNAMED: &str = "unnamed";
pub(crate) const WARNINGS: &str = "warnings";
pub(crate) const WHAT: &str = "what";
pub(crate) const WHEN: &str = "when";
pub(crate) const WITH: &str = "with";
pub(crate) const WORK_FAILED: &str = "work_failed";
pub(crate) const WORK_RUNNING: &str = "work_running";
pub(crate) const WORK_WARNED: &str = "work_warned";

/// One entry in every language the devtools speak, a message with a value in it written as its parts between braces.
macro_rules! translated {
    ($key:expr, ar: $ar:tt, en: $en:tt, es: $es:tt $(,)?) => {
        Entry {
            key: $key,
            messages: &[
                (locale_tag!("ar"), translated!(@message $ar)),
                (locale_tag!("en"), translated!(@message $en)),
                (locale_tag!("es"), translated!(@message $es)),
            ],
        }
    };
    (@message { $($part:tt),+ }) => {
        Message::Format(&[$(translated!(@part $part)),+])
    };
    (@message $text:literal) => {
        Message::Plain($text)
    };
    (@part $text:literal) => {
        Part::Lit($text)
    };
    (@part $name:ident) => {
        Part::Arg(stringify!($name))
    };
}

static CATALOG: Catalog = Catalog {
    locales: &[locale_tag!("ar"), locale_tag!("en"), locale_tag!("es")],
    default_locale: locale_tag!("en"),
    // Sorted by key: a lookup binary-searches them.
    entries: &[
        english!(ACCESSIBILITY, "Accessibility"),
        english!(APP_PANICKED, "App panicked"),
        english!(
            APP_PANICKED_HINT,
            "Nothing more of this build runs; the next build that compiles takes over."
        ),
        english!(APP_UNREADABLE, "Out of step with this host"),
        english!(
            APP_UNREADABLE_HINT,
            "This build answers in a way this host cannot read, so nothing of it runs; restart cargo telar to build both from the same sources."
        ),
        english!(AUDIT_CLEAN, "No problems found."),
        english!(
            AUDIT_UNAVAILABLE,
            "Nothing to show: the app has not told a screen reader anything."
        ),
        english!(BORDER, "Border"),
        Entry {
            key: BUILD_ERRORS,
            messages: &[(
                locale_tag!("en"),
                Message::Plural(&[
                    (PluralCategory::One, Message::Plain("1 error")),
                    (
                        PluralCategory::Other,
                        Message::Format(&[Part::Arg("count"), Part::Lit(" errors")]),
                    ),
                ]),
            )],
        },
        english!(BUILD_FAILED, "Build failed"),
        english!(
            BUILD_FAILED_HINT,
            "The app keeps running the last build that compiled."
        ),
        english!(BUILDING, "Building…"),
        translated!(
            BYTES_LEFT_OUT,
            ar: { "بايتات غير معروضة: ", arg },
            en: { "Bytes not shown: ", arg },
            es: { "Bytes sin mostrar: ", arg },
        ),
        translated!(
            CLOSE,
            ar: "إغلاق",
            en: "Close",
            es: "Cerrar",
        ),
        english!(COLLAPSE, "Collapse"),
        english!(COLLAPSE_ALL, "Collapse all"),
        english!(COMPONENTS, "Components"),
        english!(COPIED, "Copied"),
        english!(COPY_REPORT, "Copy the report"),
        english!(CORNER_BOTTOM_LEFT, "Bottom left corner"),
        english!(CORNER_BOTTOM_RIGHT, "Bottom right corner"),
        english!(CORNER_TOP_LEFT, "Top left corner"),
        english!(CORNER_TOP_RIGHT, "Top right corner"),
        english!(DEPTH, "Depth"),
        translated!(
            DETAILS,
            ar: "التفاصيل",
            en: "Details",
            es: "Detalles",
        ),
        english!(DEV, "DEV"),
        english!(DEVTOOLS, "Telar devtools"),
        translated!(
            EARLIER_DROPPED,
            ar: { "أحداث أقدم لم تُحفظ: ", arg },
            en: { "Earlier events let go of: ", arg },
            es: { "Eventos anteriores descartados: ", arg },
        ),
        english!(ERROR_POSITION, { at }, " of ", { count }),
        english!(ERROR_SOURCE, "Code at the error"),
        english!(ERRORS, { arg }, " errors"),
        english!(EXPAND, "Expand"),
        english!(EXPAND_ALL, "Expand all"),
        translated!(
            FLAG_OFF,
            ar: "لا",
            en: "no",
            es: "no",
        ),
        translated!(
            FLAG_ON,
            ar: "نعم",
            en: "yes",
            es: "sí",
        ),
        english!(FOCUSED, "has focus"),
        english!(FOLD, "Fold away"),
        english!(FPS, { arg }, " fps"),
        english!(FRAME_TIME, { arg }, " ms per frame"),
        english!(GAP, "Gap"),
        english!(HELP, "Help"),
        translated!(
            HISTORY,
            ar: "السجل",
            en: "History",
            es: "Historial",
        ),
        english!(INSPECTOR, "Inspector"),
        translated!(
            LASTED,
            ar: "المدة",
            en: "How long",
            es: "Duración",
        ),
        english!(MARGIN, "Margin"),
        english!(MEASURE, "Measure"),
        translated!(
            MILLISECONDS,
            ar: { arg, " م.ث" },
            en: { arg, " ms" },
            es: { arg, " ms" },
        ),
        english!(MOVES_WITH_ALT, { arg }, ". Alt with an arrow moves it."),
        english!(NEXT_ERROR, "Next error"),
        translated!(
            NO_PANELS,
            ar: "لا توجد لوحات",
            en: "No panels",
            es: "No hay paneles",
        ),
        translated!(
            NO_PANELS_HINT,
            ar: "تظهر هنا اللوحة التي يسجلها ملحق أو التطبيق عبر telar::panels::register.",
            en: "A panel that a plugin or the application registers with telar::panels::register shows up here.",
            es: "Aquí aparece cada panel que un plugin o la aplicación registra con telar::panels::register.",
        ),
        translated!(
            NO_ROWS,
            ar: "لا توجد صفوف",
            en: "No rows",
            es: "No hay filas",
        ),
        english!(NODES, { arg }, " components"),
        translated!(
            NOT_RUNNING,
            ar: { arg, " غير قيد التشغيل الآن" },
            en: { arg, " is not running now" },
            es: { arg, " no está en marcha ahora" },
        ),
        translated!(
            NOT_RUNNING_HINT,
            ar: "تعود إلى الظهور هنا حين يعود ما يسجلها.",
            en: "It shows here again once what registers it is back.",
            es: "Vuelve a mostrarse aquí en cuanto regrese lo que lo registra.",
        ),
        translated!(
            NOT_THERE_NOW,
            ar: "لم يعد هذا العنصر موجودًا.",
            en: "This is not there now.",
            es: "Esto ya no está.",
        ),
        english!(NOTE, "Note"),
        translated!(
            NOTHING_FOUND,
            ar: "لا شيء يطابق البحث",
            en: "Nothing matches the search",
            es: "Nada coincide con la búsqueda",
        ),
        translated!(
            NOTHING_HAPPENED,
            ar: "لم يحدث شيء بعد.",
            en: "Nothing has happened yet.",
            es: "Todavía no ha ocurrido nada.",
        ),
        translated!(
            NOTHING_OPENED,
            ar: "اختر صفًا أو حدثًا لعرضه كاملًا.",
            en: "Choose a row or an event to see it whole.",
            es: "Elige una fila o un evento para verlo completo.",
        ),
        english!(NOTHING_SELECTED, "Select a component to see its box."),
        english!(OUTLINE, "Outline"),
        english!(PADDING, "Padding"),
        translated!(
            PANEL,
            ar: "اللوحة",
            en: "Panel",
            es: "Panel",
        ),
        translated!(
            PANELS_UNREADABLE,
            ar: "لا يمكن قراءة اللوحات هنا",
            en: "Panels cannot be read here",
            es: "Aquí no se pueden leer los paneles",
        ),
        translated!(
            PANELS_UNREADABLE_HINT,
            ar: "يعمل التطبيق مع إعادة التحميل السريع، ولا تصل لوحاته إلى الأدوات فيها بعد. شغّله بالأمر cargo telar dev --no-hot-reload لرؤيتها.",
            en: "The application runs under hot reload, where its panels do not reach the devtools yet. Run it with cargo telar dev --no-hot-reload to see them.",
            es: "La aplicación se ejecuta con recarga en caliente, donde sus paneles todavía no llegan a las herramientas. Ejecútala con cargo telar dev --no-hot-reload para verlos.",
        ),
        translated!(
            PARTS_LEFT_OUT,
            ar: { "أجزاء غير معروضة: ", arg },
            en: { "Parts not shown: ", arg },
            es: { "Partes sin mostrar: ", arg },
        ),
        english!(POSITION, "Position"),
        english!(PREVIOUS_ERROR, "Previous error"),
        english!(PROBLEMS, "Problems"),
        english!(RAW_OUTPUT, "Raw output"),
        english!(READER, "Screen reader"),
        english!(RELOAD_REFUSED, "Reload refused"),
        english!(
            RELOAD_REFUSED_HINT,
            "The build compiled, but the app keeps running the last build it loaded."
        ),
        english!(RELOADED, "Reloaded"),
        english!(RENDERER, "Renderer"),
        english!(RENDERER_STARTING, "Starting"),
        translated!(
            RESIZE_DETAILS,
            ar: "تغيير حجم التفاصيل",
            en: "Resize the details",
            es: "Cambiar el tamaño de los detalles",
        ),
        english!(RESIZE_INSPECTOR, "Resize the inspector"),
        translated!(
            ROWS_LEFT_OUT,
            ar: { "صفوف غير معروضة: ", arg },
            en: { "Rows not shown: ", arg },
            es: { "Filas sin mostrar: ", arg },
        ),
        translated!(
            SEARCH,
            ar: "بحث",
            en: "Search",
            es: "Buscar",
        ),
        translated!(
            SECONDS,
            ar: { arg, " ث" },
            en: { arg, " s" },
            es: { arg, " s" },
        ),
        english!(SHOW_INSPECTOR, "Inspector"),
        translated!(
            SHOW_ITS_ROW,
            ar: "عرض صفه",
            en: "Show its row",
            es: "Mostrar su fila",
        ),
        english!(SHOW_PANEL, "This panel"),
        english!(SIZE, "Size"),
        translated!(
            STATE,
            ar: "الحالة",
            en: "State",
            es: "Estado",
        ),
        english!(SWITCH_RENDERER, "Switch renderer"),
        english!(TOGGLE_PANEL, "Devtools panel"),
        english!(UNNAMED, "No name"),
        english!(WARNINGS, { arg }, " warnings"),
        translated!(
            WHAT,
            ar: "الحدث",
            en: "What",
            es: "Qué",
        ),
        translated!(
            WHEN,
            ar: "الوقت",
            en: "When",
            es: "Cuándo",
        ),
        translated!(
            WITH,
            ar: "مع",
            en: "With",
            es: "Con",
        ),
        translated!(
            WORK_FAILED,
            ar: "فشل",
            en: "failed",
            es: "falló",
        ),
        translated!(
            WORK_RUNNING,
            ar: "جارٍ",
            en: "running",
            es: "en curso",
        ),
        translated!(
            WORK_WARNED,
            ar: "مع تحذير",
            en: "with a warning",
            es: "con advertencia",
        ),
    ],
};

/// Resolves `key` for the active locale, preferring the application's `telar_devtools.<key>` message over the one shipped here. Call it inside a reactive closure so a locale switch re-renders.
pub(crate) fn text(key: &str) -> String {
    translate_with_override(NAMESPACE, &CATALOG, key, &[])
}

/// [`text`] for a message with named values in it.
pub(crate) fn text_args(key: &str, args: &[(&str, &str)]) -> String {
    translate_with_override(NAMESPACE, &CATALOG, key, args)
}

/// [`text`] for a message with one value in it, as `{arg}`: a count or a duration.
pub(crate) fn text_with(key: &str, arg: &str) -> String {
    translate_with_override(NAMESPACE, &CATALOG, key, &[("arg", arg)])
}

#[cfg(test)]
#[path = "strings.test.rs"]
mod tests;
