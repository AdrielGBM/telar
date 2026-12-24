[logic]
use crate::controls::input_frame::input_frame::text_indent_beside;
use crate::forms::field::context::MissingValue;
use crate::shared::Mark;
use crate::shared::field_member::FieldMember;
use crate::{LabelPlacement, TextInputTokens, shared, strings};
use telar::NodeId;
use telar::files::{self, FileDialog, FileFilter, PickedFile};
use telar_i18n::{Decimal, format_number};

/// A field files are picked into through the platform's file picker: a framed box, as a [`text_input`](crate::text_input)'s, that names what was picked, with a button at its end that opens the picker and, while it holds files, one that clears them. With [`multiple`](Self::multiple), each file picked is listed under the frame with its size and a button that removes it alone.
///
/// A pick replaces what the field held; canceling the picker leaves it as it was. The picker offers the files [`filters`](Self::filters) accept, and every file where there are none. A reader calls the group by its `label` and hears what the frame names.
///
/// Inside a [`field`](crate::field), its group is described by the field's description and errors and announced invalid while there is an error; while the field is required, the mark stands after its caption and a reader hears "Required" first in what describes the group, since a group is not filled in itself, and inside a [`form`](crate::form) the field misses a value while it holds no file. Its frame is drawn in the danger tone while invalid. Inside a [`field_group`](crate::field_group), it is disabled while the group is.
pub struct Props {
    /// The bound files. `None` (the default) is uncontrolled, starting with none.
    #[props(some, into, default)]
    pub value: Option<Binding<Vec<PickedFile>>>,
    /// Picks any number of files rather than one, and lists them under the frame. Off by default.
    #[props(default)]
    pub multiple: bool,
    /// The kinds of file the picker offers, each a name the user reads and the extensions it accepts. Empty (the default) offers every file.
    #[props(default)]
    pub filters: Vec<FileFilter>,
    /// A small caption stacked above the frame, and what a reader calls the field and the picker's title.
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
    /// What sits in the frame before the name of what was picked, in the input's ink: a glyph, an `icon`, a `spinner`. It stands as far from the frame's side as from its top and bottom, centered in a square at least an icon wide.
    #[props(default)]
    pub leading: Children,
    /// What sits in the frame after the name of what was picked, before the buttons that clear it and open the picker, in the input's ink: a glyph, an `icon`, or a control such as a `button`, built as a member of the frame ([`FramedContext`](crate::FramedContext)), so a `button` there rounds its corners concentric with the frame's.
    #[props(default)]
    pub trailing: Children,
    /// What the field's color says: a named tone, or a color of the caller's (`tone:$theme.brand`), which the soft button that opens the picker is drawn in. `ink` (the default) draws it in the ink of the place, as the frame's other buttons are.
    #[props(into)]
    pub tone: Reactive<Tone> = Reactive::Const(Tone::Ink),
    /// How large the field is drawn: the frame's height, padding and text, its buttons, the caption and the list, as [`ControlSize`] works them out.
    #[props(default)]
    pub size: ControlSize,
    /// Whether the field is unavailable. While true, or while a [`field_group`](crate::field_group) it is in is disabled, its buttons take no press, are skipped by Tab and announced as disabled, and it draws muted.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Fires with the files every change leaves the field holding: a pick, a clear, a removal.
    #[props(some, default)]
    pub on_change: Option<Handler<fn(Vec<PickedFile>)>>,
    /// Amends the paint of the frame, the field's **principal surface**. See [`telar::SurfaceStyle`] for when a theme token or [`TextInputTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
}

/// `bytes` as a reader reads a file's size: whole kilobytes up to a megabyte, never below one, then megabytes to a tenth, in the locale's digits.
fn written_size(bytes: u64) -> String {
    match bytes < 1_000_000 {
        true => {
            let kilobytes = bytes.div_ceil(1_000).max(1);
            strings::text_with(strings::KILOBYTES, &[("count", &format_number(kilobytes))])
        }
        false => {
            let tenths = (bytes + 50_000) / 100_000;
            let mut megabytes = Decimal::from(tenths);
            megabytes.multiply_pow10(-1);
            strings::text_with(strings::MEGABYTES, &[("count", &format_number(megabytes))])
        }
    }
}

