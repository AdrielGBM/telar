use std::cell::RefCell;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::panic::catch_unwind;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::thread;

use proc_macro2::{Delimiter, Group, TokenStream, TokenTree};
use test_generated::{Just, Strategy, any, collection, law, prop_oneof};

use telar_parser::{
    ArgKind, RsxDocument, Section, SyntaxKind, highlight_rsx, line_parts, line_sections,
    match_arm_lines,
};

use super::logic::attributes_and_comments;
use super::tests::formatted;
use super::*;
use crate::declaration::struct_declaration;

type Pick = usize;

#[derive(Clone, Debug)]
enum Edit {
    Cut { at: Pick, lines: usize },
    CutWithin { at: Pick, from: Pick, chars: usize },
    Repeat { at: Pick, to: Pick },
    Swap(Pick, Pick),
    Indent { at: Pick, lines: usize, by: isize },
    Borrow { file: Pick, at: Pick, to: Pick },
}

/// A string of Rust, whose lines but the first keep the spaces they begin with.
#[derive(Clone, Debug)]
struct Text {
    quotes: (&'static str, &'static str),
    lines: Vec<(usize, &'static str)>,
}

/// A statement a zone of Rust is given, holding `text` where its `{}` is.
#[derive(Clone, Debug)]
struct Statement {
    around: &'static str,
    text: Text,
    zone: Pick,
}

#[derive(Clone, Debug)]
struct Edited {
    file: Pick,
    edits: Vec<Edit>,
    statements: Vec<Statement>,
}

/// What a string may be written in, some of it not as `rustfmt` writes it.
const AROUND: [&str; 13] = [
    "let held = {};",
    "json!({ \"a\": {} });",
    "let held = sql! { select {} };",
    "let page = html! { <p>{}</p> };",
    "println!({}, 1);",
    "if true {\n        let  held = {};\n    }",
    "#[doc = {}]\nfn held() {}",
    "#[cfg(feature = \"b\")]\nuse b::B;\n#[cfg(feature = {})]\nuse a::A;",
    "extern fn held() {\n    let  held = {};\n}",
    "#[cfg(held = '\"')]\nlet  held = {};",
    "#[doc = r\"\\\"]\nlet  held = {};",
    "#[doc = r#\"a \" b\"#]\nlet  held = {};",
    "if a  && b != &c {\n    held({});\n}",
];

const QUOTES: [(&str, &str); 4] = [("\"", "\""), ("b\"", "\""), ("r\"", "\""), ("r#\"", "\"#")];

fn statements() -> impl Strategy<Value = Statement> {
    let around = (0..AROUND.len()).prop_map(|at| AROUND[at]);
    let quotes = (0..QUOTES.len()).prop_map(|at| QUOTES[at]);
    let words = prop_oneof![
        Just("one"),
        Just("[two]"),
        Just("// three"),
        Just("four {}"),
        Just("five \" ]"),
        Just("\\"),
        Just("")
    ];
    let lines = collection::vec((0..12usize, words), 1..4);
    (around, quotes, lines, any::<Pick>()).prop_map(|(around, quotes, lines, zone)| Statement {
        around,
        text: Text { quotes, lines },
        zone,
    })
}

fn edited() -> impl Strategy<Value = Edited> {
    let edit = prop_oneof![
        2 => (any::<Pick>(), 1..6usize).prop_map(|(at, lines)| Edit::Cut { at, lines }),
        3 => (any::<Pick>(), any::<Pick>(), 1..12usize)
            .prop_map(|(at, from, chars)| Edit::CutWithin { at, from, chars }),
        2 => (any::<Pick>(), any::<Pick>()).prop_map(|(at, to)| Edit::Repeat { at, to }),
        2 => (any::<Pick>(), any::<Pick>()).prop_map(|(one, other)| Edit::Swap(one, other)),
        2 => (any::<Pick>(), 1..6usize, -8..9isize)
            .prop_map(|(at, lines, by)| Edit::Indent { at, lines, by }),
        2 => (any::<Pick>(), any::<Pick>(), any::<Pick>())
            .prop_map(|(file, at, to)| Edit::Borrow { file, at, to }),
    ];
    let edits = collection::vec(edit, 0..5);
    let statements = collection::vec(statements(), 0..3);
    (any::<Pick>(), edits, statements).prop_map(|(file, edits, statements)| Edited {
        file,
        edits,
        statements,
    })
}

#[derive(Clone)]
struct File {
    path: String,
    source: String,
}

fn repository_files() -> Vec<File> {
    let mut paths = Vec::new();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    collect(&root, &mut paths);
    assert!(!paths.is_empty(), "no `.rsx` file under {}", root.display());
    let files = paths.iter().map(|path| {
        let within = path.strip_prefix(&root).expect("found under it");
        let names = within.iter().map(|name| name.to_string_lossy());
        File {
            path: names.collect::<Vec<_>>().join("/"),
            source: fs::read_to_string(path).expect("a source is readable text"),
        }
    });
    files.collect()
}

/// The file `pick` names, which another file being added or removed seldom changes.
fn picked(pick: Pick, files: &[File]) -> &File {
    let weight = |file: &&File| {
        let mut hasher = DefaultHasher::new();
        (pick as u64, &file.path).hash(&mut hasher);
        hasher.finish()
    };
    files.iter().max_by_key(weight).expect("there are some")
}

fn collect(dir: &Path, into: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("a readable directory").flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let kind = entry.file_type().expect("an entry has a kind");
        if kind.is_dir() && !name.starts_with('.') && name != "target" && name != "node_modules" {
            collect(&entry.path(), into);
        } else if kind.is_file() && name.ends_with(".rsx") {
            into.push(entry.path());
        }
    }
}

