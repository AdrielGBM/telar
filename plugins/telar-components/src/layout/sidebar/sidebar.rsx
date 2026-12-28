[logic]
use std::borrow::Cow;

use crate::layout::resizable::resize_handle::{ResizeHandleProps, SizeEdit, resize_handle};
use crate::layout::sidebar::context::{SidebarArrangement, SidebarContext, SidebarFold};
use crate::overlays::drawer::drawer::{DrawerProps, drawer};
use crate::shared;
use crate::strings;
use telar::motion::{Animated, plays_instantly};
use telar::{
    Chord, Color, CommandScope, ControlSize, DeclaredCommand, JustifyContent, KeySequence,
    LayoutStyle, Movable, NodeId, Role, RwSignal, Side, Size, commands_from, focus,
    store_preference, stored_preference, untrack, use_surface_width, use_theme_tokens,
};

/// A sidebar's own tokens, which an application's theme supplies through a `#[theme(extension)]` field. They hold its geometry: its colors are the theme's roles.
///
/// Every field left `None` follows what is named beside it, read when the sidebar is laid out.
#[derive(Clone, Copy, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct SidebarTokens {
    /// How wide the panel stands beside the page until something resizes it, at the regular size, scaled with the text to the sidebar's own. `None` is 16 ems of the document's text.
    pub width: Option<f32>,
    /// The narrowest the panel is resized to, likewise. `None` is 12 ems.
    pub min_width: Option<f32>,
    /// The widest the panel is resized to, likewise. `None` is 24 ems.
    pub max_width: Option<f32>,
    /// How wide the drawer is that the panel becomes on a narrow surface, likewise. `None` is 18 ems.
    pub drawer_width: Option<f32>,
    /// Space between the panel's edge and what it holds, at the regular size, scaled with the sidebar's own. `None` is [`metrics::gap_md`](crate::metrics::gap_md).
    #[token(or = shared::gap_md, scaled)]
    pub pad: Option<f32>,
    /// Space between the edges and the card of a floating sidebar, or of the page beside an inset one, likewise. `None` is [`metrics::gap_md`](crate::metrics::gap_md).
    #[token(or = shared::gap_md, scaled)]
    pub margin: Option<f32>,
    /// Corner of that card. `None` is the theme's `radius_surface`.
    #[token(or = shared::radius_surface)]
    pub radius: Option<f32>,
    /// How wide the surface has to be for the panel to stand beside the page, in px; under it the panel opens in a drawer. `None` is the theme's `breakpoint_narrow`.
    #[token(or = || use_theme_tokens().breakpoint_narrow())]
    pub breakpoint: Option<f32>,
}

impl SidebarTokens {
    /// How wide the panel of a sidebar of `size` stands until something resizes it.
    pub fn width(&self, size: ControlSize) -> f32 {
        shared::width_or_measure(size, self.width, 16.0)
    }

    /// The narrowest and the widest the panel of a sidebar of `size` is resized to.
    pub fn limits(&self, size: ControlSize) -> (f32, f32) {
        let min = shared::width_or_measure(size, self.min_width, 12.0);
        (
            min,
            shared::width_or_measure(size, self.max_width, 24.0).max(min),
        )
    }

    /// How wide the drawer is that the panel of a sidebar of `size` becomes.
    pub fn drawer_width(&self, size: ControlSize) -> f32 {
        shared::width_or_measure(size, self.drawer_width, 18.0)
    }

    /// How wide the strip of icons is that the panel of a sidebar of `size` folds to: a control and the space on either side of it.
    pub fn strip_width(&self, size: ControlSize) -> f32 {
        (shared::control_height(size) + 2.0 * self.pad(size)).round()
    }
}

/// The keys the preference store keeps a sidebar under.
struct Kept {
    open: String,
    width: String,
}

impl Kept {
    fn under(key: &str) -> Self {
        Self {
            open: format!("{key}.open"),
            width: format!("{key}.width"),
        }
    }

    fn open(&self) -> Option<bool> {
        stored_preference(&self.open)?.parse().ok()
    }

    fn width(&self) -> Option<f32> {
        let width: f32 = stored_preference(&self.width)?.parse().ok()?;
        width.is_finite().then_some(width)
    }
}

