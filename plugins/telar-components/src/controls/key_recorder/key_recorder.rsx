[logic]
use std::cell::Cell;
use std::rc::Rc;

use crate::forms::field::context::{MissingValue, said_together};
use crate::forms::field::error_lines::{ErrorLinesProps, error_lines};
use crate::shared::field_member::FieldMember;
use crate::shared::{self, Mark, shown_chord};
use crate::{LabelPlacement, TextInputTokens, strings};
use telar::focus::{self, FocusId};
use telar::{
    CloseRequest, ConsumedKeys, DismissRegistration, Key, KeyPress, KeySequence, NamedKey,
    NodeId, Timer, keyboard_convention, use_sequence_timeout,
};

/// A field a shortcut is given by pressing it: it shows the one it has on key caps and, once pressed, takes the next keys as the shortcut, with a button at its end that leaves it without any.
///
/// Pressed, or by Enter or Space, it records: every key is its own until the shortcut is in, but Escape, which gives up, and Tab, which goes on. What is pressed is kept so that it means the same on every platform ([`KeyPress::chord`]): the primary modifier as `Mod`, a letter of another script as the Latin one of its key. A character typed with `AltGr` is refused, and so is a chord the browser or the terminal at hand never gives ([`telar::host_reserves`]); it says so and goes on recording. With [`steps`](Self::steps) above one, a shortcut may be a sequence: Enter, or the time a sequence waits for its next step ([`telar::use_sequence_timeout`]), ends it earlier.
///
/// It keeps nothing: [`on_record`](Self::on_record) hears each shortcut, and the field shows what [`value`](Self::value) reads then, so whoever holds the shortcuts decides what becomes of one another command has ([`telar::AnyCommand::conflicts`]). The keys of a command are given with [`telar::rebind_command`].
///
/// A reader hears its `label`, then its shortcut, and that it waits for keys while it records. Inside a [`field`](crate::field) it is described by the field's description and errors and announced invalid while there is an error; while the field is required a reader hears "Required" first in what describes it, since a button has no required state of its own.
pub struct Props {
    /// The shortcut it has, `None` for none.
    #[props(into, default)]
    pub value: Reactive<Option<KeySequence>>,
    /// Hears the shortcut recorded, or `None` as the one it had is taken away.
    #[props(some, default)]
    pub on_record: Option<Handler<fn(Option<KeySequence>)>>,
    /// How many chords may follow one another in a shortcut. One by default: the first chord is the shortcut.
    pub steps: usize = 1,
    /// A small caption stacked above the frame, and what a reader calls the field: what the shortcut runs.
    #[props(into)]
    pub label: Reactive<String>,
    /// Where the caption stands: above the frame (the default) or beside it, at its start.
    #[props(default)]
    pub label_placement: LabelPlacement,
    /// What qualifies the caption, drawn after it on its line. Not part of the name a reader calls the field by.
    #[props(default)]
    pub label_note: Children,
    /// Leaves the caption undrawn while it stays the name a reader hears. A component that takes a `label` and this flag means the same by it.
    #[props(default)]
    pub label_hidden: bool,
    /// How large the field is drawn: the frame's height, padding and text, its key caps, its button and the caption, as [`ControlSize`] works them out.
    #[props(default)]
    pub size: ControlSize,
    /// Whether the field is unavailable. While true, or while a [`field_group`](crate::field_group) it is in is disabled, it takes no press, is skipped by Tab and announced as disabled, and it draws muted.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Amends the paint of the frame, the field's **principal surface**. See [`telar::amend_surface`] for when a theme token or [`TextInputTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

/// What a press adds to the shortcut being recorded, `so_far` of it in: the shortcut with it, or what is said of a press no shortcut can have. Nothing for a lock key, which types nothing.
fn recorded(
    press: &KeyPress,
    so_far: Option<KeySequence>,
) -> Option<Result<KeySequence, String>> {
    let convention = keyboard_convention();
    let Some(chord) = press.chord(convention) else {
        return press
            .is_alt_graph
            .then(|| Err(strings::text(strings::NO_SUCH_SHORTCUT)));
    };
    let step = KeySequence::from(chord.clone());
    if telar::host_reserves(&step) {
        let refused =
            strings::text_with(strings::KEYS_RESERVED, &[("keys", &shown_chord(&step))]);
        return Some(Err(refused));
    }
    Some(Ok(match so_far {
        Some(so_far) => so_far.then(chord),
        None => step,
    }))
}

let size = props.size;
let steps = props.steps;
let value = props.value;
let on_record = props.on_record;
let recording = signal(false);
let so_far: RwSignal<Option<KeySequence>> = signal(None);
let refused: RwSignal<Option<String>> = signal(None);
let wait: Rc<Cell<Option<Timer>>> = Rc::default();
let stop = Handler::from({
    let wait = Rc::clone(&wait);
    move || {
        wait.take();
        recording.set_if_changed(false);
        so_far.set_if_changed(None);
        refused.set_if_changed(None);
    }
});
let give = Handler::from(move |keys: Option<KeySequence>| {
    stop.run();
    if let Some(on_record) = &on_record {
        on_record.run(keys);
    }
});
let press = move |_: Press| match recording.peek() {
    true => stop.run(),
    false => recording.set(true),
};
let take = Handler::from(move |press: KeyPress| {
    if press.is_repeat {
        return;
    }
    let held = so_far.peek();
    let is_enter =
        press.key == Key::Named(NamedKey::Enter) && press.modifiers == Default::default();
    if is_enter && held.is_some() {
        give.run(held);
        return;
    }
    match recorded(&press, held) {
        Some(Ok(keys)) if keys.steps().count() >= steps => give.run(Some(keys)),
        Some(Ok(keys)) => {
            refused.set_if_changed(None);
            so_far.set(Some(keys.clone()));
            wait.set(
                untrack(use_sequence_timeout)
                    .map(|timeout| telar::run_after(timeout, move || give.run(Some(keys)))),
            );
        }
        Some(Err(said)) => refused.set(Some(said)),
        None => {}
    }
});
let hear = move || {
    let pressed = telar::peek_key_press().filter(|_| recording.peek());
    if let Some(pressed) = &pressed {
        take.run(pressed.clone());
    }
    pressed.is_some()
};
let node: RwSignal<Option<NodeId>> = signal(None);
effect(move || {
    if let Some(node) = node.get().filter(|_| recording.get()) {
        let escape = DismissRegistration::within(node, move |_: CloseRequest| stop.run());
        telar::on_cleanup(move || drop(escape));
    }
});

let member = FieldMember::find();
let unavailable = member.disabled(props.disabled);
let (invalid, described) = (member.invalid(), member.group_description());
member.prefers_width(move || TextInputTokens::current().width(size));
member.holds(move || value.get());
member.missing_when(MissingValue::Shortcut, move || value.get().is_none());
let shown = move || match recording.get() {
    true => so_far.get(),
    false => value.get(),
};
let words = move || match (recording.get(), shown().is_some()) {
    (true, _) => Some(strings::text(strings::PRESS_SHORTCUT)),
    (false, false) => Some(strings::text(strings::NO_SHORTCUT)),
    (false, true) => None,
};
let said =
    move || said_together([shown().map(|keys| shown_chord(&keys)), words(), described()]);
let note: RwSignal<Option<NodeId>> = signal(None);
let held: RwSignal<Option<FocusId>> = signal(None);
// It takes every key while it records, so it shows that it has the keyboard as a field being typed into does, whatever pressed it.
focus::show_cursor_on(held, move || recording.get());
let clear = move |_: Press| {
    give.run(None);
    if let Some(field) = held.peek() {
        focus::pass_to(field);
    }
};
let has_caption = !props.label_hidden;
let preferred = || Reactive::of(move || TextInputTokens::current().width(size));
let caption_width = (!member.in_field() && has_caption).then(preferred);
let frame_width = (!member.in_field() && !has_caption).then(preferred);
let caption_mark = member.caption_mark();
let caption = match props.label_hidden {
    true => Reactive::default(),
    false => props.label,
};

[view]
captioned size:size label:caption placement:(props.label_placement) note:(props.label_note) track_note_id:note required:caption_mark preferred_width:caption_width
    col align:stretch
        input_frame size:size focus:held disabled:(unavailable()) invalid:(invalid()) preferred_width:frame_width style:props.style
            row role:button a11y_label:(props.label.get()) described:(said()) described_by:(note.get()) invalid:(invalid()) disabled:(unavailable())
                    on_press:press on_key:(move |_: &Key| hear()) on_focus:(move |has: bool| if !has { stop.run() })
                    consumes_keys:(if recording.get() { ConsumedKeys::ALL_BUT_TAB } else { ConsumedKeys::ACTIVATION })
                    ringed_by_frame:true track_focus_id:held track_node_id:node
                    align:center gap:(shared::gap_sm(size)) min_height:(shared::control_height(size)) grow:1 min_width:0
                if let Some(keys) = shown()
                    kbd shortcut:keys size:size
                if let Some(words) = words()
                    row min_width:0 color:($text.ink.with_alpha($text.ink.a * shared::QUIET_ALPHA))
                        text "{words}" min_width:0 clip:(Clip::x()) text_wrap:nowrap font_size:(size.text_scale())em
            row slot:"trailing"
                if value.get().is_some() && !recording.get()
                    button icon:Mark::Close label:(strings::text(strings::CLEAR)) variant:ghost tone:ink size:small
                            disabled:(unavailable()) on_press:clear
        col font_size:(size.text_scale() * shared::CAPTION_RATIO)em
            error_lines errors:(Vec::from_iter(refused.get())) size:size