let size = props.size;
let multiple = props.multiple;
let value = props.value.unwrap_or_else(|| signal(Vec::new()).into());
let note: RwSignal<Option<NodeId>> = signal(None);
let member = FieldMember::find();
let unavailable = member.disabled(props.disabled.clone());
let invalid = member.invalid();
let described = member.group_description();
member.prefers_width(move || TextInputTokens::current().width(size));
{
    let empty = value.clone();
    member.missing_when(MissingValue::File, move || empty.with(Vec::is_empty));
}
let changed = {
    let (on_change, value) = (props.on_change.clone(), value.clone());
    move |files: Vec<PickedFile>| {
        value.set(files.clone());
        if let Some(on_change) = &on_change {
            on_change.run(files);
        }
    }
};
let choose = {
    let (label, filters, changed) =
        (props.label.clone(), props.filters.clone(), changed.clone());
    move |_: Press| {
        let request = FileDialog {
            title: Some(label.get()),
            filters: filters.clone(),
            ..FileDialog::default()
        };
        let changed = changed.clone();
        let picked = move |files: Vec<PickedFile>| {
            if !files.is_empty() {
                changed(files);
            }
        };
        let _task = match multiple {
            true => files::open_files(request, picked),
            false => files::open_file(request, move |file| picked(file.into_iter().collect())),
        };
    }
};
let clear = {
    let changed = changed.clone();
    move |_: Press| changed(Vec::new())
};
let remove = {
    let (changed, value) = (changed.clone(), value.clone());
    move |at: usize| {
        let mut files = value.get();
        if at < files.len() {
            files.remove(at);
            changed(files);
        }
    }
};
let named = {
    let value = value.clone();
    move || {
        value.with(|files| match files.as_slice() {
            [] => strings::text(strings::NO_FILE_CHOSEN),
            [file] => file.name().to_string(),
            many => strings::text_with(
                strings::FILES_CHOSEN,
                &[("count", &format_number(many.len() as u64))],
            ),
        })
    }
};
let holding = {
    let value = value.clone();
    move || value.with(|files| !files.is_empty())
};
let listed = move || value.get().into_iter().enumerate().collect::<Vec<_>>();
let has_caption = !props.label_hidden;
let preferred = || Reactive::of(move || TextInputTokens::current().width(size));
let caption_width = (!member.in_field() && has_caption).then(preferred);
let frame_width = (!member.in_field() && !has_caption).then(preferred);
let caption_mark = member.caption_mark();
let caption = match props.label_hidden {
    true => Reactive::default(),
    false => props.label.clone(),
};
let choose_label = match multiple {
    true => strings::CHOOSE_FILES,
    false => strings::CHOOSE_FILE,
};
let leading = FieldMember::slot(&props.leading);
let trailing = FieldMember::slot(&props.trailing);

[view]
captioned size:size label:caption placement:(props.label_placement) note:(props.label_note.clone()) note_id:note required:caption_mark preferred_width:caption_width
    col role:namedgroup a11y_label:(props.label.get()) described:(described()) described_by:(note.get()) invalid:(invalid())
        input_frame size:size disabled:(unavailable()) invalid:(invalid()) preferred_width:frame_width style:props.style
                leading:(leading.clone())
            row align:center grow:1 min_width:0 height:(shared::control_height(size)) font_size:(size.text_scale())em
                    color:(if holding() { $text.ink } else { shared::muted() })
                text "{named()}" lines:1 ellipsis
            row slot:"trailing" align:center gap:(shared::gap_xs(size))
                children trailing
                if holding()
                    button icon:Mark::Close label:(strings::text(strings::CLEAR)) variant:ghost tone:ink size:small
                            disabled:(unavailable()) on_press:(clear.clone())
                button label:(strings::text(choose_label)) variant:soft tone:(props.tone.clone()) size:small
                        disabled:(unavailable()) on_press:(choose.clone())
            col slot:"footer" align:stretch
                if multiple
                    for (at, file) in listed() key (*at, file.name().to_string(), file.size())
                        row align:center gap:(shared::gap_sm(size)) font_size:(size.text_scale())em
                            text "{file.name()}" lines:1 ellipsis grow:1 min_width:0
                                    margin_start:(text_indent_beside(size, shared::control_height(ControlSize::Small)))
                            if let Some(bytes) = file.size()
                                text "{written_size(bytes)}" color:(shared::muted()) shrink:0
                            button icon:Mark::Close label:(strings::text_with(strings::REMOVE_FILE, &[("name", file.name())])) variant:ghost tone:ink size:small
                                    disabled:(unavailable()) on_press:({ let remove = remove.clone(); move |_| remove(at) })
