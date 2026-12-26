//! `cargo telar docs`: the reference of the language and of the project's components, as text.
//!
//! Nothing is described here. The language comes from the transpiler's tables, the ones hover and the tags' docs pages are written from, and a component from its own source, through the reading of `#[props(…)]` its derive builds from.

mod components;
mod reference;

use super::cli::{DocsArgs, DocsFormat};
use super::config::{Here, package_named};
use reference::Reference;

pub(super) fn run_docs_cmd(args: DocsArgs) {
    let found = match &args.package {
        Some(name) => match package_named(name) {
            Some(dir) => components::components_of(&dir),
            None => {
                eprintln!("[cargo-telar] error: no package here is named `{name}`");
                std::process::exit(2);
            }
        },
        None => match Here::find() {
            Here::Package(dir) => components::components_of(&dir),
            Here::Workspace(root) => components::components_of_workspace(&root),
        },
    };
    for problem in &found.problems {
        eprintln!("[cargo-telar] {problem}");
    }
    if found.components.is_empty() {
        eprintln!(
            "[cargo-telar] warning: no component is described, only the language: neither the sources read nor the crates their `[telar] prelude` names have one"
        );
    }
    let everything = Reference::of(found.components);
    let reference = match everything.only(&args.names) {
        Ok(reference) => reference,
        Err(unknown) => {
            for name in unknown {
                eprintln!(
                    "[cargo-telar] error: nothing the project can write is named `{name}`: `cargo telar docs --list` names it all"
                );
            }
            std::process::exit(1);
        }
    };
    print!(
        "{}",
        match (args.list, args.format) {
            (false, DocsFormat::Markdown) => reference.markdown(),
            (false, DocsFormat::Json) => reference::json(&reference),
            (true, DocsFormat::Markdown) => reference.index().markdown(),
            (true, DocsFormat::Json) => reference::json(&reference.index()),
        }
    );
}
