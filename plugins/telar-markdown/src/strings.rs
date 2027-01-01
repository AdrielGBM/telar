//! The text the plugin draws itself, in the locales it ships, and the one way a part of a document asks for it.

use telar::i18n::{
    Catalog, Entry, Message, Part, PluralCategory, locale_tag, translate_with_override,
};

const NAMESPACE: &str = "telar_markdown";

pub(crate) const BACK_TO_TEXT: &str = "back_to_text";
pub(crate) const CAUTION: &str = "caution";
pub(crate) const CODE: &str = "code";
pub(crate) const CODE_IN: &str = "code_in";
pub(crate) const CODE_SIZE: &str = "code_size";
pub(crate) const COLUMNS: &str = "columns";
pub(crate) const EXTERNAL_LINK: &str = "external_link";
pub(crate) const FOOTNOTE: &str = "footnote";
pub(crate) const FOOTNOTES: &str = "footnotes";
pub(crate) const IMPORTANT: &str = "important";
pub(crate) const LINES: &str = "lines";
pub(crate) const NOTE: &str = "note";
pub(crate) const PICTURE: &str = "picture";
pub(crate) const QUOTE: &str = "quote";
pub(crate) const ROWS: &str = "rows";
pub(crate) const TABLE: &str = "table";
pub(crate) const TABLE_SIZE: &str = "table_size";
pub(crate) const TASK: &str = "task";
pub(crate) const TIP: &str = "tip";
pub(crate) const WARNING: &str = "warning";

