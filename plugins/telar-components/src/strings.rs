//! The text the catalog draws itself, in the locales it ships, and the one way a widget asks for it.

use telar::i18n::{Catalog, Entry, Message, Part, locale_tag, translate_with_override};

const NAMESPACE: &str = "telar_components";

pub(crate) const BLUE: &str = "blue";
pub(crate) const BREADCRUMB: &str = "breadcrumb";
pub(crate) const BRIGHTNESS: &str = "brightness";
pub(crate) const CAROUSEL: &str = "carousel";
pub(crate) const CHARACTERS: &str = "characters";
pub(crate) const CHARACTERS_OF: &str = "characters_of";
pub(crate) const CHECK_TO_CONTINUE: &str = "check_to_continue";
pub(crate) const CHOOSE_COLOR: &str = "choose_color";
pub(crate) const CHOOSE_DATE: &str = "choose_date";
pub(crate) const CHOOSE_FILE: &str = "choose_file";
pub(crate) const CHOOSE_FILES: &str = "choose_files";
pub(crate) const CHOOSE_A_DATE: &str = "choose_a_date";
pub(crate) const CHOOSE_A_FILE: &str = "choose_a_file";
pub(crate) const FILES_CHOSEN: &str = "files_chosen";
pub(crate) const KILOBYTES: &str = "kilobytes";
pub(crate) const MEGABYTES: &str = "megabytes";
pub(crate) const NO_FILE_CHOSEN: &str = "no_file_chosen";
pub(crate) const REMOVE_FILE: &str = "remove_file";
pub(crate) const KEYS_RESERVED: &str = "keys_reserved";
pub(crate) const NO_SHORTCUT: &str = "no_shortcut";
pub(crate) const NO_SUCH_SHORTCUT: &str = "no_such_shortcut";
pub(crate) const PRESS_A_SHORTCUT: &str = "press_a_shortcut";
pub(crate) const PRESS_SHORTCUT: &str = "press_shortcut";
pub(crate) const CHOOSE_ONE: &str = "choose_one";
pub(crate) const CLEAR: &str = "clear";
pub(crate) const CLOSE: &str = "close";
pub(crate) const ADDED: &str = "added";
pub(crate) const CELLS_BY: &str = "cells_by";
pub(crate) const COLOR_FORMAT: &str = "color_format";
pub(crate) const COLUMN_MOVED: &str = "column_moved";
pub(crate) const COLUMN_PINNED_TO_END: &str = "column_pinned_to_end";
pub(crate) const COLUMN_PINNED_TO_START: &str = "column_pinned_to_start";
pub(crate) const COLUMN_UNPINNED: &str = "column_unpinned";
pub(crate) const COLUMNS: &str = "columns";
pub(crate) const CONTEXT_MENU: &str = "context_menu";
pub(crate) const COPIED: &str = "copied";
pub(crate) const COPY: &str = "copy";
pub(crate) const CREATE: &str = "create";
pub(crate) const REMOVED: &str = "removed";
pub(crate) const DATE_FROM: &str = "date_from";
pub(crate) const DATE_UNAVAILABLE: &str = "date_unavailable";
pub(crate) const DATE_UNTIL: &str = "date_until";
pub(crate) const DATE_WITHIN: &str = "date_within";
pub(crate) const DAY: &str = "day";
pub(crate) const DECIMAL_SEPARATOR: &str = "decimal_separator";
pub(crate) const DECREASE: &str = "decrease";
pub(crate) const DISCARD: &str = "discard";
pub(crate) const DISMISS: &str = "dismiss";
pub(crate) const END_BEFORE_START: &str = "end_before_start";
pub(crate) const END_DATE: &str = "end_date";
pub(crate) const ENTER_ALL_CHARACTERS: &str = "enter_all_characters";
pub(crate) const ENTER_ALL_DIGITS: &str = "enter_all_digits";
pub(crate) const ENTER_WHOLE_DATE: &str = "enter_whole_date";
pub(crate) const ENTER_WHOLE_RANGE: &str = "enter_whole_range";
pub(crate) const ENTER_WHOLE_TIME: &str = "enter_whole_time";
pub(crate) const ERROR: &str = "error";
pub(crate) const EXTERNAL_LINK: &str = "external_link";
pub(crate) const FILL_IN: &str = "fill_in";
pub(crate) const GO_TO_SLIDE: &str = "go_to_slide";
pub(crate) const GO_TO_NEXT_PAGE: &str = "go_to_next_page";
pub(crate) const GO_TO_PREVIOUS_PAGE: &str = "go_to_previous_page";
pub(crate) const GREEN: &str = "green";
pub(crate) const GROUP: &str = "group";
pub(crate) const GROUP_BY_COLUMN: &str = "group_by_column";
pub(crate) const GROUP_OF_ROWS: &str = "group_of_rows";
pub(crate) const GROUPED_BY: &str = "grouped_by";
pub(crate) const HEX: &str = "hex";
pub(crate) const HIDE_PASSWORD: &str = "hide_password";
pub(crate) const HOUR: &str = "hour";
pub(crate) const HUE: &str = "hue";
pub(crate) const INCREASE: &str = "increase";
pub(crate) const INFORMATION: &str = "information";
pub(crate) const KEEP_EDITING: &str = "keep_editing";
pub(crate) const LEAVING_LOSES_CHANGES: &str = "leaving_loses_changes";
pub(crate) const LIGHTNESS: &str = "lightness";
pub(crate) const LOADING: &str = "loading";
pub(crate) const MAXIMIZE: &str = "maximize";
pub(crate) const MENU_BAR: &str = "menu_bar";
pub(crate) const MINIMIZE: &str = "minimize";
pub(crate) const MINUTE: &str = "minute";
pub(crate) const MONTH: &str = "month";
pub(crate) const MORE: &str = "more";
pub(crate) const MOVE_AFTER: &str = "move_after";
pub(crate) const MOVE_BEFORE: &str = "move_before";
pub(crate) const NAME: &str = "name";
pub(crate) const NEXT: &str = "next";
pub(crate) const NEXT_MONTH: &str = "next_month";
pub(crate) const NEXT_YEAR: &str = "next_year";
pub(crate) const NEXT_YEARS: &str = "next_years";
pub(crate) const NO_LONGER_GROUPED_BY: &str = "no_longer_grouped_by";
pub(crate) const NO_RESULTS: &str = "no_results";
pub(crate) const NO_SUCH_DATE: &str = "no_such_date";
pub(crate) const NO_SUCH_TIME: &str = "no_such_time";
pub(crate) const NOTHING_TO_SHOW: &str = "nothing_to_show";
pub(crate) const NOTICE: &str = "notice";
pub(crate) const NOTIFICATIONS: &str = "notifications";
pub(crate) const ONE_COLUMN: &str = "one_column";
pub(crate) const ONE_OF: &str = "one_of";
pub(crate) const ONE_ROW: &str = "one_row";
pub(crate) const OPACITY: &str = "opacity";
pub(crate) const PAUSE: &str = "pause";
pub(crate) const PAGE: &str = "page";
pub(crate) const PAGINATION: &str = "pagination";
pub(crate) const PERIOD: &str = "period";
pub(crate) const PIN_TO_END: &str = "pin_to_end";
pub(crate) const PIN_TO_START: &str = "pin_to_start";
pub(crate) const PLAY: &str = "play";
pub(crate) const POSITION_OF: &str = "position_of";
pub(crate) const PRESETS: &str = "presets";
pub(crate) const PREVIOUS: &str = "previous";
pub(crate) const PROCESSING: &str = "processing";
pub(crate) const PREVIOUS_MONTH: &str = "previous_month";
pub(crate) const PREVIOUS_YEAR: &str = "previous_year";
pub(crate) const PREVIOUS_YEARS: &str = "previous_years";
pub(crate) const REACTIONS: &str = "reactions";
pub(crate) const REACTIONS_AND_MORE: &str = "reactions_and_more";
pub(crate) const RED: &str = "red";
pub(crate) const REMOVE: &str = "remove";
pub(crate) const REQUIRED: &str = "required";
pub(crate) const RESET: &str = "reset";
pub(crate) const RESIZE: &str = "resize";
pub(crate) const RESIZE_COLUMN: &str = "resize_column";
pub(crate) const NO_VALUE: &str = "no_value";
pub(crate) const NOT_SORTED: &str = "not_sorted";
pub(crate) const SORTED_BY: &str = "sorted_by";
pub(crate) const SORTED_THEN: &str = "sorted_then";
pub(crate) const SORTED_ASCENDING: &str = "sorted_ascending";
pub(crate) const SORTED_DESCENDING: &str = "sorted_descending";
pub(crate) const SORT_PLACE_ASCENDING: &str = "sort_place_ascending";
pub(crate) const SORT_PLACE_DESCENDING: &str = "sort_place_descending";
pub(crate) const SORT: &str = "sort";
pub(crate) const SORT_BY: &str = "sort_by";
pub(crate) const SORT_ASCENDING: &str = "sort_ascending";
pub(crate) const SORT_DESCENDING: &str = "sort_descending";
pub(crate) const ADD_TO_SORT: &str = "add_to_sort";
pub(crate) const STOP_GROUPING: &str = "stop_grouping";
pub(crate) const STOP_SORTING: &str = "stop_sorting";
pub(crate) const RESIZE_HEIGHT: &str = "resize_height";
pub(crate) const RESIZE_WIDTH: &str = "resize_width";
pub(crate) const RESTORE: &str = "restore";
pub(crate) const RETRY_FILE: &str = "retry_file";
pub(crate) const ROWS: &str = "rows";
pub(crate) const SATURATION: &str = "saturation";
pub(crate) const SATURATION_BRIGHTNESS: &str = "saturation_brightness";
pub(crate) const SAVE: &str = "save";
pub(crate) const SEARCH: &str = "search";
pub(crate) const SEARCH_COMMANDS: &str = "search_commands";
pub(crate) const SEARCH_LIST: &str = "search_list";
pub(crate) const SECOND: &str = "second";
pub(crate) const SELECT: &str = "select";
pub(crate) const SELECT_COLUMN: &str = "select_column";
pub(crate) const SHOW_PASSWORD: &str = "show_password";
pub(crate) const SHOW_PATH: &str = "show_path";
pub(crate) const SKIP: &str = "skip";
pub(crate) const SLIDE: &str = "slide";
pub(crate) const SLIDE_OF: &str = "slide_of";
pub(crate) const SLIDES_OF: &str = "slides_of";
pub(crate) const START_DATE: &str = "start_date";
pub(crate) const STEP_OF: &str = "step_of";
pub(crate) const SUBMIT: &str = "submit";
pub(crate) const SUCCESS: &str = "success";
pub(crate) const SWATCHES: &str = "swatches";
pub(crate) const THEN: &str = "then";
pub(crate) const THUMB_OF: &str = "thumb_of";
pub(crate) const TIME_FROM: &str = "time_from";
pub(crate) const TIME_UNTIL: &str = "time_until";
pub(crate) const TIME_WITHIN: &str = "time_within";
pub(crate) const TITLED_MESSAGE: &str = "titled_message";
pub(crate) const TITLED_NOTICE: &str = "titled_notice";
pub(crate) const TOGGLE_SIDEBAR: &str = "toggle_sidebar";
pub(crate) const TOO_LONG: &str = "too_long";
pub(crate) const TOTAL: &str = "total";
pub(crate) const UNPIN: &str = "unpin";
pub(crate) const UNSAVED_CHANGES: &str = "unsaved_changes";
pub(crate) const UPLOAD_FAILED: &str = "upload_failed";
pub(crate) const UPLOADING: &str = "uploading";
pub(crate) const UPLOADING_FILE: &str = "uploading_file";
pub(crate) const WARNING: &str = "warning";
pub(crate) const WEEK: &str = "week";
pub(crate) const WINDOW: &str = "window";
pub(crate) const WITH_INDICATOR: &str = "with_indicator";
pub(crate) const YEAR: &str = "year";

