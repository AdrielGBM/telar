//! `cargo telar docs`: the reference of the language and of the project's components, as text.
//!
//! Nothing is described here. The language comes from the transpiler's tables, the ones hover and the tags' docs pages are written from, and a component from its own source, through the reading of `#[props(…)]` its derive builds from.

mod components;
mod reference;

use super::cli::{DocsArgs, DocsFormat};
use reference::Reference;

pub(super) fn run_docs_cmd(args: DocsArgs) {
    let package = args
        .package
        .iter()
        .flat_map(|name| ["-p".to_string(), name.clone()])
        .collect::<Vec<_>>();
    let dir = super::config::find_package_dir(&package);
    let found = components::components_of(&dir);
    for problem in &found.problems {
        eprintln!("[cargo-telar] {problem}");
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
