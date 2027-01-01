[logic]
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use crate::navigation::navigation_menu::context::{
    Bar, NavigationMenuContext, NavigationPanelContext,
};
use crate::navigation::navigation_menu::navigation_menu_panel::{
    NavigationMenuPanelProps, navigation_menu_panel,
};
use crate::shared;
use crate::shared::hover::HoverGroup;
use telar::motion::Animated;
use telar::{
    Align, Axis, CloseRequest, ControlSize, MemberId, NodeId, OwnerCell, Rect, RovingAxis,
    RovingGroup, Side, focus,
};

/// A navigation menu's own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the theme measure named beside it, read when the menu lays out and paints.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct NavigationMenuTokens {
    /// Corner radius of the panel. `None` is the theme's `radius_surface`.
    #[token(or = shared::radius_surface)]
    pub radius: Option<f32>,
    /// Space between the panel's edge and what it holds, at the regular size, scaled with the menu's own. `None` is [`metrics::gap_lg`](crate::metrics::gap_lg).
    #[token(or = shared::gap_lg, scaled)]
    pub pad: Option<f32>,
    /// Space between the bar and the panel, at the regular size, scaled with the menu's own. `None` is [`metrics::popup_offset`](crate::metrics::popup_offset).
    #[token(or = shared::popup_offset, scaled)]
    pub offset: Option<f32>,
    /// Width of the line that marks the item whose panel shows. `None` is the theme's `border_width_strong`.
    #[token(or = shared::border_width_strong)]
    pub line_width: Option<f32>,
    /// How far what the panel holds travels in from the side of the item it now belongs to as the panel moves from one item to another, at the regular size, scaled with the menu's own. `None` is [`metrics::gap_xl`](crate::metrics::gap_xl).
    #[token(or = shared::gap_xl, scaled)]
    pub slide: Option<f32>,
}

/// Where the line under the item whose panel shows stands, from the middle of the bar along its run, and how much of the bar's length it spans.
fn mark_under(orientation: Axis, item: Rect, bar: Rect) -> (f32, f32) {
    let (start, length, bar_start, bar_length) = match orientation {
        Axis::Horizontal => (item.x, item.width, bar.x, bar.width),
        Axis::Vertical => (item.y, item.height, bar.y, bar.height),
    };
    if bar_length <= 0.0 {
        return (0.0, 0.0);
    }
    (
        start + length / 2.0 - (bar_start + bar_length / 2.0),
        length / bar_length,
    )
}

fn lerp(from: f32, to: f32, progress: f32) -> f32 {
    from + (to - from) * progress
}

/// The site's sections in a bar, each a [`navigation_menu_item`](crate::navigation_menu_item): one with somewhere to go is a link, and one that holds content opens a panel of it, links and what introduces them, under the bar or beside it.
///
/// A panel opens as the pointer rests on its item for the menu's `open_delay`, or at once while another panel shows, and on a press, Enter, Space or the arrow toward the panel. The pointer crossing from the item to the panel keeps it, and moving on to another item hands the panel to that one at once. One panel is drawn for the whole menu: it moves to stand by the item it now belongs to, resizing to what that one holds, which slides in from that item's side, and a line under the item marks which one it is, all with no motion where the person asked for less. A press on an item whose panel the pointer opened keeps the panel open as the pointer leaves; another shuts it. It goes on Escape, which gives the keyboard back to the item where it was inside, on a press elsewhere, once the pointer has left it and its item for a moment, as the keyboard leaves an item holding it open and its panel, and as a link in it is followed.
///
/// Every item is a stop in the tab order, and the arrows of the bar's orientation also move from item to item, wrapping at either end, Home and End going to the first and the last, passing over a disabled one. Down, or along a vertical bar the arrow toward the panel, opens an item's panel and moves the keyboard to its first control. The panel's controls come right after its item in the tab order: Tab from an item whose panel shows enters it, Tab from its last control goes on to the next item, and Shift+Tab walks back the same way. A reader hears a region of navigation called by its `label` holding a list of the items, each one that opens a panel a button heard expanded or not and pointing at its panel while it shows, and each other one a link; the panel is a group called by its item's label.
///
/// A navigation menu in a panel is that panel's submenu: its panels open beside it, and keep the panel it stands in open while they show; a link followed in one puts both away.
pub struct Props {
    /// What a reader calls the region of navigation: "Main", "Documentation".
    #[props(into)]
    pub label: Reactive<String>,
    /// The way the items run: side by side (`horizontal`, the default), the panel opening under the bar, or one under the other (`vertical`), the panel opening beside it, at its end.
    #[props(default = Axis::Horizontal)]
    pub orientation: Axis,
    /// How large the items are drawn: their height, padding and words, and the panel's padding and distance from the bar, as [`ControlSize`] works them out. What a panel holds is sized where it is written.
    #[props(default)]
    pub size: ControlSize,
    /// How long the pointer rests on an item before its panel opens, while no other shows. `None` (the default) is the theme's [`HoverTokens::panel_delay`](crate::HoverTokens::panel_delay).
    #[props(some, default)]
    pub open_delay: Option<Duration>,
    /// Amends the paint of the bar, the menu's **principal surface**: a band behind it, say. See [`telar::amend_surface`] for when a theme token or [`NavigationMenuTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// Amends the paint of the panel: its fill, frame and corners.
    #[props(some, default)]
    pub panel_style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// The items: [`navigation_menu_item`](crate::navigation_menu_item)s.
    #[props(default)]
    pub children: Children,
}

