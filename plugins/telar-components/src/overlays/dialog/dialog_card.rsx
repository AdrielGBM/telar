[logic]
use crate::overlays::dialog::dialog::{DialogKind, DialogTokens, InitialFocus};
use crate::shared::icon_tile::{IconTileProps, icon_tile};
use crate::shared::scrim::Clear;
use crate::shared::{self, IconContent};
use crate::strings;
use telar::{BorderRadius, ControlSize, Point, Rect, Tone, Transition};

/// The fewest controls' heights of its body a card keeps in view between what stays put over and under it, room for a field with its label.
const BODY_LINES: f32 = 3.0;

/// The card a [`dialog`](crate::dialog) and a [`drawer`](crate::drawer) hold what they show on, so the two draw and behave alike: its `title` beside a Close, a `description` under them when it has one, its `icon` on a tile before both when it has one, then its `header`, which stays put, its `children`, which scroll when the card is too short for them, and last its `footer`, which stays in view while the body scrolls. A card too short to keep a few lines of its body between the two, as on a phone lying on its side with its keyboard up, scrolls all of it together instead, unless it has a `tallest` that is not.
///
/// It is what a reader hears as the dialog, named by its `title` and described by its `description`, and it takes the keyboard as it is built where its `initial_focus` says: onto the first control of its header, else of its body, else of its footer, else onto the card itself, or onto the card at once, unless a control it holds is marked `autofocus`. Where it stands and how large it is are its call's to say.
pub(crate) struct Props {
    /// The card's heading, shown beside its Close, and its name to a reader.
    #[props(into)]
    pub title: Reactive<String>,
    /// Where the title sits in the page's outline, [`HeadingLevel::One`] the page's own title.
    pub heading_level: HeadingLevel,
    /// Drawn quiet under the title, and what a reader hears the card described by. `None` (the default) draws and says nothing.
    #[props(into, default)]
    pub description: Reactive<Option<String>>,
    /// What a reader hears the card as; an alert draws no Close.
    #[props(default)]
    pub kind: DialogKind,
    /// Draw a Close beside the title, unless the card is an alert.
    pub close_button: bool = true,
    /// Where the keyboard lands as the card's layer hands it in, unless a control the card holds is marked `autofocus`.
    #[props(default)]
    pub initial_focus: InitialFocus,
    /// Runs each time the card has finished arriving, its `presence` played.
    #[props(some, default)]
    pub on_arrived: Option<Handler>,
    /// How large its gaps, its Close and its tile are drawn.
    #[props(default)]
    pub size: ControlSize,
    /// Space between the card's edge and what it holds.
    #[props(into)]
    pub pad: Reactive<f32>,
    /// Space kept between the card's edges and what it holds on top of `pad`, for a card that reaches under the bars the system keeps on the edges of the window. None by default.
    #[props(into)]
    pub clear: Reactive<Clear> = Reactive::default_to(|| Clear::default()),
    /// The radius of each of the card's corners.
    #[props(into)]
    pub corners: Reactive<BorderRadius>,
    /// Runs when the Close is pressed.
    #[props(some, default)]
    pub on_close: Option<Handler>,
    /// The name of the Close. `None` (the default) uses the localized `telar_components.close` message.
    #[props(some, into, default)]
    pub close_label: Option<Reactive<String>>,
    /// Amends the paint of the card.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// Drawn on a tile washed in its `tone`, before the title and the description, its side [`TileTokens::side`](crate::TileTokens::side). `None` (the default) draws no tile.
    #[props(some, into, default)]
    pub icon: Option<IconContent>,
    /// What the icon's color says.
    #[props(into)]
    pub tone: Reactive<Tone> = Reactive::default_to(|| Tone::Ink),
    /// What stays put between the title and the body while the body scrolls: a field that narrows the body, say. Nothing by default.
    #[props(default)]
    pub header: Children,
    /// The body, under the title.
    #[props(default)]
    pub children: Children,
    /// A row set at the card's end, under the body and out of its scroll.
    #[props(default)]
    pub footer: Children,
    /// A grab handle the card holds over its padding on one edge, placed and sized by itself, which a reader meets first, or last with `handle_last`. Nothing by default.
    #[props(default)]
    pub handle: Children,
    /// Whether a reader meets the handle after everything else the card holds, for one on the card's bottom edge.
    #[props(default)]
    pub handle_last: bool,
    /// How far the card is drawn from where it is laid out, across and down, as a drag on it moves it. Nowhere by default.
    #[props(into)]
    pub shift: Reactive<Point> = Reactive::default_to(|| Point::new(0.0, 0.0)),
    /// Follows a stroke that travels past a tap on the card and on anything it holds that takes no drag of its own, in the card's coordinates as it stood at the press. Nothing by default.
    #[props(some, default)]
    pub on_drag: Option<Handler<fn(f32, f32)>>,
    /// Runs as that stroke ends, where it ended.
    #[props(some, default)]
    pub on_drag_end: Option<Handler<fn(f32, f32)>>,
    /// Runs in place of [`on_drag_end`](Self::on_drag_end) where the stroke is given up: Escape, another button, or the window losing focus before it is let go.
    #[props(some, default)]
    pub on_drag_cancel: Option<Handler>,
    /// Kept at how tall the card would be laid out to hold everything it holds with its body unscrolled, whatever height it is laid out at now: for a drawer resting short of its whole panel. `None` (the default) keeps nothing.
    #[props(some, default)]
    pub whole: Option<RwSignal<f32>>,
    /// The tallest the card can stand, for a panel a stroke up or down moves between heights of its own: where that is tall enough, the stroke is the panel's over all but the body however short it stands now, and nothing else of it scrolls. `None` (the default) judges the card by the height it is laid out at.
    #[props(into, default)]
    pub tallest: Reactive<Option<f32>>,
    /// How the card arrives as its dialog opens and leaves as it closes. `None` (the default) plays nothing of its own, for a card shown on a frame that arrives and leaves for it.
    #[props(some, default)]
    pub presence: Option<Transition>,
    /// Draw no surface of its own, neither fill nor edge nor `style`, nor keep the room an edge takes on a surface of whole cells, for a card shown on a frame that paints it: a dialog's, floating or on its sheet.
    #[props(default)]
    pub bare: bool,
}

