//! The safety net: every `.rsx` in the workspace transpiled into a committed snapshot of the generated Rust *and* of its source map, so a refactor of the transpiler has to declare what it changed.
//!
//! The map is snapshotted beside the code because a refactor can leave the output byte-identical and still ruin the column mapping — and a wrong column is a diagnostic pointing at the wrong text, which is worse than none. Snapshotting only the Rust would let that through silently.
//!
//! Run with `UPDATE_GOLDEN=1` to rewrite the snapshots after a deliberate change, then read the diff.

// The corpus is transpiled, not merely placed, so there is nothing here to check in a build that carries no transpiler.
#![cfg(feature = "transpile")]

use std::path::{Path, PathBuf};

use proc_macro2::{TokenStream, TokenTree};
use telar_project::BuildFlavor;
use telar_transpiler::{GeneratedFile, PackageOptions, RsxSpan, SourceMap, TranspiledSource};

/// One package whose `src/` tree the harness transpiles. The theme is not listed: it used to be, copied out of each `app!` invocation by hand, and a copy of the one thing that decides whether `use_theme::<T>()` is typed at all is a copy that can be wrong while every snapshot passes. It is resolved the same way the editor resolves it now.
struct Project {
    name: &'static str,
    manifest: &'static str,
}

const PROJECTS: &[Project] = &[
    Project {
        name: "sandbox",
        manifest: "apps/sandbox",
    },
    Project {
        name: "landing",
        manifest: "apps/landing",
    },
    Project {
        name: "rsx-fixture",
        manifest: "plugins/telar-rsx-fixture",
    },
];

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .expect("crates/tools/telar-transpiler is three levels below the workspace root")
        .to_path_buf()
}

fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("golden")
}

/// What `run` makes of the options one package is built with: the same baked artifact, the same theme and prelude.
fn with_options<R>(
    project: &Project,
    flavor: BuildFlavor,
    run: impl FnOnce(&PackageOptions<'_>) -> R,
) -> R {
    let manifest = workspace_root().join(project.manifest);
    let src_dir = manifest.join("src");
    let telar = telar_project::TelarManifest::load(&manifest)
        .unwrap_or_else(|e| panic!("{} has no readable telar.toml: {e}", project.name))
        .telar;
    let assets = telar_project::AssetContext::load(&manifest, &telar, env!("CARGO_PKG_VERSION"));
    // Without it every `src:"…"` snapshots as a `compile_error!` telling you to bake — a diff that says nothing about the transpiler, over a snapshot that would then be wrong for everyone who did bake.
    assert!(
        assets.index().is_some(),
        "{} has no usable baked asset artifact — run `cargo run -p cargo-telar -- bake` first",
        project.name
    );
    let theme_type = telar_transpiler::resolve_theme_type(&manifest, &telar);
    assert!(
        theme_type.is_some() || telar.library,
        "{} names no theme and is no `[telar] library`, whose `$theme` reads the shared tokens — `use_theme::<T>()` would snapshot untyped, which is not what its build compiles",
        project.name
    );

    run(&PackageOptions {
        src_dir: &src_dir,
        theme_type: theme_type.as_deref(),
        assets: Some(&assets),
        prelude: telar.prelude(),
        library: telar.library,
        flavor,
    })
}

/// Transpiles one package exactly the way `app!` does — the same walk, the same component names and the same options — because it calls the same function the macro calls. Nothing is written: the snapshots are compared against what a build *would* produce, not against what one left behind.
fn transpile_project(project: &Project) -> Vec<GeneratedFile> {
    let files = with_options(
        project,
        BuildFlavor::Plain,
        telar_transpiler::transpile_package,
    )
    .unwrap_or_else(|e| panic!("{} failed to transpile: {e}", project.name));
    assert!(
        !files.is_empty(),
        "{} has no .rsx files — the harness would pass by covering nothing",
        project.name
    );
    files
}

/// The source map as a reviewable snapshot: one line per generated line, and the verbatim expression spans with the `.rsx` text they claim to cover.
///
/// Deliberately not the JSON the `.rs.map` sidecar carries. That form is one line, so a diff over it says only "the map changed" — and the whole reason for snapshotting the map is to be told *which* line stopped pointing where it did. Quoting the covered source text is what makes a shifted span self-evident.
fn render_map(out: &TranspiledSource, rsx_source: &str) -> String {
    let mut text = String::new();
    text.push_str("# generated line -> rsx line (1-based; '.' means transpiler-injected)\n");
    for (gen_line, origin) in out.source_map.iter().enumerate() {
        match origin {
            Some(rsx_line) => text.push_str(&format!("{}\t{}\n", gen_line + 1, rsx_line + 1)),
            None => text.push_str(&format!("{}\t.\n", gen_line + 1)),
        }
    }
    text.push_str("\n# verbatim expression spans: rsx[start..end] -> gen[start] `source text`\n");
    for span in &out.expr_spans {
        let start = span.rsx_start as usize;
        let end = start + span.len as usize;
        let covered = rsx_source.get(start..end).unwrap_or("<out of bounds>");
        text.push_str(&format!(
            "{start}..{end}\t{}\t`{covered}`\n",
            span.gen_start
        ));
    }
    text
}

/// Compares `actual` against the snapshot at `path`, or rewrites it under `UPDATE_GOLDEN=1`. Collects the failure instead of panicking so one run reports every drifted file rather than the first.
fn check(path: &Path, actual: &str, failures: &mut Vec<String>) {
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("cannot create the golden directory");
        }
        std::fs::write(path, actual)
            .unwrap_or_else(|e| panic!("cannot write {}: {e}", path.display()));
        return;
    }
    let Ok(expected) = std::fs::read_to_string(path) else {
        failures.push(format!(
            "{}: no snapshot (run with UPDATE_GOLDEN=1)",
            path.display()
        ));
        return;
    };
    if expected != actual {
        failures.push(format!(
            "{}\n{}",
            path.display(),
            first_diff(&expected, actual)
        ));
    }
}