let size = props.size;
let orientation = props.orientation;
let tokens = memo(NavigationMenuTokens::current);
let list: RwSignal<Option<NodeId>> = signal(None);
let frame: RwSignal<Option<NodeId>> = signal(None);
let outer = use_context::<NavigationPanelContext>();
let menu = NavigationMenuContext(Rc::new(Bar {
    orientation,
    size,
    open_delay: props.open_delay,
    hover: HoverGroup::neighbors(),
    items: RovingGroup::each_a_stop(
        match orientation {
            Axis::Horizontal => RovingAxis::Horizontal,
            Axis::Vertical => RovingAxis::Vertical,
        },
        move || list.get(),
    ),
    frame,
    reach: signal(None),
}));
let open = {
    let menu = menu.clone();
    memo(move || menu.open().map(|(item, _)| item))
};
let showing = memo(move || open.get().is_some());
if let Some(outer) = outer {
    let inner = outer.clone();
    effect(move || inner.holds(showing.get()));
    on_cleanup(move || outer.holds(false));
}

let latched = signal(None::<MemberId>);
let came_from = signal(0.0_f32);
let frame_rect = signal(Rect::default());
let resized_from = OwnerCell::new(None::<Rect>);
let before = Cell::new(None::<MemberId>);
effect({
    let menu = menu.clone();
    move || {
        let now = open.get();
        untrack(|| {
            match (before.replace(now), now) {
                (Some(was), Some(item)) if was != item => {
                    let order = menu.place(item).zip(menu.place(was));
                    came_from.set(
                        order.map_or(0.0, |(item, was)| if item > was { 1.0 } else { -1.0 }),
                    );
                    resized_from.update(|from| *from = Some(frame_rect.peek()));
                }
                (None, Some(_)) => {
                    came_from.set(0.0);
                    resized_from.update(|from| *from = None);
                }
                _ => {}
            }
            if now.is_some() && latched.peek() != now {
                latched.set(now);
            }
        });
    }
});

let resizing = Animated::new(1.0_f32, shared::motion::following());
let scale_from = signal((1.0_f32, 1.0_f32));
effect(move || {
    let now = frame_rect.get();
    untrack(|| {
        let Some(was) = resized_from.get() else {
            return;
        };
        resized_from.update(|from| *from = None);
        if now.width <= 0.0 || now.height <= 0.0 || was.width <= 0.0 || was.height <= 0.0 {
            return;
        }
        scale_from.set((was.width / now.width, was.height / now.height));
        resizing.jump(0.0);
        resizing.retarget(1.0);
    });
});
let backdrop_scale = move || {
    let (from_x, from_y) = scale_from.get();
    let progress = resizing.get();
    (lerp(from_x, 1.0, progress), lerp(from_y, 1.0, progress))
};

