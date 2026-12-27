use std::path::Path;

use super::*;

fn spot(columns: Option<std::ops::Range<u32>>) -> SourceSpot {
    SourceSpot {
        file: "src/my app/home.rsx".into(),
        line: 12,
        columns,
    }
}

/// Where `spot` is under the root `/work`, as the system writes a path.
fn file() -> String {
    let parts = ["/work", "src", "my app", "home.rsx"];
    let path: std::path::PathBuf = parts.iter().collect();
    path.display().to_string()
}

fn spelled(command: &Command) -> Vec<String> {
    std::iter::once(command.get_program())
        .chain(command.get_args())
        .map(|part| part.to_string_lossy().into_owned())
        .collect()
}

/// Each argument is filled in with the place on its own, so a path with a space in it stays one argument.
#[test]
fn the_command_names_the_file_from_the_root_its_line_and_its_column() {
    let editor = Editor::from_line("zed {file}:{line}:{column}");
    let command = editor
        .command(&spot(Some(9..14)), Path::new("/work"))
        .expect("a command");
    assert_eq!(
        spelled(&command),
        ["zed".to_string(), format!("{}:12:9", file())]
    );
}

#[test]
fn a_place_with_no_column_opens_at_the_first() {
    let editor = Editor::from_line("code --goto {file}:{line}:{column}");
    let command = editor
        .command(&spot(None), Path::new("/work"))
        .expect("a command");
    assert_eq!(
        spelled(&command),
        [
            "code".to_string(),
            "--goto".to_string(),
            format!("{}:12:1", file())
        ]
    );
}

#[test]
fn an_empty_command_opens_nothing() {
    assert!(
        Editor::from_line("  ")
            .command(&spot(None), Path::new("/work"))
            .is_none()
    );
}

#[test]
fn the_configured_editor_is_used_where_the_environment_names_none() {
    if std::env::var(EDITOR_VAR).is_ok() {
        return;
    }
    assert_eq!(
        Editor::chosen(Some("zed {file}")),
        Editor::from_line("zed {file}")
    );
    assert_eq!(Editor::chosen(None), Editor::from_line(DEFAULT_EDITOR));
}
