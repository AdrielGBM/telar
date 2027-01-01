//! The exported workshop audited the way an accessibility review would: axe-core's WCAG 2.2 A/AA and best-practice rules, the ones `plugins/telar-components/src/audit.test.rs` holds the widgets to (`crates/renderer/renderer-dom/axe.json`), run in Chrome over the canvas of every preview and matrix page of a `cargo telar preview --export <dir> --target web` export, and over the workshop's own chrome on one of them.
//!
//! It needs the export, Chrome and its driver, and axe-core's script, so it is ignored by default. Inside the dev shell, which sets `CHROMEDRIVER` and `TELAR_AXE_CORE`, run it with `TELAR_WORKSHOP_SITE=<dir> cargo test -p cargo-telar --test workshop_audit -- --ignored`; a relative `<dir>` is read from the repository root.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use serde::Deserialize;
use serde_json::{Value, json};
use telar_protocol::preview_location;

#[path = "driven_browser.test.rs"]
mod driven_browser;
#[path = "served_site.test.rs"]
mod served_site;

use driven_browser::{Driver, Session, serve};
use served_site::repo_root;

const SITE_VAR: &str = "TELAR_WORKSHOP_SITE";

/// Narrows the audit to the pages whose address, query included, contains its value.
const ONLY_VAR: &str = "TELAR_WORKSHOP_AUDIT_ONLY";

/// How axe is configured and what it is asked to run, shared with the audit of the widgets.
const AXE_AUDIT: &str = include_str!("../../../renderer/renderer-dom/axe.json");

/// The memory one browser is given, in kilobytes: its processes take some 700 MB with the app compiled and a page of it drawn, and the tallest pages take more.
const BROWSER_MEMORY: usize = 1024 * 1024;

/// Asks each page to draw as a document whatever the browser offers: pixels on a canvas give axe nothing to read.
const AS_DOCUMENT: &str = "telar-renderer=dom";

/// Puts axe-core into the page and configures it, as `audit.test.rs` does: a script element carrying its source.
const INJECT: &str = r#"
if (window.axe === undefined) {
  const script = document.createElement("script");
  script.textContent = arguments[0];
  document.head.appendChild(script);
  window.axe?.configure(arguments[1]);
}
return typeof window.axe;
"#;

/// Runs axe over the element given, or the whole document for `null`, and answers with each violation, or with why it could not run.
const RUN: &str = r#"
const [context, options, done] = arguments;
axe.run(context ?? document, options).then(
  (results) => done(results.violations.map((violation) => ({
    id: violation.id,
    impact: violation.impact ?? "",
    help: violation.help,
    helpUrl: violation.helpUrl,
    nodes: violation.nodes.map((node) => ({
      target: node.target.map(String).join(" "),
      html: node.html,
      summary: node.failureSummary ?? "",
    })),
  }))),
  (error) => done(String(error)),
);
"#;

