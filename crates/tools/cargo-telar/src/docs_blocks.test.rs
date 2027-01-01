//! Every `rsx` block of the documentation compiles: each becomes a file of `fixtures/docs-examples`, an application holding what they share, and `cargo telar check` answers for all of them at the lines they have in the Markdown.
//!
//! A comment right above a block's fence, which a reader never sees, says what the block leaves out:
//!
//! - `<!-- rsx` over lines of `.rsx` up to `-->` puts those lines ahead of the block's own;
//! - `<!-- rsx file:chips.rsx -->` names the file, for a block another one imports or calls by name;
//! - `<!-- rsx skip: reason -->` leaves the block out.
//!
//! The build compiles telar into its own target directory under `target/tmp`, so it is ignored by default: run it with `cargo test -p cargo-telar --test docs_blocks -- --ignored`. Every cargo it starts runs offline, so the registry has to hold what `Cargo.lock` names first (`cargo fetch`).

use std::path::{Path, PathBuf};
use std::process::Command;

const COMMENT: &str = "<!-- rsx";
const SECTIONS: [&str; 6] = [
    "[logic]",
    "[style]",
    "[view",
    "[preview ",
    "[previews",
    "[play]",
];

/// A block as a file of the application, its lines numbered as in the Markdown.
#[derive(Debug, PartialEq)]
struct Block {
    /// Its name under the directory of its document.
    file: String,
    source: String,
}

/// What the comment above a fence says, by the lines it stands on.
#[derive(Default)]
struct Context {
    file: Option<String>,
    skipped: bool,
    lines: Vec<(usize, String)>,
}

/// The blocks of the document `name`, or what is wrong with how one is written.
fn blocks(name: &str, markdown: &str) -> Result<Vec<Block>, String> {
    let lines: Vec<&str> = markdown.lines().collect();
    let mut blocks = Vec::new();
    let mut context = None;
    let mut at = 0;
    while at < lines.len() {
        let number = at + 1;
        let wrong = |what: &str| Err(format!("{name}:{number}: {what}"));
        let line = lines[at];
        if line.trim_start().starts_with(COMMENT) {
            let Some(length) = lines[at..].iter().position(|line| line.ends_with("-->")) else {
                return wrong("a comment that never closes");
            };
            let said = context_of(&lines[at..=at + length], at);
            context = Some(said.map_err(|what| format!("{name}:{number}: {what}"))?);
            at += length + 1;
            if lines.get(at).is_none_or(|next| fence(next) != Some("rsx")) {
                return wrong("a comment for a block with no `rsx` block right under it");
            }
            continue;
        }
        let Some(language) = fence(line) else {
            at += 1;
            continue;
        };
        let opened = line.trim_start();
        let ticks = &opened[..opened.len() - opened.trim_start_matches('`').len()];
        let Some(length) = lines[at + 1..].iter().position(|line| line.trim() == ticks) else {
            return wrong("a fence that never closes");
        };
        if language == "rsx" {
            if line != opened {
                return wrong("an indented `rsx` block, whose columns are not its file's");
            }
            let context = context.take().unwrap_or_default();
            if !context.skipped {
                blocks.push(block(&context, &lines[at + 1..=at + length], at));
            }
        }
        at += length + 2;
    }
    Ok(blocks)
}

/// The language a line opens a fence in.
fn fence(line: &str) -> Option<&str> {
    let opened = line.trim_start();
    opened
        .starts_with("```")
        .then(|| opened.trim_start_matches('`').trim())
}

/// What the comment on `lines`, the first of them the document's line `at` from zero, says.
fn context_of(lines: &[&str], at: usize) -> Result<Context, String> {
    let first = lines[0].trim_start().trim_start_matches(COMMENT);
    let directive = first.trim_end_matches("-->").trim();
    let mut context = Context::default();
    match directive.split_once(':') {
        Some(("file", file)) if file.trim().ends_with(".rsx") => {
            context.file = Some(file.trim().to_string());
        }
        Some(("skip", reason)) if !reason.trim().is_empty() => context.skipped = true,
        Some(("skip", _)) => return Err("a block skipped for no reason".to_string()),
        None if directive.is_empty() => {}
        _ => return Err(format!("an unknown directive, `{directive}`")),
    }
    if let [_, inner @ .., _] = lines {
        let numbered = inner.iter().enumerate();
        context.lines = numbered
            .map(|(line, text)| (at + 1 + line, text.to_string()))
            .collect();
    }
    Ok(context)
}

