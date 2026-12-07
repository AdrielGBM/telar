[logic]
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::overlays::menu::menu_panel::{self, Config, Keys, KeysAnswered, Spec};
use crate::shared;
use crate::shared::collection::Mode;
use crate::shared::declared_rows::Rows;
use crate::shared::dropdown;
use crate::shared::popup;
use crate::shared::search::Searching;
use crate::shared::trigger::TriggerContext;
use crate::strings;
use telar::{
    AnchorAlign, Anchored, ConsumedKeys, ControlSize, Handler, Key, NamedKey, NodeId, Rect,
    Side, effect, memo, track_layout, untrack,
};

/// A menu's own tokens — its panels, whether a `menu` dropped them or a `context_menu` opened them — which an application's theme supplies through a `#[theme(extension)]` field, and one menu through its `tokens` prop. The button a `menu` drops from is a [`button`](crate::button), drawn with its own.
///
/// Every field left `None` follows the theme role named beside it, read when the menu is laid out or painted, so a menu that names none is drawn like the list a `select` opens, in the light theme and the dark alike. A menu is chrome, which is where an application's own look shows, so every color is a token as well as every length.
#[derive(Clone, Copy, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct MenuTokens {
    /// The panel's fill. `None` is the theme's `surface`.
    #[token(or = shared::surface)]
    pub background: Option<Color>,
    /// The panel's edge and the rule between groups. `None` is the theme's `border`.
    #[token(or = shared::border)]
    pub border: Option<Color>,
    /// A row's label. `None` is the ink the menu inherits.
    pub label: Option<Color>,
    /// A hint, a submenu's mark, and a disabled row's label. `None` is the theme's `muted`.
    #[token(or = shared::muted)]
    pub faint: Option<Color>,
    /// Behind the row under the pointer or the keyboard. `None` is the theme's `highlight_low`, tinted by a `menu`'s `tone`.
    #[token(or = shared::hover_wash)]
    pub highlight: Option<Color>,
    /// Corner of a panel. `None` is the theme's `radius_surface`.
    #[token(or = shared::radius_surface)]
    pub radius: Option<f32>,
    /// Height of a row, at the regular size and scaled with each row's own. `None` is [`ListTokens::row_height`](crate::ListTokens::row_height).
    pub row_height: Option<f32>,
    /// Space between a panel's edge and its rows, at the regular size and scaled with the menu's own. `None` is [`metrics::panel_pad`](crate::metrics::panel_pad).
    #[token(or = shared::panel_pad, scaled)]
    pub padding: Option<f32>,
    /// The least width of a panel, at the regular size and scaled with the menu's own: a panel widens to its widest row, as far as the room it has. `None` is 13 ems of the document's text. A `context_menu`'s `panel_width` prop wins over it.
    pub width: Option<f32>,
    /// Space between a `menu`'s panel and its trigger, or a `context_menu`'s and the control it was asked for from the keyboard, at the regular size and scaled with the menu's own. `None` is [`metrics::popup_offset`](crate::metrics::popup_offset).
    pub offset: Option<f32>,
}

impl MenuTokens {
    /// These tokens, with every field they leave `None` taken from `fallback`.
    pub fn or(self, fallback: Self) -> Self {
        Self {
            background: self.background.or(fallback.background),
            border: self.border.or(fallback.border),
            label: self.label.or(fallback.label),
            faint: self.faint.or(fallback.faint),
            highlight: self.highlight.or(fallback.highlight),
            radius: self.radius.or(fallback.radius),
            row_height: self.row_height.or(fallback.row_height),
            padding: self.padding.or(fallback.padding),
            width: self.width.or(fallback.width),
            offset: self.offset.or(fallback.offset),
        }
    }

    /// The height of a row of `size` in a panel drawn with these tokens.
    pub fn row_height(&self, size: ControlSize) -> f32 {
        crate::layout::list::list::scaled_row_height(
            self.row_height.or(crate::ListTokens::current().row_height),
            size,
        )
    }

