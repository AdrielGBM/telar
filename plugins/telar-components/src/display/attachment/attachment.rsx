[logic]
use crate::display::attachment::attachment_actions::{
    AttachmentActionsProps, attachment_actions,
};
use crate::display::attachment::attachment_group::AttachmentListContext;
use crate::display::attachment::attachment_picture::{
    AttachmentPictureProps, attachment_picture,
};
use crate::display::attachment::attachment_progress::{
    AttachmentProgressProps, attachment_progress,
};
use crate::shared::files::{holds_picture, kind_mark, written_size};
use crate::shared::trigger::TriggerMember;
use crate::shared::work_status::WorkStatus;
use crate::shared::{IconContent, Mark};
use crate::{CardProps, CardTitle, card, strings};
use telar::files::PickedFile;
use telar::{
    Axis, ControlSize, Handler, ImageSource, LinkTarget, Press, Tone, Variant, use_membership,
};

/// Where an [`attachment`] stands: attached and not yet sent, on its way up, being worked on once it is there, failed, or done.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, telar::PreviewArg)]
pub enum AttachmentStatus {
    /// Attached and not yet sent: drawn as it is, its size under its name.
    #[default]
    Idle,
    /// On its way up: its name shimmers, "Uploading…" under it, and the bar of its `progress` across it when it has one.
    Uploading,
    /// Up, and being worked on, a document read or a video encoded: its name shimmers, "Processing…" under it.
    Processing,
    /// Failed: its name and its icon in the danger tone, and why under it, its `error` or "Upload failed"; the retry button shows where it has `on_retry`.
    Failed,
    /// Sent and ready: drawn as it is, its size under its name.
    Done,
}

impl AttachmentStatus {
    fn work(self) -> WorkStatus {
        match self {
            Self::Idle | Self::Done => WorkStatus::Done,
            Self::Uploading | Self::Processing => WorkStatus::Running,
            Self::Failed => WorkStatus::Failed,
        }
    }
}

