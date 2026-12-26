//! Bakes the syntaxes the plugin ships, and holds the ones checked in to what they are made of: `UPDATE_GRAMMARS=1 cargo test -p telar-grammars bake` writes them again, with `languages.rs` and the licenses.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use syntect::parsing::syntax_definition::{
    Context, ContextId, ContextReference, MatchOperation, MatchPattern, Pattern, SyntaxDefinition,
};
use syntect::parsing::{ClearAmount, ParseState, Scope, ScopeStack, ScopeStackOp, SyntaxSet};
use telar_components::TokenKind;

use crate::ink::Ink;

/// What a language is offered as: its function, the syntax that reads it, the names it goes by besides the endings of its files, the one shown first, and how many lines of it take some 4 ms to read in a browser.
struct Offer {
    function: &'static str,
    syntax: &'static str,
    names: &'static [&'static str],
    lines_per_frame: usize,
    is_common: bool,
}

const fn common(
    function: &'static str,
    syntax: &'static str,
    names: &'static [&'static str],
    lines_per_frame: usize,
) -> Offer {
    Offer {
        function,
        syntax,
        names,
        lines_per_frame,
        is_common: true,
    }
}

const fn other(
    function: &'static str,
    syntax: &'static str,
    names: &'static [&'static str],
    lines_per_frame: usize,
) -> Offer {
    Offer {
        is_common: false,
        ..common(function, syntax, names, lines_per_frame)
    }
}

/// The languages with a name, or a number of lines, of their own. Every other one goes by the name of its syntax.
const OFFERS: &[Offer] = &[
    common(
        "bash",
        "Bourne Again Shell (bash)",
        &["bash", "sh", "shell", "zsh", "shellscript"],
        80,
    ),
    common("css", "CSS", &["css"], 60),
    common("diff", "Diff", &["diff", "patch"], 200),
    common("go", "Go", &["go", "golang"], 40),
    common("html", "HTML", &["html"], 40),
    common(
        "javascript",
        "JavaScript",
        &["javascript", "js", "node"],
        25,
    ),
    common("json", "JSON", &["json", "jsonc", "json5"], 400),
    common("python", "Python", &["python", "py", "python3"], 35),
    common("sql", "SQL", &["sql"], 50),
    common("toml", "TOML", &["toml"], 400),
    common("tsx", "TypeScriptReact", &["tsx"], 25),
    common("typescript", "TypeScript", &["typescript", "ts"], 25),
    common("yaml", "YAML", &["yaml", "yml"], 12),
    other("batch", "Batch File", &["batch"], REST),
    other("c", "C", &["c"], REST),
    other("c_sharp", "C#", &["c#", "csharp", "cs"], REST),
    other("cpp", "C++", &["c++", "cpp"], REST),
    other("dockerfile", "Dockerfile", &["dockerfile", "docker"], REST),
    other("f_sharp", "F#", &["f#", "fsharp"], REST),
    other("java", "Java", &["java"], REST),
    other("latex", "LaTeX", &["latex", "tex"], REST),
    other("makefile", "Makefile", &["makefile", "make"], REST),
    other("markdown", "Markdown", &["markdown", "md"], REST),
    other("objective_c", "Objective-C", &["objective-c", "objc"], REST),
    other(
        "objective_cpp",
        "Objective-C++",
        &["objective-c++", "objc++", "objcpp"],
        REST,
    ),
    other("ruby", "Ruby", &["ruby", "rb"], REST),
];

/// The lines a frame of a language nobody measured.
const REST: usize = 10;

/// Left out of what is offered: a block of code reads Rust by itself, and plain text has nothing to color.
const NOT_OFFERED: &[&str] = &["Plain Text", "Rust"];

