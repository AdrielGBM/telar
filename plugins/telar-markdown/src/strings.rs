//! The text the plugin draws itself, in the locales it ships, and the one way a part of a document asks for it.

use telar::i18n::{Catalog, Entry, Message, Part, locale_tag, translate_with_override};

const NAMESPACE: &str = "telar_markdown";

pub(crate) const BACK_TO_TEXT: &str = "back_to_text";
pub(crate) const CAUTION: &str = "caution";
pub(crate) const CODE: &str = "code";
pub(crate) const CODE_IN: &str = "code_in";
pub(crate) const EXTERNAL_LINK: &str = "external_link";
pub(crate) const FOOTNOTE: &str = "footnote";
pub(crate) const FOOTNOTES: &str = "footnotes";
pub(crate) const IMPORTANT: &str = "important";
pub(crate) const NOTE: &str = "note";
pub(crate) const QUOTE: &str = "quote";
pub(crate) const TABLE: &str = "table";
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
            key: NOTE,
            messages: &[
                (locale_tag!("ar"), Message::Plain("ملاحظة")),
                (locale_tag!("en"), Message::Plain("Note")),
                (locale_tag!("es"), Message::Plain("Nota")),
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
            key: TABLE,
            messages: &[
                (locale_tag!("ar"), Message::Plain("جدول")),
                (locale_tag!("en"), Message::Plain("Table")),
                (locale_tag!("es"), Message::Plain("Tabla")),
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

/// [`text`] for a message with a `{number}`.
pub(crate) fn with_number(key: &str, number: usize) -> String {
    text_with(key, &[("number", &number.to_string())])
}

#[cfg(test)]
#[path = "strings.catalog.test.rs"]
mod tests;