/// A panel beside the page that holds the way around an application, or what is worked on beside the page: its `header` and its `footer` stay put while its `children` scroll between them, and the `page` takes the rest of the width. Its `children` are [`sidebar_group`](crate::sidebar_group)s of [`sidebar_item`](crate::sidebar_item)s, or anything else.
///
/// Open, it stands on its `side` as wide as `panel_width` says; folded, it does what `fold` says: slides away, or narrows to a strip of its items' icons. It folds and unfolds over the theme's pace, at once under reduced motion. Its rail, a splitter along its edge, folds and unfolds it on a press or Enter, resizes it on a drag or with the arrows within the [`SidebarTokens`], and folds it on a drag past halfway below the narrowest; its `shortcut` folds and unfolds it wherever the keyboard is, and a [`sidebar_trigger`](crate::sidebar_trigger) does from where it stands.
///
/// On a surface narrower than [`SidebarTokens::breakpoint`] it opens in a modal [`drawer`](crate::drawer) over the page instead, shut until the trigger or the shortcut opens it, and shut again as a link in it is followed in place. What it holds is built once and moves between the panel and the drawer, keeping its state and the keyboard inside it.
///
/// What it holds finds a [`SidebarContext`] in force, which says whether it is folded to icons and whether it stands in a drawer. A reader hears the panel as the `landmark` it is, named by its `label`, its rail inside it, and the page as the main landmark; in its drawer, as a dialog of the same name.
pub struct Props {
    /// What a reader calls the panel, and the heading of the drawer it becomes on a narrow surface.
    #[props(into)]
    pub label: Reactive<String>,
    /// Which edge of the page it stands on, [`Side::Start`] by default: the start and the end follow the way the surface reads. One at the end has no rail yet. Only the start and the end can be: another side is an error when the sidebar is built.
    #[props(default = Side::Start)]
    pub side: Side,
    /// What it does once it is folded where there is room for it: slide away, by default.
    #[props(default)]
    pub fold: SidebarFold,
    /// How it and the page stand: flush along the edge, by default.
    #[props(default)]
    pub arrangement: SidebarArrangement,
    /// Whether it is open where there is room for it beside the page, bound to a signal or a part of a value one holds, which the rail, the shortcut and the trigger write. A drawer on a narrow surface opens and shuts apart from it. `None` (the default) keeps its own, starting open.
    #[props(some, into, default)]
    pub open: Option<Binding<bool>>,
    /// Runs with whether it is open each time the person opens or folds it beside the page; a change written through `open` by the app does not run it.
    #[props(some, default)]
    pub on_change: Option<Handler<fn(bool)>>,
    /// How wide the open panel is, in px, bound to a signal or a part of a value one holds, which the rail writes and which is kept within [`SidebarTokens::limits`]. `None` (the default) keeps its own, starting at [`SidebarTokens::width`].
    #[props(some, into, default)]
    pub panel_width: Option<Binding<f32>>,
    /// Where the preference store keeps whether it is open and how wide it is, from one run of the application to the next: under this key with `.open` and `.width` after it. What is kept there wins over what `open` and `panel_width` hold as the sidebar is built. `None` (the default) keeps nothing.
    #[props(some, into, default)]
    pub preference_key: Option<String>,
    /// The chord that opens and folds it, `Mod+B` by default. `None` leaves it to the rail and the trigger.
    pub shortcut: Option<Chord> = Some(Chord::parse("Mod+B").expect("a chord")),
    /// Draw the rail along its edge. On by default.
    pub rail: bool = true,
    /// What a reader calls the rail. `None` (the default) uses the localized `telar_components.resize_width` message.
    #[props(some, into, default)]
    pub rail_label: Option<Reactive<String>>,
    /// The landmark a reader finds the panel as: [`Role::Navigation`] by default; [`Role::Complementary`] for one that holds what is worked on beside the page.
    pub landmark: Role = Role::Navigation,
    /// What a reader calls the page's landmark, for an application that names it. `None` (the default) leaves it the main one.
    #[props(some, into, default)]
    pub page_label: Option<Reactive<String>>,
    /// How large its spaces and, until something resizes it, its width are drawn, as [`ControlSize`] works them out. Its items are sized where they are written.
    #[props(default)]
    pub size: ControlSize,
    /// The context the sidebar shares with what it holds, for a control outside it to open and fold it by, as a [`sidebar_trigger`](crate::sidebar_trigger) does. `None` (the default) makes its own.
    #[props(some, default)]
    pub context: Option<SidebarContext>,
    /// Amends the paint of the panel, its **principal surface**, beside the page and in its drawer. See [`telar::amend_surface`] for when a theme token or [`SidebarTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// Amends the paint of the box the page stands in: the card of an inset arrangement.
    #[props(some, default)]
    pub page_style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// What stays put over the content: the application's name, a switcher, a search field. Nothing by default.
    #[props(default)]
    pub header: Children,
    /// What scrolls between the header and the footer.
    #[props(default)]
    pub children: Children,
    /// What stays put under the content: the account signed in, settings. Nothing by default.
    #[props(default)]
    pub footer: Children,
    /// The page beside it, which takes the room the panel leaves.
    #[props(default)]
    pub page: Children,
}