/// What each scope says of its text, found by its longest beginning named here; one written `scope in language` counts only in that language, and before the rest.
const KINDS: &[(&str, Ink)] = {
    use TokenKind::*;
    const fn says(scope: &'static str, kind: TokenKind) -> (&'static str, Ink) {
        (scope, Ink::Says(kind))
    }
    &[
        says("comment", Comment),
        says("constant", Constant),
        says("constant.character", Escape),
        says("constant.numeric", Number),
        says("constant.other.placeholder", Escape),
        says("entity.name", Type),
        says("entity.name.constant", Constant),
        says("entity.name.enum", Type),
        says("entity.name.function", Function),
        says("entity.name.label", Constant),
        says("entity.name.section", Section),
        says("entity.name.tag", Tag),
        says("entity.name.tag in yaml", Property),
        says("entity.name.tag in toml", Property),
        says("entity.name.variable", Variable),
        says("entity.other.attribute-name", Attribute),
        says("entity.other.attribute-name.class in css", Class),
        says("entity.other.attribute-name.id in css", Class),
        says("entity.other.inherited-class", Type),
        says("invalid", Invalid),
        ("invalid.deprecated", Ink::Silent),
        says("keyword", Keyword),
        says("keyword.operator", Operator),
        says("keyword.operator.expression", Keyword),
        says("keyword.operator.logical in python", Keyword),
        says("keyword.operator.new", Keyword),
        says("keyword.operator.word", Keyword),
        says("keyword.other.unit", Number),
        says("markup.bold", Strong),
        says("markup.deleted", Deleted),
        says("markup.heading", Section),
        says("markup.inserted", Inserted),
        says("markup.italic", Emphasis),
        says("markup.raw", String),
        says("markup.underline.link", Link),
        says("meta.annotation", Attribute),
        says("meta.diff.header", Section),
        says("meta.diff.range", Section),
        says("meta.embedded", Plain),
        says("meta.interpolation", Plain),
        says("meta.mapping.key", Property),
        says("meta.template.expression", Plain),
        says("punctuation", Punctuation),
        says("punctuation.definition.annotation", Attribute),
        says("punctuation.definition.comment", Comment),
        says("punctuation.definition.entity", Escape),
        says("punctuation.definition.entity in css", Class),
        says("punctuation.definition.deleted", Deleted),
        says("punctuation.definition.heading", Section),
        says("punctuation.definition.inserted", Inserted),
        says("punctuation.definition.numeric", Number),
        says("punctuation.definition.string", String),
        says("punctuation.definition.variable", Variable),
        says("punctuation.separator.decimal", Number),
        says("punctuation.terminator.entity", Escape),
        says("source", Plain),
        says("storage", Keyword),
        says("string", String),
        says("support.class", Type),
        says("support.constant", Constant),
        says("support.function", Function),
        says("support.macro", Function),
        says("support.module", Type),
        says("support.type", Type),
        says("support.type.property-name", Property),
        says("support.variable", Variable),
        says("text", Plain),
        says("variable.annotation", Attribute),
        says("variable.function", Function),
        says("variable.language", Keyword),
        says("variable.other in shell", Variable),
        says("variable.other.constant", Constant),
        says("variable.other.member", Property),
        says("variable.other.property", Property),
        says("variable.parameter", Variable),
    ]
};