fn apply(edited: &Edited, files: &[File]) -> String {
    let source = &picked(edited.file, files).source;
    let mut lines: Vec<String> = source.lines().map(str::to_owned).collect();
    for edit in &edited.edits {
        let len = lines.len();
        if len == 0 {
            break;
        }
        match *edit {
            Edit::Cut { at, lines: cut } => {
                let at = at % len;
                lines.drain(at..len.min(at + cut));
            }
            Edit::CutWithin { at, from, chars } => {
                let line = &mut lines[at % len];
                let from = from % (line.chars().count() + 1);
                let cut = from..from + chars;
                let kept = line.chars().enumerate();
                *line = kept
                    .filter(|(at, _)| !cut.contains(at))
                    .map(|(_, c)| c)
                    .collect();
            }
            Edit::Repeat { at, to } => {
                let line = lines[at % len].clone();
                lines.insert(to % (len + 1), line);
            }
            Edit::Swap(one, other) => lines.swap(one % len, other % len),
            Edit::Indent { at, lines: run, by } => {
                let at = at % len;
                for line in &mut lines[at..len.min(at + run)] {
                    let text = line.trim_start();
                    let indent = (line.len() - text.len()).saturating_add_signed(by);
                    *line = format!("{}{text}", " ".repeat(indent));
                }
            }
            Edit::Borrow { file, at, to } => {
                let lent: Vec<&str> = picked(file, files).source.lines().collect();
                if !lent.is_empty() {
                    lines.insert(to % (len + 1), lent[at % lent.len()].to_owned());
                }
            }
        }
    }
    lines.join("\n")
}

const HEADERS: [&str; 4] = ["[logic]", "[style]", "[view]", "[play]"];

fn repository_markup() -> Vec<File> {
    let files = repository_files().into_iter();
    let markup = files.map(|file| File {
        source: without_rust(&file.source),
        ..file
    });
    markup.collect()
}

fn without_rust(source: &str) -> String {
    let mut in_rust = false;
    let kept = source.lines().filter(|line| {
        let is_header = line.trim_start().starts_with('[') && line.trim_end().ends_with(']');
        if is_header {
            in_rust = matches!(line.trim(), "[logic]" | "[play]");
        }
        is_header || !in_rust
    });
    kept.collect::<Vec<_>>().join("\n")
}

impl Statement {
    fn written(&self) -> String {
        let (open, close) = self.text.quotes;
        let mut text = open.to_owned();
        for (at, (indent, word)) in self.text.lines.iter().enumerate() {
            if at > 0 {
                text.push('\n');
                text.push_str(&" ".repeat(*indent));
            }
            let word = match (open.contains('r'), open.ends_with("#\"")) {
                (true, true) => (*word).to_owned(),
                (true, false) => word.replace('"', "'"),
                (false, _) => word.replace('\\', "\\\\").replace('"', "\\\""),
            };
            text.push_str(&word);
        }
        text.push_str(close);
        self.around.replacen("{}", &text, 1)
    }
}

/// `source` with each of `statements` at the top of one of its zones of Rust, of which it is given one when it has none.
fn holding(source: &str, statements: &[Statement]) -> String {
    let mut lines: Vec<String> = source.lines().map(str::to_owned).collect();
    let is_rust = |line: &String| matches!(line.trim(), "[logic]" | "[play]");
    if !statements.is_empty() && !lines.iter().any(is_rust) {
        lines.splice(0..0, ["[logic]".to_owned(), String::new()]);
    }
    for statement in statements {
        let zones = (0..lines.len()).filter(|&at| is_rust(&lines[at]));
        let zones: Vec<usize> = zones.collect();
        lines.insert(zones[statement.zone % zones.len()] + 1, statement.written());
    }
    lines.join("\n")
}

