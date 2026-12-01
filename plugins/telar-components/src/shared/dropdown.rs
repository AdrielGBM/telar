//! What a control that drops a panel is made of — the overlay shown while it is open, the dismissal, the panel's place under it — shared by `menu`, `popover` and `select`, and the list box a `select` opens.

use std::rc::Rc;
use telar::{
    Anchored, Border, BorderRadius, Children, Color, ConsumedKeys, Container, Handler, HasPopup,
    Key, LayoutError, LayoutItem, LayoutStyle, NamedKey, NodeId, Overlay, PressAway, Reactive,
    ReactiveList, Rect, RectStyle, RwSignal, ShapeStyle, StyledContainer, box_item, children,
    effect,
    focus::{FocusId, Role},
    memo, signal, track_layout, untrack,
};

use crate::layout::list::list::{ListContext, is_typed};
use crate::shared;
use crate::shared::popup;
use crate::shared::search::{self, Searching};
use telar::ControlSize;

/// How many ems wide a trigger and the panel it opens are when their tokens name no width: room for a two-word label beside the caret, and a width the panel lines up under.
const WIDTH_EMS: f32 = 13.0;

/// The width a trigger of `size` and its panel take: what the tokens of the component they belong to name, else [`WIDTH_EMS`].
pub(crate) fn width(size: ControlSize, token: Option<f32>) -> f32 {
    shared::width_or_measure(size, token, WIDTH_EMS)
}

/// The space between a panel and the control of `size` it drops from: what the tokens of the component it belongs to name, at the regular size and scaled to `size`, else [`metrics::popup_offset`](crate::metrics::popup_offset).
pub(crate) fn offset(size: ControlSize, token: Option<f32>) -> f32 {
    token.map_or_else(
        || shared::popup_offset(size),
        |offset| offset * size.scale(),
    )
}

/// Builds `build`'s overlay while `open` holds, and nothing while it does not: modeled exactly like a reactive `if $open`. Building it lazily is what lets it portal correctly, since the page has been laid out by then.
pub(crate) fn while_open(
    open: RwSignal<bool>,
    build: impl Fn() -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
) -> Result<ReactiveList, LayoutError> {
    ReactiveList::new(
        move || vec![open.get()],
        |o: &bool| *o,
        move |is_open: bool| -> Result<Box<dyn LayoutItem>, LayoutError> {
            match is_open {
                true => build(),
                // Closed: an empty placeholder, with no overlay registered, so nothing blocks the page.
                false => Ok(box_item(Container::new(LayoutStyle::new(), vec![])?)),
            }
        },
        0.0,
    )
}

/// The width a panel opens at: its own, widened to its trigger's — a narrower list would read as a different control — but only ever widened, so a trigger narrowed by the room it has still opens a list its rows fit.
pub(crate) fn panel_width(own: f32, trigger: NodeId, laid: &RwSignal<Rect>) -> f32 {
    telar::anchor_rect(trigger, laid).width.max(own)
}

/// The list box a `select` opens under its frame: the rows, which choice they show chosen, and what picking one does. It opens at least `width` wide and as wide as the frame it drops from, which a form row may widen (`width:100%`, `grow:1`).
pub(crate) struct ListBox {
    /// The size of the control: the panel's padding and offset. The rows are sized where they are made.
    pub size: ControlSize,
    /// The panel's rows, remade on every open inside the [`ListContext`](crate::layout::list::list::ListContext) this scaffold provides.
    pub rows: Children,
    pub color: Option<Reactive<Color>>,
    /// The row of the choice held now, if one is.
    pub chosen: Reactive<Option<usize>>,
    /// Runs with the row picked, before the list closes.
    pub pick: Handler<fn(usize)>,
    /// The least width the panel opens at, at the control's size.
    pub width: fn(ControlSize) -> f32,
    pub offset: fn(ControlSize) -> f32,
    /// The field the rows are searched with, for a list searched by typing, which takes the keyboard while the list is open. `None` for a list walked from the trigger alone.
    pub search: Option<Searching>,
}

/// Where the cursor lands as a shut list opens.
#[derive(Clone, Copy)]
enum Landing {
    Chosen,
    First,
    Last,
    Typed(char),
}

/// What [`list_box`] makes of a trigger: the trigger, now the combobox that opens the list; the holder of the list while it is open, which stands anywhere beside the trigger; and the box the list drops from and lines up under, named once it is built.
pub(crate) struct Opening {
    pub trigger: StyledContainer,
    pub holder: ReactiveList,
    pub anchor: Anchor,
}

