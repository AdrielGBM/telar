[logic]
use std::rc::Rc;

use crate::overlays::menu::context_menu::MenuPlace;
use crate::overlays::menu::menu::MenuTokens;
use crate::overlays::menu::menu_layer::{MenuLayerProps, menu_layer};
use crate::overlays::menu::menu_panel::{Config, Placed, Spec, Stands, TabKey};
use crate::shared::declared_rows::Rows;
use crate::shared::openings::Openings;
use crate::shared::popup::PanelWidth;
use crate::shared::rows::RowKey;
use telar::{Align, Anchored, CloseRequest, ControlSize, NodeId, Rect, Side, memo, untrack};

/// Where a menu opened where it is asked for was asked for, while it is open, and what opens and closes it.
#[derive(Clone, Copy)]
pub(crate) struct AskedMenu {
    place: RwSignal<Option<MenuPlace>>,
    openings: Openings,
    close: Handler,
}

impl AskedMenu {
    /// A menu not asked for yet, telling `on_open` as it opens and `on_close` however it closes.
    pub(crate) fn new(on_open: Option<Handler>, on_close: Option<Handler>) -> Self {
        let place: RwSignal<Option<MenuPlace>> = signal(None);
        let openings = Openings::new(move || place.with(Option::is_some), on_open, on_close);
        let close = Handler::from(move || {
            place.set(None);
            openings.end();
        });
        Self {
            place,
            openings,
            close,
        }
    }

    /// Opens the menu as `place` says it was asked for.
    pub(crate) fn ask(&self, place: MenuPlace) {
        self.place.set(Some(place));
    }

    /// Closes the menu, the keyboard going back to what held it. Nothing while it is closed.
    pub(crate) fn close(&self) {
        self.close.run();
    }

    fn opened_at(&self) -> MenuPlace {
        self.place
            .peek()
            .expect("a menu asked for opens where it is asked for")
    }
}

/// The panels of a menu opened where it was asked for, while it is open: a [`context_menu`](crate::context_menu)'s, or that of a part of a component that answers for itself.
pub(crate) struct Props<K: RowKey> {
    /// What it is asked for through.
    pub asked: AskedMenu,
    /// The box it is asked for on, which a reader hears it opened from.
    pub owner: RwSignal<Option<NodeId>>,
    /// Fired with the key of a row committed, as a [`context_menu`](crate::context_menu)'s is.
    #[props(some, default)]
    pub on_activate: Option<Handler<fn(K)>>,
    /// The least width of each panel. `None` (the default) is [`MenuTokens::width`].
    #[props(default)]
    pub panel_width: Option<f32>,
    /// Which side of what it opens from it opens on.
    #[props(default = Side::Below)]
    pub side: Side,
    /// Which part of that side's edge it lines up with.
    #[props(default = Align::Start)]
    pub align: Align,
    /// How large its panel is drawn.
    #[props(default)]
    pub size: ControlSize,
    /// The box every panel is kept inside, as well as inside the window.
    #[props(default)]
    pub within: Option<Reactive<Option<NodeId>>>,
    /// Amends the paint of every panel.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// The rows.
    #[props(default)]
    pub children: Rows<K>,
}

let (asked, owner) = (props.asked, props.owner);
let (size, side, align, within) = (props.size, props.side, props.align, props.within);
let openings = asked.openings;
let on_dismiss = Handler::from(move |_: CloseRequest| asked.close());
let config = Rc::new(Config {
    opened_from: owner,
    width: props.panel_width,
    within,
    style: props.style,
    tone: Reactive::default_to(|| Tone::Ink),
    close: asked.close,
    across: None,
    tab: TabKey::MovesOn,
    stands: Stands::OverPage,
});
let spec = {
    let (rows, on_activate) = (props.children.clone(), props.on_activate);
    move || Spec {
        rows: rows.clone(),
        size,
        on_activate,
        seed: matches!(asked.opened_at(), MenuPlace::FromKeyboard(_)),
        search: None,
        list: signal(None),
        body: signal(None),
    }
};
let beside = move || -> Placed {
    let place = asked.opened_at();
    let offset = memo(move || MenuTokens::current().offset(size));
    Reactive::of(move || {
        let placed = match place {
            MenuPlace::At(point) => {
                Anchored::new(Rect::new(point.0, point.1, 0.0, 0.0), side).align(align)
            }
            MenuPlace::FromKeyboard(control) => {
                Anchored::new(control, side).align(align).gap(offset.get())
            }
        };
        placed.within(within.as_ref().and_then(Reactive::get))
    })
};
let as_wide = {
    let config = Rc::clone(&config);
    move || PanelWidth::AtLeast(untrack(|| config.panel_width(size)))
};

[view]
if openings.opened()
    overlay on_dismiss:on_dismiss press_away:dismisses_on_press owned_by:owner
        menu_layer spec:(spec()) config:(Rc::clone(&config)) anchored:(beside()) wide:(as_wide())