let bar_rect = signal(Rect::default());
let mark_at = Animated::new(0.0_f32, shared::motion::following());
let mark_span = Animated::new(0.0_f32, shared::motion::following());
let mark_shown = Animated::new(0.0_f32, shared::motion::following());
effect({
    let menu = menu.clone();
    move || {
        let under = open
            .get()
            .and_then(|item| untrack(|| menu.0.items.get(item)))
            .map(|entry| entry.rect.get());
        let bar = bar_rect.get();
        untrack(|| match under {
            Some(item) => {
                let (at, span) = mark_under(orientation, item, bar);
                if mark_shown.get() <= 0.0 {
                    mark_at.jump(at);
                    mark_span.jump(span);
                } else {
                    mark_at.retarget(at);
                    mark_span.retarget(span);
                }
                mark_shown.retarget(1.0);
            }
            None => mark_shown.retarget(0.0),
        });
    }
});

let over_frame = OwnerCell::new(None::<MemberId>);
let frame_hovered = {
    let menu = menu.clone();
    move |over: bool| {
        let entered = over.then(|| open.peek()).flatten();
        let item = if over { entered } else { over_frame.get() };
        over_frame.update(|item| *item = entered);
        if let Some(panel) = item
            .and_then(|item| menu.0.items.get(item))
            .and_then(|entry| entry.panel)
        {
            panel.pointer.over_panel(over);
        }
    }
};
let dismiss = {
    let menu = menu.clone();
    move |_: CloseRequest| {
        let Some((_, panel)) = untrack(|| menu.open()) else {
            return;
        };
        if let (Some(frame), Some(item)) = (frame.peek(), panel.control.peek())
            && focus::holds_within(frame)
        {
            focus::pass_to(item);
        }
        panel.put_away();
    }
};
let owner = {
    let menu = menu.clone();
    memo(move || {
        let item = latched.get()?;
        let panel = untrack(|| menu.0.items.get(item))?.panel?;
        panel.node.get()
    })
};
let (side, align) = match orientation {
    Axis::Horizontal => (Side::Below, Align::Start),
    Axis::Vertical => (Side::End, Align::Start),
};

[view]
col role:navigation a11y_label:$props.label track_rect:bar_rect surface:props.style
    match orientation
        Axis::Horizontal
            row role:list track_node_id:list align:center gap:(shared::gap_xs(size))
                children props.children member_of:menu
            box absolute inset_start:0 inset_end:0 inset_bottom:0 height:($tokens.line_width()) stroke:(shared::accent()) stroke_width_bottom:($tokens.line_width()) input_transparent
                    translate_x:(mark_at.get()) scale_x:(mark_span.get()) opacity:(mark_shown.get()) a11y:hidden
        Axis::Vertical
            col role:list track_node_id:list align:stretch gap:(shared::gap_xs(size))
                children props.children member_of:menu
            box absolute inset_top:0 inset_bottom:0 inset_end:0 width:($tokens.line_width()) fill:(shared::accent()) input_transparent
                    translate_y:(mark_at.get()) scale_y:(mark_span.get()) opacity:(mark_shown.get()) a11y:hidden
    if $showing
        overlay disclosed on_dismiss:(dismiss.clone()) owned_by:owner
            col anchored:(Anchored::new(list, side).align(align).gap($tokens.offset(size)))
                    track_node_id:frame track_rect:frame_rect on_hover:(frame_hovered.clone()) presence:(shared::motion::emerging())
                box absolute:fill fill:(shared::surface()) stroke:(shared::border()) stroke_width:(shared::border_width())
                        radius:($tokens.radius()) surface:props.panel_style
                        scale_x:(backdrop_scale().0) scale_y:(backdrop_scale().1) transform_origin:(start start) a11y:hidden
                match $latched as shown key *shown
                    Some(item)
                        navigation_menu_panel menu:(menu.clone()) item:(item.peek()) from:(came_from.peek())
                    None
