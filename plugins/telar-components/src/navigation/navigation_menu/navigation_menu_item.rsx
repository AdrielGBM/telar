[logic]
use std::cell::{Cell, OnceCell};
use std::rc::Rc;

use crate::navigation::navigation_menu::context::{Entry, NavigationMenuContext, Panel};
use crate::navigation::navigation_menu::navigation_menu_trigger::{
    NavigationMenuTriggerProps, navigation_menu_trigger,
};
use crate::shared::hover::{HoverIntent, HoverTokens};
use crate::shared::trigger::TriggerContext;
use crate::shared::{self, Mark};
use telar::focus::{self, FocusId};
use telar::{Axis, ConsumedKeys, Key, MemberId, NamedKey, NodeId, Rect, use_direction_at};

/// One item of a [`navigation_menu`](crate::navigation_menu)'s bar: a link where it is given somewhere to go `to`, else an item that opens a panel of what it holds, its `children`.
///
/// A link is drawn as its words, followed on a press or Enter, and puts away any panel of the menu showing as it is. An item that opens a panel draws its words and a chevron pointing down while the panel is shut and up while it shows, or what its `open_mark` holds, held in the theme's wash while it shows; the pointer resting on it opens the panel, as a press, Enter, Space and the arrow toward the panel do (see [`navigation_menu`](crate::navigation_menu)). A reader hears a link as a link, called by its label, and the other as a button called by its label, expanded or not, and pointing at the panel while it shows.
///
/// What the panel holds is built each time it opens, under the bar or beside it: [`navigation_menu_link`](crate::navigation_menu_link)s, links and buttons that go somewhere, which put the panel away as they are followed, and what introduces them; a navigation menu there is the panel's submenu. Built outside a navigation menu, it is refused as it builds.
pub struct Props {
    /// What the item says, and the name a reader hears it by.
    #[props(into)]
    pub label: Reactive<String>,
    /// Where it goes, which makes it a link of the bar: a route, an anchor on this page, or an address outside the application, which it marks. `None` (the default) makes it an item that opens a panel of what it holds.
    #[props(some, into, default)]
    pub to: Option<LinkTarget>,
    /// Marks it as the current one of the bar: the page shown, where it is a link, or a page its panel goes to. Drawn in the theme's strong weight and announced as current. Off by default.
    #[props(into, default)]
    pub current: Reactive<bool>,
    /// Whether it cannot be used now: it takes no press, its panel does not open, it is passed over by Tab and the arrows, announced as disabled, and drawn muted.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// What stands in place of the mark saying the item opens a panel, built from whether that is open now: an `icon` that is one while it is and another while it is not (`slot:"open_mark" with:open`), set where the mark stands and hidden from readers as it is. Not handed (the default), the mark is the catalog's; [`Template::empty`](telar::Template::empty) leaves it out.
    #[props(default)]
    pub open_mark: Template<Reactive<bool>>,
    /// Whether the item holds its panel open, a signal or a part of a value one holds ([`RwSignal::bind`](telar::RwSignal::bind)): written true by a press, Enter, Space or the keyboard moving into the panel, and false as the panel is put away, by the item, Escape, a press elsewhere, the keyboard leaving, a link followed, or another item's panel showing. The panel also shows while the pointer means the item, which writes nothing here. `None` (the default) keeps its own state, starting shut.
    #[props(some, into, default)]
    pub open: Option<Binding<bool>>,
    /// Amends the paint of the item, its **principal surface**, at rest and hovered.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// What its panel holds: [`navigation_menu_link`](crate::navigation_menu_link)s and what introduces them. Unused by a link.
    #[props(default)]
    pub children: Children,
}

let Some(menu) = use_membership::<NavigationMenuContext>() else {
    return Err(LayoutError::Engine(
        "a `navigation_menu_item` stands in the bar of a `navigation_menu`".into(),
    ));
};
let size = menu.0.size;
let orientation = menu.0.orientation;
let held: RwSignal<Option<FocusId>> = signal(None);
let node: RwSignal<Option<NodeId>> = signal(None);
let rect = signal(Rect::default());
let to = props.to.clone();
let disabled = props.disabled.clone();
let me: Rc<Cell<Option<MemberId>>> = Rc::default();
let made: Rc<OnceCell<Rc<Panel>>> = Rc::default();
let rtl = move || {
    node.peek()
        .is_some_and(|node| use_direction_at(node).is_rtl())
};