    /// The least width of a panel of a menu of `size`.
    pub fn width(&self, size: ControlSize) -> f32 {
        dropdown::width(size, self.width)
    }

    /// The space between a panel of a menu of `size` and what it opens from.
    pub fn offset(&self, size: ControlSize) -> f32 {
        dropdown::offset(size, self.offset)
    }
}

/// A menu of rows dropped under the control in its `trigger` slot: a [`button`](crate::button), which a press opens and shuts it with, as Enter, Space and the downward arrow do, the arrow landing on the first row. The button draws the mark that says it drops something, unless it is drawn as an icon, and a reader hears it as a button that opens a menu.
///
/// Committing a row, with a press, Enter or Space, closes the menu, tells `on_activate` the row's key where it has one, and runs the row's own `on_press`; Escape or a press away closes it too, and the keyboard goes back to the button. Unlike `select`, a menu holds no bound selection: its rows are one-shot actions, or toggles that carry their own state. Its rows are declared rather than built: each panel builds its rows as it opens, and only those on screen.
pub struct Props {
    /// Fired with the key of a row committed, at any depth, that its `key:`, or the `key` of the loop it is written in, names: after the menu has closed and before the row's own `on_press`. A row given no key runs its `on_press` alone.
    #[props(some, default)]
    pub on_activate: Option<Handler<fn(String)>>,
    /// Which side of what it opens from it opens on, [`Side::Below`] by default; [`Side::Start`] and [`Side::End`] follow the way the surface reads. It opens on the other side where that one has no room.
    #[props(default = Side::Below)]
    pub side: Side,
    /// Which part of that side's edge it lines up with: its start, by default, its middle or its end, following the way the surface reads.
    #[props(default = AnchorAlign::Start)]
    pub align: AnchorAlign,
    /// How large the panel is drawn: its padding, width and offset, as [`ControlSize`] works them out. The trigger and the rows are sized where they are written.
    #[props(default)]
    pub size: ControlSize,
    /// A color the washes of its rows are tinted with: a named tone, or a color of the caller's (`tone:$theme.brand`). `None` (the default) leaves them the theme's own washes.
    #[props(some, into, default)]
    pub tone: Option<Reactive<Tone>>,
    /// This menu's own panel tokens, over the theme's: each field it names wins, and each it leaves `None` is the theme's.
    #[props(default)]
    pub tokens: MenuTokens,
    /// Puts a search field over the rows of its first panel, which takes the keyboard as the menu opens and finds rows by typing: while it holds something, the panel shows every row at any depth that fuzzily matches by its label, the matched characters drawn in its `tone` or the theme's accent, by one of its `keywords`, or by the label of a `group` it is in, each row found inside a `submenu` led by the labels of the submenus it is in, and the heading of each group holding one; a `submenu` is found by its own label and opens as it does unsearched. Rows keep the order they are written in, and a `separator` stands only between rows that show. The cursor goes to the first row shown as the query changes, the arrows, Home and End walk only the rows shown, Enter runs the row under the cursor or opens its submenu, and Escape closes the menu. While nothing matches, there is no list, only `empty_label` under the field. What was typed is gone the next time it opens. Off by default: the rows are walked with their keys and found by type-ahead.
    #[props(default)]
    pub search: bool,
    /// The search field's hint. `None` (the default) uses the localized `telar_components.search_list` message, "Search…".
    #[props(some, into, default)]
    pub search_placeholder: Option<Reactive<String>>,
    /// What shows in place of the rows while the search finds none of them. `None` (the default) uses the localized `telar_components.no_results` message.
    #[props(some, into, default)]
    pub empty_label: Option<Reactive<String>>,
    /// What the menu drops from: a [`button`](crate::button), which the menu makes the one that opens it.
    pub trigger: Children,
    /// The rows: [`item`](crate::item), [`separator`](crate::separator), [`group`](crate::group) and [`submenu`](crate::submenu), keyed by a `String` where a row's `key:` names it.
    #[props(default)]
    pub children: Rows<String>,
}

