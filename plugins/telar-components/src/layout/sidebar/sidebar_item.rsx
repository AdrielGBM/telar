[logic]
use crate::layout::sidebar::context::{SidebarContext, SidebarFold, reveal_as_current};
use crate::layout::sidebar::sidebar_row::{SidebarRowProps, sidebar_row};
use crate::shared::disclosure_chevron::{
    DisclosureChevronProps, disclosure_chevron, open_mark_or,
};
use crate::shared::trigger::{TriggerContext, TriggerMember};
use crate::shared::{self, IconContent};
use crate::{ButtonProps, TooltipProps, button, tooltip};
use telar::{
    ConsumedKeys, ControlSize, Key, LinkTarget, NamedKey, NodeId, Side, Tone, Variant, focus,
    use_direction_at,
};

/// One way through a [`sidebar`](crate::sidebar): an `icon` and its words, always both, a link with `to` or a button with `on_press`, in a [`sidebar_group`](crate::sidebar_group) or alone.
///
/// Marked `current`, it is drawn in the theme's held wash, announced as the page shown, and brought into view in the sidebar's scroll as it becomes so. What sits in `trailing` stands at its end, a count in a [`tag`](crate::tag) a reader hears by the tag's own name; its `action`, a small [`button`](crate::button) with an icon, appears beside it while the pointer is over the item or the keyboard is inside it, and is there for the keyboard and a reader all along.
///
/// Items set inside it are the level under it, indented, which it opens and shuts: a press opens and shuts them where the item goes nowhere of its own, and a chevron after its words does where it is a link; its `open_mark` replaces the chevron. They are built as they first open, and keep their state while they are shut.
///
/// Every item is a stop in the tab order. The up and down arrows, Home and End move the keyboard from one shown to the next as well, round at either end, and the arrow pointing the way the line reads opens the level under an item, the other one shutting it.
///
/// In a sidebar folded to icons it is its icon alone, or the first letter of its words where it has none, its words in a tooltip and still its name; its count, its action and the level under it are out of sight, and a press on an item that would open that level opens the sidebar with it. Nothing on the item says so: it reads the [`SidebarContext`].
///
/// Set in the `trigger` slot of a [`menu`](crate::menu), a [`popover`](crate::popover) or a [`dialog`](crate::dialog), it opens it, as every control there does: a switch between workspaces in the header, an account in the footer.
pub struct Props {
    /// What it says, and the name a reader hears it by.
    #[props(into)]
    pub label: Reactive<String>,
    /// What stands before its words, and alone in a sidebar folded to icons: an icon, `set:name` (`icon:"lucide:house"`), one of the catalog's marks, or content of the caller's, such as an avatar. `None` (the default) draws none.
    #[props(some, into, default)]
    pub icon: Option<IconContent>,
    /// Makes it a link to where it goes, followed on a press or on Enter once `on_press` has run. One that leaves the application is marked so, and called so.
    #[props(some, into, default)]
    pub to: Option<LinkTarget>,
    /// Whether it goes to the page shown now. Off by default.
    #[props(into, default)]
    pub current: Reactive<bool>,
    /// Runs when it is pressed, handed the [`Press`].
    #[props(some, default)]
    pub on_press: Option<Handler<fn(Press)>>,
    /// Whether it is unavailable: it takes no press, is passed over by the keyboard, is announced as disabled, and draws muted.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Whether the level under it is open, bound to a signal or a part of a value one holds. `None` (the default) keeps its own, starting shut.
    #[props(some, into, default)]
    pub open: Option<Binding<bool>>,
    /// Runs with whether the level under it is open each time the person opens or shuts it.
    #[props(some, default)]
    pub on_change: Option<Handler<fn(bool)>>,
    /// How large it is drawn: its height, icon, words and gaps, as [`ControlSize`] works them out. What its slots hold is sized where it is written.
    #[props(default)]
    pub size: ControlSize,
    /// Amends the paint of the item, its **principal surface**, at rest, hovered and pressed.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// What stands at its end: a count in a `tag`. Nothing by default.
    #[props(default)]
    pub trailing: Children,
    /// A control for the item itself, at its end, drawn under the pointer or the keyboard: a `button` with an icon, or a [`menu`](crate::menu) of what can be done with it. Nothing by default.
    #[props(default)]
    pub action: Children,
    /// What stands in place of the mark saying the item opens the level under it, or what the component whose `trigger` it stands in shows, built from whether that is open now: an `icon` that is one while it is and another while it is not (`slot:"open_mark" with:open`), set where the mark stands and hidden from readers as it is. Left out of an item that is a link, the button that opens that level is still there to press and to be heard. Not handed (the default), the mark is the catalog's; [`Template::empty`](telar::Template::empty) leaves it out.
    #[props(default)]
    pub open_mark: Template<Reactive<bool>>,
    /// The level under it: more items.
    #[props(default)]
    pub children: Children,
}

let size = props.size;
let context = SidebarContext::find();
let icons = memo(move || context.is_some_and(|context| context.shows_icons()));
let hint = context
    .filter(|context| context.fold.peek() == SidebarFold::Icon)
    .map(|_| props.label.clone());