let opens = to.is_none().then(|| {
    let frame = menu.0.frame;
    let open = props.open.clone().unwrap_or_else(|| signal(false).into());
    let dismissed = signal(false);
    let nested = signal(false);
    let showing = Rc::new(Cell::new(false));
    let own_wait = menu.0.open_delay;
    let pointer = HoverIntent::new(
        menu.0.hover.clone(),
        move |tokens: &HoverTokens| own_wait.unwrap_or_else(|| tokens.panel_delay()),
        move || node.peek(),
        {
            let showing = showing.clone();
            move || showing.get().then(|| frame.peek()).flatten()
        },
    );
    pointer.lingers(HoverTokens::leave_delay);
    let shown = {
        let (open, disabled) = (open.clone(), disabled.clone());
        pointer.shown_when(move |means| {
            !disabled.get() && ((means && !dismissed.get()) || open.get() || nested.get())
        })
    };
    effect({
        let (menu, me, showing) = (menu.clone(), me.clone(), showing.clone());
        move || {
            let now = shown.get();
            showing.set(now);
            if let Some(me) = me.get().filter(|_| now) {
                untrack(|| menu.opening(me));
            }
        }
    });
    effect({
        let pointer = pointer.clone();
        move || {
            if !pointer.near() && dismissed.get() {
                dismissed.set(false);
            }
        }
    });
    let inside = Cell::new(false);
    effect({
        let open = open.clone();
        move || {
            let now = focus::current();
            let showing = shown.get();
            untrack(|| {
                if !showing {
                    inside.set(false);
                    return;
                }
                let in_panel = frame.peek().is_some_and(|frame| {
                    focus::holds_within(frame) || focus::opened_within(Some(frame))
                });
                if in_panel && !open.peek() {
                    open.set(true);
                }
                if now.is_some() && (now == held.peek() || in_panel) {
                    inside.set(true);
                } else if inside.replace(false) && open.peek() {
                    open.set(false);
                }
            });
        }
    });
    let press = {
        let (open, made) = (open.clone(), made.clone());
        move || match (open.peek(), made.get()) {
            (true, Some(panel)) => panel.put_away(),
            _ => {
                dismissed.set(false);
                open.set(true);
            }
        }
    };
    let keys = {
        let (open, menu, me, disabled) =
            (open.clone(), menu.clone(), me.clone(), disabled.clone());
        move |key: &Key| {
            let toward_panel = match (orientation, key) {
                (Axis::Horizontal, Key::Named(NamedKey::ArrowDown)) => true,
                (Axis::Vertical, Key::Named(NamedKey::ArrowRight)) => !rtl(),
                (Axis::Vertical, Key::Named(NamedKey::ArrowLeft)) => rtl(),
                _ => false,
            };
            if !toward_panel || untrack(|| disabled.get()) {
                return false;
            }
            dismissed.set(false);
            if !open.peek() {
                open.set(true);
            }
            menu.0.reach.set(me.get());
            true
        }
    };
    let consumes = move || {
        let toward_panel = match (orientation, rtl()) {
            (Axis::Horizontal, _) => ConsumedKeys::ARROW_DOWN,
            (Axis::Vertical, false) => ConsumedKeys::ARROW_RIGHT,
            (Axis::Vertical, true) => ConsumedKeys::ARROW_LEFT,
        };
        ConsumedKeys::ACTIVATION | toward_panel
    };
    let opener = TriggerContext::panel(
        Reactive::of(move || shown.get()),
        press,
        keys,
        consumes,
        disabled.clone(),
    );
    let panel = Rc::new(Panel {
        label: props.label.clone(),
        shown,
        held: open,
        dismissed,
        nested,
        pointer: pointer.clone(),
        control: held,
        node,
        controls: opener.controls(),
        content: props.children.clone(),
    });
    let _ = made.set(panel.clone());
    let hovered = {
        let pointer = pointer.clone();
        Handler::<fn(bool)>::from(move |over| {
            if over && dismissed.peek() {
                dismissed.set(false);
            }
            pointer.over_trigger(over);
        })
    };
    let moved: Handler = Handler::from(move || pointer.moved());
    (opener, (hovered, moved), panel)
});

let member = menu.0.items.claim(
    held,
    || false,
    || {},
    Entry {
        rect,
        panel: opens.as_ref().map(|(_, _, panel)| panel.clone()),
    },
);
me.set(Some(member));
let roving = (menu.0.items.clone(), member);
let trigger = opens.map(|(opener, (hovered, moved), _)| {
    let (label, current, style, roving) = (
        props.label.clone(),
        props.current.clone(),
        props.style.clone(),
        roving.clone(),
    );
    let open_mark = props.open_mark;
    let trigger = Children::one(move || {
        navigation_menu_trigger(
            NavigationMenuTriggerProps::props()
                .label(label.clone())
                .current(current.clone())
                .size(size)
                .held(held)
                .roving(roving.clone())
                .node(node)
                .rect(rect)
                .maybe_on_hover(Some(hovered))
                .maybe_on_pointer_move(Some(moved))
                .open_mark(open_mark)
                .maybe_style(style)
                .build(),
        )
    });
    (opener, trigger)
});
let follow = {
    let menu = menu.clone();
    move || menu.chosen()
};
let leaves = {
    let to = to.clone();
    move || to.as_ref().is_some_and(LinkTarget::leaves)
};
let roving = Some(roving);

[view]
box role:listitem
    if let Some((opener, trigger)) = trigger.clone()
        children trigger member_of:opener
    else
        row role:link to:props.to current:$props.current disabled:($props.disabled) on_press:(move |_| follow())
                roving:roving track_focus_id:held track_rect:rect a11y_label:(shared::link_name($props.label, leaves()))
                align:center gap:(shared::gap_sm(size)) min_height:(shared::control_height(size)) pad_x:(shared::control_pad_x(size))
                text_wrap:nowrap font_size:(size.text_scale())em radius:(shared::radius_control())
                hover_style(fill:(shared::hover_wash())) active_style(fill:(shared::pressed_wash()))
                color:(if $props.disabled { shared::muted() } else { $text.ink }) surface:props.style
            text "{$props.label}" font_weight:(if $props.current { Some($theme.font_weight_strong) } else { None })
            if leaves()
                mark name:Mark::External size:size
