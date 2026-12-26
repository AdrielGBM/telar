[logic]
use crate::TextInputTokens;
use crate::layout::control_part::control_part::PartMember;
use crate::layout::framed::framed::FramedContext;
use crate::shared;
use crate::shared::row_cells::ActionCellContext;
use telar::{
    BoxText, ControlSize, Direction, FocusId, ItemCursor, NodeId, Rect, SizeDimension, effect,
};

/// The framed box an input is typed into, with what sits at its edges: the frame of a [`text_input`](crate::text_input), and of any field an application builds from an `input` the same way, a currency or a color typed in.
///
/// What it holds, an `input` the whole height of the box, stands between `leading` and `trailing`, with `header` above it and `footer` below, each a member of the frame ([`FramedContext`]), so a `button` there rounds its corners concentric with the frame's and stands as far from its side as from its top and bottom. It draws the focus ring of the control [`focus`](Self::focus) names, as the frame round the line typed into, and its frame in the danger tone while [`invalid`](Self::invalid). Its paint and spacing are a text input's ([`TextInputTokens`]).
pub struct Props {
    /// How large the frame is drawn: its height, padding and gaps, as [`ControlSize`] works them out.
    #[props(default)]
    pub size: ControlSize,
    /// What is typed into: an `input`, as tall as the frame for one line.
    #[props(default)]
    pub children: Children,
    /// What sits in the frame before what is typed into, in the frame's ink: a mark, an `icon`, a `spinner`. It stands as far from the frame's side as from its top and bottom, centered in a square at least an icon wide. A text there reads in the direction its own first letter is written in, so a Latin `https://` stays left to right on a right-to-left page.
    #[props(default)]
    pub leading: Children,
    /// What sits in the frame after what is typed into: a mark, an `icon`, or a control such as a `button`, which stands far enough from the line to be found across [`MIN_TARGET`](telar::MIN_TARGET). Placed as [`leading`](Self::leading) is, at the other end.
    #[props(default)]
    pub trailing: Children,
    /// What stands inside the frame above the line typed into, across its whole width: the message being replied to, the files about to be sent. A control there is a member of the frame as what [`leading`](Self::leading) holds is, standing as far from the frame's top as from its side. While what it holds shows nothing, it takes no room.
    #[props(default)]
    pub header: Children,
    /// What stands inside the frame below the line typed into, across its whole width: the buttons a message composer attaches and sends with. Placed as [`header`](Self::header) is, against the frame's bottom.
    #[props(default)]
    pub footer: Children,
    /// The text of the lines it holds, when it holds several (`track_text:` on the `input`): the frame then pads them so one line stands as tall as an input of one line, and sets what its edges hold level with the first. `None` (the default) holds one line.
    #[props(some, into, default)]
    pub lines: Option<Reactive<BoxText>>,
    /// The control whose focus the frame shows and that a tap on the frame outside it reaches, as the `track_focus_id:` its `input` publishes. The keyboard stays in that control while it walks a list of suggestions, so the frame keeps its ring then too, and the suggestion its cursor rests on wears only the cursor's highlight. `None` (the default) shows none and passes no tap.
    #[props(some, into, default)]
    pub focus: Option<Reactive<Option<FocusId>>>,
    /// Whether what it holds is unavailable: the frame, its ink and what its edges hold draw muted, and none of it takes a press.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Whether what it holds fails its checks: the frame is drawn in the danger tone.
    #[props(into, default)]
    pub invalid: Reactive<bool>,
    /// The direction the line typed into and what stands at its ends are laid out and read in, in place of the place's around it: a field of a web address reads left to right on a right-to-left page with its `https://` at its left. `None` (the default) keeps the place's; the header, the footer and the frame keep it either way.
    #[props(default)]
    pub reads: Option<Direction>,
    /// The width the frame takes where what holds it leaves the room, never wider than what holds it, when it is the box its call places. `None` (the default) takes the width of the box around it.
    #[props(some, into, default)]
    pub preferred_width: Option<Reactive<f32>>,
    /// Amends the paint of the frame, its **principal surface**. See [`telar::amend_surface`] for when a theme token or [`TextInputTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

/// How much further than the row's gap what the trailing edge holds, `height` tall and perhaps a control the pointer operates, stands from what is typed into: that keeps every point of its own rect, so without it a control smaller than [`MIN_TARGET`](telar::MIN_TARGET) would be found across less than that on that side.
fn room_before_trailing(size: ControlSize, height: f32) -> f32 {
    ((telar::MIN_TARGET - height) / 2.0 - shared::gap_sm(size)).max(0.0)
}

/// The space above and below lines each `line` tall, so one line stands as tall as an input of one line beside it.
fn pad_y(size: ControlSize, line: f32) -> f32 {
    ((shared::control_height(size) - line) / 2.0).max(0.0)
}

/// How far further in than the side of a one-line frame's `header` or `footer`, beside controls `standing` tall there, its text starts, so it lines up with the text of the line typed into.
pub(crate) fn text_indent_beside(size: ControlSize, standing: f32) -> f32 {
    (TextInputTokens::current().pad_x(size) - pad_y(size, standing)).max(0.0)
}

let size = props.size;
let multiline = props.lines.is_some();
let lines = props.lines.clone();
let line = memo(move || lines.as_ref().map(|text| text.get().line));
let line_height = move || line.get();
let edge = || {
    FramedContext::new(
        move || TextInputTokens::current().radius(),
        move |height| match line_height() {
            Some(line) => pad_y(size, line),
            None => ((shared::control_height(size) - height) / 2.0).max(0.0),
        },
    )
};
let (leading_edge, trailing_edge) = (edge(), edge());
let (header_edge, footer_edge) = (edge(), edge());
let heads = props.header.is_handed();
let foots = props.footer.is_handed();
let (header_held, footer_held) = (signal(Rect::default()), signal(Rect::default()));
let leads = props.leading.is_handed();
let trails = props.trailing.is_handed();
let slotted = leads || trails;
let standing = move |edge: &FramedContext| {
    edge.standing_height()
        .unwrap_or_else(|| shared::icon_size(size))
};
let side = move |edge: &FramedContext| edge.inset(standing(edge));
let across_inset =
    move |edge: &FramedContext, held: RwSignal<Rect>| match held.get().height > 0.0 {
        true => side(edge),
        false => 0.0,
    };
let disabled = props.disabled.clone();
let edge_ink = {
    let (disabled, invalid) = (props.disabled.clone(), props.invalid.clone());
    move || match (disabled.get(), invalid.get()) {
        (true, _) => shared::muted(),
        (false, true) => shared::error_ink(),
        (false, false) => shared::control_border(),
    }
};
let focus = props.focus.clone();
let held = memo(move || focus.as_ref().and_then(Reactive::get));
let framed = move || held.get();
let filling = shared::sheet::filling();
let preferred = props.preferred_width.clone();
let bounded = {
    let (preferred, filling) = (preferred.clone(), filling.clone());
    move || preferred.is_some() && !filling()
};
let width = move || match (&preferred, filling()) {
    (Some(width), false) => SizeDimension::Px(width.get()),
    _ => SizeDimension::Auto,
};
let tokens = memo(TextInputTokens::current);
let frame_node: RwSignal<Option<NodeId>> = signal(None);
let typed_into = props.focus.is_some();
if typed_into {
    let entry: RwSignal<Option<FocusId>> = signal(None);
    effect(move || {
        entry.set_if_changed(held.get());
    });
    let disabled = props.disabled.clone();
    PartMember::find().entered(entry, frame_node, move || !disabled.get());
}
// What the frame holds is worked once the field's cell of a grid or its place in a toolbar is entered, as the field is, so none of it is a cell or an item of its own; with nothing typed into, a toolbar has no field to enter and its buttons are the items.
let off_toolbar = |content: &Children| match typed_into {
    true => content.without_membership::<ItemCursor>(),
    false => content.clone(),
};
let apart =
    |content: &Children| off_toolbar(&content.without_membership::<ActionCellContext>());
let lines_held = off_toolbar(&props.children);
let (leading, trailing) = (apart(&props.leading), apart(&props.trailing));
let (header, footer) = (apart(&props.header), apart(&props.footer));

[view]
col align:stretch
        width:(width()) max_width:(if bounded() { SizeDimension::Percent(1.0) } else { SizeDimension::Auto })
        min_width:(if bounded() { SizeDimension::Px(0.0) } else { SizeDimension::Auto })
        fill:(shared::surface_alt()) stroke:(edge_ink()) stroke_width:($tokens.border_width()) radius:($tokens.radius())
        surface:props.style track_node_id:frame_node frames_focus_of:(framed())
        presses:(framed())
        disabled:(disabled.get()) color:(if disabled.get() { shared::muted() } else { $text.ink })
    if heads
        col align:stretch pad_x:(side(&header_edge)) pad_top:(across_inset(&header_edge, header_held))
            col align:stretch track_rect:header_held
                children header member_of:header_edge
    row axis:(if slotted { Axis::Horizontal } else { Axis::Vertical })
            align:(match (slotted, multiline) { (false, _) => AlignItems::STRETCH, (true, true) => AlignItems::START, (true, false) => AlignItems::CENTER })
            gap:(shared::gap_sm(size)) pad_x:($tokens.pad_x(size)) dir:(props.reads)
            pad_start:(if leads { side(&leading_edge) } else { $tokens.pad_x(size) })
            pad_end:(if trails { side(&trailing_edge) } else { $tokens.pad_x(size) })
            pad_y:(line_height().map_or(0.0, |line| pad_y(size, line)))
        if leads
            row min_width:(shared::icon_size(size)) min_height:(shared::icon_size(size)) shrink:0 align:center justify:center dir:auto
                children leading member_of:leading_edge
        children lines_held
        if trails
            row min_width:(shared::icon_size(size)) min_height:(shared::icon_size(size)) shrink:0 align:center justify:center dir:auto
                    margin_start:(room_before_trailing(size, standing(&trailing_edge)))
                children trailing member_of:trailing_edge
    if foots
        col align:stretch pad_x:(side(&footer_edge)) pad_bottom:(across_inset(&footer_edge, footer_held))
            col align:stretch track_rect:footer_held
                children footer member_of:footer_edge