/// A file or a picture attached: to a message being written, in a thread, in a list of uploads. A [`card`](crate::card) laid out as a row, its picture at its start, its name with what is said of it under it, and what acts on it at its end; or, `vertical`, as a tile with its picture across its top.
///
/// Handed a `file`, a [`PickedFile`], it says what that file says of itself: its name, its size in the kilobytes and megabytes a [`file_input`](crate::file_input) writes, the mark for its kind, a picture or another file, and, under this crate's `pictures` feature, a thumbnail read from it when it is a picture, holding no more pixels than it is drawn at, the mark standing in until it is decoded and for a file that cannot be. Everything can be written by hand too, a `label`, a `description`, an `icon` or a `thumbnail`, each taking the place of what the file says.
///
/// Its `status` says where it stands, never in looks alone: while it uploads or is processed its name shimmers as the theme's loading placeholders move, held still where motion is reduced, and "Uploading…" or "Processing…" stands under it; when it fails its name and icon take the danger tone and its `error` says why under it, "Upload failed" when it has none. While it uploads with a `progress`, a thin bar across it says how far, named "Uploading sales.pdf". An attachment whose status is bound stands inside a status region with no name, from the start, so a reader hears what changes as it changes.
///
/// `on_remove` puts a button at its end named "Remove sales.pdf", and `on_retry` one named "Retry sales.pdf" while it has failed, each a Tab stop of its own, with the caller's own controls in `action` between them. With `to` or `on_press` its whole face is pressed, a link or a button named by its name, and set in the `trigger` slot of a [`dialog`](crate::dialog), a [`popover`](crate::popover) or a [`menu`](crate::menu) it opens what that shows, as a card does; its buttons stay pressed on their own. Otherwise a reader hears a group named by its name, its name no heading: a list of files is not an outline. In an [`attachment_group`](crate::attachment_group) or a [`file_input`](crate::file_input)'s list of files, it is an item of that list, the group or link inside it when its face is pressed.
///
/// Right to left its picture stands at the right, at the start of the line, and its buttons at the left.
pub struct Props {
    /// The file attached, which the name, the size, the icon and the thumbnail are read from where they are not written by hand. `None` (the default) leaves everything to the props, which then need a `label`.
    #[props(some, default)]
    pub file: Option<PickedFile>,
    /// What the attachment is called: drawn as its title, and the name a reader hears it and its buttons by. `None` (the default) is the `file`'s name.
    #[props(some, into, default)]
    pub label: Option<Reactive<String>>,
    /// What is said under the name while the attachment is idle or done. `None` (the default) is the `file`'s size, where the platform says it, and nothing otherwise.
    #[props(some, into, default)]
    pub description: Option<Reactive<String>>,
    /// Drawn on a tile at its start where it has no thumbnail: an icon, `set:name`, or one of the catalog's marks. `None` (the default) is the mark for the kind of file its name says it is.
    #[props(some, into, default)]
    pub icon: Option<IconContent>,
    /// The picture drawn in place of the icon: a decoded `ImageData`, or where a load of one stands. `None` (the default) reads one from a `file` that holds a picture, under the `pictures` feature.
    #[props(some, into, default)]
    pub thumbnail: Option<Reactive<ImageSource>>,
    /// What the icon's color says while the attachment has not failed: `ink`, the default, or a named tone or a color of the caller's.
    #[props(into)]
    pub tone: Reactive<Tone> = Reactive::Const(Tone::Ink),
    /// Where the attachment stands: idle (the default), uploading, processing, failed, or done.
    #[props(into, default)]
    pub status: Reactive<AttachmentStatus>,
    /// Why it failed, said under its name while its status is `error`, so the failure is never its color alone. `None` (the default) says "Upload failed".
    #[props(some, into, default)]
    pub error: Option<Reactive<String>>,
    /// How far it has uploaded, from 0.0 to 1.0, drawn as a thin bar across it while its status is `uploading`. `None` (the default) draws none.
    #[props(some, into, default)]
    pub progress: Option<Reactive<f32>>,
    /// Puts a button at its end, named "Remove" and its name, that runs this.
    #[props(some, default)]
    pub on_remove: Option<Handler>,
    /// Puts a button before the remove button, named "Retry" and its name, shown while it has failed, that runs this.
    #[props(some, default)]
    pub on_retry: Option<Handler>,
    /// Whether its retry and remove buttons are unavailable: skipped by Tab, announced as disabled, taking no press, as a [`file_input`](crate::file_input) that is disabled leaves the files it lists. The controls in `action` take a `disabled` of their own, and a face pressed as a whole stays available.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// The caller's own controls on the attachment, a [`button`](crate::button) or a [`tag`](crate::tag), set between the retry and remove buttons, each pressed on its own. Nothing by default.
    #[props(default)]
    pub action: Children,
    /// Makes its whole face a link to where it goes: the file opened or downloaded.
    #[props(some, into, default)]
    pub to: Option<LinkTarget>,
    /// Makes its whole face a button named by its name, run on a press anywhere on it, Enter or Space: a preview opened.
    #[props(some, default)]
    pub on_press: Option<Handler<fn(Press)>>,
    /// The way it is laid out: a row with its picture at its start (`horizontal`, the default), or a tile with its picture across its top (`vertical`).
    #[props(default = Axis::Horizontal)]
    pub orientation: Axis,
    /// How large it is drawn, as a [`card`](crate::card) of the size is, its buttons and its picture with it.
    #[props(default)]
    pub size: ControlSize,
    /// How far it is set apart from what it sits on, as a card's `variant`: `outline` by default.
    pub variant: Variant = Variant::Outline,
    /// Amends the paint of the card it is, its **principal surface**.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

let file = props.file.clone();
let name: Reactive<String> = match (props.label.clone(), &file) {
    (Some(label), _) => label,
    (None, Some(file)) => Reactive::Const(file.name().to_string()),
    (None, None) => {
        return Err(LayoutError::Engine(
            "attachment: an attachment is heard by its name, so it needs a `file` or a `label`"
                .into(),
        ));
    }
};
let kind_from = match &file {
    Some(file) => file.name().to_string(),
    None => untrack(|| name.get()),
};
let size = props.size;
let status = props.status.clone();
let worked: Reactive<WorkStatus> = match &status {
    Reactive::Const(status) => Reactive::Const(status.work()),
    Reactive::Read(_) => {
        let status = status.clone();
        Reactive::of(move || status.get().work())
    }
};
let bound = matches!(status, Reactive::Read(_));
let failed: Reactive<bool> = {
    let status = status.clone();
    Reactive::of(move || status.get() == AttachmentStatus::Failed)
};
let uploading: Reactive<bool> = {
    let status = status.clone();
    Reactive::of(move || status.get() == AttachmentStatus::Uploading)
};
let size_words = file.as_ref().and_then(PickedFile::size).map(written_size);
let described: Reactive<Option<String>> = {
    let (status, error, description) = (
        status.clone(),
        props.error.clone(),
        props.description.clone(),
    );
    Reactive::of(move || match status.get() {
        AttachmentStatus::Uploading => Some(strings::text(strings::UPLOADING)),
        AttachmentStatus::Processing => Some(strings::text(strings::PROCESSING)),
        AttachmentStatus::Failed => Some(
            error
                .as_ref()
                .map(Reactive::get)
                .unwrap_or_else(|| strings::text(strings::UPLOAD_FAILED)),
        ),
        AttachmentStatus::Idle | AttachmentStatus::Done => description
            .as_ref()
            .map(Reactive::get)
            .or_else(|| size_words.clone()),
    })
};
let tone: Reactive<Tone> = {
    let (status, tone) = (status.clone(), props.tone.clone());
    Reactive::of(move || match status.get() {
        AttachmentStatus::Failed => Tone::Danger,
        _ => tone.get(),
    })
};
let icon = props
    .icon
    .clone()
    .unwrap_or_else(|| IconContent::Mark(kind_mark(&kind_from)));
let (thumbnail, read_from): (Reactive<Option<ImageSource>>, Option<PickedFile>) =
    match (props.thumbnail.clone(), &file) {
        (Some(given), _) => (Reactive::of(move || Some(given.get())), None),
        (None, Some(file)) if props.icon.is_none() && holds_picture(file.name()) => {
            (Reactive::Const(None), Some(file.clone()))
        }
        _ => (Reactive::Const(None), None),
    };
let across = props.orientation == Axis::Vertical;
let listed = use_membership::<AttachmentListContext>();
let keeps_width = listed.as_ref().is_some_and(|list| list.keeps_width);
let pressed = TriggerMember::find().opens() || props.to.is_some() || props.on_press.is_some();
let heard = name.clone();
let picture = Children::one(move || {
    attachment_picture(
        AttachmentPictureProps::props()
            .thumbnail(thumbnail.clone())
            .maybe_read_from(read_from.clone())
            .icon(icon.clone())
            .tone(tone.clone())
            .size(size)
            .across(across)
            .build(),
    )
});
let (media, cover) = match across {
    true => (Children::default(), picture),
    false => (picture, Children::default()),
};
let acts = props.on_remove.is_some() || props.on_retry.is_some() || props.action.is_handed();
let action = match acts {
    true => {
        let (name, failed) = (name.clone(), failed.clone());
        let (on_retry, on_remove, theirs) = (
            props.on_retry.clone(),
            props.on_remove.clone(),
            props.action.clone(),
        );
        let disabled = props.disabled.clone();
        Children::one(move || {
            let mut actions = AttachmentActionsProps::props()
                .name(name.clone())
                .failed(failed.clone())
                .disabled(disabled.clone())
                .size(size)
                .children(theirs.clone())
                .build();
            actions.on_retry = on_retry.clone();
            actions.on_remove = on_remove.clone();
            attachment_actions(actions)
        })
    }
    false => Children::default(),
};
let body = match props.progress.clone() {
    Some(value) => {
        let (name, uploading) = (name.clone(), uploading.clone());
        Children::one(move || {
            attachment_progress(
                AttachmentProgressProps::props()
                    .name(name.clone())
                    .value(value.clone())
                    .uploading(uploading.clone())
                    .build(),
            )
        })
    }
    None => Children::default(),
};

[view]
if listed.is_some()
    row role:listitem a11y_label:(heard.get()) min_width:0 shrink:(if keeps_width { 0.0 } else { 1.0 })
        view reported
else if pressed
    row min_width:0 shrink:1
        view reported
else
    row role:namedgroup a11y_label:(heard.get()) min_width:0 shrink:1
        view reported

[view "reported"]
if bound
    row role:status grow:1 min_width:0
        view face
else
    view face

[view "face"]
card title:name title_kind:CardTitle::Plain description:described status:worked media:media cover:cover action:action children:body
        to:props.to on_press:props.on_press size:size variant:props.variant style:props.style grow:1 min_width:0