/// The first differing line with a little context, which is what a reader needs to judge a drift. The full diff is one `UPDATE_GOLDEN=1` and a `git diff` away, and reproducing a diff engine here would be a second implementation of something the reader already has.
fn first_diff(expected: &str, actual: &str) -> String {
    let (want, got): (Vec<_>, Vec<_>) = (expected.lines().collect(), actual.lines().collect());
    for (i, (w, g)) in want.iter().zip(got.iter()).enumerate() {
        if w != g {
            return format!("  line {}:\n  - {w}\n  + {g}", i + 1);
        }
    }
    format!(
        "  same prefix, different length: {} snapshot lines vs {} generated",
        want.len(),
        got.len()
    )
}

/// The shape of the generated code, paired with the number that declares which `telar` can compile it.
///
/// [`telar_project::BUILD_ARTIFACT_FORMAT`] is what lets one installed CLI serve projects pinning different `telar` versions: same format means compatible, whatever the versions say. It is *declared*, not derived — a digest cannot tell a cosmetic rewrite from one that reaches for an API an older `telar` never had, and deriving it from the output would refuse both alike, which is the one failure a matching CLI has to be installed to clear.
///
/// So the digest does not decide; it makes the decision unskippable. Any change to the corpus lands here beside the current format, and updating this file is where someone has to answer whether the format moves with it.
fn render_shape(corpus: &str) -> String {
    format!(
        "# The generated code changed if this digest did. When it does, decide whether an older `telar` can still compile the new shape: if it cannot, bump BUILD_ARTIFACT_FORMAT before updating this.\nBUILD_ARTIFACT_FORMAT = {}\ncorpus digest = {}\n",
        telar_project::BUILD_ARTIFACT_FORMAT,
        telar_project::content_hash(corpus.as_bytes())
    )
}