#[test]
#[ignore = "audits an exported workshop in Chrome: run it with `TELAR_WORKSHOP_SITE=<dir> cargo test -p cargo-telar --test workshop_audit -- --ignored`"]
fn every_preview_page_of_the_exported_workshop_passes_axe() {
    let site = site_dir();
    let axe = axe_script();
    let previews = preview_pages(&site);
    let Some(first) = previews.first() else {
        panic!(
            "{} holds no preview pages; is it a workshop export?",
            site.display()
        );
    };
    let mut audits: Vec<Audit> = previews
        .iter()
        .map(|address| Audit {
            address: format!("{address}?chrome=0&{AS_DOCUMENT}"),
            scope: Scope::Canvas,
        })
        .collect();
    audits.push(Audit {
        address: format!("{first}?{AS_DOCUMENT}"),
        scope: Scope::Page,
    });
    if let Some(only) = std::env::var_os(ONLY_VAR) {
        let only = only.to_string_lossy();
        audits.retain(|audit| audit.address.contains(only.as_ref()));
        assert!(!audits.is_empty(), "no page's address contains `{only}`");
    }

    let origin = serve(site.clone());
    let driver = Driver::start();
    let browsers = browsers().min(audits.len());
    let next = AtomicUsize::new(0);
    let started = Instant::now();
    let mut found: Vec<(usize, String)> = std::thread::scope(|scope| {
        let working: Vec<_> = (0..browsers)
            .map(|_| {
                scope.spawn(|| {
                    let session = driver.session();
                    let mut found = Vec::new();
                    loop {
                        let at = next.fetch_add(1, Ordering::Relaxed);
                        let Some(audit) = audits.get(at) else {
                            return found;
                        };
                        eprintln!("[{}/{}] {}", at + 1, audits.len(), audit.address);
                        if let Err(report) = audit_page(&session, &origin, audit, &axe) {
                            found.push((at, format!("{}\n{report}", audit.address)));
                        }
                    }
                })
            })
            .collect();
        working
            .into_iter()
            .flat_map(|browser| {
                browser
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    });
    eprintln!(
        "audited {} pages in {:.0?} with {browsers} browsers",
        audits.len(),
        started.elapsed()
    );
    found.sort();
    let reports: Vec<String> = found.into_iter().map(|(_, report)| report).collect();
    assert!(
        reports.is_empty(),
        "axe found problems on {} of the {} pages audited in {}:\n\n{}",
        reports.len(),
        audits.len(),
        site.display(),
        reports.join("\n\n")
    );
}

/// Loads the page at `audit`'s address, waits for the app to settle, and runs axe over what the audit covers. `Err` describes each violation, or why the page could not be audited.
fn audit_page(session: &Session, origin: &str, audit: &Audit, axe: &str) -> Result<(), String> {
    session.open(&format!("{origin}{}", audit.address))?;
    let host = session.settled()?;
    let loaded = session.run(INJECT, json!([axe, axe_audit("configure")]))?;
    if loaded != "object" {
        return Err(format!("  axe-core did not load into the page ({loaded})"));
    }
    let context = match audit.scope {
        Scope::Canvas => host,
        Scope::Page => Value::Null,
    };
    let found = session.wait_for(RUN, json!([context, audit.scope.options()]))?;
    if let Some(reason) = found.as_str() {
        return Err(format!("  axe could not run: {reason}"));
    }
    let violations: Vec<Violation> = serde_json::from_value(found)
        .map_err(|e| format!("  axe answered with something unexpected: {e}"))?;
    match violations.is_empty() {
        true => Ok(()),
        false => Err(describe(&violations)),
    }
}

/// As many browsers as the machine has cores for and memory free for now, one at least.
fn browsers() -> usize {
    let cores = std::thread::available_parallelism().map_or(1, |cores| cores.get());
    let room = free_memory().map_or(cores, |free| free / BROWSER_MEMORY);
    cores.min(room).max(1)
}

/// The kilobytes a new program could take without the machine swapping, where the system says it as a file.
fn free_memory() -> Option<usize> {
    let memory = std::fs::read_to_string("/proc/meminfo").ok()?;
    let available = memory
        .lines()
        .find_map(|line| line.strip_prefix("MemAvailable:"))?;
    available
        .trim()
        .trim_end_matches("kB")
        .trim_end()
        .parse()
        .ok()
}

struct Audit {
    address: String,
    scope: Scope,
}

enum Scope {
    /// The canvas alone, one fragment of a page, audited within the app's host as `audit.test.rs` audits its fixture.
    Canvas,
    /// The workshop's chrome around the canvas, audited as the whole page it is, which has to sit in landmarks.
    Page,
}

impl Scope {
    fn options(&self) -> Value {
        let mut options = axe_audit("run");
        if let Scope::Page = self {
            options["rules"]["region"]["enabled"] = Value::Bool(true);
        }
        options
    }
}

fn axe_audit(part: &str) -> Value {
    let mut audit: Value = serde_json::from_str(AXE_AUDIT).expect("renderer-dom/axe.json is JSON");
    audit[part].take()
}

#[derive(Deserialize)]
struct Violation {
    id: String,
    impact: String,
    help: String,
    #[serde(rename = "helpUrl")]
    help_url: String,
    nodes: Vec<ViolatingNode>,
}

#[derive(Deserialize)]
struct ViolatingNode {
    target: String,
    html: String,
    summary: String,
}

/// Each violation, one paragraph each, naming the rule, every element that breaks it and what is wrong with each.
fn describe(violations: &[Violation]) -> String {
    let mut text = String::new();
    for violation in violations {
        text.push_str(&format!(
            "  {} ({}): {}\n    {}\n",
            violation.id, violation.impact, violation.help, violation.help_url
        ));
        for node in &violation.nodes {
            text.push_str(&format!(
                "    {}: {}\n      {}\n",
                node.target,
                shortened(&node.html),
                node.summary.replace('\n', "\n      ")
            ));
        }
    }
    text
}

fn shortened(html: &str) -> String {
    const LIMIT: usize = 200;
    match html.char_indices().nth(LIMIT) {
        Some((end, _)) => format!("{}…", &html[..end]),
        None => html.to_string(),
    }
}

fn site_dir() -> PathBuf {
    let dir = std::env::var_os(SITE_VAR).unwrap_or_else(|| {
        panic!(
            "{SITE_VAR} names no exported workshop: export one with `cargo telar preview -p catalogue --export <dir> --target web` and set it to that directory"
        )
    });
    let dir = repo_root().join(dir);
    assert!(
        dir.join("index.html").is_file(),
        "{} ({SITE_VAR}) holds no exported site",
        dir.display()
    );
    dir
}

fn axe_script() -> String {
    let path = std::env::var_os("TELAR_AXE_CORE").unwrap_or_else(|| {
        panic!(
            "TELAR_AXE_CORE names axe-core's script; the repository's dev shell sets it, so run inside `nix develop`"
        )
    });
    std::fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "could not read axe-core from {}: {e}",
            Path::new(&path).display()
        )
    })
}

/// The address of every preview page of the site and then of every matrix page, each in the order of its id.
fn preview_pages(site: &Path) -> Vec<String> {
    let mut pages = Vec::new();
    for kind in ["preview", "matrix"] {
        let Ok(entries) = std::fs::read_dir(site.join(kind)) else {
            continue;
        };
        let mut ids: Vec<String> = entries
            .flatten()
            .filter(|entry| entry.path().join("index.html").is_file())
            .filter_map(|entry| entry.file_name().into_string().ok())
            .collect();
        ids.sort();
        pages.extend(ids.iter().map(|id| {
            let preview = preview_location(id);
            match kind {
                "preview" => preview,
                _ => format!("/matrix/{}", preview.trim_start_matches("/preview/")),
            }
        }));
    }
    pages
}