fn begins(scope: &str, beginning: &str) -> bool {
    let rest = scope.strip_prefix(beginning);
    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

fn ink_of(scope: &str) -> Ink {
    let fitting = KINDS.iter().filter_map(|(named, ink)| {
        let (beginning, language) = match named.split_once(" in ") {
            Some((beginning, language)) => (beginning, Some(language)),
            None => (*named, None),
        };
        let fits = begins(scope, beginning)
            && language.is_none_or(|language| scope.split('.').any(|atom| atom == language));
        fits.then_some(((language.is_some(), beginning.len()), *ink))
    });
    fitting
        .max_by_key(|(rank, _)| *rank)
        .map_or(Ink::Silent, |(_, ink)| ink)
}

fn inks(scopes: &[Scope]) -> Vec<u8> {
    let bytes = scopes
        .iter()
        .map(|scope| ink_of(&scope.to_string()).to_byte());
    bytes.collect()
}

/// A context by the places of its syntax and of itself in it.
type Place = (usize, usize);

fn place_of(id: ContextId) -> Place {
    let written = serde_json::to_value(id).expect("a place is two numbers");
    let part = |name: &str| written[name].as_u64().expect("a place is two numbers") as usize;
    (part("syntax_index"), part("context_index"))
}

/// Where `reference` leads; `None` for a syntax that is not in the set.
fn target(reference: &ContextReference) -> Option<Place> {
    reference.id().ok().map(place_of)
}

struct Source {
    definitions: Vec<SyntaxDefinition>,
    /// The contexts of each definition in the order their places count them, which is that of their names.
    contexts: Vec<Vec<Context>>,
    starts: Vec<Place>,
}

impl Source {
    fn new(set: &SyntaxSet) -> Self {
        let builder = set.clone().into_builder();
        let definitions = builder.syntaxes().to_vec();
        let mut contexts = Vec::new();
        let mut starts = Vec::new();
        for (syntax, definition) in definitions.iter().enumerate() {
            let named: BTreeMap<&String, &Context> = definition.contexts.iter().collect();
            let start = named.keys().position(|name| *name == "__start");
            starts.push((syntax, start.expect("a syntax starts somewhere")));
            contexts.push(named.into_values().cloned().collect());
        }
        Self {
            definitions,
            contexts,
            starts,
        }
    }

    fn context(&self, (syntax, context): Place) -> &Context {
        &self.contexts[syntax][context]
    }

    fn led_to(&self, place: Place) -> Vec<Place> {
        let context = self.context(place);
        let mut led: Vec<Place> = context.prototype.map(place_of).into_iter().collect();
        for pattern in &context.patterns {
            match pattern {
                Pattern::Include(reference) => led.extend(target(reference)),
                Pattern::Match(rule) => {
                    led.extend(rule.with_prototype.as_ref().and_then(target));
                    if let MatchOperation::Push(references) | MatchOperation::Set(references) =
                        &rule.operation
                    {
                        led.extend(references.iter().filter_map(target));
                    }
                }
            }
        }
        led
    }

    fn reached_from(&self, syntaxes: impl Iterator<Item = usize>) -> BTreeSet<Place> {
        let mut waiting: Vec<Place> = syntaxes.map(|syntax| self.starts[syntax]).collect();
        let mut reached = BTreeSet::new();
        while let Some(place) = waiting.pop() {
            if reached.insert(place) {
                waiting.extend(self.led_to(place));
            }
        }
        reached
    }
}

/// A baked syntax: its bytes, and the syntaxes it embeds in the order its bytes count them.
struct Baked {
    bytes: Vec<u8>,
    embeds: Vec<usize>,
}

struct Baker<'a> {
    source: &'a Source,
    syntax: usize,
    /// The contexts kept of every syntax: the start of each first, then the rest.
    kept: &'a BTreeMap<usize, Vec<usize>>,
    out: Vec<u8>,
    embeds: Vec<usize>,
}

