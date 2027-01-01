//! A site written ahead of time, opened in Chrome by the readers a page is fitted to: on a phone and on a desktop, in each color scheme. With scripts off every page shows each of them their own colors, no wider than their surface, and the app repaints nothing of it as it starts. A page that shows a reader the same elements the app does is taken over as it stands, with nothing put in or taken out.
//!
//! It needs the site, Chrome and its driver, so it is ignored by default. Inside the dev shell, which sets `CHROMEDRIVER`, build a site with `cargo telar build -p landing --target web --prerender` and run it with `TELAR_PRERENDERED_SITE=<dir> cargo test -p cargo-telar --test prerendered_site -- --ignored --nocapture`; a relative `<dir>` is read from the repository root.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::{Value, json};

#[path = "driven_browser.test.rs"]
mod driven_browser;
#[path = "served_site.test.rs"]
mod served_site;

use driven_browser::{Driver, Session, serve};
use served_site::repo_root;

const SITE_VAR: &str = "TELAR_PRERENDERED_SITE";

/// Narrows the visit to the pages whose address contains its value.
const ONLY_VAR: &str = "TELAR_PRERENDERED_ONLY";

/// A phone between two of the widths a page is written at, and a desktop.
const SURFACES: [(u32, u32); 2] = [(393, 800), (1280, 800)];

const SCHEMES: [&str; 2] = ["light", "dark"];

/// Answers with how the page looks: what goes past its edge, and the colors of each box in sight.
const LOOK: &str = r#"
const host = document.querySelector("[data-telar]");
const boxes = {};
for (const element of host.querySelectorAll("[data-telar-id]")) {
  if (element.getClientRects().length === 0) continue;
  const style = getComputedStyle(element);
  boxes[element.dataset.telarId] = `${style.color} on ${style.backgroundColor}`;
}
const root = document.documentElement;
return {
  overflow: root.scrollWidth - root.clientWidth,
  background: getComputedStyle(host).backgroundColor,
  boxes,
};
"#;

/// Notes, from the moment the page is read and no script of it has run, every element put in or taken out of what the app fills but the one it types through, and every color the page is seen in.
const WATCH: &str = r#"
const moved = [];
const painted = new Set();
window.telarWatch = { moved, painted };
document.addEventListener("readystatechange", () => {
  const host = document.querySelector("[data-telar]");
  if (document.readyState !== "interactive" || host === null) return;
  new MutationObserver((records) => {
    for (const { addedNodes, removedNodes } of records) {
      for (const node of [...addedNodes, ...removedNodes]) {
        if (!node.matches?.("[data-telar-entry]")) moved.push(node.nodeName);
      }
    }
  }).observe(host, { childList: true, subtree: true });
  const look = () => {
    painted.add(getComputedStyle(host).backgroundColor);
    requestAnimationFrame(look);
  };
  look();
});
"#;

const WATCHED: &str =
    "return { moved: window.telarWatch.moved, painted: [...window.telarWatch.painted] };";

