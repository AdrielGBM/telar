//! Opening a place in a source file for the app `cargo telar` runs: the editor command the person chose, filled in with where.

use std::path::Path;
use std::process::{Command, Stdio};

use telar_project::protocol::SourceSpot;

/// The environment variable that names the editor command, over `[telar.dev] editor`.
const EDITOR_VAR: &str = "TELAR_EDITOR";

/// The command when nothing names one.
const DEFAULT_EDITOR: &str = "code --goto {file}:{line}:{column}";

/// An editor command, as the arguments it runs with: `{file}`, `{line}` and `{column}` in any of them are filled in with the place to open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Editor {
    arguments: Vec<String>,
}

impl Editor {
    /// The editor `TELAR_EDITOR` names, else the one `configured` in `[telar.dev] editor`, else Visual Studio Code's.
    pub(crate) fn chosen(configured: Option<&str>) -> Self {
        let named = std::env::var(EDITOR_VAR)
            .ok()
            .filter(|named| !named.trim().is_empty());
        Self::from_line(named.as_deref().or(configured).unwrap_or(DEFAULT_EDITOR))
    }

    /// The command `line` spells, split at whitespace: it never passes through a shell, so a path with a quote or a `;` in it is one argument.
    pub(crate) fn from_line(line: &str) -> Self {
        Self {
            arguments: line.split_whitespace().map(str::to_owned).collect(),
        }
    }

    /// The command that opens `spot`, its file taken from `root` where it is relative; the first column where it names none.
    pub(crate) fn command(&self, spot: &SourceSpot, root: &Path) -> Option<Command> {
        // Joined part by part: a place is written with `/` everywhere, and the editor is handed the system's own separator.
        let mut file = root.to_path_buf();
        file.extend(Path::new(&spot.file).components());
        let column = spot.columns.as_ref().map_or(1, |columns| columns.start);
        let fill = |argument: &str| {
            argument
                .replace("{file}", &file.to_string_lossy())
                .replace("{line}", &spot.line.to_string())
                .replace("{column}", &column.to_string())
        };
        let (program, arguments) = self.arguments.split_first()?;
        let mut command = Command::new(fill(program));
        command.args(arguments.iter().map(|argument| fill(argument)));
        Some(command)
    }

    /// Opens `spot`, saying where it is on the terminal when the editor cannot be started, so the place is never lost.
    pub(crate) fn open(&self, spot: &SourceSpot, root: &Path) {
        let started = self.command(spot, root).map(|mut command| {
            command
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
        });
        match started {
            Some(Ok(mut child)) => {
                std::thread::spawn(move || child.wait());
            }
            Some(Err(error)) => eprintln!(
                "[cargo-telar] The editor could not be started ({error}); set {EDITOR_VAR} or `[telar.dev] editor`. The place: {}:{}",
                spot.file, spot.line
            ),
            None => eprintln!(
                "[cargo-telar] No editor command to open {}:{} with; set {EDITOR_VAR} or `[telar.dev] editor`.",
                spot.file, spot.line
            ),
        }
    }
}

#[cfg(test)]
#[path = "editor.test.rs"]
mod tests;