#[test]
fn generated_rust_and_source_maps_match_the_snapshots() {
    let mut failures = Vec::new();
    let mut covered = 0usize;
    let mut corpus = String::new();

    for project in PROJECTS {
        for file in transpile_project(project) {
            let source = std::fs::read_to_string(&file.rsx_path).unwrap_or_default();
            let base = golden_dir().join(project.name).join(&file.rel_out);
            check(&base, &file.source.rust_code, &mut failures);
            check(
                &base.with_extension("rs.map"),
                &render_map(&file.source, &source),
                &mut failures,
            );
            corpus.push_str(&file.source.rust_code);
            covered += 1;
        }
    }
    check(
        &golden_dir().join("shape.txt"),
        &render_shape(&corpus),
        &mut failures,
    );

    assert!(
        covered >= 39,
        "the harness covered only {covered} files — the corpus lost coverage rather than the snapshots passing"
    );
    assert!(
        failures.is_empty(),
        "{} snapshot(s) drifted:\n\n{}",
        failures.len(),
        failures.join("\n\n")
    );
}

/// `source` with each statement of its `[logic]` on one line, its attributes included: what an author writes before the formatter breaks it. One holding a comment or an open string stays as it is, since joined it would say something else.
fn on_one_line(source: &str) -> String {
    let mut out = String::new();
    let mut statement: Vec<&str> = Vec::new();
    let mut is_logic = false;
    let flush = |statement: &mut Vec<&str>| {
        let stays = |line: &&str| line.contains("//") || line.matches('"').count() % 2 == 1;
        let text = match statement.len() == 1 || statement.iter().any(stays) {
            true => statement.join("\n"),
            false => {
                let lines: Vec<&str> = statement.iter().map(|line| line.trim()).collect();
                lines.join(" ")
            }
        };
        statement.clear();
        text
    };
    for line in source.lines() {
        let is_attributed = statement
            .first()
            .is_some_and(|first| first.starts_with("#["))
            && statement.last().is_some_and(|last| last.ends_with(']'));
        let continues = is_logic
            && !statement.is_empty()
            && !line.is_empty()
            && (is_attributed || line.starts_with([' ', '}', ')', ']', '>']));
        if !continues && !statement.is_empty() {
            out.push_str(&flush(&mut statement));
            out.push('\n');
        }
        if line.starts_with('[') {
            is_logic = line.trim_end() == "[logic]";
        }
        statement.push(line);
    }
    out.push_str(&flush(&mut statement));
    out.push('\n');
    out
}

/// The words of some Rust, with nothing of how they are laid out: neither the spaces, nor the comma the formatter leaves after the last item of a list it breaks, nor what a preview quotes of its source and where from.
fn words(code: &str) -> Vec<String> {
    fn walk(tokens: TokenStream, out: &mut Vec<String>) {
        let mut tokens = tokens.into_iter().peekable();
        while let Some(token) = tokens.next() {
            match token {
                TokenTree::Group(group) => {
                    out.push(format!("{:?}", group.delimiter()));
                    walk(group.stream(), out);
                    out.push("end".to_string());
                }
                TokenTree::Punct(comma) if comma.as_char() == ',' && tokens.peek().is_none() => {}
                token => out.push(token.to_string()),
            }
        }
    }
    let unplaced: Vec<&str> = code
        .lines()
        .filter(|line| {
            let line = line.trim_start();
            !line.starts_with(".location(") && !line.starts_with(".source(")
        })
        .collect();
    let tokens = unplaced.join("\n").parse();
    let mut out = Vec::new();
    walk(
        tokens.expect("the generated code is made of tokens"),
        &mut out,
    );
    out
}