/// The box a list drops from, as [`Anchor::set`] names it.
#[derive(Clone, Default)]
pub(crate) struct Anchor(Rc<std::cell::Cell<Option<(NodeId, RwSignal<Rect>)>>>);

impl Anchor {
    /// Names the box the list drops from and is as wide as: the frame round the trigger.
    pub(crate) fn set(&self, node: NodeId) {
        let laid = track_layout(node).expect("the anchor is a laid-out node");
        self.0.set(Some((node, laid)));
    }

    fn get(&self) -> (NodeId, RwSignal<Rect>) {
        self.0.get().expect("a list opens once its anchor is built")
    }
}

/// Makes `trigger` the combobox that opens `props`' list: a press opens and shuts it, and the keys the select-only combobox pattern gives it. Shut, Down, Up, Enter and Space open it on the choice held, Home and End on the first and last row, and a character on the first row it starts. Open, the arrows and the edges move the cursor without choosing, a character finds a row, Enter, Space, Alt+Up and Tab choose the row under the cursor (Tab moving on, as a field keeps what was typed when it is left), and Escape shuts it with nothing chosen.
///
/// A list searched by typing opens with the keyboard in its field, which a character typed on the shut trigger starts the search in: the same keys walk and choose from there, but for a space, which is typed.
pub(crate) fn list_box(props: ListBox, trigger: StyledContainer) -> Result<Opening, LayoutError> {
    let ListBox {
        size,
        rows,
        color,
        chosen,
        pick,
        width,
        offset,
        search,
    } = props;
    let open = signal(false);
    // Not the same as what is chosen: a select opens with its value under the cursor, and moving off it must not commit anything.
    let highlighted: RwSignal<Option<usize>> = signal(None);
    let landing = Rc::new(std::cell::Cell::new(Landing::Chosen));
    let tabbing: Rc<std::cell::Cell<Option<bool>>> = Rc::default();
    let picked = Handler::from(move |index: usize| {
        pick.run(index);
        open.set(false);
    });
    // Made here rather than per open, so the key handler, which lives as long as the trigger, asks the same registry the last build filled.
    let list = ListContext::new(
        picked,
        highlighted,
        Some(chosen.clone()),
        color,
        search.as_ref().map(|_| signal(String::new())),
    );
    let open_list: RwSignal<Option<FocusId>> = signal(None);
    let anchor = Anchor::default();

    // Key events are broadcast, so without this a bare Enter would open every select on the page.
    let trigger_focused = signal(false);
    let open_at = {
        let landing = landing.clone();
        move |at: Landing| {
            landing.set(at);
            open.set(true);
        }
    };
    let toggle = {
        let open_at = open_at.clone();
        Handler::from(move || match open.peek() {
            true => open.set(false),
            false => open_at(Landing::Chosen),
        })
    };
    let choose_highlighted = {
        let list = list.clone();
        move || match highlighted.peek() {
            Some(index) => list.commit(index),
            None => open.set(false),
        }
    };
    // One handler on the trigger, which lives for the widget's whole life. The panel is rebuilt on every open and would lose a handler hung on it; a search field over it answers the same keys through it.
    let on_key: Rc<dyn Fn(&Key) -> bool> = {
        let list = list.clone();
        let tabbing = Rc::clone(&tabbing);
        Rc::new(move |key: &Key| -> bool {
            let mods = telar::modifiers();
            if !open.peek() {
                if !trigger_focused.peek() {
                    return false;
                }
                match key {
                    Key::Named(NamedKey::ArrowDown | NamedKey::ArrowUp) => open_at(Landing::Chosen),
                    Key::Named(NamedKey::Home) => open_at(Landing::First),
                    Key::Named(NamedKey::End) => open_at(Landing::Last),
                    Key::Char(c) if is_typed(*c) => open_at(Landing::Typed(*c)),
                    // Enter and Space fall through to the press, which opens it.
                    _ => return false,
                }
                return true;
            }
            match key {
                // `dispatch_overlays` only dismisses when nothing holds focus: right for a field, which blurs itself first, and wrong here, where the focused thing is the control the list belongs to.
                Key::Named(NamedKey::Escape) => open.set(false),
                Key::Named(NamedKey::ArrowUp) if mods.is_alt => choose_highlighted(),
                key if list.steer(key) => {}
                Key::Named(NamedKey::Tab) => {
                    tabbing.set(Some(mods.is_shift));
                    choose_highlighted();
                }
                key if list.commits(key) => choose_highlighted(),
                _ => return false,
            }
            // Taken, so the list the panel scrolls does not also answer an arrow by scrolling when it holds focus.
            true
        })
    };
    let trigger = {
        let list = list.clone();
        let on_key = Rc::clone(&on_key);
        trigger
            .on_press(toggle)
            // A control, which is what makes every key above addressable; Enter and Space on a shut list fall through to the press, which opens it.
            .control(Role::ComboBox)
            .has_popup(HasPopup::ListBox)
            .expanded(move || open.get())
            .on_focus(move |now| trigger_focused.set(now))
            .on_key(move |key: &Key| on_key(key))
            .consumes_keys(|| {
                ConsumedKeys::VERTICAL_ARROWS | ConsumedKeys::EDGES | ConsumedKeys::ACTIVATION
            })
            .controls(move || open_list.get())
            // A select keeps the keyboard while its list is open, so it is what points a reader at the row the cursor is on.
            .active_descendant(move || {
                open.get()
                    .then(|| highlighted.get())
                    .flatten()
                    .and_then(|i| list.focus_of(i))
            })
    };
    let trigger_node = trigger.layout_node();
    list.held_by(vec![trigger.focus_id().expect("a combobox is a control")]);

    let dropped_from = anchor.clone();
    let holder = while_open(open, move || {
        let (frame, frame_rect) = dropped_from.get();
        let overlay = Overlay::dismissable(
            LayoutStyle::column(),
            move || open.set(false),
            PressAway::Dismisses,
            || {
                // The registry is cleared first: this builder runs again on every open, and rows left over from the last would leave the keyboard walking positions that no longer exist.
                list.begin();
                let row_items = rows.build_with(list.clone())?;
                list.claimed_all();
                highlighted.set(match (landing.get(), list.query()) {
                    (Landing::Chosen, _) => untrack(|| chosen.get()),
                    (Landing::First, _) => list.edge(1),
                    (Landing::Last, _) => list.edge(-1),
                    (Landing::Typed(c), Some(query)) => {
                        query.set(c.to_string());
                        list.edge(1)
                    }
                    (Landing::Typed(c), None) => {
                        let from = untrack(|| chosen.get());
                        list.type_ahead(c, from).or(from)
                    }
                });
                list.follow_query();
                let panel_width = panel_width(width(size), frame, &frame_rect);
                let row_column = Container::column(row_items)?;
                let cursor = {
                    let list = list.clone();
                    Rc::new(move || highlighted.get().and_then(|i| list.node_of(i)))
                };
                let field = signal(None);
                let head = match &search {
                    Some(searching) => Some(search::head(
                        &list,
                        searching,
                        size,
                        Rc::clone(&on_key),
                        open_list,
                        field,
                    )?),
                    None => None,
                };
                let placed = popup::Popup {
                    place: popup::Place::Anchored {
                        anchored: {
                            let gap = memo(move || offset(size));
                            Rc::new(move || Anchored::below(frame).gap(gap.get()))
                        },
                        width: popup::Width::Exactly(panel_width),
                    },
                    padding: shared::panel_pad(size),
                    cursor,
                    keyboard: popup::Keyboard::Stays,
                    size,
                    fill: Rc::new(shared::surface),
                    search: head,
                };
                let opened = popup::popup(placed, box_item(row_column), |_r| panel_rect_style())?;
                open_list.set(Some(opened.list));
                if let Some(field) = field.peek() {
                    list.held_by(vec![field]);
                }
                Ok(children![opened.panel])
            },
        )?
        .owned_by(trigger_node);
        Ok(box_item(overlay))
    })?;

    // Every way of closing comes through `open`, and each has to leave the keyboard on the field, where it was before the list opened, unless Tab takes it on.
    effect(move || {
        if !open.get() {
            // Once the list is gone, since while it is up it holds Tab on the trigger.
            if let Some(backwards) = tabbing.take() {
                telar::after_settle(move || match backwards {
                    true => telar::focus::focus_prev(),
                    false => telar::focus::focus_next(),
                });
            }
            if open_list.peek().is_some() {
                open_list.set(None);
            }
        }
    });
    Ok(Opening {
        trigger,
        holder,
        anchor,
    })
}

fn panel_rect_style() -> RectStyle {
    RectStyle::default()
        .with_fill(shared::surface())
        .with_border(Border::uniform(shared::border(), shared::border_width()))
        .with_radius(BorderRadius::all(shared::radius_surface()))
}

#[cfg(test)]
#[path = "dropdown.test.rs"]
mod tests;