impl Baker<'_> {
    fn number(&mut self, mut number: usize) {
        while number >= 0x80 {
            self.out.push((number & 0x7f) as u8 | 0x80);
            number >>= 7;
        }
        self.out.push(number as u8);
    }

    fn bytes(&mut self, bytes: &[u8]) {
        self.number(bytes.len());
        self.out.extend_from_slice(bytes);
    }

    fn reference(&mut self, (syntax, context): Place) {
        let place = if syntax == self.syntax {
            0
        } else {
            let known = self.embeds.iter().position(|embedded| *embedded == syntax);
            known.unwrap_or_else(|| {
                self.embeds.push(syntax);
                self.embeds.len() - 1
            }) + 1
        };
        self.number(place);
        let kept = self.kept[&syntax].iter().position(|kept| *kept == context);
        self.number(kept.expect("what is led to is kept"));
    }

    fn references(&mut self, references: &[ContextReference]) {
        let known: Vec<Place> = references.iter().filter_map(target).collect();
        self.number(known.len());
        for place in known {
            self.reference(place);
        }
    }

    fn context(&mut self, place: Place) {
        let context = self.source.context(place);
        self.number(usize::from(context.uses_backrefs));
        self.bytes(&inks(&context.meta_scope));
        self.bytes(&inks(&context.meta_content_scope));
        self.number(match context.clear_scopes {
            None => 0,
            Some(ClearAmount::All) => 1,
            Some(ClearAmount::TopN(count)) => count + 2,
        });
        let prelude = context.prototype.map(place_of).map_or(0, |(_, prelude)| {
            let kept = &self.kept[&place.0];
            kept.iter()
                .position(|kept| *kept == prelude)
                .expect("a prelude is kept")
                + 1
        });
        self.number(prelude);
        let entries: Vec<&Pattern> = context
            .patterns
            .iter()
            .filter(|pattern| !matches!(pattern, Pattern::Include(to) if target(to).is_none()))
            .collect();
        self.number(entries.len());
        for entry in entries {
            match entry {
                Pattern::Include(reference) => {
                    self.number(0);
                    self.reference(target(reference).expect("the rest were left out"));
                }
                Pattern::Match(rule) => {
                    self.number(1);
                    self.rule(rule);
                }
            }
        }
    }

    fn rule(&mut self, rule: &MatchPattern) {
        self.bytes(rule.regex.regex_str().as_bytes());
        let opened: &[ContextReference] = match &rule.operation {
            MatchOperation::Push(opened) | MatchOperation::Set(opened) => opened,
            MatchOperation::Pop | MatchOperation::None => &[],
        };
        let groups = rule.captures.as_deref().unwrap_or_default();
        let is_recalled = opened.iter().chain(&rule.with_prototype).filter_map(target);
        let is_recalled = is_recalled.map(|place| self.source.context(place).uses_backrefs);
        let is_grouped = !groups.is_empty() || is_recalled.into_iter().any(|recalled| recalled);
        self.number(usize::from(rule.has_captures) | usize::from(is_grouped) << 1);
        self.bytes(&inks(&rule.scope));
        self.number(groups.len());
        for (group, scopes) in groups {
            self.number(*group);
            self.bytes(&inks(scopes));
        }
        match &rule.operation {
            MatchOperation::None => self.number(0),
            MatchOperation::Pop => self.number(1),
            MatchOperation::Push(opened) => {
                self.number(2);
                self.references(opened);
            }
            MatchOperation::Set(opened) => {
                self.number(3);
                self.references(opened);
            }
        }
        match rule.with_prototype.as_ref().and_then(target) {
            None => self.number(0),
            Some(place) => {
                self.number(1);
                self.reference(place);
            }
        }
    }
}

fn baked(source: &Source, syntax: usize, kept: &BTreeMap<usize, Vec<usize>>) -> Baked {
    let mut baker = Baker {
        source,
        syntax,
        kept,
        out: Vec::new(),
        embeds: Vec::new(),
    };
    baker.number(kept[&syntax].len());
    for context in &kept[&syntax] {
        baker.context((syntax, *context));
    }
    Baked {
        bytes: baker.out,
        embeds: baker.embeds,
    }
}

/// `name` as a function goes by it.
fn function_name(name: &str) -> String {
    let spelled = name.replace("++", "pp");
    let words = spelled
        .split(|letter: char| !letter.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_ascii_lowercase);
    let name = words.collect::<Vec<_>>().join("_");
    if name.starts_with(|first: char| first.is_ascii_digit()) {
        format!("syntax_{name}")
    } else {
        name
    }
}

/// A language as `languages.rs` writes it.
struct Language {
    function: String,
    title: String,
    names: Vec<String>,
    lines_per_frame: usize,
    is_common: bool,
    is_offered: bool,
    baked: Baked,
}

struct Shipped {
    languages: BTreeMap<usize, Language>,
}