/// The formatter breaks what an author writes on one line, so a transpiler that read any of it by its lines would refuse, or build otherwise, a file it had compiled.
#[test]
fn what_the_formatter_writes_generates_the_code_of_what_it_was_given() {
    let mut broken = 0;
    for project in PROJECTS {
        for file in transpile_project(project) {
            let source = std::fs::read_to_string(&file.rsx_path).expect("the file just transpiled");
            let given = on_one_line(&source);
            let written = telar_transpiler::format::format_document(&given)
                .unwrap_or_else(|e| panic!("{}: {e}", file.rsx_path.display()));
            assert_eq!(written.left, [], "{}", file.rsx_path.display());
            let written = written.source;
            broken += usize::from(written.lines().count() > given.lines().count());
            for flavor in [BuildFlavor::Plain, BuildFlavor::Hot] {
                let [given, written] = [&given, &written].map(|source| {
                    with_options(project, flavor, |options| {
                        telar_transpiler::transpile_buffer(&file.rsx_path, source, options)
                    })
                    .map(|out| words(&out.rust_code))
                    .unwrap_or_else(|e| panic!("{}: {e}", file.rsx_path.display()))
                });
                let parted = given.iter().zip(&written).position(|(a, b)| a != b);
                let from = |words: &[String]| {
                    let rest = words.iter().skip(parted.unwrap_or(0)).take(12);
                    rest.cloned().collect::<Vec<_>>().join(" ")
                };
                assert!(
                    given == written,
                    "{}: formatted, it generates `{}` where it was given `{}`",
                    file.rsx_path.display(),
                    from(&written),
                    from(&given),
                );
            }
        }
    }
    assert!(
        broken >= 50,
        "the formatter broke a line of only {broken} files, so little was put to the test"
    );
}

/// What `cargo telar check` and the editor both rest on: a span of generated Rust, handed back through [`SourceMap::locate`], names the `.rsx` text it actually came from.
///
/// The snapshots above freeze the map's *contents*; this exercises the *lookup* over the whole corpus. The two fail apart — a refactor can leave every byte of both output and map identical and still break `locate`, and that shows up as a diagnostic underlining the wrong words rather than as a diff.
#[test]
fn every_verbatim_span_locates_back_to_the_text_it_came_from() {
    let mut checked = 0usize;

    for project in PROJECTS {
        for file in transpile_project(project) {
            let rsx_path = file.rsx_path;
            let out = file.source;
            let rsx = std::fs::read_to_string(&rsx_path).expect("the file just transpiled");
            let map = SourceMap::new(out.source_map.clone(), out.expr_spans.clone());

            for span in &out.expr_spans {
                let gen_end = span.gen_start + span.len;
                let generated = &out.rust_code[span.gen_start as usize..gen_end as usize];
                let located = map
                    .locate(&out.rust_code, span.gen_start, gen_end, &rsx)
                    .unwrap_or_else(|| {
                        panic!("{}: `{generated}` located nowhere", rsx_path.display())
                    });
                let RsxSpan::Exact { start, end } = located else {
                    panic!(
                        "{}: `{generated}` came back as a whole line, losing the column it had",
                        rsx_path.display()
                    );
                };
                assert_eq!(
                    rsx.get(start as usize..end as usize),
                    Some(generated),
                    "{}: generated `{generated}` mapped to rsx[{start}..{end}], which is different text",
                    rsx_path.display()
                );
                checked += 1;
            }

            let lines = rsx.lines().count() as u32;
            for (gen_line, origin) in out.source_map.iter().enumerate() {
                if let Some(rsx_line) = origin {
                    assert!(
                        *rsx_line < lines,
                        "{}: generated line {} claims rsx line {}, past the file's {lines}",
                        rsx_path.display(),
                        gen_line + 1,
                        rsx_line + 1
                    );
                }
            }
        }
    }

    // A floor, not a target: a span is only emitted for text copied through byte-for-byte, so this should climb as more of the grammar passes values through verbatim. It catches the count collapsing instead.
    assert!(
        checked >= 50,
        "only {checked} verbatim spans checked — the corpus stopped producing them, which is itself the regression"
    );
}