let size = props.size;
let kind = props.kind;
let holds_nothing =
    !props.header.is_handed() && !props.children.is_handed() && !props.footer.is_handed();
let panel_first = holds_nothing || props.initial_focus == InitialFocus::Panel;
let presence = props.presence;
let style = props.style;
let heading_level = props.heading_level;
let tokens = memo(DialogTokens::current);
let title_scale = move || {
    tokens
        .with(|tokens| tokens.title_scale)
        .unwrap_or_else(|| shared::heading_scale(heading_level))
};
let corners = props.corners;
let room = {
    let pad = props.pad;
    memo(move || shared::line_room(pad.get()))
};
let close_label = {
    let label = props.close_label;
    move || {
        label
            .as_ref()
            .map_or_else(|| strings::text(strings::CLOSE), |label| label.get())
    }
};
let top = signal(Rect::default());
let head = signal(Rect::default());
let held = signal(Rect::default());
let foot = signal(Rect::default());
let around_body = {
    let has_head = props.header.is_handed();
    let (has_body, has_foot) = (props.children.is_handed(), props.footer.is_handed());
    memo(move || {
        let gap = shared::gap_lg(size);
        let header = match has_head {
            true => gap + head.get().height,
            false => 0.0,
        };
        let footer = match has_foot {
            true => gap + foot.get().height,
            false => 0.0,
        };
        let above_body = match has_body {
            true => gap,
            false => 0.0,
        };
        top.get().height + header + above_body + footer
    })
};
let (pad, clear) = (props.pad, props.clear);
let around_all = memo(move || {
    let clear = clear.get();
    pad.get() * 2.0 + clear.top + clear.bottom
});
if let Some(whole) = props.whole {
    effect(move || {
        let laid = around_body.get() + held.get().height + around_all.get();
        if top.get().height > 0.0 && whole.peek() != laid {
            whole.set(laid);
        }
    });
}
let needed = memo(move || {
    let body = held
        .get()
        .height
        .min(BODY_LINES * shared::control_height(size));
    around_body.get() + body
});
let tallest = props.tallest;
let stands_taller = memo(move || {
    tallest
        .get()
        .is_some_and(|tallest| tallest - around_all.get() >= needed.get())
});
let least_shown = memo(move || match stands_taller.get() {
    true => around_body.get() + room.get() * 2.0,
    false => 0.0,
});
let least_held = memo(move || match stands_taller.get() {
    true => 0.0,
    false => needed.get() + room.get() * 2.0,
});
let close_pressed = props
    .on_close
    .map(|close| Handler::from(move |_: Press| close.run()));