#[derive(Deserialize)]
struct Look {
    overflow: i64,
    background: String,
    boxes: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct Watched {
    moved: Vec<String>,
    painted: Vec<String>,
}

#[test]
#[ignore = "opens a prerendered site in Chrome: run it with `TELAR_PRERENDERED_SITE=<dir> cargo test -p cargo-telar --test prerendered_site -- --ignored`"]
fn every_page_fits_whoever_opens_it_before_and_after_the_app_runs() {
    let site = site_dir();
    let mut pages = pages_of(&site);
    if let Some(only) = std::env::var_os(ONLY_VAR) {
        let only = only.to_string_lossy();
        pages.retain(|page| page.contains(only.as_ref()));
    }
    assert!(!pages.is_empty(), "{} holds no such page", site.display());
    let origin = serve(site);
    let driver = Driver::start();
    let session = driver.session();
    command(
        &session,
        "Page.addScriptToEvaluateOnNewDocument",
        json!({ "source": WATCH }),
    );
    let mut wrong = Vec::new();
    for ((width, height), scheme) in SURFACES
        .into_iter()
        .flat_map(|surface| SCHEMES.map(|scheme| (surface, scheme)))
    {
        become_reader(&session, width, height, scheme);
        for page in &pages {
            let found = visit(&session, &format!("{origin}{page}?telar-renderer=dom"));
            wrong.extend(
                found
                    .iter()
                    .map(|said| format!("{page} at {width} px in the {scheme} scheme: {said}")),
            );
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Opens a page with no script of it run and again with the app, and answers with whatever is wrong with it.
fn visit(session: &Session, url: &str) -> Vec<String> {
    run_scripts(session, false);
    session.open(url).expect("the page opened");
    let written = look(session);
    run_scripts(session, true);
    session.open(url).expect("the page opened");
    session.settled().unwrap_or_else(|e| panic!("{url}: {e}"));
    let running = look(session);
    let watched: Watched = serde_json::from_value(
        session
            .run(WATCHED, json!([]))
            .expect("the page was watched"),
    )
    .expect("what the page was seen to do");
    let mut wrong = Vec::new();
    if written.overflow > 0 {
        wrong.push(format!("it goes {} px past the edge", written.overflow));
    }
    for (id, before) in &written.boxes {
        if let Some(after) = running.boxes.get(id).filter(|after| *after != before) {
            wrong.push(format!("box {id} is {before} and becomes {after}"));
        }
    }
    if watched.painted != [written.background.as_str()] {
        wrong.push(format!("it is painted over: {:?}", watched.painted));
    }
    if !written.boxes.keys().eq(running.boxes.keys()) {
        eprintln!("{url} shows this reader other elements once the app runs");
    } else if !watched.moved.is_empty() {
        wrong.push(format!("the app put in or took out {:?}", watched.moved));
    }
    wrong
}

fn look(session: &Session) -> Look {
    let look = session
        .run(LOOK, json!([]))
        .expect("the page was looked at");
    serde_json::from_value(look).expect("how the page looks")
}

fn become_reader(session: &Session, width: u32, height: u32, scheme: &str) {
    command(
        session,
        "Emulation.setDeviceMetricsOverride",
        json!({ "width": width, "height": height, "deviceScaleFactor": 1, "mobile": width < 600 }),
    );
    command(
        session,
        "Emulation.setEmulatedMedia",
        json!({ "features": [
            { "name": "prefers-color-scheme", "value": scheme },
            { "name": "prefers-reduced-motion", "value": "reduce" },
        ] }),
    );
}

fn run_scripts(session: &Session, are_run: bool) {
    command(
        session,
        "Emulation.setScriptExecutionDisabled",
        json!({ "value": !are_run }),
    );
}

fn command(session: &Session, name: &str, params: Value) {
    let body = json!({ "cmd": name, "params": params });
    session
        .send("POST", "/goog/cdp/execute", body)
        .unwrap_or_else(|e| panic!("{name}: {e}"));
}

fn site_dir() -> PathBuf {
    let dir = std::env::var_os(SITE_VAR).unwrap_or_else(|| {
        panic!(
            "{SITE_VAR} names no prerendered site: build one with `cargo telar build -p landing --target web --prerender` and set it to its output directory"
        )
    });
    repo_root().join(dir)
}

/// The address of every page the site was written with, the one a host answers a missing address with left out.
fn pages_of(site: &Path) -> Vec<String> {
    let mut pages = Vec::new();
    let mut left = vec![(site.to_path_buf(), "/".to_string())];
    while let Some((dir, address)) = left.pop() {
        let page = std::fs::read_to_string(dir.join("index.html")).unwrap_or_default();
        if page.contains("id=\"telar-state\"") {
            pages.push(address.clone());
        }
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            if let (true, Ok(name)) = (entry.path().is_dir(), entry.file_name().into_string()) {
                left.push((entry.path(), format!("{address}{name}/")));
            }
        }
    }
    pages.sort();
    pages
}
