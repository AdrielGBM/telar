use std::sync::Arc;

use telar::backend::{PanelAsk, PanelBlock, PanelText, read_panels};

use super::*;
use crate::driven::{finish, outcome};
use crate::{MemorySecrets, Secret, SecretStore, set_secret_store};

const TOKEN: Secret<String> = Secret::new("session.token", 1);
const PIN: Secret<u32> = Secret::new("vault.pin", 1);

fn read_panel() -> (Vec<PanelBlock>, String, telar::backend::PanelActions) {
    let listed = read_panels(&PanelAsk::default()).answer.panels;
    assert_eq!(listed.len(), 1);
    let read = read_panels(&PanelAsk {
        shown: Some(listed[0].key),
        open_row: None,
    });
    let printed = format!("{:?}", read.answer);
    let blocks = read.answer.shown.expect("it is registered").blocks;
    (blocks, printed, read.actions)
}

fn words(cell: &PanelCell) -> String {
    match cell {
        PanelCell::Text(PanelText { shown, .. }) | PanelCell::State(shown, _) => shown.clone(),
        other => panic!("{other:?} is not in words"),
    }
}

/// Each secret the panel lists, as its cells read.
fn listed() -> Vec<Vec<String>> {
    let (blocks, ..) = read_panel();
    let table = blocks.into_iter().find_map(|block| match block {
        PanelBlock::Table(table) => Some(table),
        _ => None,
    });
    let rows = table.expect("it has a table").rows;
    rows.iter()
        .map(|row| row.cells.iter().map(words).collect())
        .collect()
}

#[test]
fn the_panel_says_which_secrets_there_are_and_never_what_they_are() {
    outcome(TOKEN.keep(&"hunter2".to_owned())).unwrap();
    outcome(TOKEN.read()).unwrap();
    outcome(PIN.read()).unwrap_err();
    assert_eq!(
        listed(),
        [
            ["session.token".to_owned(), "kept".to_owned()],
            ["vault.pin".to_owned(), "nothing kept".to_owned()],
        ]
    );
    let (_, printed, _) = read_panel();
    assert!(printed.contains("session.token") && !printed.contains("hunter2"));
}

#[test]
fn a_secret_is_forgotten_from_the_panel() {
    let store = Arc::new(MemorySecrets::default());
    set_secret_store(Arc::clone(&store) as Arc<dyn SecretStore>);
    outcome(TOKEN.keep(&"hunter2".to_owned())).unwrap();
    let (.., actions) = read_panel();
    assert!(actions.run(0));
    finish();
    assert_eq!(store.read("session.token"), Err(SecretError::NothingKept));
    assert_eq!(listed()[0][1], "nothing kept");
}
