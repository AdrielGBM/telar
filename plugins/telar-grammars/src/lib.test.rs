use super::*;
use crate::languages as l;
use telar_components::{CodeLanguage, Grammars};

const TYPESCRIPT: &str = "import { a } from './a';\n/* two\n lines */\nexport class Box<T> extends Base {\n  private count = 0x1f;\n  get(name: string): Promise<T | null> {\n    const word = `n ${this.count + 1} \\n`;\n    return fetch(word, /a+b/g); // done\n  }\n}\n";
const JAVASCRIPT: &str = "async function load(url, { retry = 3 } = {}) {\n  const it = await fetch(`${url}/x?${retry}`);\n  if (it.ok !== true) throw new Error('no \\'way\\'');\n  return items.map((x) => x * 1.5e3);\n}\n";
const PYTHON: &str = "@cached\nclass Box(Base):\n    \"\"\"Doc\n    more.\"\"\"\n    def get(self, name: str = 'a') -> int:\n        # note\n        return f\"{name!r} {len(name)}\" if name is not None else 0x1F\n";
const BASH: &str = "#!/bin/bash\n# note\nset -euo pipefail\nfor f in *.txt; do\n  echo \"a $f ${HOME:-x}\" | grep -v 'b' > out && cat <<EOF\ntext $f\nEOF\ndone\n";
const JSON: &str = "{\n  \"name\": \"a\\n\",\n  \"count\": -1.5e3,\n  \"all\": [true, null]\n}\n";
const YAML: &str = "# note\nname: a b\non:\n  push: { branches: [main, 'dev'] }\nrun: |\n  one\n  two\ncount: 12\nis: true\n";
const TOML: &str = "# note\n[package]\nname = \"a\"\ncount = 12\nis = true\nlist = [\"a\", 'b']\n";
const HTML: &str = "<!doctype html>\n<!-- note -->\n<p class=\"a\">One &amp; two</p>\n<style>\n.card { color: red; }\n</style>\n<script>\nconst a = 1;\n</script>\n";
const CSS: &str = "/* note */\n@media (min-width: 40rem) {\n  .card:hover > #id a { color: #fff; margin: 0 auto; width: calc(100% - 2px); }\n}\n";
const SQL: &str = "-- note\nSELECT a, count(*) AS n FROM users WHERE name = 'it''s' AND id > 10 ORDER BY n DESC;\n";
const GO: &str = "package main\n\nimport \"fmt\"\n\n// note\nfunc main() {\n\tx := []int{1, 2}\n\tfmt.Printf(\"%d\\n\", len(x))\n\tif x == nil { return }\n}\n";
const DIFF: &str = "--- a/x\n+++ b/x\n@@ -1,2 +1,2 @@\n same\n-old\n+new\n";
const TSX: &str = "const A = ({ n }: Props) => (\n  <Card title=\"a\" onPress={() => go(n)}>\n    {n > 1 ? <b>many</b> : 'one'}\n  </Card>\n);\n";
const RUBY: &str = "class A < B\n  def get(name)\n    text = <<~SQL\n      select #{name}\n    SQL\n    text\n  end\nend\n";

/// A code of each common language, and of one that remembers what opened a text, by the name of its syntax.
pub(crate) const SAMPLES: [(&str, &Syntax, &str); 14] = [
    ("TypeScript", &l::TYPESCRIPT, TYPESCRIPT),
    ("JavaScript", &l::JAVASCRIPT, JAVASCRIPT),
    ("Python", &l::PYTHON, PYTHON),
    ("Bourne Again Shell (bash)", &l::BASH, BASH),
    ("JSON", &l::JSON, JSON),
    ("YAML", &l::YAML, YAML),
    ("TOML", &l::TOML, TOML),
    ("HTML", &l::HTML, HTML),
    ("CSS", &l::CSS, CSS),
    ("SQL", &l::SQL, SQL),
    ("Go", &l::GO, GO),
    ("Diff", &l::DIFF, DIFF),
    ("TypeScriptReact", &l::TSX, TSX),
    ("Ruby", &l::RUBY, RUBY),
];

/// The kind of each byte of `code`.
pub(crate) fn kinds(syntax: &'static Syntax, code: &str) -> Vec<TokenKind> {
    kinds_of(&Baked(syntax), code)
}

fn kinds_of(highlighter: &impl Highlighter, code: &str) -> Vec<TokenKind> {
    let mut kinds = vec![TokenKind::Plain; code.len()];
    for span in Tokens::of(highlighter, code).spans() {
        kinds[span.range.clone()].fill(span.kind);
    }
    kinds
}

