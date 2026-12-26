[logic]
use crate::handed::CodeBlock;
use crate::strings;
use crate::view::diff::{self, DIFF};
use crate::view::drawing::Drawing;
use std::sync::Arc;
use telar_components::{CodeLanguage, CodeViewProps, Grammar, Grammars, code_view};

/// A block of code under the name of its language, colored where the application's languages know it.
pub(crate) struct Props {
    /// What follows the opening fence, the language first.
    #[props(into)]
    pub info: Reactive<Arc<str>>,
    #[props(into)]
    pub code: Reactive<Arc<str>>,
    #[props(into)]
    pub closed: Reactive<bool>,
    pub drawing: Drawing,
}

/// The language `info` names: its first word, as far as anything that is no part of a name.
fn language_named(info: &str) -> &str {
    let end = |letter: char| letter.is_whitespace() || matches!(letter, ',' | '{' | ':');
    info.split(end).next().unwrap_or_default()
}

/// What a block of code whose fence says `info` is called.
pub(crate) fn code_label(info: &str) -> String {
    match language_named(info) {
        "" => strings::text(strings::CODE),
        name => strings::text_with(strings::CODE_IN, &[("language", name)]),
    }
}

/// The language that goes by `name` among the application's, or a change's lines added and removed where none of them does.
fn language(name: &str, languages: &Grammars) -> CodeLanguage {
    match languages.find(name) {
        CodeLanguage::Plain if DIFF.iter().any(|known| known.eq_ignore_ascii_case(name)) => {
            CodeLanguage::Grammar(Grammar::new(diff::Diff))
        }
        found => found,
    }
}

let code = props.code.clone();
let block = {
    let (info, code, closed) = (props.info.clone(), props.code.clone(), props.closed.clone());
    memo(move || CodeBlock {
        info: info.get(),
        code: code.get(),
        closed: closed.get(),
    })
};
let is_own = {
    let (info, fences) = (props.info.clone(), props.drawing.fences);
    memo(move || fences.take(&info.get()))
};
let drawing = props.drawing.clone();
let named = {
    let info = props.info.clone();
    memo(move || language_named(&info.get()).to_owned())
};

[view]
if $is_own
    children drawing.fences.template with:block
else
    match $named as named key named.clone()
        named
            if named.peek().is_empty()
                code_view label:(code_label("")) code:($code.to_string()) language:(language(&named.peek(), &drawing.languages))
                        line_numbers:(drawing.line_numbers) action:(drawing.fences.action_of(block))
            else
                code_view label:(code_label(&$named)) title:"{$named}"
                        code:($code.to_string()) language:(language(&named.peek(), &drawing.languages)) line_numbers:(drawing.line_numbers)
                        action:(drawing.fences.action_of(block))