[view]
if props.bare
    col gap:(shared::gap_lg(size)) pad_top:($props.pad + $props.clear.top) pad_bottom:($props.pad + $props.clear.bottom)
            pad_start:($props.clear.start) pad_end:($props.clear.end)
            role:(kind.role()) takes_focus a11y_label:$props.title described:($props.description) autofocus:(panel_first)
        view held
else
    col gap:(shared::gap_lg(size)) pad_top:($props.pad + $props.clear.top) pad_bottom:($props.pad + $props.clear.bottom)
            pad_start:($props.clear.start) pad_end:($props.clear.end)
            fill:(shared::surface()) stroke:(shared::border()) stroke_width:(shared::border_width()) radius_top_left:(corners.get().top_left)
            radius_top_right:(corners.get().top_right) radius_bottom_right:(corners.get().bottom_right)
            radius_bottom_left:(corners.get().bottom_left)
            surface:(style.clone()) role:(kind.role()) takes_focus a11y_label:$props.title described:($props.description)
            translate_x:($props.shift.x) translate_y:($props.shift.y)
            drag_threshold:(telar::DRAG_THRESHOLD) on_drag:props.on_drag on_drag_end:props.on_drag_end on_drag_cancel:props.on_drag_cancel
            presence:(presence) on_arrived:props.on_arrived autofocus:(panel_first)
        view held

[view "held"]
if props.handle.is_handed() && !props.handle_last
    children props.handle
// The room is inside what scrolls, not around it: the scroll of the body runs into it, and would otherwise run past it.
scroll shrink:1 min_height:$least_shown margin_top:(-$room) margin_bottom:(-$room) a11y_label:$props.title
    col pad_y:$room height:100% min_height:$least_held gap:(shared::gap_lg(size))
        view parts
if props.handle.is_handed() && props.handle_last
    children props.handle

[view "parts"]
col gap:(shared::gap_sm(size)) pad_x:$props.pad track_rect:top
    row align:start gap:(shared::gap_lg(size))
        if let Some(icon) = props.icon.clone()
            icon_tile icon:icon tone:props.tone size:size
        col grow:1 shrink:1 min_width:0 gap:(shared::gap_sm(size))
            row align:center justify:between gap:(shared::gap_lg(size))
                text "{$props.title}" role:(Role::Heading(heading_level)) font_size:(title_scale())em font_weight:$theme.font_weight_strong
                if kind.shows_close() && props.close_button
                    button icon:Mark::Close label:(close_label()) variant:ghost tone:ink size:size
                            on_press:close_pressed
            if let Some(description) = $props.description
                text "{$description}" color:(shared::muted()) a11y:hidden
if props.header.is_handed()
    col pad_x:$props.pad autofocus:fallback track_rect:head
        children props.header
if props.children.is_handed()
    // As wide as the card, so its bar stands in the padding rather than over the ends of the rows.
    scroll shrink:1 pad_x:$props.pad pad_y:$room margin_top:(-$room) margin_bottom:(-$room) a11y_label:$props.title
        col gap:(shared::gap_lg(size)) autofocus:fallback track_rect:held
            children props.children
if props.footer.is_handed()
    row justify:end wrap gap:(shared::gap_md(size)) pad_x:$props.pad autofocus:fallback track_rect:foot
        children props.footer