/// Holds the kind of each of `words`, the first time it is written in `code` after the ones before it.
#[track_caller]
fn reads(syntax: &'static Syntax, code: &str, words: &[(&str, TokenKind)]) {
    let kinds = kinds(syntax, code);
    let mut from = 0;
    for (word, kind) in words {
        let at = from
            + code[from..]
                .find(word)
                .expect("the word is written further on");
        from = at + word.len();
        for (letter, found) in word.bytes().zip(&kinds[at..from]) {
            assert!(
                found == kind || letter == b'\n',
                "{word:?} is {found:?} and not {kind:?}"
            );
        }
    }
}

use TokenKind::*;

#[test]
fn typescript_is_colored() {
    reads(
        &l::TYPESCRIPT,
        TYPESCRIPT,
        &[
            ("import", Keyword),
            ("'./a'", String),
            ("/* two\n lines */", Comment),
            ("export", Keyword),
            ("class", Keyword),
            ("Box", Type),
            ("private", Keyword),
            ("0x1f", Number),
            ("get", Function),
            ("string", Type),
            ("const", Keyword),
            ("n ", String),
            ("this", Keyword),
            ("+", Operator),
            ("1", Number),
            ("\\n", Escape),
            ("return", Keyword),
            ("fetch", Function),
            ("// done", Comment),
        ],
    );
}

#[test]
fn javascript_is_colored() {
    reads(
        &l::JAVASCRIPT,
        JAVASCRIPT,
        &[
            ("async", Keyword),
            ("function", Keyword),
            ("load", Function),
            ("3", Number),
            ("await", Keyword),
            ("fetch", Function),
            ("/x?", String),
            ("true", Constant),
            ("'no ", String),
            ("\\'", Escape),
            ("1.5e3", Number),
        ],
    );
}

#[test]
fn python_is_colored() {
    reads(
        &l::PYTHON,
        PYTHON,
        &[
            ("cached", Attribute),
            ("class", Keyword),
            ("Box", Type),
            ("def", Keyword),
            ("get", Function),
            ("'a'", String),
            ("# note", Comment),
            ("return", Keyword),
            ("len", Function),
            ("if", Keyword),
            ("None", Constant),
            ("0x1F", Number),
        ],
    );
}

#[test]
fn a_shell_is_colored() {
    reads(
        &l::BASH,
        BASH,
        &[
            ("# note", Comment),
            ("for", Keyword),
            ("echo", Function),
            ("\"a ", String),
            ("f", Variable),
            ("HOME", Variable),
            ("'b'", String),
        ],
    );
}

#[test]
fn data_is_colored_with_its_keys_apart_from_its_values() {
    reads(
        &l::JSON,
        JSON,
        &[
            ("\"name\"", Property),
            ("\"a", String),
            ("\\n", Escape),
            ("\"count\"", Property),
            ("-1.5e3", Number),
            ("true", Constant),
            ("null", Constant),
        ],
    );
    reads(
        &l::YAML,
        YAML,
        &[
            ("# note", Comment),
            ("name", Property),
            ("a b", String),
            ("push", Property),
            ("'dev'", String),
            ("run", Property),
            ("one\n  two", String),
            ("12", Number),
            ("true", Constant),
        ],
    );
    reads(
        &l::TOML,
        TOML,
        &[
            ("# note", Comment),
            ("name", Property),
            ("\"a\"", String),
            ("12", Number),
            ("true", Constant),
        ],
    );
}

#[test]
fn a_page_is_colored_with_what_it_holds_in_its_own_language() {
    reads(
        &l::HTML,
        HTML,
        &[
            ("<!-- note -->", Comment),
            ("p", Tag),
            ("class", Attribute),
            ("\"a\"", String),
            ("&amp;", Escape),
            ("style", Tag),
            (".card", Class),
            ("color", Property),
            ("script", Tag),
            ("const", Keyword),
            ("1", Number),
        ],
    );
    reads(
        &l::CSS,
        CSS,
        &[
            ("/* note */", Comment),
            (".card", Class),
            ("a", Tag),
            ("color", Property),
            ("0", Number),
            ("calc", Function),
        ],
    );
}

#[test]
fn a_query_and_a_program_are_colored() {
    reads(
        &l::SQL,
        SQL,
        &[
            ("-- note", Comment),
            ("SELECT", Keyword),
            ("count", Function),
            ("FROM", Keyword),
            ("10", Number),
            ("DESC", Keyword),
        ],
    );
    reads(
        &l::GO,
        GO,
        &[
            ("package", Keyword),
            ("\"fmt\"", String),
            ("// note", Comment),
            ("func", Keyword),
            ("main", Function),
            ("int", Type),
            ("Printf", Function),
            ("%d", Escape),
            ("nil", Constant),
            ("return", Keyword),
        ],
    );
}

