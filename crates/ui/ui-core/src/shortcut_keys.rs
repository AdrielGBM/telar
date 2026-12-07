//! What the shortcut tables of a surface answer wherever the keyboard is, for a platform that decides whether to keep a key from its host before the app has heard it.
//!
//! A [shortcut table](crate::StyledContainer::on_any_key) hears keys whatever holds focus, so what it answers is the surface's, not one box's: a declaration made with [`StyledContainer::shortcut_keys`](crate::StyledContainer::shortcut_keys) counts while its box takes input, and a surface drawn behind a focus stop adds its own while it holds the keyboard. The runner reports the answer after every frame.

use std::rc::Rc;
use std::sync::LazyLock;

use layout_core::NodeId;
use platform_core::{ConsumedKeys, ModifiersState};

use crate::focus;
use crate::roster::Roster;

type Declared = Rc<dyn Fn() -> ConsumedKeys>;

struct Table {
    node: NodeId,
    keys: Declared,
}

#[derive(Default)]
struct Tables {
    next: u64,
    tables: Roster<u64, Table>,
}

reactive_core::surface_local! {
    /// The active surface's shortcut tables that declared what they answer.
    slot TABLES: Tables = Tables::default();
    access with_tables, with_tables_ref;
    context ShortcutTablesContext;
}

/// A table's declaration as registered, withdrawn with [`withdraw`] when its box goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TableId(u64);

/// Counts `keys` as what the shortcut table on `node` answers, in the active surface.
pub(crate) fn declare(node: NodeId, keys: Declared) -> TableId {
    with_tables(|tables| {
        tables.next += 1;
        let id = tables.next;
        tables.tables.push(id, Table { node, keys });
        TableId(id)
    })
}

/// Stops counting the declaration `id` names.
pub(crate) fn withdraw(id: TableId) {
    with_tables(|tables| {
        tables.tables.remove(id.0);
    });
}

/// The keys and chords the active surface's shortcut tables answer now wherever the keyboard is: what each table whose box takes input declared, with what the surface a focused frame holds the keyboard for answers, less what a focused text entry takes as text, which every table stands aside for.
pub fn shortcut_keys() -> ConsumedKeys {
    let declared: Vec<Declared> = with_tables_ref(|tables| {
        tables
            .tables
            .iter()
            .filter(|table| {
                crate::input_region::receives_input(table.node) && !focus::disabled_at(table.node)
            })
            .map(|table| Rc::clone(&table.keys))
            .collect()
    });
    let answered = declared
        .iter()
        .fold(focus::shortcut_keys_inside(), |all, keys| all | keys());
    match focus::text_entry_focused() {
        true => answered.without(*TEXT_EDITS),
        false => answered,
    }
}

/// Every press a focused text entry takes as text or as a caret move, as [`focus::text_entry_takes_key`] judges it, among the keys a set can hold.
static TEXT_EDITS: LazyLock<ConsumedKeys> = LazyLock::new(|| {
    platform_core::member_keys()
        .flat_map(|key| {
            (0..16u8).filter_map(move |held| {
                let modifiers = ModifiersState {
                    is_shift: held & 1 != 0,
                    is_ctrl: held & 2 != 0,
                    is_alt: held & 4 != 0,
                    is_meta: held & 8 != 0,
                };
                focus::edits_text(&key, modifiers)
                    .then(|| platform_core::press_keys(&key, modifiers))
            })
        })
        .fold(ConsumedKeys::EMPTY, ConsumedKeys::with)
});

#[cfg(test)]
#[path = "shortcut_keys.test.rs"]
mod tests;