if !matches!(props.side, Side::Start | Side::End) {
    return Err(LayoutError::Engine(format!(
        "sidebar: it stands at the start or the end of the page, not {:?}",
        props.side
    )));
}
let size = props.size;
let side = props.side;
let fold = props.fold;
let arrangement = props.arrangement;
let tokens = memo(SidebarTokens::current);
let room = memo(move || shared::line_room(tokens.get().pad(size)));
let context = props.context.unwrap_or_default();
context.fold.set(fold);
context.side.set(side);
context.shortcut.set(props.shortcut.clone());
if let Some(open) = props.open {
    context.bind(open);
}
let wanted: Binding<f32> = props
    .panel_width
    .unwrap_or_else(|| signal(untrack(|| tokens.get().width(size))).into());
let dragging = signal(false);
let kept = props.preference_key.as_deref().map(Kept::under);
if let Some(was) = kept.as_ref().and_then(Kept::open) {
    context.standing().set_if_changed(was);
}
if let Some(on_change) = props.on_change {
    context.bind(context.standing().on_set(move |open| on_change.run(open)));
}
let open = context.standing();
if let Some(kept) = kept {
    if let Some(was) = kept.width() {
        wanted.set_if_changed(was);
    }
    effect(move || {
        let (open, width) = (open.get(), wanted.get());
        if !dragging.get() {
            store_preference(&kept.open, Some(&open.to_string()));
            store_preference(&kept.width, Some(&width.to_string()));
        }
    });
}

// A surface given no size yet is taken as a wide one, so nothing is built in a drawer for a width nobody has reported.
let narrow = memo(move || {
    let surface = use_surface_width();
    surface > 0.0 && surface < tokens.get().breakpoint()
});
effect(move || {
    let now = narrow.get();
    context.narrow.set_if_changed(now);
    if !now {
        context.drawer_open.set_if_changed(false);
    }
});
let width = memo(move || {
    let (min, max) = tokens.get().limits(size);
    wanted.get().clamp(min, max)
});
let folded_width = move || match fold {
    SidebarFold::Icon => tokens.get().strip_width(size),
    _ => 0.0,
};
let is_open = memo(move || context.stands_open());
let standing_width = move || match is_open.get() {
    true => width.get(),
    false => folded_width(),
};
let across = Animated::new(untrack(standing_width), shared::motion::settling());
let was_open = std::cell::Cell::new(is_open.peek());
effect(move || {
    let to = standing_width();
    let turned = was_open.replace(is_open.get()) != is_open.get();
    untrack(
        || match (turned || !across.is_settled()) && !plays_instantly() {
            true => across.retarget(to),
            false => across.jump(to),
        },
    );
});
let shows = memo(move || across.get() > 0.0 || dragging.get());
// Sliding away, the panel keeps the width it had, so nothing in it wraps anew on its way out.
let held_width = move || match fold {
    SidebarFold::Offcanvas => width.get(),
    _ => across.get(),
};
let panel_node: RwSignal<Option<NodeId>> = signal(None);
effect(move || {
    if is_open.get() || fold != SidebarFold::Offcanvas {
        return;
    }
    untrack(|| {
        let inside = panel_node.peek().is_some_and(focus::holds_within);
        if let Some(trigger) = context.trigger.peek().filter(|_| inside) {
            focus::request(trigger);
        }
    });
});

let column = |gap: f32| LayoutStyle::column().gap(gap).min_width(0.0);
let gap = shared::gap_md(size);
let header = context.hold(props.header, column(gap))?;
let content = context.hold(props.children, column(gap).grow(1.0))?;
let footer = context.hold(props.footer, column(gap))?;
let outlet = |held: Movable, handed: bool| match handed {
    true => Children::one(move || {
        let outlet = held.outlet(LayoutStyle::column().grow(1.0).min_width(0.0))?;
        Ok(telar::box_item(outlet))
    }),
    false => Children::default(),
};
let (has_header, has_footer) = (props.header.is_handed(), props.footer.is_handed());
let header = outlet(header, has_header);
let content = outlet(content, true);
let footer = outlet(footer, has_footer);
let page = {
    let page = props.page;
    Children::new(move || page.build_with(context))
};

let rail = props.rail && side == Side::Start;
let folds = (fold != SidebarFold::None).then(|| {
    open.bind(
        |open: &bool| !*open,
        |open: &mut bool, folded| *open = !folded,
    )
});
let rail_label = props.rail_label;
let panel_size = Reactive::of(move || Size::new(width.get(), 0.0));
let least = Size::new(untrack(|| tokens.get().limits(size).0), 0.0);
let most = Reactive::of(move || Size::new(tokens.get().limits(size).1, 0.0));
// Thin, so a scrollbar at the panel's edge stays in reach: a pointer meets the rail from further off than it is drawn.
let rail_width = shared::gap_xs(ControlSize::Regular);

/// Opens or folds the sidebar, on the keys its `shortcut` names.
#[derive(Clone, PartialEq)]
struct ToggleSidebar(Chord);