/// Rust as `rustfmt` does not leave it, for each of the ways it does more than lay code out.
const REWRITTEN: [&str; 26] = [
    "use b::B;\nuse a::{C, self, A, A};\nuse {f};\nuse g::{h as h};\nuse i::{};",
    "mod held {\n    pub(in crate) mod b;\n    mod a;\n    extern crate d;\n    extern crate c;\n}",
    "let held = |text: &str| { if text.is_empty() { a } else { b } };",
    "held(|text| if text.is_empty() { a } else { b.with_a_name_that_is_long_enough_to_need(another) }, more, and_more);",
    "let held = move || { match a { _ => { b } } };",
    "let held = |a, b,| {{ a + b }};",
    "match held { | A | B => { a } , C => { b; } #[cfg(d)] | D => return {}, E => { return f::<A, B>(a, b) } }",
    "match held { A => f::<First, Second, Third>(a_first_argument, a_second_argument, a_third_one, a_fourth_one), }",
    "if let | A | B = c {}\nfor | a in b {}",
    "held(a, b,);\nlet held = [a, b,];\nlet held = (a,);\nlet held = S { a, b, };",
    "let held = ((a + b));\nheld((a));\nreturn ((a));",
    "loop { if a { break } else { continue } }",
    "fn held() -> S { return S { a: 1 } }",
    "let held = 1;;\n;\nlet last = 2;",
    "extern {}\nextern fn held() {}\ntype Held = extern fn();",
    "fn held<T: , U>(a: A,) where {}\nstruct Held<>;\nimpl<> A for B<> {}",
    "fn held<T,>(a: A) where T: A, {}\nstruct Held<T> where T: A,;",
    "type Held = for<> fn(Vec::<A,>, Fn(B,) -> C);",
    "let held = Vec::<A,>::new();\nlet held = f::<>(a);",
    "#[derive(Clone)]\n#[derive(Debug,)]\nstruct Held;",
    "let held = vec!(a, b);\nlet held = vec!{a};",
    "macro_rules! held { () => (a); ($a:expr) => [b] }",
    "macro_rules! held { ($a:expr) => { $a } }",
    "let held = a.0 .1;\nlet held = a.0. 1;",
    "pub struct Props { pub a: u8  =  1, pub b: Vec<u8>=vec!(1, 2,), c: Handler = |_| { held(a_first_argument, a_second_argument, a_third) } }\nlet  held = 1;",
    "struct Props { #[props(into)] /* a */ a /* b */ : /* c */ u8 /* d */ = /* e */ 1 /* f */, /* g */ }",
];

