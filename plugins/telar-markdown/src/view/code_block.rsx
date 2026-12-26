[logic]
use crate::strings;
use crate::view::diff::{self, DIFF};
use std::rc::Rc;
use std::sync::Arc;
use telar_components::{CodeLanguage, CodeViewProps, Grammar, Grammars, code_view};

/// A block of code under the name of its language, colored where the application's languages know it.
pub(crate) struct Props {
    /// What follows the opening fence, the language first.
    #[props(into)]
    pub info: Reactive<Arc<str>>,
    #[props(into)]
    pub code: Reactive<Arc<str>>,
    pub languages: Rc<Grammars>,
}

/// The language `info` names: its first word, as far as anything that is no part of a name.
fn language_named(info: &str) -> &str {
    let end = |letter: char| letter.is_whitespace() || matches!(letter, ',' | '{' | ':');
    info.split(end).next().unwrap_or_default()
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
let languages = props.languages.clone();
let named = {
    let info = props.info.clone();
    memo(move || language_named(&info.get()).to_owned())
};

[view]
match $named as named key named.clone()
    named
        if named.peek().is_empty()
            code_view line_numbers:false label:(strings::text(strings::CODE)) code:($code.to_string()) language:(language(&named.peek(), &languages))
        else
            code_view line_numbers:false label:(strings::text_with(strings::CODE_IN, &[("language", &$named)])) title:"{$named}"
                    code:($code.to_string()) language:(language(&named.peek(), &languages))