impl Shipped {
    fn of(set: &SyntaxSet) -> Self {
        let source = Source::new(set);
        let offered: Vec<usize> = (0..source.definitions.len())
            .filter(|at| {
                let definition = &source.definitions[*at];
                !definition.hidden && !NOT_OFFERED.contains(&&*definition.name)
            })
            .collect();
        let mut kept: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (syntax, context) in source.reached_from(offered.iter().copied()) {
            let contexts = kept.entry(syntax).or_default();
            if source.starts[syntax] == (syntax, context) {
                contexts.insert(0, context);
            } else {
                contexts.push(context);
            }
        }
        let languages = kept.keys().map(|syntax| {
            let definition = &source.definitions[*syntax];
            let is_offered = offered.contains(syntax);
            let offer = OFFERS
                .iter()
                .find(|offer| is_offered && offer.syntax == definition.name);
            let mut names: Vec<String> = match offer {
                Some(offer) => offer.names.iter().map(|name| (*name).to_owned()).collect(),
                None => vec![definition.name.to_ascii_lowercase()],
            };
            for ending in &definition.file_extensions {
                if !names.iter().any(|name| name.eq_ignore_ascii_case(ending)) {
                    names.push(ending.clone());
                }
            }
            let language = Language {
                function: match offer {
                    Some(offer) => offer.function.to_owned(),
                    None if is_offered => function_name(&definition.name),
                    None => format!("held_{}", function_name(&definition.name)),
                },
                title: definition.name.clone(),
                names,
                lines_per_frame: offer.map_or(REST, |offer| offer.lines_per_frame),
                is_common: offer.is_some_and(|offer| offer.is_common),
                is_offered,
                baked: baked(&source, *syntax, &kept),
            };
            (*syntax, language)
        });
        Self {
            languages: languages.collect(),
        }
    }

    /// The offered ones by their functions, then the ones named in [`OFFERS`] with the first of them last, so a name two share goes to the one listed first.
    fn offered(&self) -> Vec<&Language> {
        let mut offered: Vec<&Language> = self
            .languages
            .values()
            .filter(|language| language.is_offered)
            .collect();
        offered.sort_by_key(|language| {
            let listed = OFFERS
                .iter()
                .rev()
                .position(|offer| offer.syntax == language.title);
            (listed, &language.function)
        });
        offered
    }

    fn languages_rs(&self) -> String {
        let mut out = String::from(
            "//! Every language by a function of its own. Written by `UPDATE_GRAMMARS=1 cargo test -p telar-grammars bake`, not by hand.\n\nuse telar_components::{Grammar, Grammars};\n\nuse crate::grammar;\nuse crate::syntax::Syntax;\n\n",
        );
        let offered = self.offered();
        let set = |languages: &[&&Language]| {
            languages.iter().fold(String::new(), |mut set, language| {
                let _ = write!(set, ".with({}())", language.function);
                set
            })
        };
        let common: Vec<_> = offered
            .iter()
            .filter(|language| language.is_common)
            .collect();
        let mut listed: Vec<&str> = common.iter().map(|language| &*language.title).collect();
        listed.sort_unstable();
        let _ = writeln!(
            out,
            "/// The languages most code is written in, beside the ones a block of code reads by itself: {}.\n#[rustfmt::skip]\npub fn common() -> Grammars {{ Grammars::default(){} }}\n",
            listed.join(", "),
            set(&common),
        );
        let _ = writeln!(
            out,
            "/// Every language of the plugin, beside the ones a block of code reads by itself. Several times the size of [`common`], which is what an application downloaded by its users wants.\n#[rustfmt::skip]\npub fn all() -> Grammars {{ Grammars::default(){} }}\n",
            set(&offered.iter().collect::<Vec<_>>()),
        );
        let mut by_function: Vec<&Language> = self.languages.values().collect();
        by_function.sort_by_key(|language| &language.function);
        for language in &by_function {
            if language.is_offered {
                let _ = writeln!(
                    out,
                    "/// {}.\npub fn {}() -> Grammar {{\n    grammar(&{})\n}}\n",
                    language.title.replace('[', "\\[").replace(']', "\\]"),
                    language.function,
                    language.function.to_uppercase(),
                );
            }
        }
        for language in &by_function {
            let embeds: String = language
                .baked
                .embeds
                .iter()
                .fold(String::new(), |mut all, at| {
                    let _ = write!(all, "&{}, ", self.languages[at].function.to_uppercase());
                    all
                });
            let _ = writeln!(
                out,
                "#[rustfmt::skip]\npub(crate) static {}: Syntax = Syntax {{ names: &{:?}, lines_per_frame: {}, baked: include_bytes!(\"../syntaxes/{}.bin\"), embeds: &[{}] }};",
                language.function.to_uppercase(),
                language.names,
                language.lines_per_frame,
                language.function,
                embeds.trim_end_matches(", "),
            );
        }
        out
    }

