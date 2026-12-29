//! The sections and the statements of the `.rsx` language, each with how it is written and what it means, as `cargo telar docs` tells them.

use telar_parser::ControlFlowKeyword;

/// One piece of the language that is neither a tag nor an attribute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LanguageForm {
    /// What it is looked up by.
    pub name: &'static str,
    /// How it is written, what may be left out in square brackets for a statement.
    pub form: &'static str,
    /// What it means.
    pub doc: &'static str,
}

/// The sections a `.rsx` file is made of, in the order a file writes them.
pub const SECTIONS: &[LanguageForm] = &[
    LanguageForm {
        name: "[logic]",
        form: "[logic]",
        doc: "Rust, kept as written. An item at the left margin (`use`, `const`, `fn`, `struct`…) belongs to the file's module; a statement (a `let`, an `effect(…)`) runs in the component each time it is built, with `props` in scope, and the view reads what it binds. `pub struct Props` declares what a call may set.",
    },
    LanguageForm {
        name: "[style]",
        form: "[style]",
        doc: "Classes: `@name` over indented attributes, written on an element as `box @name`, which writes them there. A class is the file's own unless `pub @name` shares it, and `use crate::path::{name};` brings a shared one in.",
    },
    LanguageForm {
        name: "[view]",
        form: "[view]",
        doc: "What the component draws: one tag a line, its attributes as `key:value` after it, and what it holds indented under it. A tag that is not built in calls the component of that name. A handle written `$name` is read, and what was made from it follows it; written bare it is handed over.",
    },
    LanguageForm {
        name: "[view \"name\"]",
        form: "[view \"name\"]",
        doc: "A part of the view with a name, placed with `view name` wherever a tag may stand, as often as needed. Its header may take values, handed over with `with:`.",
    },
    LanguageForm {
        name: "[previews]",
        form: "[previews \"Group/Title\" …]",
        doc: "What every preview of the file shares: where the workshop lists them, the options they all take and, under it, the prose that opens the component's docs page.",
    },
    LanguageForm {
        name: "[preview]",
        form: "[preview \"Name\" …]",
        doc: "An example the workshop shows, `cargo telar test` builds and an application never ships. Its header takes options and declares the signals and the args its body reads. The previews of `card.rsx` may stand in `card.preview.rsx`, beside it.",
    },
    LanguageForm {
        name: "[play]",
        form: "[play]",
        doc: "Rust run against the preview above it: `canvas` finds what the preview draws, by role and name or by text, presses and types into it, and checks what came of it.",
    },
];

/// How `keyword` is written and what it means.
pub fn statement(keyword: ControlFlowKeyword) -> LanguageForm {
    let (form, doc) = match keyword {
        ControlFlowKeyword::If => (
            "if <condition>",
            "Draws what is under it while the condition holds, built again each time the condition starts to hold. `if let Some(name) = $value` keeps what it built and follows the value `name` stands for. To hide something and keep its state, write `shown:` on it.",
        ),
        ControlFlowKeyword::Else => (
            "else",
            "What to draw while the `if` above it, written at the same indentation, does not hold. `else if <condition>` asks again.",
        ),
        ControlFlowKeyword::For => (
            "for <pattern> in <items> [key <expression>] [gap:<number>] [virtual (row_height:<number> | estimated_height:<number> | over:<rows>) [overscan:<number>] [rows:<signal>] [group:<group>] [keep:<keys>] [motion:<motion>] [copies:<words>]]",
            "Draws what is under it once for each item. Over a reading (`$items`), or with a `key`, a change adds, moves and removes rows and the others keep their state: told apart by `key`, or by their place without one. Over anything else the whole loop is built again when what it read changes. `gap:` spaces the rows of a loop whose rows are kept. `virtual`, inside a `scroll`, builds only the rows in view: `row_height:` says the height all of them have, `estimated_height:` a first guess where they differ, `overscan:` how far past the edges to build, and `rows:` the signal the list's handle is written to. `over:` stands the rows over a `VirtualRows` the component made itself, in the scroll that one names, whatever scroll the loop is written in. `group:` says the `RowGroup` a row is in, if any, read over the item as the key is: each run of rows in one group is heard as a group of its name, however few of them are built. `keep:` says the keys of the rows built wherever the view is, an `Option` or a `Vec` of them, as the one a cursor points a reader at has to be; `motion:` how rows that come or go together do, a `RunMotion`; and `copies:` what a row copies when it is selected whole.",
        ),
        ControlFlowKeyword::Match => (
            "match <value> [as <name>] [key <expression>] [swap]",
            "Draws the first arm whose pattern matches: each arm is the pattern alone, with what it draws indented under it. Over a reading (`$value`) an arm stays, following what its pattern binds, for as long as it is the one that matches; over anything else it is built again when what was read changes. `key` builds it again when the key changes, `as` naming the value for the key to read. `swap` takes the arm that goes out at once, without its exit.",
        ),
        ControlFlowKeyword::Let => (
            "let <pattern> = <expression>",
            "Names a value for the lines after it at the same indentation. It is Rust, worked out when what holds it is built.",
        ),
    };
    LanguageForm {
        name: keyword.word(),
        form,
        doc,
    }
}

#[cfg(test)]
#[path = "language.test.rs"]
mod tests;
