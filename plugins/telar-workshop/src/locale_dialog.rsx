[logic]
use telar::{LocaleTag, RwSignal};
use telar_components::{ButtonProps, DialogProps, TextInputProps, button, dialog, text_input};

use crate::strings::{self, LOCALE_OTHER_ABOUT, LOCALE_OTHER_TITLE, LOCALE_SHOW, LOCALE_TAG};

/// A dialog that asks for any locale to show every canvas in, by its language tag, for one neither the application's catalog nor a preview names: a field it is typed into, and a button that shows it once the tag parses.
pub(crate) struct Props {
    /// Whether the dialog is open.
    pub open: RwSignal<bool>,
    /// Takes the locale typed, once it is shown.
    #[props(some, default)]
    pub show: Option<Handler<fn(LocaleTag)>>,
}

let open = props.open;
let typed = signal(String::new());
let tag = move || LocaleTag::parse(typed.get().trim()).ok();
let show = {
    let show = props.show.clone();
    move || {
        if let Some(tag) = LocaleTag::parse(typed.peek().trim()).ok() {
            open.set(false);
            if let Some(show) = &show {
                show.run(tag);
            }
        }
    }
};

[view]
dialog control:open title:(strings::text(LOCALE_OTHER_TITLE)) description:(strings::text(LOCALE_OTHER_ABOUT))
    text_input label:(strings::text(LOCALE_TAG)) value:typed width:100% on_submit:(move || show())
    button slot:"footer" label:(strings::text(LOCALE_SHOW)) disabled:(tag().is_none()) on_press:(move |_| show())