/// The file of the block holding `body`, whose fence is the document's line `at` from zero.
fn block(context: &Context, body: &[&str], at: usize) -> Block {
    let is_header = |line: &&str| SECTIONS.iter().any(|section| line.starts_with(section));
    let whole = body.iter().any(is_header);
    let mut source = vec![String::new(); at];
    for (line, text) in &context.lines {
        source[*line].clone_from(text);
    }
    source.push(if whole { "" } else { "[view]" }.to_string());
    source.extend(body.iter().map(|line| line.to_string()));

    let sections = source.iter().map(String::as_str).filter(is_header);
    let previews = sections
        .clone()
        .all(|header| header.starts_with("[preview") || header == "[play]");
    let extension = if previews { "preview.rsx" } else { "rsx" };
    let file = context.file.clone();
    Block {
        file: file.unwrap_or_else(|| format!("line_{}.{extension}", at + 1)),
        source: source.join("\n") + "\n",
    }
}

fn only_block(markdown: &str) -> Block {
    let mut blocks = blocks("page.md", markdown).expect("the page is well written");
    assert_eq!(blocks.len(), 1);
    blocks.remove(0)
}

#[test]
fn a_fragment_keeps_its_line_and_is_the_view_its_fence_opens() {
    let block = only_block("# Title\n\n```rsx\ntext \"One\"\n```\n");
    assert_eq!(block.source, "\n\n[view]\ntext \"One\"\n");
    assert_eq!(block.file, "line_3.rsx");
}

#[test]
fn a_whole_file_is_taken_as_it_is_written() {
    let block = only_block("```rsx\n[logic]\nlet a = 1;\n\n[view]\ntext \"{a}\"\n```\n");
    assert_eq!(
        block.source,
        "\n[logic]\nlet a = 1;\n\n[view]\ntext \"{a}\"\n"
    );
}

#[test]
fn a_comment_puts_its_lines_ahead_of_the_block() {
    let block = only_block("<!-- rsx\n[logic]\nlet a = 1;\n-->\n```rsx\ntext \"{a}\"\n```\n");
    assert_eq!(
        block.source,
        "\n[logic]\nlet a = 1;\n\n[view]\ntext \"{a}\"\n"
    );
}

#[test]
fn a_comment_names_the_file_or_leaves_the_block_out() {
    let named = only_block("<!-- rsx file:chips.rsx -->\n```rsx\ntext \"One\"\n```\n");
    assert_eq!(named.file, "chips.rsx");
    let skipped = blocks(
        "page.md",
        "<!-- rsx skip: what not to write -->\n```rsx\ntext \"One\"\n```\n",
    );
    assert_eq!(skipped, Ok(vec![]));
}

#[test]
fn a_block_of_previews_alone_is_a_file_of_previews() {
    let block = only_block("```rsx\n[preview \"One\"]\ntext \"One\"\n```\n");
    assert_eq!(block.file, "line_1.preview.rsx");
}

#[test]
fn a_block_of_another_language_is_passed_over_with_the_fences_it_shows() {
    let page = "````markdown\n```rsx\ntext \"One\"\n```\n````\n\n```rust\nlet a = 1;\n```\n";
    assert_eq!(blocks("page.md", page), Ok(vec![]));
}

#[test]
fn what_cannot_be_read_is_an_error_at_its_line() {
    for (page, wrong) in [
        (
            "\n```rsx\ntext \"One\"\n",
            "page.md:2: a fence that never closes",
        ),
        (
            "<!-- rsx\n[logic]\n",
            "page.md:1: a comment that never closes",
        ),
        (
            "<!-- rsx fil:a.rsx -->\n```rsx\n```\n",
            "page.md:1: an unknown directive, `fil:a.rsx`",
        ),
        (
            "<!-- rsx skip: -->\n```rsx\n```\n",
            "page.md:1: a block skipped for no reason",
        ),
        (
            "<!-- rsx file:a.rsx -->\n\n```rsx\n```\n",
            "page.md:1: a comment for a block with no `rsx` block right under it",
        ),
        (
            "- item\n\n  ```rsx\n  text \"One\"\n  ```\n",
            "page.md:3: an indented `rsx` block, whose columns are not its file's",
        ),
    ] {
        assert_eq!(blocks("page.md", page), Err(wrong.to_string()));
    }
}

#[test]
#[ignore = "builds an application: run it with `cargo test -p cargo-telar --test docs_blocks -- --ignored`"]
fn every_rsx_block_of_the_docs_compiles() {
    let repo = repo_root();
    let pages: Vec<(String, String)> = pages(&repo)
        .into_iter()
        .map(|page| {
            let markdown = std::fs::read_to_string(repo.join(&page)).expect("read a page");
            (page, markdown)
        })
        .collect();
    let checked = check(&repo, "every-block", &pages);
    assert!(checked.is_ok(), "{}", checked.unwrap_err());
}

#[test]
#[ignore = "builds an application: run it with `cargo test -p cargo-telar --test docs_blocks -- --ignored`"]
fn a_wrong_block_fails_at_its_own_line() {
    let page = "# Title\n\n```rsx\ntext \"One\"\ntext missing\n```\n";
    let wrong = [("docs/wrong.md".to_string(), page.to_string())];
    let said = check(&repo_root(), "wrong-block", &wrong).expect_err("nothing is named `missing`");
    assert!(said.contains("docs/wrong.md:5"), "{said}");
}

