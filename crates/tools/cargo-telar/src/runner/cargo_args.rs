//! What `cargo telar` reads back out of the cargo arguments it forwards: only which package and manifest they select, and where the binary's own arguments begin.
//!
//! Everything else in them is cargo's to interpret, and reaches cargo verbatim. A flag read here as well would be a second interpretation that drifts from cargo's whenever it is spelled another way.

use std::ffi::OsStr;
use std::path::PathBuf;

/// The package `args` select, in any spelling cargo accepts: `-p x`, `-px`, `-p=x`, `--package x` or `--package=x`. Nothing after a `--` is cargo's, so nothing there is read.
pub(crate) fn selected_package(args: &[String]) -> Option<&str> {
    let mut args = args.iter().take_while(|arg| *arg != "--");
    while let Some(arg) = args.next() {
        if arg == "-p" || arg == "--package" {
            return args.next().map(String::as_str);
        }
        if let Some(name) = arg.strip_prefix("--package=") {
            return Some(name);
        }
        if let Some(name) = arg.strip_prefix("-p") {
            return Some(name.strip_prefix('=').unwrap_or(name));
        }
    }
    None
}

/// The `--manifest-path` among cargo's own arguments: after the `apk --` that hands them to cargo under the NDK's environment, if they start with one, and up to the `--` that ends them.
pub(crate) fn manifest_path<'a>(args: impl IntoIterator<Item = &'a OsStr>) -> Option<PathBuf> {
    let mut args = args.into_iter().peekable();
    if args.next_if_eq(&OsStr::new("apk")).is_some() {
        args.next_if_eq(&OsStr::new("--"));
    }
    let mut args = args.take_while(|arg| *arg != "--");
    while let Some(arg) = args.next() {
        if arg == "--manifest-path" {
            return args.next().map(PathBuf::from);
        }
        if let Some(path) = arg
            .to_str()
            .and_then(|arg| arg.strip_prefix("--manifest-path="))
        {
            return Some(PathBuf::from(path));
        }
    }
    None
}

/// `args` split at their first `--`: what cargo reads, and what is handed on to the binary it builds.
pub(crate) fn split_app_args(mut args: Vec<String>) -> (Vec<String>, Vec<String>) {
    match args.iter().position(|arg| arg == "--") {
        Some(at) => {
            let app = args.split_off(at + 1);
            args.pop();
            (args, app)
        }
        None => (args, Vec::new()),
    }
}

#[cfg(test)]
#[path = "cargo_args.test.rs"]
mod tests;