impl DeclaredCommand for ToggleSidebar {
    fn name(&self) -> Cow<'static, str> {
        Cow::Borrowed("sidebar.toggle")
    }

    fn label(&self) -> String {
        strings::text(strings::TOGGLE_SIDEBAR)
    }

    fn keys(&self) -> Vec<KeySequence> {
        vec![self.0.clone().into()]
    }
}

let chord = props.shortcut.clone();
let toggles = commands_from(
    CommandScope::Surface,
    move || match &chord {
        Some(chord) if context.folds() => vec![ToggleSidebar(chord.clone())],
        _ => Vec::new(),
    },
    move |_: ToggleSidebar| context.toggle(),
);

let floating = arrangement == SidebarArrangement::Floating;
let inset = arrangement == SidebarArrangement::Inset;
// How much of the panel stands beside the page now, so the space round it comes and goes with it.
let standing_share = move || match fold {
    _ if narrow.get() || !shows.get() => 0.0,
    SidebarFold::Offcanvas => (across.get() / width.get()).clamp(0.0, 1.0),
    _ => 1.0,
};
let margin = move |stands: bool| match stands {
    true => tokens.get().margin(size),
    false => 0.0,
};
let page_margin = move |on: Side| match inset && on == side {
    true => margin(true) * (1.0 - standing_share()),
    false => margin(inset),
};
let corners = move |rounded: bool| match rounded {
    true => tokens.get().radius(),
    false => 0.0,
};
let framed = move |on: bool| match on {
    true => shared::border_width(),
    false => 0.0,
};
let edge =
    move |on: Side| framed(floating || arrangement == SidebarArrangement::Flush && on != side);
let page_label = props.page_label;
let page_name = move || page_label.as_ref().map(Reactive::get).unwrap_or_default();
let landmark = props.landmark.clone();
let panel_id = context.panel;
let drawer_width = untrack(|| tokens.get().drawer_width(size));
let slid = match side {
    Side::End => JustifyContent::START,
    _ => JustifyContent::END,
};

[view]
row grow:1 shrink:1 min_width:0 min_height:0 commands:toggles.clone()
        fill:(if inset { shared::surface_alt() } else { Color::TRANSPARENT })
    if side == Side::Start
        view panel
    col role:main a11y_label:(page_name()) grow:1 shrink:1 min_width:0 min_height:0
            margin_top:(margin(inset)) margin_bottom:(margin(inset)) margin_start:(page_margin(Side::Start)) margin_end:(page_margin(Side::End))
            fill:(if inset { shared::surface() } else { Color::TRANSPARENT }) stroke:(shared::border()) stroke_width:(framed(inset)) radius:(corners(inset))
            surface:props.page_style
        children page
    if side == Side::End
        view panel
    drawer open:context.drawer_open title:$props.label side:side extent:drawer_width size:size style:props.style
            header:header footer:footer
        col role:(landmark.clone()) a11y_label:$props.label commands:toggles
            children content

[view "panel"]
if !$narrow
    box role:(landmark.clone()) a11y_label:$props.label reached_by:(|| {}) track_focus_id:panel_id track_node_id:panel_node
            shown:$shows shrink:0 axis:row width:$across
            margin_top:(margin(floating)) margin_bottom:(margin(floating)) margin_start:(margin(floating) * standing_share()) margin_end:(margin(floating) * standing_share())
        row clip grow:1 shrink:1 min_width:0 justify:(slid)
                fill:(if inset { Color::TRANSPARENT } else { shared::surface() }) stroke:(shared::border()) radius:(corners(floating))
                stroke_width_start:(edge(Side::Start)) stroke_width_end:(edge(Side::End)) stroke_width_top:(framed(floating)) stroke_width_bottom:(framed(floating))
                surface:props.style
            col shrink:0 width:(held_width()) min_height:0 gap:(shared::gap_md(size)) pad_y:($tokens.pad(size))
                if has_header
                    col shrink:0 pad_x:($tokens.pad(size))
                        children header
                scroll grow:1 shrink:1 min_height:0 pad_x:($tokens.pad(size)) pad_y:$room margin_top:(-$room) margin_bottom:(-$room) a11y_label:$props.label
                    col min_height:100%
                        children content
                if has_footer
                    col shrink:0 pad_x:($tokens.pad(size))
                        children footer
        if rail
            box absolute inset_end:0 inset_top:0 inset_bottom:0 axis:row
                resize_handle content_size:panel_size edits:(SizeEdit::new(wanted, |width: &mut f32, size: Size| *width = size.width))
                        min:least max:most collapsed:folds collapsed_size:(folded_width()) track_dragging:dragging
                        thickness:rail_width reach:(telar::MIN_TARGET - $tokens.pad(size)) label:rail_label