#[test]
fn a_change_is_colored_by_what_it_adds_and_removes() {
    reads(&l::DIFF, DIFF, &[("-old", Deleted), ("+new", Inserted)]);
}

/// Reads on from a place told, as a block of code does when what is below changed.
struct From {
    syntax: &'static Syntax,
    at: usize,
    state: Rc<State>,
}

impl Highlighter for From {
    type State = Rc<State>;

    fn names(&self) -> &[&str] {
        self.syntax.names
    }

    fn start(&self) -> Rc<State> {
        Rc::clone(&self.state)
    }

    fn lines_per_frame(&self) -> usize {
        self.syntax.lines_per_frame
    }

    fn read(
        &self,
        code: &str,
        at: usize,
        state: Rc<State>,
        out: &mut Tokens<Rc<State>>,
    ) -> Reading {
        Baked(self.syntax).read(code, at.max(self.at), state, out)
    }
}

#[test]
fn a_code_that_grows_is_read_on_from_any_place_told_as_it_is_read_whole() {
    for (name, syntax, code) in SAMPLES {
        let whole = kinds(syntax, code);
        for cut in (0..=code.len()).step_by(11) {
            for (at, state) in Tokens::of(&Baked(syntax), &code[..cut]).places() {
                let from = From {
                    syntax,
                    at: *at,
                    state: Rc::clone(state),
                };
                assert_eq!(
                    kinds_of(&from, code)[*at..],
                    whole[*at..],
                    "{name}, cut at {cut} and read from {at}"
                );
            }
        }
    }
}

#[test]
fn the_ends_of_lines_a_file_was_written_with_change_no_color() {
    for (name, syntax, code) in SAMPLES {
        let written = code.replace('\n', "\r\n");
        let kept: Vec<TokenKind> = kinds(syntax, &written)
            .into_iter()
            .zip(written.bytes())
            .filter(|(_, byte)| !matches!(byte, b'\r' | b'\n'))
            .map(|(kind, _)| kind)
            .collect();
        let expected: Vec<TokenKind> = kinds(syntax, code)
            .into_iter()
            .zip(code.bytes())
            .filter(|(_, byte)| *byte != b'\n')
            .map(|(kind, _)| kind)
            .collect();
        assert_eq!(kept, expected, "{name}");
    }
}

#[test]
fn a_line_too_long_to_be_read_by_anybody_stays_plain_and_the_rest_is_colored() {
    let long = "x".repeat(LONGEST_LINE + 1);
    let code = format!("const a = 1;\n{long}\nconst b = 2;\n");
    let kinds = kinds(&l::TYPESCRIPT, &code);
    assert_eq!(kinds[0], Keyword);
    let after = code.rfind("const").expect("the last line");
    assert!(kinds[13..after].iter().all(|kind| *kind == Plain));
    assert_eq!(kinds[after], Keyword);
}

#[test]
fn a_text_made_to_exhaust_a_reader_is_read_to_its_end() {
    let hostile = [
        "(".repeat(4_000),
        "`${".repeat(1_300),
        "<a ".repeat(1_300),
        "a: ".repeat(1_300),
        "\\".repeat(4_000),
        "{[".repeat(2_000),
    ];
    for (name, syntax, _) in SAMPLES {
        for text in &hostile {
            let code = format!("{text}\n{text}\n");
            assert_eq!(kinds(syntax, &code).len(), code.len(), "{name}");
        }
    }
}

#[test]
fn a_language_is_found_by_the_names_it_goes_by() {
    let common = common();
    for name in [
        "ts",
        "TypeScript",
        "js",
        "py",
        "sh",
        "bash",
        "yml",
        "golang",
        "tsx",
    ] {
        assert_ne!(common.find(name), CodeLanguage::Plain, "{name}");
    }
    assert_eq!(common.find("rust"), CodeLanguage::Rust);
    assert_eq!(common.find("haskell"), CodeLanguage::Plain);
    let all = all();
    for (name, shown) in [("hs", "haskell"), ("h", "c"), ("cs", "c#"), ("rs", "rust")] {
        match all.find(name) {
            CodeLanguage::Grammar(grammar) => assert_eq!(grammar.names()[0], shown),
            CodeLanguage::Rust => assert_eq!(shown, "rust"),
            other => panic!("{name} is read as {other:?}"),
        }
    }
    assert_eq!(Grammars::default().find("ts"), CodeLanguage::Plain);
}