static CATALOG: Catalog = Catalog {
    locales: &[locale_tag!("ar"), locale_tag!("en"), locale_tag!("es")],
    default_locale: locale_tag!("en"),
    // Sorted by key: a lookup is a binary search, and an entry out of order is never found.
    entries: &[
        Entry {
            key: ADD_TO_SORT,
            messages: &[
                (locale_tag!("ar"), Message::Plain("إضافة إلى الترتيب")),
                (locale_tag!("en"), Message::Plain("Add to the sort")),
                (locale_tag!("es"), Message::Plain("Añadir al orden")),
            ],
        },
        Entry {
            key: ADDED,
            messages: &[
                (locale_tag!("ar"), Message::Plain("مضاف")),
                (locale_tag!("en"), Message::Plain("Added")),
                (locale_tag!("es"), Message::Plain("Añadido")),
            ],
        },
        Entry {
            key: BLUE,
            messages: &[
                (locale_tag!("ar"), Message::Plain("أزرق")),
                (locale_tag!("en"), Message::Plain("Blue")),
                (locale_tag!("es"), Message::Plain("Azul")),
            ],
        },
        Entry {
            key: BREADCRUMB,
            messages: &[
                (locale_tag!("ar"), Message::Plain("مسار التنقل")),
                (locale_tag!("en"), Message::Plain("Breadcrumb")),
                (locale_tag!("es"), Message::Plain("Ruta de navegación")),
            ],
        },
        Entry {
            key: BRIGHTNESS,
            messages: &[
                (locale_tag!("ar"), Message::Plain("السطوع")),
                (locale_tag!("en"), Message::Plain("Brightness")),
                (locale_tag!("es"), Message::Plain("Brillo")),
            ],
        },
        Entry {
            key: CAROUSEL,
            messages: &[
                (locale_tag!("ar"), Message::Plain("عرض شرائح")),
                (locale_tag!("en"), Message::Plain("carousel")),
                (locale_tag!("es"), Message::Plain("carrusel")),
            ],
        },
        Entry {
            key: CELLS_BY,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[Part::Arg("rows"), Part::Lit(" في "), Part::Arg("columns")]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[Part::Arg("rows"), Part::Lit(" by "), Part::Arg("columns")]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[Part::Arg("rows"), Part::Lit(" por "), Part::Arg("columns")]),
                ),
            ],
        },
        Entry {
            key: CHARACTERS,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[Part::Arg("count"), Part::Lit(" حرف")]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[Part::Arg("count"), Part::Lit(" characters")]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[Part::Arg("count"), Part::Lit(" caracteres")]),
                ),
            ],
        },
        Entry {
            key: CHARACTERS_OF,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[
                        Part::Arg("count"),
                        Part::Lit(" من "),
                        Part::Arg("max"),
                        Part::Lit(" حرف"),
                    ]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[
                        Part::Arg("count"),
                        Part::Lit(" of "),
                        Part::Arg("max"),
                        Part::Lit(" characters"),
                    ]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[
                        Part::Arg("count"),
                        Part::Lit(" de "),
                        Part::Arg("max"),
                        Part::Lit(" caracteres"),
                    ]),
                ),
            ],
        },
        Entry {
            key: CHECK_TO_CONTINUE,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Plain("حدّد هذا المربع للمتابعة."),
                ),
                (
                    locale_tag!("en"),
                    Message::Plain("Check this box to continue."),
                ),
                (
                    locale_tag!("es"),
                    Message::Plain("Marca esta casilla para continuar."),
                ),
            ],
        },
        Entry {
            key: CHOOSE_A_DATE,
            messages: &[
                (locale_tag!("ar"), Message::Plain("اختر تاريخًا.")),
                (locale_tag!("en"), Message::Plain("Choose a date.")),
                (locale_tag!("es"), Message::Plain("Elige una fecha.")),
            ],
        },
        Entry {
            key: CHOOSE_A_FILE,
            messages: &[
                (locale_tag!("ar"), Message::Plain("اختر ملفًا.")),
                (locale_tag!("en"), Message::Plain("Choose a file.")),
                (locale_tag!("es"), Message::Plain("Elige un archivo.")),
            ],
        },
        Entry {
            key: CHOOSE_COLOR,
            messages: &[
                (locale_tag!("ar"), Message::Plain("اختيار اللون")),
                (locale_tag!("en"), Message::Plain("Choose color")),
                (locale_tag!("es"), Message::Plain("Elegir color")),
            ],
        },
        Entry {
            key: CHOOSE_DATE,
            messages: &[
                (locale_tag!("ar"), Message::Plain("اختيار التاريخ")),
                (locale_tag!("en"), Message::Plain("Choose date")),
                (locale_tag!("es"), Message::Plain("Elegir fecha")),
            ],
        },
        Entry {
            key: CHOOSE_FILE,
            messages: &[
                (locale_tag!("ar"), Message::Plain("اختيار ملف")),
                (locale_tag!("en"), Message::Plain("Choose file")),
                (locale_tag!("es"), Message::Plain("Elegir archivo")),
            ],
        },
        Entry {
            key: CHOOSE_FILES,
            messages: &[
                (locale_tag!("ar"), Message::Plain("اختيار ملفات")),
                (locale_tag!("en"), Message::Plain("Choose files")),
                (locale_tag!("es"), Message::Plain("Elegir archivos")),
            ],
        },
        Entry {
            key: CHOOSE_ONE,
            messages: &[
                (locale_tag!("ar"), Message::Plain("اختر أحد الخيارات.")),
                (locale_tag!("en"), Message::Plain("Choose an option.")),
                (locale_tag!("es"), Message::Plain("Elige una opción.")),
            ],
        },
        Entry {
            key: CLEAR,
            messages: &[
                (locale_tag!("ar"), Message::Plain("مسح")),
                (locale_tag!("en"), Message::Plain("Clear")),
                (locale_tag!("es"), Message::Plain("Borrar")),
            ],
        },
        Entry {
            key: CLOSE,
            messages: &[
                (locale_tag!("ar"), Message::Plain("إغلاق")),
                (locale_tag!("en"), Message::Plain("Close")),
                (locale_tag!("es"), Message::Plain("Cerrar")),
            ],
        },
        Entry {
            key: COLOR_FORMAT,
            messages: &[
                (locale_tag!("ar"), Message::Plain("التنسيق")),
                (locale_tag!("en"), Message::Plain("Format")),
                (locale_tag!("es"), Message::Plain("Formato")),
            ],
        },
        Entry {
            key: COLUMN_MOVED,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[
                        Part::Arg("label"),
                        Part::Lit("، العمود "),
                        Part::Arg("position"),
                        Part::Lit(" من "),
                        Part::Arg("count"),
                    ]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[
                        Part::Arg("label"),
                        Part::Lit(", column "),
                        Part::Arg("position"),
                        Part::Lit(" of "),
                        Part::Arg("count"),
                    ]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[
                        Part::Arg("label"),
                        Part::Lit(", columna "),
                        Part::Arg("position"),
                        Part::Lit(" de "),
                        Part::Arg("count"),
                    ]),
                ),
            ],
        },
        Entry {
            key: COLUMN_PINNED_TO_END,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[
                        Part::Lit("ثُبِّت العمود "),
                        Part::Arg("label"),
                        Part::Lit(" في النهاية، العمود "),
                        Part::Arg("position"),
                        Part::Lit(" من "),
                        Part::Arg("count"),
                    ]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[
                        Part::Arg("label"),
                        Part::Lit(" pinned to the end, column "),
                        Part::Arg("position"),
                        Part::Lit(" of "),
                        Part::Arg("count"),
                    ]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[
                        Part::Arg("label"),
                        Part::Lit(", fijada al final, columna "),
                        Part::Arg("position"),
                        Part::Lit(" de "),
                        Part::Arg("count"),
                    ]),
                ),
            ],
        },
        Entry {
            key: COLUMN_PINNED_TO_START,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[
                        Part::Lit("ثُبِّت العمود "),
                        Part::Arg("label"),
                        Part::Lit(" في البداية، العمود "),
                        Part::Arg("position"),
                        Part::Lit(" من "),
                        Part::Arg("count"),
                    ]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[
                        Part::Arg("label"),
                        Part::Lit(" pinned to the start, column "),
                        Part::Arg("position"),
                        Part::Lit(" of "),
                        Part::Arg("count"),
                    ]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[
                        Part::Arg("label"),
                        Part::Lit(", fijada al inicio, columna "),
                        Part::Arg("position"),
                        Part::Lit(" de "),
                        Part::Arg("count"),
                    ]),
                ),
            ],
        },
        Entry {
            key: COLUMN_UNPINNED,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[
                        Part::Lit("أُلغي تثبيت العمود "),
                        Part::Arg("label"),
                        Part::Lit("، العمود "),
                        Part::Arg("position"),
                        Part::Lit(" من "),
                        Part::Arg("count"),
                    ]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[
                        Part::Arg("label"),
                        Part::Lit(" unpinned, column "),
                        Part::Arg("position"),
                        Part::Lit(" of "),
                        Part::Arg("count"),
                    ]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[
                        Part::Arg("label"),
                        Part::Lit(", sin fijar, columna "),
                        Part::Arg("position"),
                        Part::Lit(" de "),
                        Part::Arg("count"),
                    ]),
                ),
            ],
        },
        Entry {
            key: COLUMNS,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[Part::Arg("count"), Part::Lit(" من الأعمدة")]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[Part::Arg("count"), Part::Lit(" columns")]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[Part::Arg("count"), Part::Lit(" columnas")]),
                ),
            ],
        },
        Entry {
            key: CONTEXT_MENU,
            messages: &[
                (locale_tag!("ar"), Message::Plain("قائمة السياق")),
                (locale_tag!("en"), Message::Plain("Context menu")),
                (locale_tag!("es"), Message::Plain("Menú contextual")),
            ],
        },
        Entry {
            key: COPIED,
            messages: &[
                (locale_tag!("ar"), Message::Plain("تم النسخ")),
                (locale_tag!("en"), Message::Plain("Copied")),
                (locale_tag!("es"), Message::Plain("Copiado")),
            ],
        },
        Entry {
            key: COPY,
            messages: &[
                (locale_tag!("ar"), Message::Plain("نسخ")),
                (locale_tag!("en"), Message::Plain("Copy")),
                (locale_tag!("es"), Message::Plain("Copiar")),
            ],
        },
        Entry {
            key: CREATE,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[Part::Lit("إنشاء «"), Part::Arg("query"), Part::Lit("»")]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[Part::Lit("Create “"), Part::Arg("query"), Part::Lit("”")]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[Part::Lit("Crear «"), Part::Arg("query"), Part::Lit("»")]),
                ),
            ],
        },
        Entry {
            key: DATE_FROM,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[
                        Part::Lit("أدخل تاريخًا لا يسبق "),
                        Part::Arg("min"),
                        Part::Lit("."),
                    ]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[
                        Part::Lit("Enter a date on or after "),
                        Part::Arg("min"),
                        Part::Lit("."),
                    ]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[
                        Part::Lit("La primera fecha permitida es "),
                        Part::Arg("min"),
                        Part::Lit("."),
                    ]),
                ),
            ],
        },
        Entry {
            key: DATE_UNAVAILABLE,
            messages: &[
                (locale_tag!("ar"), Message::Plain("هذا اليوم غير متاح.")),
                (
                    locale_tag!("en"),
                    Message::Plain("That day is not available."),
                ),
                (
                    locale_tag!("es"),
                    Message::Plain("Ese día no está disponible."),
                ),
            ],
        },
        Entry {
            key: DATE_UNTIL,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[
                        Part::Lit("أدخل تاريخًا لا يتجاوز "),
                        Part::Arg("max"),
                        Part::Lit("."),
                    ]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[
                        Part::Lit("Enter a date on or before "),
                        Part::Arg("max"),
                        Part::Lit("."),
                    ]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[
                        Part::Lit("La última fecha permitida es "),
                        Part::Arg("max"),
                        Part::Lit("."),
                    ]),
                ),
            ],
        },
        Entry {
            key: DATE_WITHIN,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[
                        Part::Lit("أدخل تاريخًا من "),
                        Part::Arg("min"),
                        Part::Lit(" إلى "),
                        Part::Arg("max"),
                        Part::Lit("."),
                    ]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[
                        Part::Lit("Enter a date from "),
                        Part::Arg("min"),
                        Part::Lit(" to "),
                        Part::Arg("max"),
                        Part::Lit("."),
                    ]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[
                        Part::Lit("La fecha debe estar entre "),
                        Part::Arg("min"),
                        Part::Lit(" y "),
                        Part::Arg("max"),
                        Part::Lit("."),
                    ]),
                ),
            ],
        },
        Entry {
            key: DAY,
            messages: &[
                (locale_tag!("ar"), Message::Plain("اليوم")),
                (locale_tag!("en"), Message::Plain("Day")),
                (locale_tag!("es"), Message::Plain("Día")),
            ],
        },
        Entry {
            key: DECIMAL_SEPARATOR,
            messages: &[
                (locale_tag!("ar"), Message::Plain(".")),
                (locale_tag!("en"), Message::Plain(".")),
                (locale_tag!("es"), Message::Plain(",")),
            ],
        },
        Entry {
            key: DECREASE,
            messages: &[
                (locale_tag!("ar"), Message::Plain("إنقاص")),
                (locale_tag!("en"), Message::Plain("Decrease")),
                (locale_tag!("es"), Message::Plain("Disminuir")),
            ],
        },
        Entry {
            key: DISCARD,
            messages: &[
                (locale_tag!("ar"), Message::Plain("تجاهل")),
                (locale_tag!("en"), Message::Plain("Discard")),
                (locale_tag!("es"), Message::Plain("Descartar")),
            ],
        },
        Entry {
            key: DISMISS,
            messages: &[
                (locale_tag!("ar"), Message::Plain("تجاهل")),
                (locale_tag!("en"), Message::Plain("Dismiss")),
                (locale_tag!("es"), Message::Plain("Descartar")),
            ],
        },
        Entry {
            key: END_BEFORE_START,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Plain("تاريخ النهاية يسبق تاريخ البداية."),
                ),
                (
                    locale_tag!("en"),
                    Message::Plain("The end date comes before the start date."),
                ),
                (
                    locale_tag!("es"),
                    Message::Plain("La fecha de fin es anterior a la de inicio."),
                ),
            ],
        },
        Entry {
            key: END_DATE,
            messages: &[
                (locale_tag!("ar"), Message::Plain("تاريخ الانتهاء")),
                (locale_tag!("en"), Message::Plain("End date")),
                (locale_tag!("es"), Message::Plain("Fecha de fin")),
            ],
        },
        Entry {
            key: ENTER_ALL_CHARACTERS,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[
                        Part::Lit("أدخل كل الأحرف الـ"),
                        Part::Arg("count"),
                        Part::Lit("."),
                    ]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[
                        Part::Lit("Enter all "),
                        Part::Arg("count"),
                        Part::Lit(" characters."),
                    ]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[
                        Part::Lit("Escribe los "),
                        Part::Arg("count"),
                        Part::Lit(" caracteres."),
                    ]),
                ),
            ],
        },
        Entry {
            key: ENTER_ALL_DIGITS,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[
                        Part::Lit("أدخل كل الأرقام الـ"),
                        Part::Arg("count"),
                        Part::Lit("."),
                    ]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[
                        Part::Lit("Enter all "),
                        Part::Arg("count"),
                        Part::Lit(" digits."),
                    ]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[
                        Part::Lit("Escribe los "),
                        Part::Arg("count"),
                        Part::Lit(" dígitos."),
                    ]),
                ),
            ],
        },
        Entry {
            key: ENTER_WHOLE_DATE,
            messages: &[
                (locale_tag!("ar"), Message::Plain("أدخل التاريخ كاملًا.")),
                (locale_tag!("en"), Message::Plain("Enter the whole date.")),
                (
                    locale_tag!("es"),
                    Message::Plain("Escribe la fecha completa."),
                ),
            ],
        },
        Entry {
            key: ENTER_WHOLE_RANGE,
            messages: &[
                (locale_tag!("ar"), Message::Plain("أدخل التاريخين كاملين.")),
                (
                    locale_tag!("en"),
                    Message::Plain("Enter both dates in full."),
                ),
                (
                    locale_tag!("es"),
                    Message::Plain("Escribe las dos fechas completas."),
                ),
            ],
        },
        Entry {
            key: ENTER_WHOLE_TIME,
            messages: &[
                (locale_tag!("ar"), Message::Plain("أدخل الوقت كاملًا.")),
                (locale_tag!("en"), Message::Plain("Enter the whole time.")),
                (
                    locale_tag!("es"),
                    Message::Plain("Escribe la hora completa."),
                ),
            ],
        },
        Entry {
            key: ERROR,
            messages: &[
                (locale_tag!("ar"), Message::Plain("خطأ")),
                (locale_tag!("en"), Message::Plain("Error")),
                (locale_tag!("es"), Message::Plain("Error")),
            ],
        },
        Entry {
            key: EXTERNAL_LINK,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[Part::Arg("label"), Part::Lit(" (رابط خارجي)")]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[Part::Arg("label"), Part::Lit(" (external link)")]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[Part::Arg("label"), Part::Lit(" (enlace externo)")]),
                ),
            ],
        },
        Entry {
            key: FILES_CHOSEN,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[Part::Lit("عدد الملفات: "), Part::Arg("count")]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[Part::Arg("count"), Part::Lit(" files")]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[Part::Arg("count"), Part::Lit(" archivos")]),
                ),
            ],
        },
        Entry {
            key: FILL_IN,
            messages: &[
                (locale_tag!("ar"), Message::Plain("املأ هذا الحقل.")),
                (locale_tag!("en"), Message::Plain("Fill in this field.")),
                (locale_tag!("es"), Message::Plain("Rellena este campo.")),
            ],
        },
        Entry {
            key: GO_TO_NEXT_PAGE,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Plain("الانتقال إلى الصفحة التالية"),
                ),
                (locale_tag!("en"), Message::Plain("Go to next page")),
                (
                    locale_tag!("es"),
                    Message::Plain("Ir a la página siguiente"),
                ),
            ],
        },
        Entry {
            key: GO_TO_PREVIOUS_PAGE,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Plain("الانتقال إلى الصفحة السابقة"),
                ),
                (locale_tag!("en"), Message::Plain("Go to previous page")),
                (locale_tag!("es"), Message::Plain("Ir a la página anterior")),
            ],
        },
        Entry {
            key: GO_TO_SLIDE,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[Part::Lit("الانتقال إلى الشريحة "), Part::Arg("position")]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[Part::Lit("Go to slide "), Part::Arg("position")]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[Part::Lit("Ir a la diapositiva "), Part::Arg("position")]),
                ),
            ],
        },
        Entry {
            key: GREEN,
            messages: &[
                (locale_tag!("ar"), Message::Plain("أخضر")),
                (locale_tag!("en"), Message::Plain("Green")),
                (locale_tag!("es"), Message::Plain("Verde")),
            ],
        },
        Entry {
            key: GROUP,
            messages: &[
                (locale_tag!("ar"), Message::Plain("تجميع")),
                (locale_tag!("en"), Message::Plain("Group")),
                (locale_tag!("es"), Message::Plain("Agrupar")),
            ],
        },
        Entry {
            key: GROUP_BY_COLUMN,
            messages: &[
                (locale_tag!("ar"), Message::Plain("تجميع حسب هذا العمود")),
                (locale_tag!("en"), Message::Plain("Group by this column")),
                (
                    locale_tag!("es"),
                    Message::Plain("Agrupar por esta columna"),
                ),
            ],
        },
        Entry {
            key: GROUP_OF_ROWS,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[Part::Arg("name"), Part::Lit("، "), Part::Arg("rows")]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[Part::Arg("name"), Part::Lit(", "), Part::Arg("rows")]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[Part::Arg("name"), Part::Lit(", "), Part::Arg("rows")]),
                ),
            ],
        },
        Entry {
            key: GROUPED_BY,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[
                        Part::Lit("مُجمَّع حسب "),
                        Part::Arg("label"),
                        Part::Lit("، المستوى "),
                        Part::Arg("level"),
                    ]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[
                        Part::Lit("Grouped by "),
                        Part::Arg("label"),
                        Part::Lit(", level "),
                        Part::Arg("level"),
                    ]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[
                        Part::Lit("Agrupado por "),
                        Part::Arg("label"),
                        Part::Lit(", nivel "),
                        Part::Arg("level"),
                    ]),
                ),
            ],
        },
        Entry {
            key: HEX,
            messages: &[
                (locale_tag!("ar"), Message::Plain("الرمز الست عشري")),
                (locale_tag!("en"), Message::Plain("Hex")),
                (locale_tag!("es"), Message::Plain("Hexadecimal")),
            ],
        },
        Entry {
            key: HIDE_PASSWORD,
            messages: &[
                (locale_tag!("ar"), Message::Plain("إخفاء كلمة المرور")),
                (locale_tag!("en"), Message::Plain("Hide password")),
                (locale_tag!("es"), Message::Plain("Ocultar contraseña")),
            ],
        },
        Entry {
            key: HOUR,
            messages: &[
                (locale_tag!("ar"), Message::Plain("الساعة")),
                (locale_tag!("en"), Message::Plain("Hour")),
                (locale_tag!("es"), Message::Plain("Hora")),
            ],
        },
        Entry {
            key: HUE,
            messages: &[
                (locale_tag!("ar"), Message::Plain("درجة اللون")),
                (locale_tag!("en"), Message::Plain("Hue")),
                (locale_tag!("es"), Message::Plain("Tono")),
            ],
        },
        Entry {
            key: INCREASE,
            messages: &[
                (locale_tag!("ar"), Message::Plain("زيادة")),
                (locale_tag!("en"), Message::Plain("Increase")),
                (locale_tag!("es"), Message::Plain("Aumentar")),
            ],
        },
        Entry {
            key: INFORMATION,
            messages: &[
                (locale_tag!("ar"), Message::Plain("معلومة")),
                (locale_tag!("en"), Message::Plain("Information")),
                (locale_tag!("es"), Message::Plain("Información")),
            ],
        },
        Entry {
            key: KEEP_EDITING,
            messages: &[
                (locale_tag!("ar"), Message::Plain("متابعة التحرير")),
                (locale_tag!("en"), Message::Plain("Keep editing")),
                (locale_tag!("es"), Message::Plain("Seguir editando")),
            ],
        },
        Entry {
            key: KEYS_RESERVED,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[
                        Part::Lit("لا يصل "),
                        Part::Arg("keys"),
                        Part::Lit(" إلى التطبيق أبدًا."),
                    ]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[
                        Part::Arg("keys"),
                        Part::Lit(" never reaches the application."),
                    ]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[
                        Part::Arg("keys"),
                        Part::Lit(" nunca llega a la aplicación."),
                    ]),
                ),
            ],
        },
        Entry {
            key: KILOBYTES,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[Part::Arg("count"), Part::Lit(" ك.ب")]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[Part::Arg("count"), Part::Lit(" KB")]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[Part::Arg("count"), Part::Lit(" kB")]),
                ),
            ],
        },
        Entry {
            key: LEAVING_LOSES_CHANGES,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Plain("إذا خرجت دون حفظها فستفقدها."),
                ),
                (
                    locale_tag!("en"),
                    Message::Plain("If you leave without saving them, they are lost."),
                ),
                (
                    locale_tag!("es"),
                    Message::Plain("Si sales sin guardarlos, se pierden."),
                ),
            ],
        },
        Entry {
            key: LIGHTNESS,
            messages: &[
                (locale_tag!("ar"), Message::Plain("الإضاءة")),
                (locale_tag!("en"), Message::Plain("Lightness")),
                (locale_tag!("es"), Message::Plain("Luminosidad")),
            ],
        },
        Entry {
            key: LOADING,
            messages: &[
                (locale_tag!("ar"), Message::Plain("جارٍ التحميل…")),
                (locale_tag!("en"), Message::Plain("Loading…")),
                (locale_tag!("es"), Message::Plain("Cargando…")),
            ],
        },
        Entry {
            key: MAXIMIZE,
            messages: &[
                (locale_tag!("ar"), Message::Plain("تكبير")),
                (locale_tag!("en"), Message::Plain("Maximize")),
                (locale_tag!("es"), Message::Plain("Maximizar")),
            ],
        },
        Entry {
            key: MEGABYTES,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[Part::Arg("count"), Part::Lit(" م.ب")]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[Part::Arg("count"), Part::Lit(" MB")]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[Part::Arg("count"), Part::Lit(" MB")]),
                ),
            ],
        },
        Entry {
            key: MENU_BAR,
            messages: &[
                (locale_tag!("ar"), Message::Plain("شريط القوائم")),
                (locale_tag!("en"), Message::Plain("Menu bar")),
                (locale_tag!("es"), Message::Plain("Barra de menús")),
            ],
        },
        Entry {
            key: MINIMIZE,
            messages: &[
                (locale_tag!("ar"), Message::Plain("تصغير")),
                (locale_tag!("en"), Message::Plain("Minimize")),
                (locale_tag!("es"), Message::Plain("Minimizar")),
            ],
        },
        Entry {
            key: MINUTE,
            messages: &[
                (locale_tag!("ar"), Message::Plain("الدقيقة")),
                (locale_tag!("en"), Message::Plain("Minute")),
                (locale_tag!("es"), Message::Plain("Minuto")),
            ],
        },
        Entry {
            key: MONTH,
            messages: &[
                (locale_tag!("ar"), Message::Plain("الشهر")),
                (locale_tag!("en"), Message::Plain("Month")),
                (locale_tag!("es"), Message::Plain("Mes")),
            ],
        },
        Entry {
            key: MORE,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[Part::Lit("المزيد: "), Part::Arg("count")]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[Part::Arg("count"), Part::Lit(" more")]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[Part::Arg("count"), Part::Lit(" más")]),
                ),
            ],
        },
        Entry {
            key: MOVE_AFTER,
            messages: &[
                (locale_tag!("ar"), Message::Plain("نقل إلى ما بعد")),
                (locale_tag!("en"), Message::Plain("Move after")),
                (locale_tag!("es"), Message::Plain("Mover después")),
            ],
        },
        Entry {
            key: MOVE_BEFORE,
            messages: &[
                (locale_tag!("ar"), Message::Plain("نقل إلى ما قبل")),
                (locale_tag!("en"), Message::Plain("Move before")),
                (locale_tag!("es"), Message::Plain("Mover antes")),
            ],
        },
        Entry {
            key: NAME,
            messages: &[
                (locale_tag!("ar"), Message::Plain("الاسم")),
                (locale_tag!("en"), Message::Plain("Name")),
                (locale_tag!("es"), Message::Plain("Nombre")),
            ],
        },
        Entry {
            key: NEXT,
            messages: &[
                (locale_tag!("ar"), Message::Plain("التالي")),
                (locale_tag!("en"), Message::Plain("Next")),
                (locale_tag!("es"), Message::Plain("Siguiente")),
            ],
        },
        Entry {
            key: NEXT_MONTH,
            messages: &[
                (locale_tag!("ar"), Message::Plain("الشهر التالي")),
                (locale_tag!("en"), Message::Plain("Next month")),
                (locale_tag!("es"), Message::Plain("Mes siguiente")),
            ],
        },
        Entry {
            key: NEXT_YEAR,
            messages: &[
                (locale_tag!("ar"), Message::Plain("السنة التالية")),
                (locale_tag!("en"), Message::Plain("Next year")),
                (locale_tag!("es"), Message::Plain("Año siguiente")),
            ],
        },
        Entry {
            key: NEXT_YEARS,
            messages: &[
                (locale_tag!("ar"), Message::Plain("السنوات التالية")),
                (locale_tag!("en"), Message::Plain("Later years")),
                (locale_tag!("es"), Message::Plain("Años siguientes")),
            ],
        },
        Entry {
            key: NO_FILE_CHOSEN,
            messages: &[
                (locale_tag!("ar"), Message::Plain("لم يتم اختيار ملف")),
                (locale_tag!("en"), Message::Plain("No file chosen")),
                (locale_tag!("es"), Message::Plain("Ningún archivo elegido")),
            ],
        },
        Entry {
            key: NO_LONGER_GROUPED_BY,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[Part::Lit("لم يعد مُجمَّعًا حسب "), Part::Arg("label")]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[Part::Lit("No longer grouped by "), Part::Arg("label")]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[Part::Lit("Ya no se agrupa por "), Part::Arg("label")]),
                ),
            ],
        },
        Entry {
            key: NO_RESULTS,
            messages: &[
                (locale_tag!("ar"), Message::Plain("لا توجد نتائج")),
                (locale_tag!("en"), Message::Plain("No results")),
                (locale_tag!("es"), Message::Plain("Sin resultados")),
            ],
        },
        Entry {
            key: NO_SHORTCUT,
            messages: &[
                (locale_tag!("ar"), Message::Plain("بلا اختصار")),
                (locale_tag!("en"), Message::Plain("No shortcut")),
                (locale_tag!("es"), Message::Plain("Sin atajo")),
            ],
        },
        Entry {
            key: NO_SUCH_DATE,
            messages: &[
                (locale_tag!("ar"), Message::Plain("هذا التاريخ غير موجود.")),
                (
                    locale_tag!("en"),
                    Message::Plain("That date does not exist."),
                ),
                (locale_tag!("es"), Message::Plain("Esa fecha no existe.")),
            ],
        },
        Entry {
            key: NO_SUCH_SHORTCUT,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Plain("لا يمكن أن يكون هذا المفتاح اختصارًا."),
                ),
                (
                    locale_tag!("en"),
                    Message::Plain("That key cannot be a shortcut."),
                ),
                (
                    locale_tag!("es"),
                    Message::Plain("Esa tecla no puede ser un atajo."),
                ),
            ],
        },
        Entry {
            key: NO_SUCH_TIME,
            messages: &[
                (locale_tag!("ar"), Message::Plain("هذا الوقت غير موجود.")),
                (
                    locale_tag!("en"),
                    Message::Plain("That time does not exist."),
                ),
                (locale_tag!("es"), Message::Plain("Esa hora no existe.")),
            ],
        },
        Entry {
            key: NO_VALUE,
            messages: &[
                (locale_tag!("ar"), Message::Plain("بلا قيمة")),
                (locale_tag!("en"), Message::Plain("No value")),
                (locale_tag!("es"), Message::Plain("Sin valor")),
            ],
        },
        Entry {
            key: NOT_SORTED,
            messages: &[
                (locale_tag!("ar"), Message::Plain("غير مرتب")),
                (locale_tag!("en"), Message::Plain("Not sorted")),
                (locale_tag!("es"), Message::Plain("Sin ordenar")),
            ],
        },
        Entry {
            key: NOTHING_TO_SHOW,
            messages: &[
                (locale_tag!("ar"), Message::Plain("لا يوجد شيء لعرضه")),
                (locale_tag!("en"), Message::Plain("Nothing to show")),
                (locale_tag!("es"), Message::Plain("No hay nada que mostrar")),
            ],
        },
        Entry {
            key: NOTICE,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[Part::Arg("tone"), Part::Lit(": "), Part::Arg("message")]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[Part::Arg("tone"), Part::Lit(": "), Part::Arg("message")]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[Part::Arg("tone"), Part::Lit(": "), Part::Arg("message")]),
                ),
            ],
        },
        Entry {
            key: NOTIFICATIONS,
            messages: &[
                (locale_tag!("ar"), Message::Plain("الإشعارات")),
                (locale_tag!("en"), Message::Plain("Notifications")),
                (locale_tag!("es"), Message::Plain("Notificaciones")),
            ],
        },
        Entry {
            key: ONE_COLUMN,
            messages: &[
                (locale_tag!("ar"), Message::Plain("عمود واحد")),
                (locale_tag!("en"), Message::Plain("1 column")),
                (locale_tag!("es"), Message::Plain("1 columna")),
            ],
        },
        Entry {
            key: ONE_OF,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[
                        Part::Arg("position"),
                        Part::Lit(" من "),
                        Part::Arg("count"),
                    ]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[
                        Part::Arg("position"),
                        Part::Lit(" of "),
                        Part::Arg("count"),
                    ]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[
                        Part::Arg("position"),
                        Part::Lit(" de "),
                        Part::Arg("count"),
                    ]),
                ),
            ],
        },
        Entry {
            key: ONE_ROW,
            messages: &[
                (locale_tag!("ar"), Message::Plain("صف واحد")),
                (locale_tag!("en"), Message::Plain("1 row")),
                (locale_tag!("es"), Message::Plain("1 fila")),
            ],
        },
        Entry {
            key: OPACITY,
            messages: &[
                (locale_tag!("ar"), Message::Plain("العتامة")),
                (locale_tag!("en"), Message::Plain("Opacity")),
                (locale_tag!("es"), Message::Plain("Opacidad")),
            ],
        },
        Entry {
            key: PAGE,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[Part::Lit("الصفحة "), Part::Arg("page")]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[Part::Lit("Page "), Part::Arg("page")]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[Part::Lit("Página "), Part::Arg("page")]),
                ),
            ],
        },
        Entry {
            key: PAGINATION,
            messages: &[
                (locale_tag!("ar"), Message::Plain("ترقيم الصفحات")),
                (locale_tag!("en"), Message::Plain("Pagination")),
                (locale_tag!("es"), Message::Plain("Paginación")),
            ],
        },
        Entry {
            key: PAUSE,
            messages: &[
                (locale_tag!("ar"), Message::Plain("إيقاف مؤقت")),
                (locale_tag!("en"), Message::Plain("Pause")),
                (locale_tag!("es"), Message::Plain("Pausar")),
            ],
        },
        Entry {
            key: PERIOD,
            messages: &[
                (locale_tag!("ar"), Message::Plain("ص/م")),
                (locale_tag!("en"), Message::Plain("AM/PM")),
                (locale_tag!("es"), Message::Plain("a. m./p. m.")),
            ],
        },
        Entry {
            key: PIN_TO_END,
            messages: &[
                (locale_tag!("ar"), Message::Plain("تثبيت في النهاية")),
                (locale_tag!("en"), Message::Plain("Pin to end")),
                (locale_tag!("es"), Message::Plain("Fijar al final")),
            ],
        },
        Entry {
            key: PIN_TO_START,
            messages: &[
                (locale_tag!("ar"), Message::Plain("تثبيت في البداية")),
                (locale_tag!("en"), Message::Plain("Pin to start")),
                (locale_tag!("es"), Message::Plain("Fijar al inicio")),
            ],
        },
        Entry {
            key: PLAY,
            messages: &[
                (locale_tag!("ar"), Message::Plain("تشغيل")),
                (locale_tag!("en"), Message::Plain("Play")),
                (locale_tag!("es"), Message::Plain("Reproducir")),
            ],
        },
        Entry {
            key: POSITION_OF,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[
                        Part::Lit("الموضع "),
                        Part::Arg("position"),
                        Part::Lit(" من "),
                        Part::Arg("count"),
                    ]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[
                        Part::Lit("Position "),
                        Part::Arg("position"),
                        Part::Lit(" of "),
                        Part::Arg("count"),
                    ]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[
                        Part::Lit("Posición "),
                        Part::Arg("position"),
                        Part::Lit(" de "),
                        Part::Arg("count"),
                    ]),
                ),
            ],
        },
        Entry {
            key: PRESETS,
            messages: &[
                (locale_tag!("ar"), Message::Plain("اختيارات سريعة")),
                (locale_tag!("en"), Message::Plain("Presets")),
                (locale_tag!("es"), Message::Plain("Atajos")),
            ],
        },
        Entry {
            key: PRESS_A_SHORTCUT,
            messages: &[
                (locale_tag!("ar"), Message::Plain("اضغط اختصارًا.")),
                (locale_tag!("en"), Message::Plain("Press a shortcut.")),
                (locale_tag!("es"), Message::Plain("Pulsa un atajo.")),
            ],
        },
        Entry {
            key: PRESS_SHORTCUT,
            messages: &[
                (locale_tag!("ar"), Message::Plain("اضغط الاختصار")),
                (locale_tag!("en"), Message::Plain("Press the shortcut")),
                (locale_tag!("es"), Message::Plain("Pulsa el atajo")),
            ],
        },
        Entry {
            key: PREVIOUS,
            messages: &[
                (locale_tag!("ar"), Message::Plain("السابق")),
                (locale_tag!("en"), Message::Plain("Previous")),
                (locale_tag!("es"), Message::Plain("Anterior")),
            ],
        },
        Entry {
            key: PREVIOUS_MONTH,
            messages: &[
                (locale_tag!("ar"), Message::Plain("الشهر السابق")),
                (locale_tag!("en"), Message::Plain("Previous month")),
                (locale_tag!("es"), Message::Plain("Mes anterior")),
            ],
        },
        Entry {
            key: PREVIOUS_YEAR,
            messages: &[
                (locale_tag!("ar"), Message::Plain("السنة السابقة")),
                (locale_tag!("en"), Message::Plain("Previous year")),
                (locale_tag!("es"), Message::Plain("Año anterior")),
            ],
        },
        Entry {
            key: PREVIOUS_YEARS,
            messages: &[
                (locale_tag!("ar"), Message::Plain("السنوات السابقة")),
                (locale_tag!("en"), Message::Plain("Earlier years")),
                (locale_tag!("es"), Message::Plain("Años anteriores")),
            ],
        },
        Entry {
            key: PROCESSING,
            messages: &[
                (locale_tag!("ar"), Message::Plain("جارٍ المعالجة…")),
                (locale_tag!("en"), Message::Plain("Processing…")),
                (locale_tag!("es"), Message::Plain("Procesando…")),
            ],
        },
        Entry {
            key: REACTIONS,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[Part::Lit("التفاعلات: "), Part::Arg("names")]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[Part::Lit("Reactions: "), Part::Arg("names")]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[Part::Lit("Reacciones: "), Part::Arg("names")]),
                ),
            ],
        },
        Entry {
            key: REACTIONS_AND_MORE,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[
                        Part::Lit("التفاعلات: "),
                        Part::Arg("names"),
                        Part::Lit("، والمزيد: "),
                        Part::Arg("count"),
                    ]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[
                        Part::Lit("Reactions: "),
                        Part::Arg("names"),
                        Part::Lit(" and "),
                        Part::Arg("count"),
                        Part::Lit(" more"),
                    ]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[
                        Part::Lit("Reacciones: "),
                        Part::Arg("names"),
                        Part::Lit(" y "),
                        Part::Arg("count"),
                        Part::Lit(" más"),
                    ]),
                ),
            ],
        },
        Entry {
            key: RED,
            messages: &[
                (locale_tag!("ar"), Message::Plain("أحمر")),
                (locale_tag!("en"), Message::Plain("Red")),
                (locale_tag!("es"), Message::Plain("Rojo")),
            ],
        },
        Entry {
            key: REMOVE,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[Part::Lit("إزالة "), Part::Arg("label")]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[Part::Lit("Remove "), Part::Arg("label")]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[Part::Lit("Quitar "), Part::Arg("label")]),
                ),
            ],
        },
        Entry {
            key: REMOVE_FILE,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[Part::Lit("إزالة "), Part::Arg("name")]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[Part::Lit("Remove "), Part::Arg("name")]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[Part::Lit("Quitar "), Part::Arg("name")]),
                ),
            ],
        },
        Entry {
            key: REMOVED,
            messages: &[
                (locale_tag!("ar"), Message::Plain("محذوف")),
                (locale_tag!("en"), Message::Plain("Removed")),
                (locale_tag!("es"), Message::Plain("Eliminado")),
            ],
        },
        Entry {
            key: REQUIRED,
            messages: &[
                (locale_tag!("ar"), Message::Plain("مطلوب.")),
                (locale_tag!("en"), Message::Plain("Required.")),
                (locale_tag!("es"), Message::Plain("Obligatorio.")),
            ],
        },
        Entry {
            key: RESET,
            messages: &[
                (locale_tag!("ar"), Message::Plain("إعادة تعيين")),
                (locale_tag!("en"), Message::Plain("Reset")),
                (locale_tag!("es"), Message::Plain("Restablecer")),
            ],
        },
        Entry {
            key: RESIZE,
            messages: &[
                (locale_tag!("ar"), Message::Plain("تغيير الحجم")),
                (locale_tag!("en"), Message::Plain("Resize")),
                (locale_tag!("es"), Message::Plain("Redimensionar")),
            ],
        },
        Entry {
            key: RESIZE_COLUMN,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[Part::Lit("تغيير عرض العمود "), Part::Arg("label")]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[
                        Part::Lit("Resize "),
                        Part::Arg("label"),
                        Part::Lit(" column"),
                    ]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[
                        Part::Lit("Cambiar el ancho de la columna "),
                        Part::Arg("label"),
                    ]),
                ),
            ],
        },
        Entry {
            key: RESIZE_HEIGHT,
            messages: &[
                (locale_tag!("ar"), Message::Plain("تغيير الارتفاع")),
                (locale_tag!("en"), Message::Plain("Resize height")),
                (locale_tag!("es"), Message::Plain("Cambiar el alto")),
            ],
        },
        Entry {
            key: RESIZE_WIDTH,
            messages: &[
                (locale_tag!("ar"), Message::Plain("تغيير العرض")),
                (locale_tag!("en"), Message::Plain("Resize width")),
                (locale_tag!("es"), Message::Plain("Cambiar el ancho")),
            ],
        },
        Entry {
            key: RESTORE,
            messages: &[
                (locale_tag!("ar"), Message::Plain("استعادة")),
                (locale_tag!("en"), Message::Plain("Restore")),
                (locale_tag!("es"), Message::Plain("Restaurar")),
            ],
        },
        Entry {
            key: RETRY_FILE,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[Part::Lit("إعادة محاولة "), Part::Arg("name")]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[Part::Lit("Retry "), Part::Arg("name")]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[Part::Lit("Reintentar "), Part::Arg("name")]),
                ),
            ],
        },
        Entry {
            key: ROWS,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[Part::Arg("count"), Part::Lit(" من الصفوف")]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[Part::Arg("count"), Part::Lit(" rows")]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[Part::Arg("count"), Part::Lit(" filas")]),
                ),
            ],
        },
        Entry {
            key: SATURATION,
            messages: &[
                (locale_tag!("ar"), Message::Plain("التشبع")),
                (locale_tag!("en"), Message::Plain("Saturation")),
                (locale_tag!("es"), Message::Plain("Saturación")),
            ],
        },
        Entry {
            key: SATURATION_BRIGHTNESS,
            messages: &[
                (locale_tag!("ar"), Message::Plain("التشبع والسطوع")),
                (
                    locale_tag!("en"),
                    Message::Plain("Saturation and brightness"),
                ),
                (locale_tag!("es"), Message::Plain("Saturación y brillo")),
            ],
        },
        Entry {
            key: SAVE,
            messages: &[
                (locale_tag!("ar"), Message::Plain("حفظ")),
                (locale_tag!("en"), Message::Plain("Save")),
                (locale_tag!("es"), Message::Plain("Guardar")),
            ],
        },
        Entry {
            key: SEARCH,
            messages: &[
                (locale_tag!("ar"), Message::Plain("بحث")),
                (locale_tag!("en"), Message::Plain("Search")),
                (locale_tag!("es"), Message::Plain("Buscar")),
            ],
        },
        Entry {
            key: SEARCH_COMMANDS,
            messages: &[
                (locale_tag!("ar"), Message::Plain("اكتب أمرًا أو ابحث…")),
                (
                    locale_tag!("en"),
                    Message::Plain("Type a command or search…"),
                ),
                (
                    locale_tag!("es"),
                    Message::Plain("Escribe un comando o busca…"),
                ),
            ],
        },
        Entry {
            key: SEARCH_LIST,
            messages: &[
                (locale_tag!("ar"), Message::Plain("بحث…")),
                (locale_tag!("en"), Message::Plain("Search…")),
                (locale_tag!("es"), Message::Plain("Buscar…")),
            ],
        },
        Entry {
            key: SECOND,
            messages: &[
                (locale_tag!("ar"), Message::Plain("الثانية")),
                (locale_tag!("en"), Message::Plain("Second")),
                (locale_tag!("es"), Message::Plain("Segundo")),
            ],
        },
        Entry {
            key: SELECT,
            messages: &[
                (locale_tag!("ar"), Message::Plain("اختر")),
                (locale_tag!("en"), Message::Plain("Select")),
                (locale_tag!("es"), Message::Plain("Seleccionar")),
            ],
        },
        Entry {
            key: SELECT_COLUMN,
            messages: &[
                (locale_tag!("ar"), Message::Plain("تحديد العمود")),
                (locale_tag!("en"), Message::Plain("Select column")),
                (locale_tag!("es"), Message::Plain("Seleccionar columna")),
            ],
        },
        Entry {
            key: SHOW_PASSWORD,
            messages: &[
                (locale_tag!("ar"), Message::Plain("إظهار كلمة المرور")),
                (locale_tag!("en"), Message::Plain("Show password")),
                (locale_tag!("es"), Message::Plain("Mostrar contraseña")),
            ],
        },
        Entry {
            key: SHOW_PATH,
            messages: &[
                (locale_tag!("ar"), Message::Plain("إظهار المسار")),
                (locale_tag!("en"), Message::Plain("Show path")),
                (locale_tag!("es"), Message::Plain("Mostrar ruta")),
            ],
        },
        Entry {
            key: SKIP,
            messages: &[
                (locale_tag!("ar"), Message::Plain("تخطي")),
                (locale_tag!("en"), Message::Plain("Skip")),
                (locale_tag!("es"), Message::Plain("Omitir")),
            ],
        },
        Entry {
            key: SLIDE,
            messages: &[
                (locale_tag!("ar"), Message::Plain("شريحة")),
                (locale_tag!("en"), Message::Plain("slide")),
                (locale_tag!("es"), Message::Plain("diapositiva")),
            ],
        },
        Entry {
            key: SLIDE_OF,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[
                        Part::Lit("الشريحة "),
                        Part::Arg("position"),
                        Part::Lit(" من "),
                        Part::Arg("count"),
                    ]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[
                        Part::Lit("Slide "),
                        Part::Arg("position"),
                        Part::Lit(" of "),
                        Part::Arg("count"),
                    ]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[
                        Part::Lit("Diapositiva "),
                        Part::Arg("position"),
                        Part::Lit(" de "),
                        Part::Arg("count"),
                    ]),
                ),
            ],
        },
        Entry {
            key: SLIDES_OF,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[
                        Part::Lit("الشرائح "),
                        Part::Arg("first"),
                        Part::Lit(" إلى "),
                        Part::Arg("last"),
                        Part::Lit(" من "),
                        Part::Arg("count"),
                    ]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[
                        Part::Lit("Slides "),
                        Part::Arg("first"),
                        Part::Lit(" to "),
                        Part::Arg("last"),
                        Part::Lit(" of "),
                        Part::Arg("count"),
                    ]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[
                        Part::Lit("Diapositivas "),
                        Part::Arg("first"),
                        Part::Lit(" a "),
                        Part::Arg("last"),
                        Part::Lit(" de "),
                        Part::Arg("count"),
                    ]),
                ),
            ],
        },
        Entry {
            key: SORT,
            messages: &[
                (locale_tag!("ar"), Message::Plain("ترتيب")),
                (locale_tag!("en"), Message::Plain("Sort")),
                (locale_tag!("es"), Message::Plain("Ordenar")),
            ],
        },
        Entry {
            key: SORT_ASCENDING,
            messages: &[
                (locale_tag!("ar"), Message::Plain("ترتيب تصاعدي")),
                (locale_tag!("en"), Message::Plain("Sort ascending")),
                (locale_tag!("es"), Message::Plain("Orden ascendente")),
            ],
        },
        Entry {
            key: SORT_BY,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[Part::Lit("ترتيب: "), Part::Arg("label")]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[Part::Lit("Sort: "), Part::Arg("label")]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[Part::Lit("Ordenar: "), Part::Arg("label")]),
                ),
            ],
        },
        Entry {
            key: SORT_DESCENDING,
            messages: &[
                (locale_tag!("ar"), Message::Plain("ترتيب تنازلي")),
                (locale_tag!("en"), Message::Plain("Sort descending")),
                (locale_tag!("es"), Message::Plain("Orden descendente")),
            ],
        },
        Entry {
            key: SORT_PLACE_ASCENDING,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[
                        Part::Lit("مرتب تصاعديًا، "),
                        Part::Arg("place"),
                        Part::Lit(" من "),
                        Part::Arg("count"),
                    ]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[
                        Part::Lit("Sorted ascending, "),
                        Part::Arg("place"),
                        Part::Lit(" of "),
                        Part::Arg("count"),
                    ]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[
                        Part::Lit("Orden ascendente, "),
                        Part::Arg("place"),
                        Part::Lit(" de "),
                        Part::Arg("count"),
                    ]),
                ),
            ],
        },
        Entry {
            key: SORT_PLACE_DESCENDING,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[
                        Part::Lit("مرتب تنازليًا، "),
                        Part::Arg("place"),
                        Part::Lit(" من "),
                        Part::Arg("count"),
                    ]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[
                        Part::Lit("Sorted descending, "),
                        Part::Arg("place"),
                        Part::Lit(" of "),
                        Part::Arg("count"),
                    ]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[
                        Part::Lit("Orden descendente, "),
                        Part::Arg("place"),
                        Part::Lit(" de "),
                        Part::Arg("count"),
                    ]),
                ),
            ],
        },
        Entry {
            key: SORTED_ASCENDING,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[Part::Arg("label"), Part::Lit("، تصاعديًا")]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[Part::Arg("label"), Part::Lit(", ascending")]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[Part::Arg("label"), Part::Lit(", ascendente")]),
                ),
            ],
        },
        Entry {
            key: SORTED_BY,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[Part::Lit("مرتب حسب "), Part::Arg("columns")]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[Part::Lit("Sorted by "), Part::Arg("columns")]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[Part::Lit("Ordenado por "), Part::Arg("columns")]),
                ),
            ],
        },
        Entry {
            key: SORTED_DESCENDING,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[Part::Arg("label"), Part::Lit("، تنازليًا")]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[Part::Arg("label"), Part::Lit(", descending")]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[Part::Arg("label"), Part::Lit(", descendente")]),
                ),
            ],
        },
        Entry {
            key: SORTED_THEN,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[Part::Arg("columns"), Part::Lit("، ثم "), Part::Arg("next")]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[
                        Part::Arg("columns"),
                        Part::Lit(", then "),
                        Part::Arg("next"),
                    ]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[
                        Part::Arg("columns"),
                        Part::Lit(", luego "),
                        Part::Arg("next"),
                    ]),
                ),
            ],
        },
        Entry {
            key: START_DATE,
            messages: &[
                (locale_tag!("ar"), Message::Plain("تاريخ البدء")),
                (locale_tag!("en"), Message::Plain("Start date")),
                (locale_tag!("es"), Message::Plain("Fecha de inicio")),
            ],
        },
        Entry {
            key: STEP_OF,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[
                        Part::Lit("الخطوة "),
                        Part::Arg("position"),
                        Part::Lit(" من "),
                        Part::Arg("count"),
                    ]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[
                        Part::Lit("Step "),
                        Part::Arg("position"),
                        Part::Lit(" of "),
                        Part::Arg("count"),
                    ]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[
                        Part::Lit("Paso "),
                        Part::Arg("position"),
                        Part::Lit(" de "),
                        Part::Arg("count"),
                    ]),
                ),
            ],
        },
        Entry {
            key: STOP_GROUPING,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Plain("إيقاف التجميع حسب هذا العمود"),
                ),
                (
                    locale_tag!("en"),
                    Message::Plain("Stop grouping by this column"),
                ),
                (
                    locale_tag!("es"),
                    Message::Plain("Dejar de agrupar por esta columna"),
                ),
            ],
        },
        Entry {
            key: STOP_SORTING,
            messages: &[
                (locale_tag!("ar"), Message::Plain("إيقاف الترتيب")),
                (locale_tag!("en"), Message::Plain("Stop sorting")),
                (locale_tag!("es"), Message::Plain("Dejar de ordenar")),
            ],
        },
        Entry {
            key: SUBMIT,
            messages: &[
                (locale_tag!("ar"), Message::Plain("إرسال")),
                (locale_tag!("en"), Message::Plain("Submit")),
                (locale_tag!("es"), Message::Plain("Enviar")),
            ],
        },
        Entry {
            key: SUCCESS,
            messages: &[
                (locale_tag!("ar"), Message::Plain("نجاح")),
                (locale_tag!("en"), Message::Plain("Success")),
                (locale_tag!("es"), Message::Plain("Éxito")),
            ],
        },
        Entry {
            key: SWATCHES,
            messages: &[
                (locale_tag!("ar"), Message::Plain("عينات الألوان")),
                (locale_tag!("en"), Message::Plain("Swatches")),
                (locale_tag!("es"), Message::Plain("Muestras")),
            ],
        },
        Entry {
            key: THEN,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[Part::Arg("first"), Part::Lit("، ثم "), Part::Arg("next")]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[Part::Arg("first"), Part::Lit(", then "), Part::Arg("next")]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[
                        Part::Arg("first"),
                        Part::Lit(", luego "),
                        Part::Arg("next"),
                    ]),
                ),
            ],
        },
        Entry {
            key: THUMB_OF,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[
                        Part::Arg("label"),
                        Part::Lit("، "),
                        Part::Arg("position"),
                        Part::Lit(" من "),
                        Part::Arg("count"),
                    ]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[
                        Part::Arg("label"),
                        Part::Lit(", "),
                        Part::Arg("position"),
                        Part::Lit(" of "),
                        Part::Arg("count"),
                    ]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[
                        Part::Arg("label"),
                        Part::Lit(", "),
                        Part::Arg("position"),
                        Part::Lit(" de "),
                        Part::Arg("count"),
                    ]),
                ),
            ],
        },
        Entry {
            key: TIME_FROM,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[
                        Part::Lit("أدخل وقتًا لا يسبق "),
                        Part::Arg("min"),
                        Part::Lit("."),
                    ]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[
                        Part::Lit("Enter a time no earlier than "),
                        Part::Arg("min"),
                        Part::Lit("."),
                    ]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[
                        Part::Lit("La primera hora permitida es "),
                        Part::Arg("min"),
                        Part::Lit("."),
                    ]),
                ),
            ],
        },
        Entry {
            key: TIME_UNTIL,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[
                        Part::Lit("أدخل وقتًا لا يتجاوز "),
                        Part::Arg("max"),
                        Part::Lit("."),
                    ]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[
                        Part::Lit("Enter a time no later than "),
                        Part::Arg("max"),
                        Part::Lit("."),
                    ]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[
                        Part::Lit("La última hora permitida es "),
                        Part::Arg("max"),
                        Part::Lit("."),
                    ]),
                ),
            ],
        },
        Entry {
            key: TIME_WITHIN,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[
                        Part::Lit("أدخل وقتًا من "),
                        Part::Arg("min"),
                        Part::Lit(" إلى "),
                        Part::Arg("max"),
                        Part::Lit("."),
                    ]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[
                        Part::Lit("Enter a time from "),
                        Part::Arg("min"),
                        Part::Lit(" to "),
                        Part::Arg("max"),
                        Part::Lit("."),
                    ]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[
                        Part::Lit("La hora debe estar entre "),
                        Part::Arg("min"),
                        Part::Lit(" y "),
                        Part::Arg("max"),
                        Part::Lit("."),
                    ]),
                ),
            ],
        },
        Entry {
            key: TITLED_MESSAGE,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[Part::Arg("title"), Part::Lit(". "), Part::Arg("message")]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[Part::Arg("title"), Part::Lit(". "), Part::Arg("message")]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[Part::Arg("title"), Part::Lit(". "), Part::Arg("message")]),
                ),
            ],
        },
        Entry {
            key: TITLED_NOTICE,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[
                        Part::Arg("tone"),
                        Part::Lit(": "),
                        Part::Arg("title"),
                        Part::Lit(". "),
                        Part::Arg("message"),
                    ]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[
                        Part::Arg("tone"),
                        Part::Lit(": "),
                        Part::Arg("title"),
                        Part::Lit(". "),
                        Part::Arg("message"),
                    ]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[
                        Part::Arg("tone"),
                        Part::Lit(": "),
                        Part::Arg("title"),
                        Part::Lit(". "),
                        Part::Arg("message"),
                    ]),
                ),
            ],
        },
        Entry {
            key: TOGGLE_SIDEBAR,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Plain("إظهار الشريط الجانبي أو إخفاؤه"),
                ),
                (locale_tag!("en"), Message::Plain("Toggle sidebar")),
                (
                    locale_tag!("es"),
                    Message::Plain("Mostrar u ocultar la barra lateral"),
                ),
            ],
        },
        Entry {
            key: TOO_LONG,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[
                        Part::Lit("استخدم "),
                        Part::Arg("max"),
                        Part::Lit(" حرفًا على الأكثر."),
                    ]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[
                        Part::Lit("Use at most "),
                        Part::Arg("max"),
                        Part::Lit(" characters."),
                    ]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[
                        Part::Lit("Usa como máximo "),
                        Part::Arg("max"),
                        Part::Lit(" caracteres."),
                    ]),
                ),
            ],
        },
        Entry {
            key: TOTAL,
            messages: &[
                (locale_tag!("ar"), Message::Plain("الإجمالي")),
                (locale_tag!("en"), Message::Plain("Total")),
                (locale_tag!("es"), Message::Plain("Total")),
            ],
        },
        Entry {
            key: UNPIN,
            messages: &[
                (locale_tag!("ar"), Message::Plain("إلغاء التثبيت")),
                (locale_tag!("en"), Message::Plain("Unpin")),
                (locale_tag!("es"), Message::Plain("Dejar de fijar")),
            ],
        },
        Entry {
            key: UNSAVED_CHANGES,
            messages: &[
                (locale_tag!("ar"), Message::Plain("لديك تغييرات غير محفوظة")),
                (
                    locale_tag!("en"),
                    Message::Plain("You have unsaved changes"),
                ),
                (
                    locale_tag!("es"),
                    Message::Plain("Tienes cambios sin guardar"),
                ),
            ],
        },
        Entry {
            key: UPLOAD_FAILED,
            messages: &[
                (locale_tag!("ar"), Message::Plain("تعذّر الرفع")),
                (locale_tag!("en"), Message::Plain("Upload failed")),
                (locale_tag!("es"), Message::Plain("No se pudo subir")),
            ],
        },
        Entry {
            key: UPLOADING,
            messages: &[
                (locale_tag!("ar"), Message::Plain("جارٍ الرفع…")),
                (locale_tag!("en"), Message::Plain("Uploading…")),
                (locale_tag!("es"), Message::Plain("Subiendo…")),
            ],
        },
        Entry {
            key: UPLOADING_FILE,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[Part::Lit("جارٍ رفع "), Part::Arg("name")]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[Part::Lit("Uploading "), Part::Arg("name")]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[Part::Lit("Subiendo "), Part::Arg("name")]),
                ),
            ],
        },
        Entry {
            key: WARNING,
            messages: &[
                (locale_tag!("ar"), Message::Plain("تحذير")),
                (locale_tag!("en"), Message::Plain("Warning")),
                (locale_tag!("es"), Message::Plain("Advertencia")),
            ],
        },
        Entry {
            key: WEEK,
            messages: &[
                (locale_tag!("ar"), Message::Plain("الأسبوع")),
                (locale_tag!("en"), Message::Plain("Week")),
                (locale_tag!("es"), Message::Plain("Semana")),
            ],
        },
        Entry {
            key: WINDOW,
            messages: &[
                (locale_tag!("ar"), Message::Plain("النافذة")),
                (locale_tag!("en"), Message::Plain("Window")),
                (locale_tag!("es"), Message::Plain("Ventana")),
            ],
        },
        Entry {
            key: WITH_INDICATOR,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[Part::Arg("name"), Part::Lit("، "), Part::Arg("indicator")]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[Part::Arg("name"), Part::Lit(", "), Part::Arg("indicator")]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[Part::Arg("name"), Part::Lit(", "), Part::Arg("indicator")]),
                ),
            ],
        },
        Entry {
            key: YEAR,
            messages: &[
                (locale_tag!("ar"), Message::Plain("السنة")),
                (locale_tag!("en"), Message::Plain("Year")),
                (locale_tag!("es"), Message::Plain("Año")),
            ],
        },
    ],
};

/// Resolves `key` for the active locale, preferring the application's `telar_components.<key>` message over the one shipped here. Call it inside a reactive closure so a locale switch re-renders.
pub(crate) fn text(key: &str) -> String {
    translate_with_override(NAMESPACE, &CATALOG, key, &[])
}

/// [`text`] for a message with named placeholders, filled from `args`.
pub(crate) fn text_with(key: &str, args: &[(&str, &str)]) -> String {
    translate_with_override(NAMESPACE, &CATALOG, key, args)
}

#[cfg(test)]
#[path = "strings.catalog.test.rs"]
mod tests;