/// An example of `.rsx` in Rust documentation is compiled by nothing: it goes in the Markdown the documentation links to.
#[test]
fn no_rust_documentation_holds_an_rsx_block() {
    let found = Command::new("git")
        .args(["grep", "-nE", "^ *//[/!] *```rsx", "--", "*.rs", "*.rsx"])
        .current_dir(repo_root())
        .output()
        .expect("git searches the repository");
    assert_eq!(String::from_utf8_lossy(&found.stdout), "");
}

#[test]
fn the_index_of_the_readme_leads_to_every_page_of_the_docs() {
    let repo = repo_root();
    let readme = std::fs::read_to_string(repo.join("README.md")).expect("read the README");
    let index = readme
        .split("\n## ")
        .find_map(|section| section.strip_prefix("Find your way\n"))
        .expect("the README has an index");
    let unreached: Vec<String> = pages(&repo)
        .into_iter()
        .filter(|page| page.starts_with("docs/") && !index.contains(&format!("({page})")))
        .collect();
    assert_eq!(unreached, Vec::<String>::new());
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .expect("cargo-telar sits three levels below the repository root")
        .to_path_buf()
}

/// The Markdown git tracks, from the root of the repository.
fn pages(repo: &Path) -> Vec<String> {
    let listed = Command::new("git")
        .args(["ls-files", "--", "*.md"])
        .current_dir(repo)
        .output()
        .expect("git lists the repository");
    assert!(listed.status.success(), "git could not list the repository");
    let listed = String::from_utf8(listed.stdout).expect("the paths are UTF-8");
    listed.lines().map(str::to_string).collect()
}

/// The directory of the application the blocks of `page` go in, which is a module's name.
fn directory_of(page: &str) -> String {
    let stem = page.trim_end_matches(".md").to_lowercase();
    stem.replace(|c: char| !c.is_ascii_alphanumeric(), "_")
}

/// Checks the blocks of `pages` as one application built in `run`, or gives what the check said, in the lines of the pages.
fn check(repo: &Path, run: &str, pages: &[(String, String)]) -> Result<(), String> {
    let work = Path::new(env!("CARGO_TARGET_TMPDIR")).join("docs-blocks");
    let app = work.join(run);
    if app.exists() {
        std::fs::remove_dir_all(&app).expect("remove the previous run");
    }
    copy_tree(&repo.join("fixtures/docs-examples"), &app);
    let manifest = app.join("Cargo.toml");
    let declared = std::fs::read_to_string(&manifest).expect("read the application's manifest");
    let root = repo.display().to_string().replace('\\', "/");
    let absolute = declared.replace("path = \"../../", &format!("path = \"{root}/"));
    std::fs::write(&manifest, absolute).expect("write the application's manifest");
    // Offline, the versions the workspace already fetched are the only ones the application can resolve to.
    std::fs::copy(repo.join("Cargo.lock"), app.join("Cargo.lock")).expect("copy Cargo.lock");

    for (page, markdown) in pages {
        let directory = app.join("src").join(directory_of(page));
        for block in blocks(page, markdown)? {
            std::fs::create_dir_all(&directory).expect("create a page's directory");
            let file = directory.join(&block.file);
            assert!(!file.exists(), "{page} names {} twice", block.file);
            std::fs::write(file, block.source).expect("write a block");
        }
    }

    let output = Command::new(env!("CARGO_BIN_EXE_cargo-telar"))
        .arg("check")
        .current_dir(&app)
        .env("CARGO_TARGET_DIR", work.join("target"))
        .env("CARGO_NET_OFFLINE", "true")
        .output()
        .expect("start `cargo telar check`");
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr).replace('\\', "/");
    let said = said.replace(&format!("{}/", app.display()).replace('\\', "/"), "");
    Err(said
        .lines()
        .map(|line| in_the_page(line, pages))
        .collect::<Vec<_>>()
        .join("\n"))
}

/// `line` of what the check said, a position in a block's file told in its page.
fn in_the_page(line: &str, pages: &[(String, String)]) -> String {
    for (page, _) in pages {
        let directory = format!("src/{}/", directory_of(page));
        if let Some((before, place)) = line.split_once(&directory)
            && let Some((file, position)) = place.split_once(".rsx:")
        {
            return format!("{before}{page}:{position} ({file}.rsx)");
        }
    }
    line.to_string()
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("create a directory");
    for entry in std::fs::read_dir(from).expect("read a directory") {
        let entry = entry.expect("read a directory entry");
        let (path, copy) = (entry.path(), to.join(entry.file_name()));
        if entry.file_name() == ".telar" || entry.file_name() == "target" {
            continue;
        }
        match path.is_dir() {
            true => copy_tree(&path, &copy),
            false => {
                std::fs::copy(&path, &copy).expect("copy a file");
            }
        }
    }
}