static CATALOG: Catalog = Catalog {
    locales: &[locale_tag!("ar"), locale_tag!("en"), locale_tag!("es")],
    default_locale: locale_tag!("en"),
    entries: &[
        Entry {
            key: BACK_TO_TEXT,
            messages: &[
                (locale_tag!("ar"), Message::Plain("العودة إلى النص")),
                (locale_tag!("en"), Message::Plain("Back to the text")),
                (locale_tag!("es"), Message::Plain("Volver al texto")),
            ],
        },
        Entry {
            key: CAUTION,
            messages: &[
                (locale_tag!("ar"), Message::Plain("انتباه")),
                (locale_tag!("en"), Message::Plain("Caution")),
                (locale_tag!("es"), Message::Plain("Precaución")),
            ],
        },
        Entry {
            key: CODE,
            messages: &[
                (locale_tag!("ar"), Message::Plain("شيفرة")),
                (locale_tag!("en"), Message::Plain("Code")),
                (locale_tag!("es"), Message::Plain("Código")),
            ],
        },
        Entry {
            key: CODE_IN,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[Part::Lit("شيفرة "), Part::Arg("language")]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[Part::Arg("language"), Part::Lit(" code")]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[Part::Lit("Código "), Part::Arg("language")]),
                ),
            ],
        },
        Entry {
            key: CODE_SIZE,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[Part::Arg("name"), Part::Lit("، "), Part::Arg("lines")]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[Part::Arg("name"), Part::Lit(", "), Part::Arg("lines")]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[Part::Arg("name"), Part::Lit(", "), Part::Arg("lines")]),
                ),
            ],
        },
        Entry {
            key: COLUMNS,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Plural(&[
                        (
                            PluralCategory::Zero,
                            Message::Format(&[Part::Arg("count"), Part::Lit(" عمود")]),
                        ),
                        (PluralCategory::One, Message::Plain("عمود واحد")),
                        (PluralCategory::Two, Message::Plain("عمودان")),
                        (
                            PluralCategory::Few,
                            Message::Format(&[Part::Arg("count"), Part::Lit(" أعمدة")]),
                        ),
                        (
                            PluralCategory::Many,
                            Message::Format(&[Part::Arg("count"), Part::Lit(" عمودًا")]),
                        ),
                        (
                            PluralCategory::Other,
                            Message::Format(&[Part::Arg("count"), Part::Lit(" عمود")]),
                        ),
                    ]),
                ),
                (
                    locale_tag!("en"),
                    Message::Plural(&[
                        (PluralCategory::One, Message::Plain("1 column")),
                        (
                            PluralCategory::Other,
                            Message::Format(&[Part::Arg("count"), Part::Lit(" columns")]),
                        ),
                    ]),
                ),
                (
                    locale_tag!("es"),
                    Message::Plural(&[
                        (PluralCategory::One, Message::Plain("1 columna")),
                        (
                            PluralCategory::Other,
                            Message::Format(&[Part::Arg("count"), Part::Lit(" columnas")]),
                        ),
                    ]),
                ),
            ],
        },
        Entry {
            key: EXTERNAL_LINK,
            messages: &[
                (locale_tag!("ar"), Message::Plain("(رابط خارجي)")),
                (locale_tag!("en"), Message::Plain("(external link)")),
                (locale_tag!("es"), Message::Plain("(enlace externo)")),
            ],
        },
        Entry {
            key: FOOTNOTE,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[Part::Lit("الحاشية "), Part::Arg("number")]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[Part::Lit("Footnote "), Part::Arg("number")]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[Part::Lit("Nota "), Part::Arg("number")]),
                ),
            ],
        },
        Entry {
            key: FOOTNOTES,
            messages: &[
                (locale_tag!("ar"), Message::Plain("الحواشي")),
                (locale_tag!("en"), Message::Plain("Footnotes")),
                (locale_tag!("es"), Message::Plain("Notas")),
            ],
        },
        Entry {
            key: IMPORTANT,
            messages: &[
                (locale_tag!("ar"), Message::Plain("مهم")),
                (locale_tag!("en"), Message::Plain("Important")),
                (locale_tag!("es"), Message::Plain("Importante")),
            ],
        },
        Entry {
            key: LINES,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Plural(&[
                        (
                            PluralCategory::Zero,
                            Message::Format(&[Part::Arg("count"), Part::Lit(" سطر")]),
                        ),
                        (PluralCategory::One, Message::Plain("سطر واحد")),
                        (PluralCategory::Two, Message::Plain("سطران")),
                        (
                            PluralCategory::Few,
                            Message::Format(&[Part::Arg("count"), Part::Lit(" أسطر")]),
                        ),
                        (
                            PluralCategory::Many,
                            Message::Format(&[Part::Arg("count"), Part::Lit(" سطرًا")]),
                        ),
                        (
                            PluralCategory::Other,
                            Message::Format(&[Part::Arg("count"), Part::Lit(" سطر")]),
                        ),
                    ]),
                ),
                (
                    locale_tag!("en"),
                    Message::Plural(&[
                        (PluralCategory::One, Message::Plain("1 line")),
                        (
                            PluralCategory::Other,
                            Message::Format(&[Part::Arg("count"), Part::Lit(" lines")]),
                        ),
                    ]),
                ),
                (
                    locale_tag!("es"),
                    Message::Plural(&[
                        (PluralCategory::One, Message::Plain("1 línea")),
                        (
                            PluralCategory::Other,
                            Message::Format(&[Part::Arg("count"), Part::Lit(" líneas")]),
                        ),
                    ]),
                ),
            ],
        },
        Entry {
            key: NOTE,
            messages: &[
                (locale_tag!("ar"), Message::Plain("ملاحظة")),
                (locale_tag!("en"), Message::Plain("Note")),
                (locale_tag!("es"), Message::Plain("Nota")),
            ],
        },
        Entry {
            key: PICTURE,
            messages: &[
                (locale_tag!("ar"), Message::Plain("صورة")),
                (locale_tag!("en"), Message::Plain("Picture")),
                (locale_tag!("es"), Message::Plain("Imagen")),
            ],
        },
        Entry {
            key: QUOTE,
            messages: &[
                (locale_tag!("ar"), Message::Plain("اقتباس")),
                (locale_tag!("en"), Message::Plain("Quote")),
                (locale_tag!("es"), Message::Plain("Cita")),
            ],
        },
        Entry {
            key: ROWS,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Plural(&[
                        (
                            PluralCategory::Zero,
                            Message::Format(&[Part::Arg("count"), Part::Lit(" صف")]),
                        ),
                        (PluralCategory::One, Message::Plain("صف واحد")),
                        (PluralCategory::Two, Message::Plain("صفان")),
                        (
                            PluralCategory::Few,
                            Message::Format(&[Part::Arg("count"), Part::Lit(" صفوف")]),
                        ),
                        (
                            PluralCategory::Many,
                            Message::Format(&[Part::Arg("count"), Part::Lit(" صفًا")]),
                        ),
                        (
                            PluralCategory::Other,
                            Message::Format(&[Part::Arg("count"), Part::Lit(" صف")]),
                        ),
                    ]),
                ),
                (
                    locale_tag!("en"),
                    Message::Plural(&[
                        (PluralCategory::One, Message::Plain("1 row")),
                        (
                            PluralCategory::Other,
                            Message::Format(&[Part::Arg("count"), Part::Lit(" rows")]),
                        ),
                    ]),
                ),
                (
                    locale_tag!("es"),
                    Message::Plural(&[
                        (PluralCategory::One, Message::Plain("1 fila")),
                        (
                            PluralCategory::Other,
                            Message::Format(&[Part::Arg("count"), Part::Lit(" filas")]),
                        ),
                    ]),
                ),
            ],
        },
        Entry {
            key: TABLE,
            messages: &[
                (locale_tag!("ar"), Message::Plain("جدول")),
                (locale_tag!("en"), Message::Plain("Table")),
                (locale_tag!("es"), Message::Plain("Tabla")),
            ],
        },
        Entry {
            key: TABLE_SIZE,
            messages: &[
                (
                    locale_tag!("ar"),
                    Message::Format(&[
                        Part::Lit("جدول، "),
                        Part::Arg("columns"),
                        Part::Lit("، "),
                        Part::Arg("rows"),
                    ]),
                ),
                (
                    locale_tag!("en"),
                    Message::Format(&[
                        Part::Lit("Table, "),
                        Part::Arg("columns"),
                        Part::Lit(", "),
                        Part::Arg("rows"),
                    ]),
                ),
                (
                    locale_tag!("es"),
                    Message::Format(&[
                        Part::Lit("Tabla, "),
                        Part::Arg("columns"),
                        Part::Lit(", "),
                        Part::Arg("rows"),
                    ]),
                ),
            ],
        },
        Entry {
            key: TASK,
            messages: &[
                (locale_tag!("ar"), Message::Plain("مهمة")),
                (locale_tag!("en"), Message::Plain("Task")),
                (locale_tag!("es"), Message::Plain("Tarea")),
            ],
        },
        Entry {
            key: TIP,
            messages: &[
                (locale_tag!("ar"), Message::Plain("نصيحة")),
                (locale_tag!("en"), Message::Plain("Tip")),
                (locale_tag!("es"), Message::Plain("Consejo")),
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
    ],
};

/// Resolves `key` for the active locale, preferring the application's `telar_markdown.<key>` message over the one shipped here. Call it inside a reactive closure so a locale switch re-renders.
pub(crate) fn text(key: &str) -> String {
    translate_with_override(NAMESPACE, &CATALOG, key, &[])
}

/// [`text`] for a message with named placeholders, filled from `args`.
pub(crate) fn text_with(key: &str, args: &[(&str, &str)]) -> String {
    translate_with_override(NAMESPACE, &CATALOG, key, args)
}

/// [`text`] for a message that says how many there are.
pub(crate) fn counted(key: &str, count: usize) -> String {
    text_with(key, &[("count", &count.to_string())])
}

/// [`text`] for a message with a `{number}`.
pub(crate) fn with_number(key: &str, number: usize) -> String {
    text_with(key, &[("number", &number.to_string())])
}

#[cfg(test)]
#[path = "strings.catalog.test.rs"]
mod tests;