let around = TriggerMember::find();
let branches = props.children.is_handed();
let links = props.to.is_some();
let kept_open: Binding<bool> = props.open.unwrap_or_else(|| signal(false).into());
let open = match props.on_change {
    Some(on_change) => kept_open.on_set(move |open| on_change.run(*open)),
    None => kept_open,
};
let row: RwSignal<Option<NodeId>> = signal(None);
// Folded to icons there is no room for the level under the item, so opening it opens the sidebar too.
let set_open = move |now: bool| {
    if now && let Some(context) = context.filter(|_| icons.peek()) {
        context.set_open(true);
    }
    open.set_if_changed(now);
};
let shown = memo(move || open.get() && !icons.get());
let toggle = move || set_open(!untrack(|| shown.get()));
let deeper = move || match row.get().is_some_and(|row| use_direction_at(row).is_rtl()) {
    true => (NamedKey::ArrowLeft, NamedKey::ArrowRight),
    false => (NamedKey::ArrowRight, NamedKey::ArrowLeft),
};
let walks = move |key: &Key| {
    let (into, out) = untrack(deeper);
    match key {
        Key::Named(named) if *named == into && !shown.peek() => set_open(true),
        Key::Named(named) if *named == out && shown.peek() => set_open(false),
        _ => return false,
    }
    true
};
let disclosure = branches.then(|| {
    TriggerContext::panel(
        Reactive::of(move || shown.get()),
        toggle,
        walks,
        || ConsumedKeys::ACTIVATION | ConsumedKeys::ARROW_LEFT | ConsumedKeys::ARROW_RIGHT,
        props.disabled.clone(),
    )
});
let content_id = disclosure
    .as_ref()
    .map_or_else(|| signal(None), TriggerContext::controls);
let content_node: RwSignal<Option<NodeId>> = signal(None);
let reach = move || {
    if let Some(node) = content_node.peek() {
        focus::focus_first_in(node);
    }
};
let ever_shown = signal(false);
effect(move || {
    if shown.get() {
        ever_shown.set_if_changed(true);
    }
});

reveal_as_current(props.current.clone(), row);
let revealed = signal(false);
let tail = signal(telar::Rect::default());
let room = Reactive::of(move || tail.get().width);
let trailing = TriggerMember::slot(&props.trailing);
let action = TriggerMember::slot(&props.action);
let acts = props.action.is_handed();
let toggles_apart = branches && links;
let tailed = acts || toggles_apart || props.trailing.is_handed();
let face = {
    let props = props.clone();
    Children::one(move || {
        sidebar_row(
            SidebarRowProps::props()
                .label(props.label.clone())
                .maybe_icon(props.icon.clone())
                .maybe_to(props.to.clone())
                .current(props.current.clone())
                .maybe_on_press(props.on_press)
                .disabled(props.disabled.clone())
                .icons(Reactive::of(move || icons.get()))
                .room(room.clone())
                .maybe_on_key(
                    (branches && links)
                        .then(|| Handler::<fn(Key) -> bool>::from(move |key: Key| walks(&key))),
                )
                .size(size)
                .open_mark(props.open_mark)
                .node(row)
                .maybe_style(props.style)
                .build(),
        )
    })
};
let mark = {
    let open = Reactive::of(move || shown.get());
    let chevron = Children::one(move || {
        disclosure_chevron(
            DisclosureChevronProps::props()
                .open(open)
                .size(ControlSize::Small)
                .build(),
        )
    });
    open_mark_or(props.open_mark, open, true, chevron)
};
let toggles = {
    let label = props.label.clone();
    Children::one(move || {
        button(
            ButtonProps::props()
                .label(label.clone())
                .icon(IconContent::drawn(mark))
                .size(ControlSize::Small)
                .variant(Variant::Ghost)
                .tone(Tone::Ink)
                .build(),
        )
    })
};

[view]
col min_width:0
    tooltip text:hint names_trigger side:Side::End disabled:(!$icons)
        box track_revealed:revealed axis:row min_width:0
            if let Some(disclosure) = disclosure.clone().filter(|_| !links)
                children face member_of:disclosure
            else
                children face
            if tailed
                row absolute inset_top:0 inset_bottom:0 inset_end:(if acts || toggles_apart { shared::gap_xs(size) } else { shared::beside_lone_icon(size) }) align:center gap:(shared::gap_xs(size))
                        track_rect:tail shown:(!$icons)
                    children trailing
                    if acts
                        row shrink:0 opacity:(if $revealed { 1.0 } else { 0.0 }) reachable_when_faded
                            children action
                    if let Some(disclosure) = disclosure.clone().filter(|_| links)
                        children toggles member_of:disclosure
    if branches
        col shown:$shown role:group a11y_label:$props.label reached_by:reach track_focus_id:content_id track_node_id:content_node
                presence:(shared::motion::collapsing())
                margin_start:(shared::control_height(size) / 2.0) pad_start:(shared::gap_sm(size)) pad_top:(shared::gap_xs(size)) gap:(shared::gap_xs(size))
                stroke:(shared::border()) stroke_width_start:(shared::border_width())
            if $ever_shown
                children props.children