/// The tokens of `rust` in order, or all of it where it is no Rust, but for what `rustfmt` adds, drops or moves with the settings it is run with, each left out here however it was written:
///
/// - the order of `use`, `mod x;` and `extern crate`, and in a `use` the order of a list, a name listed twice, a list of one or of none and a name given itself;
/// - the braces around what a closure or a match arm answers, whatever is around what an arm of `macro_rules!` does, a parenthesis right inside another, and what `vec!` is written with;
/// - the comma after the last of a list, after a block and between match arms, the `;` after another and the one that ends a last `return`, `break` or `continue`;
/// - an empty `<>`, `where` or list of bounds, the `::` before a parenthesis or a `<`, the `in` of `pub(in crate)`, the `|` a pattern starts with, and the `"C"` of an `extern`;
/// - a `derive` right after another, which joins it.
fn tokens(rust: &str) -> Vec<String> {
    // A doc comment is read as a string too, and the spaces a line of one ends with are not kept.
    let without_ends = rust
        .lines()
        .map(|line| match line.trim_start().starts_with("//") {
            true => line.trim_end(),
            false => line,
        });
    let rust = without_ends.collect::<Vec<_>>().join("\n");
    match rust.parse::<TokenStream>() {
        Ok(stream) => with_derives_merged(tokens_of(stream, Within::Code)),
        Err(_) => vec![rust.trim_end().to_owned()],
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Within {
    Code,
    /// What a closure or a match arm answers, whose commas are left out as those around it are when `among_arms`.
    ABody {
        among_arms: bool,
    },
    MacroRules,
}

fn tokens_of(stream: TokenStream, within: Within) -> Vec<String> {
    let stream: Vec<TokenTree> = stream.into_iter().collect();
    let are_arms = (1..stream.len()).any(|at| ends_with(&stream[..=at], "=>"));
    let among_arms = are_arms || within == Within::ABody { among_arms: true };
    let mut written = Written::default();
    let mut declared = Vec::new();
    let (mut from, mut written_from) = (0, 0);
    for (at, token) in stream.iter().enumerate() {
        let before = &stream[..at];
        let is_an_attribute = |group: &TokenTree| {
            at > 1 && matches!(group, TokenTree::Group(_)) && is_punct(&stream[at - 2], '#')
        };
        let begins_an_arm = before
            .last()
            .is_none_or(|last| is_punct(last, ',') || is_block(last) || is_an_attribute(last));
        match token {
            TokenTree::Group(group) => {
                let is_a_body = (at == 0 && matches!(within, Within::ABody { .. }))
                    || ends_with(before, "|")
                    || ends_with(before, "=>");
                let is_a_body = is_a_body && (is_block(token) || within == Within::MacroRules);
                written.group(
                    group,
                    before,
                    is_a_body.then_some(Within::ABody { among_arms }),
                );
            }
            comma if among_arms && is_punct(comma, ',') => {}
            end if is_punct(end, ';') && at + 1 == stream.len() && is_jump(&stream[from]) => {}
            pipe if are_arms && begins_an_arm && is_punct(pipe, '|') => {}
            token => written.push(&token.to_string()),
        }
        let statement = &stream[from..=at];
        let is_whole = is_punct(token, ';')
            || ends_with(before, "#!")
            || (is_block(token) && !is_use(statement) && !is_jump(&statement[0]));
        if !is_whole {
            continue;
        }
        if is_declaration(statement) {
            written.0.truncate(written_from);
            declared.extend(declaration(statement));
        }
        (from, written_from) = (at + 1, written.0.len());
    }
    if within == Within::MacroRules {
        written.drop_last(";");
    }
    written.0.extend(sorted(declared));
    written.0
}

/// The tokens written so far, with those that say nothing beside the next one dropped as it comes.
#[derive(Default)]
struct Written(Vec<String>);

impl Written {
    fn last(&self) -> Option<&str> {
        self.0.last().map(String::as_str)
    }

    fn ends_with(&self, tokens: &[&str]) -> bool {
        let from = self.0.len().checked_sub(tokens.len());
        from.is_some_and(|from| self.0[from..] == *tokens)
    }

    fn drop_last(&mut self, token: &str) {
        if self.last() == Some(token) {
            self.0.pop();
        }
    }

    fn drop_empty_bounds(&mut self) {
        if !self.ends_with(&[":", ":"]) {
            self.drop_last(":");
        }
    }

    fn drop_path_separator(&mut self) {
        if self.ends_with(&[":", ":"]) {
            self.0.truncate(self.0.len() - 2);
        }
    }

    fn drop_empty_where(&mut self) {
        self.drop_last(",");
        self.drop_empty_bounds();
        self.drop_last("where");
    }

    fn push(&mut self, token: &str) {
        match token {
            "," => {
                self.drop_empty_bounds();
                if matches!(self.last(), None | Some("," | ";" | "}")) {
                    return;
                }
            }
            ";" => {
                self.drop_empty_where();
                if matches!(self.last(), None | Some(";")) {
                    return;
                }
            }
            "=" => self.drop_empty_where(),
            ">" => {
                self.drop_last(",");
                self.drop_empty_bounds();
                if self.last() == Some("<") {
                    self.0.pop();
                    self.drop_last("for");
                    return;
                }
            }
            "|" => {
                self.drop_last(",");
                if matches!(self.last(), Some("let" | "for")) {
                    return;
                }
            }
            "\"C\"" if self.last() == Some("extern") => return,
            "<" => self.drop_path_separator(),
            // Two indices in a row, `x.0.1`, are one number or two by whether something is between them.
            number if number.starts_with(|c: char| c.is_ascii_digit()) => {
                let (whole, rest) = number.split_once('.').unwrap_or((number, ""));
                self.0.push(whole.to_owned());
                if whole.len() < number.len() {
                    self.0.push(".".to_owned());
                }
                if !rest.is_empty() {
                    self.push(rest);
                }
                return;
            }
            _ => {}
        }
        self.0.push(token.to_owned());
    }

    fn group(&mut self, group: &Group, before: &[TokenTree], body: Option<Within>) {
        let is_plain = group.delimiter() == Delimiter::Parenthesis && !is_called(before);
        if is_plain && let Some(inner) = only_parenthesis(group) {
            return self.group(&inner, before, body);
        }
        let after_macro = |name: &str| {
            let mut last = before
                .iter()
                .rev()
                .skip_while(|token| matches!(token, TokenTree::Ident(word) if word != name));
            last.next().is_some_and(|token| is_punct(token, '!'))
                && last.next().is_some_and(|token| is_word(token, name))
        };
        let within = body.unwrap_or(match after_macro("macro_rules") {
            true => Within::MacroRules,
            false => Within::Code,
        });
        let mut inside = Written(tokens_of(group.stream(), within));
        let commas = group
            .stream()
            .into_iter()
            .filter(|token| is_punct(token, ','));
        if !(is_plain && commas.count() == 1) {
            inside.drop_last(",");
        }
        if before.last().is_some_and(|last| is_word(last, "pub")) && inside.0.len() == 2 {
            inside.0.retain(|token| token != "in");
        }
        let (open, close) = match group.delimiter() {
            _ if body.is_some() => ("", ""),
            Delimiter::None => ("", ""),
            _ if after_macro("vec") => ("[", "]"),
            Delimiter::Parenthesis => ("(", ")"),
            Delimiter::Brace => ("{", "}"),
            Delimiter::Bracket => ("[", "]"),
        };
        match open {
            "(" => self.drop_path_separator(),
            "{" => self.drop_empty_where(),
            _ => {}
        }
        let tokens = [vec![open.to_owned()], inside.0, vec![close.to_owned()]].concat();
        self.0
            .extend(tokens.into_iter().filter(|token| !token.is_empty()));
    }
}

/// The parenthesis that is all there is in `group`.
fn only_parenthesis(group: &Group) -> Option<Group> {
    let mut inside = group.stream().into_iter();
    match (inside.next(), inside.next()) {
        (Some(TokenTree::Group(inner)), None) if inner.delimiter() == Delimiter::Parenthesis => {
            Some(inner)
        }
        _ => None,
    }
}

/// Whether a parenthesis after `before` holds what something is called with, or is declared with, instead of standing on its own.
fn is_called(before: &[TokenTree]) -> bool {
    before.last().is_some_and(|last| match last {
        TokenTree::Punct(punct) => {
            ">!?".contains(punct.as_char()) && !ends_with(before, "=>") && !ends_with(before, "->")
        }
        TokenTree::Ident(word) => ![
            "return", "break", "if", "while", "match", "in", "as", "let", "for",
        ]
        .iter()
        .any(|it| word == it),
        _ => true,
    })
}

fn is_word(token: &TokenTree, word: &str) -> bool {
    matches!(token, TokenTree::Ident(found) if found == word)
}

fn is_jump(token: &TokenTree) -> bool {
    ["return", "break", "continue"]
        .iter()
        .any(|jump| is_word(token, jump))
}

fn is_punct(token: &TokenTree, punct: char) -> bool {
    matches!(token, TokenTree::Punct(found) if found.as_char() == punct)
}

fn ends_with(tokens: &[TokenTree], puncts: &str) -> bool {
    let last = tokens.len().checked_sub(puncts.len());
    last.is_some_and(|from| {
        tokens[from..]
            .iter()
            .zip(puncts.chars())
            .all(|(token, punct)| is_punct(token, punct))
    })
}

fn is_block(token: &TokenTree) -> bool {
    matches!(token, TokenTree::Group(group) if group.delimiter() == Delimiter::Brace)
}

/// The words `statement` starts with, its attributes and whether it is public aside.
fn first_words(statement: &[TokenTree]) -> (Option<String>, Option<String>) {
    let mut words = statement.iter().filter_map(|token| match token {
        TokenTree::Ident(word) if word != "pub" => Some(word.to_string()),
        _ => None,
    });
    (words.next(), words.next())
}

fn is_use(statement: &[TokenTree]) -> bool {
    first_words(statement).0.as_deref() == Some("use")
}

/// Whether the order of `statement` among others says nothing.
fn is_declaration(statement: &[TokenTree]) -> bool {
    match first_words(statement) {
        (Some(first), _) if first == "use" => true,
        (Some(first), _) if first == "mod" => !statement.iter().any(is_block),
        (Some(first), Some(second)) => first == "extern" && second == "crate",
        _ => false,
    }
}

/// What the declaration `tokens` says, its lists sorted, or `None` where it names nothing.
fn declaration(tokens: &[TokenTree]) -> Option<String> {
    let mut said: Vec<String> = Vec::new();
    for (at, token) in tokens.iter().enumerate() {
        match token {
            TokenTree::Group(list) if list.delimiter() == Delimiter::Brace => {
                let list: Vec<TokenTree> = list.stream().into_iter().collect();
                let names = list.split(|token| is_punct(token, ','));
                let mut names = sorted(names.filter_map(declaration).collect());
                names.dedup();
                match &names[..] {
                    [] => return None,
                    [name] => said.push(name.clone()),
                    names => said.push(format!("{{{}}}", names.join(","))),
                }
            }
            TokenTree::Group(group) => {
                let mut written = Written::default();
                written.group(group, &tokens[..at], None);
                said.push(written.0.concat());
            }
            token => said.push(token.to_string()),
        }
        if let [.., name, renamed, same] = &said[..]
            && renamed == "as"
            && name == same
        {
            said.truncate(said.len() - 2);
        }
    }
    (!said.is_empty()).then(|| said.join(" "))
}

fn sorted<T: Ord>(mut items: Vec<T>) -> Vec<T> {
    items.sort_unstable();
    items
}

fn with_derives_merged(tokens: Vec<String>) -> Vec<String> {
    let mut merged = Written::default();
    for token in tokens {
        merged.0.push(token);
        if merged.ends_with(&[")", "]", "#", "[", "derive", "("]) {
            merged.0.truncate(merged.0.len() - 6);
            merged.0.push(",".to_owned());
        }
    }
    merged.0
}

/// Everything a document says, without where in the file it says it or how its Rust is laid out, but for its tokens.
fn tree(source: &str) -> Option<String> {
    const POSITIONS: [&str; 11] = [
        "line:",
        "code_start:",
        "start_line:",
        "content_start:",
        "value_start:",
        "default_start:",
        "source_start:",
        "condition_start:",
        "pattern_start:",
        "name_start:",
        "ty_start:",
    ];
    let mut document: RsxDocument = parse(source).ok()?;
    document.logic.source = format!("{:?}", tokens(&document.logic.source));
    for preview in &mut document.previews {
        // `signals(…)` and `args(…)` are two lists, which a formatted header writes in that order.
        preview.args.sort_by_key(|arg| arg.kind == ArgKind::Value);
        if let Some(play) = &mut preview.play {
            play.source = format!("{:?}", tokens(&play.source));
        }
    }
    let shown = format!("{document:#?}");
    let said = shown.lines().filter(|line| {
        let field = line.trim_start();
        !POSITIONS.iter().any(|position| field.starts_with(position))
            && !field.starts_with("scrutinee_start:")
    });
    Some(said.collect::<Vec<_>>().join("\n"))
}

/// Every word of `source`, a file that parses, sorted, but for the fixed headers, which a formatted file writes once, the `r` of a raw string, which it writes escaped, and its Rust, whose [`tokens`] are compared, notes aside.
fn words(source: &str) -> Vec<String> {
    let is_rust =
        |section: &Section| matches!(section, Section::Unknown | Section::Logic | Section::Play);
    let markup = source
        .lines()
        .zip(line_sections(source))
        .filter(|(_, section)| !is_rust(section));
    let zones = zones(source);
    let notes = zones.iter().flat_map(|zone| {
        let stretches = attributes_and_comments(zone).into_iter();
        stretches
            .filter(|(_, kind)| *kind == SyntaxKind::Comment)
            .map(|(note, _)| &zone[note])
    });
    let mut words = Vec::new();
    let lines = markup.map(|(line, _)| line).chain(notes);
    for line in lines.filter(|line| !HEADERS.contains(&line.trim())) {
        let mut rest = line;
        while let Some(start) = rest.find(is_of_a_word) {
            let end = rest[start..]
                .find(|c| !is_of_a_word(c))
                .map_or(rest.len(), |len| start + len);
            let word = &rest[start..end];
            rest = &rest[end..];
            if word != "r" || !rest.starts_with('"') {
                words.push(word.to_owned());
            }
        }
    }
    words.sort_unstable();
    words
}

fn is_of_a_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The lines of `rust`, each with whether it begins inside a string.
fn lines_and_whether_in_a_text(rust: &str) -> Vec<(&str, bool)> {
    let mut at = 0;
    let mut texts = Vec::new();
    for text in tokens(rust).iter().filter(|token| token.contains('\n')) {
        if let Some(found) = rust[at..].find(text) {
            texts.push(at + found..at + found + text.len());
            at += found + text.len();
        }
    }
    let mut start = 0;
    let lines = rust.split('\n').map(|line| {
        let in_a_text = texts
            .iter()
            .any(|text| text.start < start && start < text.end);
        start += line.len() + 1;
        (line, in_a_text)
    });
    lines.collect()
}

/// The [`tokens`] of `rust` without the spaces the lines of a string begin with, which `rustfmt` changes in the body of some macros.
fn tokens_wherever_they_stand(rust: &str) -> Vec<String> {
    let tokens = tokens(rust).into_iter();
    let moved = tokens.map(|token| {
        token
            .lines()
            .map(str::trim_start)
            .collect::<Vec<_>>()
            .join("\n")
    });
    moved.collect()
}

/// `zone` without `Props` where a prop of it has an inline default, which is no Rust and `rustfmt` alone leaves as it was.
fn without_defaulted_props(zone: &str) -> String {
    let props = struct_declaration(zone, "Props");
    let props = props.filter(|props| {
        props
            .fields(zone)
            .iter()
            .any(|field| field.default.is_some())
    });
    let Some((first, last)) = props.map(|props| props.lines) else {
        return zone.to_owned();
    };
    let kept = zone
        .lines()
        .enumerate()
        .filter(|(at, _)| !(first..=last).contains(at));
    kept.map(|(_, line)| line).collect::<Vec<_>>().join("\n")
}

/// The lines `rustfmt` makes of a zone of Rust on its own, without the spaces they begin with, or `None` where there is a reason to leave the zone as it was written: it is no Rust, a token of it would change, or a part of it is given up on.
fn formatted_alone(zone: &str) -> Option<Vec<String>> {
    let wrapped = format!("fn alone() {{\n{zone}\n}}\n");
    let formatted = rustfmt_stdin(&wrapped).ok()?;
    let is_one_function = formatted.parse::<TokenStream>().ok()?.into_iter().count() == 4;
    if zone.trim().is_empty()
        || !is_one_function
        || tokens_wherever_they_stand(&formatted) != tokens_wherever_they_stand(&wrapped)
    {
        return None;
    }
    let within = formatted
        .trim_end()
        .strip_prefix("fn alone() {\n")?
        .strip_suffix("\n}")?;
    let mut lines = Vec::new();
    for (line, in_a_text) in lines_and_whether_in_a_text(within) {
        if !in_a_text && !line.is_empty() && !line.starts_with(INDENT) {
            return None;
        }
        lines.push(line.trim_start().to_owned());
    }
    Some(lines)
}

fn zones(source: &str) -> Vec<String> {
    let document = parse(source).expect("it parses");
    let plays = document
        .previews
        .into_iter()
        .filter_map(|preview| preview.play);
    let zones = std::iter::once(document.logic.source).chain(plays.map(|play| play.source));
    zones.collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Reached {
    ARefusedFile,
    AnEditedFileThatParses,
    AFileWrittenOtherwise,
    ARustZoneFormatted,
    ARustZoneLeftAsItWas,
}

const STATES_OF_MARKUP: [Reached; 3] = [
    Reached::ARefusedFile,
    Reached::AnEditedFileThatParses,
    Reached::AFileWrittenOtherwise,
];

const STATES_WITH_RUST: [Reached; 5] = [
    Reached::ARefusedFile,
    Reached::AnEditedFileThatParses,
    Reached::AFileWrittenOtherwise,
    Reached::ARustZoneFormatted,
    Reached::ARustZoneLeftAsItWas,
];

type Reaches = Rc<RefCell<Vec<Reached>>>;

fn is_faithful(source: &str, reached: &Reaches, format: impl Fn(&str) -> Option<String>) {
    let mut reached = reached.borrow_mut();
    let written = source;
    let source = &*with_plain_code(written);
    assert_eq!(
        with_plain_code(source),
        source,
        "the code of a text is rewritten again"
    );
    let Some(said) = tree(source) else {
        reached.push(Reached::ARefusedFile);
        assert_eq!(
            format(written),
            None,
            "a file that does not parse is formatted"
        );
        return;
    };
    let once = format(written).expect("a file that parses is formatted");
    if once.trim_end() != source.trim_end() {
        reached.push(Reached::AFileWrittenOtherwise);
    }
    let shown = || format!("{source}\n=== is formatted as\n{once}");
    assert_eq!(tree(&once), Some(said), "another tree:\n{}", shown());
    let (left, wrote) = (words(&once), words(source));
    let lost: Vec<&String> = wrote.iter().filter(|word| !left.contains(word)).collect();
    assert!(
        left == wrote,
        "words lost, {lost:?} among them:\n{}",
        shown()
    );
    for (was, is) in zones(source).iter().zip(zones(&once)) {
        let Some(formatted) = formatted_alone(was) else {
            reached.push(Reached::ARustZoneLeftAsItWas);
            continue;
        };
        reached.push(Reached::ARustZoneFormatted);
        let is = without_defaulted_props(&is);
        let lines: Vec<&str> = is.trim_end().lines().map(str::trim_start).collect();
        let formatted = without_defaulted_props(&formatted.join("\n"));
        assert_eq!(
            lines,
            formatted.trim_end().lines().collect::<Vec<_>>(),
            "Rust left as it was:\n{}",
            shown()
        );
    }
    let twice = format(&once);
    assert_eq!(twice.as_deref(), Some(&*once), "unsteady:\n{}", shown());
}

fn judge(
    cases: u32,
    states: &[Reached],
    write: impl Fn(&Edited) -> String,
    format: impl Fn(&str) -> Option<String>,
) {
    let reached = Reaches::default();
    law(cases, edited(), |edited| {
        let source = write(&edited);
        if !edited.edits.is_empty() && parse(&source).is_ok() {
            reached.borrow_mut().push(Reached::AnEditedFileThatParses);
        }
        is_faithful(&source, &reached, &format);
    });
    let reached = reached.borrow();
    let missed: Vec<Reached> = states
        .iter()
        .copied()
        .filter(|state| !reached.contains(state))
        .collect();
    assert_eq!(missed, [], "the inputs never got there");
}

#[test]
fn however_a_file_is_broken_reading_it_never_panics() {
    let files = repository_files();
    law(1024, edited(), |edited| {
        let source = apply(&edited, &files);
        parse(&source).ok();
        match_arm_lines(&source);
        highlight_rsx(&source);
        with_plain_code(&source);
        for line in source.lines() {
            line_parts(line, false);
        }
    });
}

#[test]
fn whatever_parses_is_formatted_into_the_same_tree_with_no_word_lost_and_stays_so() {
    let markup = repository_markup();
    judge(
        512,
        &STATES_OF_MARKUP,
        |edited| apply(edited, &markup),
        formatted,
    );
}

fn with_their_rust() -> impl Fn(&Edited) -> String {
    let files = repository_files();
    move |edited| holding(&apply(edited, &files), &edited.statements)
}

#[test]
fn a_file_with_its_rust_is_formatted_as_faithfully_and_no_text_in_it_changes() {
    judge(48, &STATES_WITH_RUST, with_their_rust(), formatted);
}

#[test]
fn a_string_of_any_kind_is_kept_wherever_it_is_written_and_the_rust_around_it_formatted() {
    let judge = |around: &'static str, quotes| {
        let reached = Reaches::default();
        let text = Text {
            quotes,
            lines: vec![(0, "five \" ]"), (6, "[two]")],
        };
        let statement = Statement {
            around,
            text,
            zone: 0,
        };
        is_faithful(&holding("", &[statement]), &reached, formatted);
        let is_left = reached.borrow().contains(&Reached::ARustZoneLeftAsItWas);
        assert!(!is_left, "{around} with {quotes:?}");
    };
    thread::scope(|scope| {
        for around in AROUND {
            scope.spawn(move || QUOTES.map(|quotes| judge(around, quotes)));
        }
    });
}

#[test]
fn whatever_rustfmt_does_to_rust_besides_laying_it_out_is_no_change() {
    let reached = Reaches::default();
    for rust in REWRITTEN {
        let source = format!("[logic]\n{rust}\n");
        is_faithful(&source, &reached, formatted);
        assert_ne!(formatted(&source), Some(source), "it was left as it was");
    }
    assert!(!reached.borrow().contains(&Reached::ARustZoneLeftAsItWas));
}

#[test]
fn every_file_of_the_repository_is_formatted_faithfully_as_it_is() {
    let files = repository_files();
    let threads = thread::available_parallelism().map_or(1, usize::from);
    thread::scope(|scope| {
        for share in files.chunks(files.len().div_ceil(threads)) {
            scope.spawn(move || {
                for file in share {
                    is_faithful(&file.source, &Reaches::default(), formatted);
                }
            });
        }
    });
}

#[test]
#[should_panic(expected = "does not hold for this input")]
fn a_formatter_that_forgets_the_notes_is_refuted() {
    let markup = repository_markup();
    judge(
        512,
        &STATES_OF_MARKUP,
        |edited| apply(edited, &markup),
        |source| {
            let formatted = formatted(source)?;
            let kept = formatted
                .lines()
                .filter(|line| !line.trim_start().starts_with("//"));
            Some(kept.map(|line| format!("{line}\n")).collect())
        },
    );
}

/// [`formatted`], with each zone of Rust of what it makes put through `change`, which is given what the zone was as well.
fn with_zones(source: &str, change: impl Fn(&str, &str) -> String) -> Option<String> {
    let mut formatted = formatted(source)?;
    for (was, is) in zones(source).iter().zip(zones(&formatted)) {
        let (was, is) = (was.trim_end(), is.trim_end());
        if !is.is_empty() {
            formatted = formatted.replacen(is, &change(was, is), 1);
        }
    }
    Some(formatted)
}

fn some_rust() -> String {
    "[logic]\nif a  && b != &c {\n    held(move |d| (d, e)..=f);\n}\n".to_owned()
}

#[test]
fn a_formatter_that_changes_an_operator_of_the_rust_is_refuted() {
    for (operator, other) in [
        (" != ", " == "),
        (" && ", " || "),
        ("&c", "c"),
        ("move ", ""),
        ("..=", ".."),
        ("(d, e)", "(e, d)"),
        ("(d, e)", "d"),
    ] {
        let raised = catch_unwind(|| {
            is_faithful(&some_rust(), &Reaches::default(), |source| {
                with_zones(source, |_, is| is.replace(operator, other))
            });
        });
        let raised = raised.expect_err("a formatter that changes what the Rust says passed");
        let message = raised.downcast_ref::<String>().expect("the law's report");
        assert!(message.contains("another tree"), "{message}");
    }
}

#[test]
#[should_panic(expected = "Rust left as it was")]
fn a_formatter_that_leaves_the_rust_alone_is_refuted() {
    is_faithful(&some_rust(), &Reaches::default(), |source| {
        with_zones(source, |was, _| was.to_owned())
    });
}

/// What the code of a text may be made of, whichever of the quotes, braces and backslashes of Rust it has.
const CODE: [&str; 14] = [
    "x",
    "$x.len()",
    r#"t!("key", name = "Ada")"#,
    r#"f("a\nb\t\\")"#,
    r#"f("say \"hi\"")"#,
    r#"f("} { \" }")"#,
    r"f('\n', '\'', '\\', '}')",
    r"f(b'\\')",
    r#"f(r"\d\")"#,
    r##"f(r#"a " } b"#)"##,
    r#"f("\u{e9}é")"#,
    "g::<&'static str>()",
    r#"if x { "a" } else { "b" }"#,
    "x /* } */",
];

/// A text written with its code escaped as the words around it are, which every quote and backslash of it once had to be, is written as the code alone reads, whatever the code is.
#[test]
fn whatever_code_a_text_was_given_escaped_is_written_plain_and_stays_so() {
    let words = prop_oneof![Just(""), Just(" and "), Just(r#"\n\"a\" "#), Just("{{b}} ")];
    let code = (0..CODE.len()).prop_map(|at| CODE[at]);
    law(512, collection::vec((words, code), 1..4), |parts| {
        let text = |written: &dyn Fn(&str) -> String| -> String {
            let inside = parts
                .iter()
                .map(|(words, code)| format!("{words}{{{}}}", written(code)));
            format!("[view]\ntext \"{}\" bold\n", inside.collect::<String>())
        };
        let plain = text(&str::to_string);
        let escaped = text(&|code| view::escape_rsx_string(code));
        assert_eq!(formatted(&escaped).as_ref(), Some(&plain), "{escaped}");
        assert_eq!(formatted(&plain).as_ref(), Some(&plain));
    });
}