    fn files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut files = BTreeMap::new();
        for language in self.languages.values() {
            let path = PathBuf::from(format!("syntaxes/{}.bin", language.function));
            let clash = files.insert(path, language.baked.bytes.clone());
            assert!(clash.is_none(), "two syntaxes go by {}", language.function);
        }
        files.insert("src/languages.rs".into(), self.languages_rs().into_bytes());
        files.insert("LICENSES.md".into(), licenses().into_bytes());
        files
    }
}

/// The licenses of the syntaxes shipped and of the reader they were written for.
fn licenses() -> String {
    let mut out = String::from(
        "# Licenses\n\nWhat this plugin ships that was written by others. The syntaxes are baked from the ones `two-face` gathers, and reading a line follows `syntect`, both under the MIT license.\n\n",
    );
    for license in two_face::acknowledgement::listing().for_syntaxes() {
        license.write_md(&mut out);
        out.push('\n');
    }
    out
}

fn set() -> SyntaxSet {
    two_face::syntax::extra_newlines()
}

#[test]
fn what_is_shipped_is_baked_from_the_syntaxes_it_names() {
    let home = Path::new(env!("CARGO_MANIFEST_DIR"));
    let files = Shipped::of(&set()).files();
    if std::env::var_os("UPDATE_GRAMMARS").is_some() {
        std::fs::remove_dir_all(home.join("syntaxes")).ok();
        std::fs::create_dir_all(home.join("syntaxes")).expect("the syntaxes have a folder");
        for (path, bytes) in &files {
            std::fs::write(home.join(path), bytes).expect("the file is written");
        }
        return;
    }
    for (path, bytes) in &files {
        let shipped = std::fs::read(home.join(path)).unwrap_or_default();
        assert!(
            &shipped == bytes,
            "{} is not what is baked now: UPDATE_GRAMMARS=1 writes it again",
            path.display()
        );
    }
}

/// The kind of each byte of `code`, as the engine the syntaxes were written for reads them.
fn kinds_expected(set: &SyntaxSet, syntax: &str, code: &str) -> Vec<TokenKind> {
    let syntax = set
        .find_syntax_by_name(syntax)
        .expect("a syntax of the set");
    let mut state = ParseState::new(syntax);
    let mut scopes = ScopeStack::new();
    let mut kinds = Vec::new();
    for line in code.split_inclusive('\n') {
        let whole = format!("{}\n", line.trim_end_matches('\n'));
        let mut at = 0;
        for (end, op) in state.parse_line(&whole, set).expect("the line is read") {
            if end > at {
                kinds.resize(kinds.len() + end - at, kind_of(&scopes));
                at = end;
            }
            if !matches!(op, ScopeStackOp::Noop) {
                scopes.apply(&op).expect("scopes open and close in order");
            }
        }
        kinds.resize(kinds.len() + whole.len() - at, kind_of(&scopes));
        if !line.ends_with('\n') {
            kinds.pop();
        }
    }
    kinds
}

fn kind_of(scopes: &ScopeStack) -> TokenKind {
    scopes
        .as_slice()
        .iter()
        .fold(TokenKind::Plain, |around, scope| {
            ink_of(&scope.to_string()).over(around)
        })
}

#[test]
fn a_code_is_read_as_the_engine_the_syntaxes_were_written_for_reads_it() {
    let set = set();
    for (syntax, grammar, code) in crate::tests::SAMPLES {
        let found = crate::tests::kinds(grammar, code);
        let expected = kinds_expected(&set, syntax, code);
        let differs = (0..code.len()).find(|at| {
            let is_break = matches!(code.as_bytes()[*at], b'\n');
            !is_break && found[*at] != expected[*at]
        });
        if let Some(at) = differs {
            panic!(
                "{syntax}: byte {at} is {:?} and not {:?}, before {:?}",
                found[at],
                expected[at],
                code[at..].chars().take(40).collect::<String>()
            );
        }
    }
}
