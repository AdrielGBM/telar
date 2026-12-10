[logic]
use crate::look::ToneLook;
use crate::overlays::dialog::dialog::{DialogKind, DialogTokens};
use crate::shared::scrim::Clear;
use crate::shared::{self, Picture, PictureProps, picture};
use crate::strings;
use telar::{BorderRadius, ControlSize, Point, Rect, Tone, Transition, Variant};

/// The card a [`dialog`](crate::dialog) and a [`drawer`](crate::drawer) hold what they show on, so the two draw and behave alike: its `title` beside a Close, a `description` under them when it has one, its `icon` on a badge before both when it has one, then its `children`, which scroll when the card is too short for them, and last its `footer`, which stays in view while the body scrolls.
///
/// It is what a reader hears as the dialog, named by its `title` and described by its `description`, and it takes the keyboard as it is built: onto the first control of its body, else of its footer, else onto the card itself. Where it stands and how large it is are its call's to say.
pub(crate) struct Props {
    /// The card's heading, shown beside its Close, and its name to a reader.
    #[props(into)]
    pub title: Reactive<String>,
    /// Where the title sits in the page's outline: 1 for the page's own title, down to 6; a number outside is the nearest of the two.
    pub heading_level: u8,
    /// Drawn quiet under the title, and what a reader hears the card described by. `None` (the default) draws and says nothing.
    #[props(some, into, default)]
    pub description: Option<Reactive<String>>,
    /// What a reader hears the card as, and whether it draws a Close.
    #[props(default)]
    pub kind: DialogKind,
    /// How large its gaps, its Close and its badge are drawn.
    #[props(default)]
    pub size: ControlSize,
    /// Space between the card's edge and what it holds.
    #[props(into)]
    pub pad: Reactive<f32>,
    /// Space kept between the card's edges and what it holds on top of `pad`, for a card that reaches under the bars the system keeps on the edges of the window. None by default.
    #[props(into)]
    pub clear: Reactive<Clear> = Reactive::Const(Clear::default()),
    /// The radius of each of the card's corners.
    #[props(into)]
    pub corners: Reactive<BorderRadius>,
    /// Runs when the Close is pressed.
    #[props(default = Handler::from(|| {}))]
    pub on_close: Handler,
    /// The name of the Close. `None` (the default) uses the localized `telar_components.close` message.
    #[props(some, into, default)]
    pub close_label: Option<Reactive<String>>,
    /// The card's surface color. `None` (the default) is the theme's `surface`.
    #[props(some, into, default)]
    pub color: Option<Reactive<Color>>,
    /// Amends the paint of the card.
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
    /// Drawn on a badge washed in its `tone`, before the title and the description, its side [`DialogTokens::badge`]. `None` (the default) draws no badge.
    #[props(some, into, default)]
    pub icon: Option<Picture>,
    /// What the icon's color says.
    #[props(into)]
    pub tone: Reactive<Tone> = Reactive::Const(Tone::Ink),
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
    pub shift: Reactive<Point> = Reactive::Const(Point::new(0.0, 0.0)),
    /// Follows a stroke that travels past a tap on the card and on anything it holds that takes no drag of its own, in the card's coordinates as it stood at the press. Nothing by default.
    #[props(some, default)]
    pub on_drag: Option<Handler<fn(f32, f32)>>,
    /// Runs as that stroke ends, where it ended.
    #[props(some, default)]
    pub on_drag_end: Option<Handler<fn(f32, f32)>>,
    /// Kept at how tall the card would be laid out to hold everything it holds with its body unscrolled, whatever height it is laid out at now: for a drawer resting short of its whole panel. `None` (the default) keeps nothing.
    #[props(some, default)]
    pub whole: Option<RwSignal<f32>>,
    /// How the card arrives as its dialog opens and leaves as it closes.
    pub presence: Transition,
}

let size = props.size;
let kind = props.kind;
let presence = props.presence;
let heading_level = props.heading_level;
let tokens = memo(DialogTokens::current);
let badge = ToneLook::shown(props.tone.clone(), Variant::Soft);
let corners = props.corners.clone();
let close_label = {
    let label = props.close_label.clone();
    move || label.as_ref().map_or_else(|| strings::text(strings::CLOSE), |label| label.get())
};
let described = {
    let description = props.description.clone();
    move || description.as_ref().map(|description| description.get())
};
let card = signal(Rect::default());
let top = signal(Rect::default());
let held = signal(Rect::default());
let foot = signal(Rect::default());
if let Some(whole) = props.whole {
    let (pad, clear) = (props.pad.clone(), props.clear.clone());
    let (has_body, has_foot) = (props.children.is_handed(), props.footer.is_handed());
    effect(move || {
        let card = card.get();
        let top = top.get();
        let gap = shared::gap_lg(size);
        let body = match has_body {
            true => gap + held.get().height,
            false => 0.0,
        };
        let footer = match has_foot {
            true => gap + foot.get().height,
            false => 0.0,
        };
        let laid = top.y + top.height - card.y + body + footer + pad.get() + clear.get().bottom;
        if card.height > 0.0 && whole.peek() != laid {
            whole.set(laid);
        }
    });
}

[view]
col gap:(shared::gap_lg(size)) pad_top:($props.pad + $props.clear.top) pad_bottom:($props.pad + $props.clear.bottom)
        pad_start:($props.pad + $props.clear.start) pad_end:($props.pad + $props.clear.end)
        fill:(shared::resolve(&props.color, shared::surface)) stroke:(shared::border())
        stroke_width:(shared::border_width()) radius_top_left:(corners.get().top_left)
        radius_top_right:(corners.get().top_right) radius_bottom_right:(corners.get().bottom_right)
        radius_bottom_left:(corners.get().bottom_left)
        surface:(props.style.clone()) role:(kind.role()) takes_focus a11y_label:$props.title described:(described()) input_opaque
        translate_x:($props.shift.x) translate_y:($props.shift.y)
        drag_threshold:(telar::DRAG_THRESHOLD) on_drag:props.on_drag on_drag_end:props.on_drag_end
        presence:(presence) track_rect:card
    if props.handle.is_handed() && !props.handle_last
        children props.handle
    col gap:(shared::gap_sm(size)) track_rect:top
        row align:start gap:(shared::gap_lg(size))
            if let Some(icon) = props.icon.clone()
                col shrink:0 width:($tokens.badge(size)) height:($tokens.badge(size))
                        radius:(shared::radius_control()) align:center justify:center
                        fill:(badge.fill($text.ink)) color:(badge.ink($text.ink)) a11y:hidden
                    picture icon:icon size:size
            col grow:1 shrink:1 min_width:0 gap:(shared::gap_sm(size))
                row align:center justify:between gap:(shared::gap_lg(size))
                    heading text:$props.title level:heading_level
                    if kind.shows_close()
                        button icon:Mark::Close label:(close_label()) variant:ghost tone:ink size:size
                                on_press:(props.on_close.clone())
                if let Some(description) = props.description.clone()
                    text "{$description}" color:(shared::muted()) a11y:hidden
    if props.children.is_handed()
        scroll shrink:1 a11y_label:$props.title
            col gap:(shared::gap_lg(size)) focus_start track_rect:held
                children props.children
    if props.footer.is_handed()
        row justify:end wrap gap:(shared::gap_md(size)) focus_start track_rect:foot
            children props.footer
    if props.handle.is_handed() && props.handle_last
        children props.handle
