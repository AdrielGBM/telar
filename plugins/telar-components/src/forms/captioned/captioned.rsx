[logic]
use crate::shared;
use crate::shared::field_member::FieldMember;
use telar::focus;
use telar::{BoxText, ControlSize, FocusId, NodeId, Rect, SizeDimension};

/// Where a control's caption stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, telar::PreviewArg)]
pub enum LabelPlacement {
    /// Above the control, as wide as it.
    #[default]
    Above,
    /// Beside it, at its start, centered on its first line. Inside a [`field_group`](crate::field_group) every caption beside its control takes the widest one's width, so the controls stand in one column; inside a [`field`](crate::field) the texts under the control begin under the control.
    Beside,
}

/// A small caption by a control, outside its frame, as a [`text_input`](crate::text_input) and a [`number_input`](crate::number_input) draw theirs: muted and at a caption's share of the text, above the control or beside it, with the required mark after it while [`required`](Self::required) says so. An empty `label` draws no caption and leaves the control as it is, with no box around it.
///
/// The caption is drawn and not heard: the control says its own name, which is the caption's text, and that it is required. A press on its words takes the keyboard to the control ([`focus`](Self::focus)), opening nothing, and shows the ring there, since the press landed somewhere else; for a control that [`activates`](Self::activates) it does what a press on the control does.
pub struct Props {
    /// How large the caption is drawn, at a caption's share of the text of a control this size.
    #[props(default)]
    pub size: ControlSize,
    /// The caption. Empty (the default) draws none.
    #[props(into, default)]
    pub label: Reactive<String>,
    /// Where the caption stands: above the control (the default) or beside it.
    #[props(default)]
    pub placement: LabelPlacement,
    /// Whether the control must be filled in, which the mark after the caption says while it reads true. `None` (the default) leaves no room for a mark: what a control outside a [`field`](crate::field) does, since only a field says it is required.
    #[props(some, into, default)]
    pub required: Option<Reactive<bool>>,
    /// The width the control takes where what holds it leaves the room, never wider than what holds it, when the caption and the control are the box their call places: with the caption beside it, that box is as much wider as the caption and the gap after it take. `None` (the default) takes the width of the box around it.
    #[props(some, into, default)]
    pub preferred_width: Option<Reactive<f32>>,
    /// What qualifies the caption, drawn after it on its line: a `tag` saying the field is recommended, or in beta. It is no part of the control's name: the control says it is described by the box holding it ([`track_note_id`](Self::track_note_id)), so a reader hears it after what else describes the control, as well as where it stands.
    #[props(default)]
    pub note: Children,
    /// Receives the node of the box holding [`note`](Self::note) once it is built, and is emptied when it goes: what the control names as described by it. `None` (the default) hands it to no one.
    #[props(some, default)]
    pub track_note_id: Option<RwSignal<Option<NodeId>>>,
    /// What the control holds, written out, as a slider's reading: at the end of the caption's line while the caption stands above the control, and after the control on its line otherwise, or while there is no caption. Drawn and not heard: the control says its own value.
    #[props(default)]
    pub value: Children,
    /// How tall the control's first line is, which a caption beside it is centered on. `None` (the default) is a control's height at this size, as a field's frame is.
    #[props(some, into, default)]
    pub line: Option<Reactive<f32>>,
    /// The control a press on the caption focuses, as the `track_focus_id:` its line publishes, for a frame that may hold controls of its own before that line, as a button in a text input's `header`. `None` (the default) focuses the first Tab stop inside the control, where Tab into it lands: the checked radio of a group, a slider's first thumb.
    #[props(some, into, default)]
    pub focus: Option<Reactive<Option<FocusId>>>,
    /// Whether a press on the caption activates the control it names, as a press on a checkbox's words ticks it, rather than only taking the keyboard there. For a control whose one action is what a press does.
    #[props(default)]
    pub activates: bool,
    /// The control the caption names.
    #[props(default)]
    pub children: Children,
}

