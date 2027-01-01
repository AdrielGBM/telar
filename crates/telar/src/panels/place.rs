//! Where in the sources of an application something a panel tells of was written.

use std::panic::Location;

/// Where `at` is as its author knows it: a file and a line, or for code generated from a `.rsx` that file alone, since the line is not one of its own.
pub(crate) fn place_of(at: &Location<'_>) -> String {
    rsx_of(at.file()).unwrap_or_else(|| format!("{}:{}", at.file(), at.line()))
}

/// The `.rsx` under its package's sources that the Rust in `file` was generated from, `None` for Rust a person wrote. A `..` is taken back off the name before it, as the compiler names a module by the path that reached it.
fn rsx_of(file: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for part in file.split(['/', '\\']) {
        match part {
            "." => {}
            ".." if parts.last().is_some_and(|last| *last != "..") => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    let at = parts
        .windows(2)
        .position(|pair| pair[0] == ".telar" && pair[1].starts_with("build"))?;
    let written = parts[at + 2..].join("/");
    Some(format!("{}.rsx", written.strip_suffix(".rs")?))
}

#[cfg(test)]
#[path = "place.test.rs"]
mod tests;
