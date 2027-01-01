[logic]
use std::rc::Rc;

use telar::focus::FocusId;
use telar::{Key, ModifiersState, NamedKey};
use telar_components::{Mark, MarkProps, TextInputProps, mark, text_input};

use crate::sidebar::Panel;
use crate::strings::{self, SEARCH};

/// The field that narrows the previews the sidebar lists. Enter selects the first one found, and the down arrow, or Escape once it is empty, takes the keyboard to the rows.
pub(crate) struct Props {
    pub panel: Rc<Panel>,
}

let panel = props.panel;
let search = panel.state.search();
let field = signal(None::<FocusId>);
effect({
    let state = panel.state.clone();
    move || {
        if let Some(field) = field.get() {
            state.set_search_field(field);
        }
    }
});
let submit = {
    let panel = Rc::clone(&panel);
    move || panel.pick_first_match()
};
let on_key = move |key: Key, modifiers: ModifiersState| match key {
    Key::Named(NamedKey::ArrowDown) if modifiers.is_plain() => {
        panel.focus_rows();
        true
    }
    Key::Named(NamedKey::Escape) if search.with(String::is_empty) => {
        panel.focus_rows();
        true
    }
    _ => false,
};

[view]
text_input value:search label:(strings::text(SEARCH)) label_hidden placeholder:(strings::text(SEARCH)) on_clear:(|| {}) track_focus_id:field on_submit:submit on_key:on_key width:100%
    mark slot:"leading" name:Mark::Search