let size = props.size;
let noted = props.note.is_handed();
let note = FieldMember::slot(&props.note);
let valued = props.value.is_handed();
let line = props.line.clone();
let first_line = move || {
    line.as_ref()
        .map_or_else(|| shared::control_height(size), Reactive::get)
};
let note_box = props.track_note_id.unwrap_or_else(|| signal(None));
let has_caption = shared::is_captioned(&props.label);
let beside = has_caption && props.placement == LabelPlacement::Beside;
let required = props.required.clone();
let marked = required.is_some();
let mark = {
    let required = required.clone();
    move || match required.as_ref().is_some_and(Reactive::get) {
        true => shared::REQUIRED_MARK,
        false => "",
    }
};
let marking = {
    let required = required.clone();
    move || required.as_ref().is_some_and(Reactive::get)
};
let caption_text = signal(BoxText::initial());
let caption_line = move || {
    telar::single_line_box(caption_text.get().em * size.text_scale() * shared::CAPTION_RATIO)
};
let gap = move || shared::gap_md(size);
let own_label = signal(Rect::default());
let label_box = signal(Rect::default());
let room = move || match beside {
    true => label_box.get().width + gap(),
    false => 0.0,
};
let member = FieldMember::find();
if beside {
    member.lines_up_label(move || own_label.get().width);
    member.stands_after(room);
}
let column = member.label_column();
let whole = signal(None::<NodeId>);
let named = props.focus.clone().map(|focus| memo(move || focus.get()));
// The note stands before the control in Tab order and may hold a control of its own, which the caption does not name.
let reached = move || match named {
    Some(named) => telar::untrack(|| named.get()),
    None => {
        let noted = note_box
            .peek()
            .map(focus::controls_within)
            .unwrap_or_default();
        let stops = whole.peek().map(focus::stops_in).unwrap_or_default();
        stops.into_iter().find(|stop| !noted.contains(stop))
    }
};
let filling = shared::sheet::filling();
let preferred = props.preferred_width.clone();
let bounded = {
    let (preferred, filling) = (preferred.clone(), filling.clone());
    move || preferred.is_some() && !filling()
};
let width = move || match (&preferred, filling()) {
    (Some(width), false) => SizeDimension::Px(width.get() + room()),
    _ => SizeDimension::Auto,
};

[view]
if beside
    row gap:(gap()) align:start track_text:caption_text track_node_id:whole
            width:(width()) max_width:(if bounded() { SizeDimension::Percent(1.0) } else { SizeDimension::Auto })
            min_width:(if bounded() { SizeDimension::Px(0.0) } else { SizeDimension::Auto })
        col shrink:0 justify:center min_width:(column()) min_height:(first_line()) track_rect:label_box
            row track_rect:own_label
                view heading
        col grow:1 min_width:0
            view control
else if has_caption
    col gap:(shared::spacing(size) * 0.75) track_text:caption_text track_node_id:whole
            width:(width()) max_width:(if bounded() { SizeDimension::Percent(1.0) } else { SizeDimension::Auto })
            min_width:(if bounded() { SizeDimension::Px(0.0) } else { SizeDimension::Auto })
        if valued
            row gap:(shared::gap_sm(size)) align:center
                row grow:1 min_width:0
                    view heading
                row shrink:0
                    children props.value
        else
            view heading
        children props.children
else
    view control

[view "control"]
if valued
    row gap:(shared::gap_sm(size)) align:center
        col grow:1 min_width:0
            children props.children
        row shrink:0
            children props.value
else
    children props.children

[view "heading"]
if noted
    row gap:(shared::gap_sm(size)) align:center
        row
            view marked
        row track_node_id:note_box align:center
            children note
else
    view marked

[view "marked"]
if props.activates
    row gap:(shared::gap_xs(size)) presses:(reached())
        view words
else
    row gap:(shared::gap_xs(size)) focuses:(reached())
        view words

[view "words"]
view caption
if marked
    text "{mark()}" font_size:(size.text_scale() * shared::CAPTION_RATIO)em color:(shared::error_ink())
            height:(caption_line()) shown:(marking()) a11y:hidden

[view "caption"]
text "{$props.label}" font_size:(size.text_scale() * shared::CAPTION_RATIO)em color:(shared::muted()) height:(caption_line())
