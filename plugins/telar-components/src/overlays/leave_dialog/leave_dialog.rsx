[logic]
use crate::overlays::dialog::dialog::DialogKind;
use crate::strings;
use telar::{ControlSize, Leave, Rect, hold_leave};

/// Keeps a person on unsaved work and asks what to do with it as they leave: a dialog, which draws nothing until then, over the page or the form it is written in.
///
/// While `dirty` reads true, whatever would take the page away asks first ([`hold_leave`](telar::hold_leave)): going back, another page put in its place, and the window or the terminal closing; a browser asks in words of its own as its tab closes. The person keeps editing, the choice the keyboard lands on and Escape and Back make too, discards the work and leaves, or saves it, where there is an `on_save`. It knows only that there is work: beside a form it is handed the form's own word, `leave_dialog dirty:(signup.is_dirty())`.
///
/// A reader hears it as an alert dialog named by its `title` and described by its `description`.
pub struct Props {
    /// Whether there is unsaved work, which leaving now would lose, read as the person leaves.
    #[props(into)]
    pub dirty: Reactive<bool>,
    /// The question, and its name to a reader. `None` (the default) uses the localized `telar_components.unsaved_changes` message.
    #[props(some, into, default)]
    pub title: Option<Reactive<String>>,
    /// What leaving would lose, in a sentence under the title. `None` (the default) uses the localized `telar_components.leaving_loses_changes` message.
    #[props(some, into, default)]
    pub description: Option<Reactive<String>>,
    /// Saves the work and leaves: run as Save is pressed, the dialog put away, with the [`Leave`](telar::Leave) whose [`go`](telar::Leave::go) it calls once the work is saved, at once or much later. Never called, the person stays, as they should where saving failed. `None` (the default) draws no Save.
    #[props(some, default)]
    pub on_save: Option<Handler<fn(Leave)>>,
    /// The words on the button that stays. `None` (the default) uses the localized `telar_components.keep_editing` message.
    #[props(some, into, default)]
    pub keep_editing_label: Option<Reactive<String>>,
    /// The words on the button that leaves without saving. `None` (the default) uses the localized `telar_components.discard` message.
    #[props(some, into, default)]
    pub discard_label: Option<Reactive<String>>,
    /// The words on the button that saves. `None` (the default) uses the localized `telar_components.save` message.
    #[props(some, into, default)]
    pub save_label: Option<Reactive<String>>,
    /// How large the dialog and its buttons are drawn.
    #[props(default)]
    pub size: ControlSize,
    /// Amends the paint of the dialog's card, its **principal surface**, as a [`dialog`](crate::dialog)'s does.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

let size = props.size;
let leaving: RwSignal<Option<Leave>> = signal(None);
let asking = signal(false);
let dirty = props.dirty.clone();
hold_leave(
    move || dirty.get(),
    move |leave| {
        leaving.set(Some(leave));
        asking.set(true);
    },
);
let answer = move || {
    let leave = leaving.peek();
    asking.set(false);
    leave
};
let save = props.on_save.clone().map(|on_save| {
    Handler::from(move |_: Press| {
        if let Some(leave) = answer() {
            on_save.run(leave);
        }
    })
});
let says = |own: &Option<Reactive<String>>, key: &'static str| {
    let own = own.clone();
    Reactive::of(move || {
        own.as_ref()
            .map_or_else(|| strings::text(key), Reactive::get)
    })
};
let title = says(&props.title, strings::UNSAVED_CHANGES);
let description = says(&props.description, strings::LEAVING_LOSES_CHANGES);
let keep_editing = says(&props.keep_editing_label, strings::KEEP_EDITING);
let discard = says(&props.discard_label, strings::DISCARD);
let save_words = says(&props.save_label, strings::SAVE);

[view]
dialog open:asking kind:DialogKind::Alert title:title description:(Some($description)) size:size style:props.style
        on_close:(move || leaving.set(None))
    button slot:"footer" label:keep_editing variant:outline size:size on_press:(move |_| asking.set(false))
    button slot:"footer" label:discard tone:danger size:size on_press:(move |_| {
        if let Some(leave) = answer() {
            leave.go();
        }
    })
    if let Some(save) = save.clone()
        button slot:"footer" label:(save_words.clone()) size:size on_press:save