// Refused where the menu is written, as a list refuses its rows, rather than as it first opens.
untrack(|| props.children.flatten(Mode::Activating))?;
let open = signal(false);
let size = props.size;
let (side, align) = (props.side, props.align);
let tokens = props.tokens;
let color = props
    .tone
    .clone()
    .map(|tone| Reactive::of(move || tone.get().color(telar::use_theme_tokens().ink())));
// Opening with the down arrow lands on the first row, as a native menu button does; opening with a press highlights nothing.
let seed: Rc<Cell<bool>> = Rc::default();
// The keys of the panel open now: the trigger answers them, since it lives for the menu's whole life and the panel is rebuilt on every open.
let held: Rc<RefCell<Option<Keys>>> = Rc::default();
let opener = {
    let (held, seed) = (Rc::clone(&held), Rc::clone(&seed));
    TriggerContext::menu(
        open,
        move |key: &Key, focused: bool| {
            if open.peek() {
                let keys = held.borrow().clone();
                return keys.is_some_and(|keys| keys(key));
            }
            match key {
                Key::Named(NamedKey::ArrowDown) if focused && telar::modifiers().is_plain() => {
                    seed.set(true);
                    open.set(true);
                    true
                }
                _ => false,
            }
        },
        move || match open.get() {
            true => ConsumedKeys::ARROWS | ConsumedKeys::EDGES | ConsumedKeys::ACTIVATION,
            false => ConsumedKeys::ARROW_DOWN | ConsumedKeys::ACTIVATION,
        },
    )
};
let open_list = opener.controls();
let anchor: RwSignal<Option<NodeId>> = signal(None);
let search = props.search.then(|| {
    Searching::new(
        props.search_placeholder.clone(),
        props.empty_label.clone(),
        strings::SEARCH_LIST,
    )
});
let panel = {
    let (rows, on_activate, held) = (
        props.children.clone(),
        props.on_activate.clone(),
        Rc::clone(&held),
    );
    Children::one(move || {
        let trigger = anchor
            .peek()
            .expect("a menu opens once its trigger is built");
        let laid = track_layout(trigger).expect("a trigger is a laid-out node");
        let config = Rc::new(Config {
            tokens,
            width: None,
            within: Rect::new(0.0, 0.0, f32::MAX, f32::MAX),
            style: None,
            color: color.clone(),
            close: Handler::from(move || open.set(false)),
        });
        let look = tokens.or(MenuTokens::current());
        let offset = memo(move || tokens.or(MenuTokens::current()).offset(size));
        let (rows, on_activate, held, seed, search) = (
            rows.clone(),
            on_activate.clone(),
            Rc::clone(&held),
            Rc::clone(&seed),
            search.clone(),
        );
        let build = move || {
            let built = menu_panel::panel(
                Spec {
                    rows,
                    size,
                    on_activate,
                    place: popup::Place::Anchored {
                        anchored: Rc::new(move || {
                            Anchored::new(trigger, side).align(align).gap(offset.get())
                        }),
                        width: popup::Width::AtLeast(dropdown::panel_width(
                            look.width(size),
                            trigger,
                            &laid,
                        )),
                    },
                    seed: seed.take(),
                    search,
                },
                config,
            )?;
            held.replace(Some(built.keys.clone()));
            open_list.set(Some(built.list));
            Ok(built)
        };
        menu_panel::content(build, KeysAnswered::ByOpener)
    })
};
effect(move || {
    if !open.get() {
        held.replace(None);
        if open_list.peek().is_some() {
            open_list.set(None);
        }
    }
});

[view]
col
    col node_id:anchor
        children props.trigger member_of:opener
    if $open
        overlay on_dismiss:(move || open.set(false)) owned_by:anchor
            children panel
