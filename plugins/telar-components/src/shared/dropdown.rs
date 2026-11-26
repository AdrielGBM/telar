//! What a control that drops a panel is made of — its trigger, the overlay shown while it is open, the dismissal, the panel's place under it — shared by `menu` and `select`, and the list box a `select` opens.

use std::rc::Rc;
use telar::{
    AlignItems, Anchoring, Border, BorderRadius, Children, Clip, ClippedItem, Color, ConsumedKeys,
    Container, DismissRegistration, Handler, HasPopup, JustifyContent, Key, LayoutError,
    LayoutItem, LayoutStyle, Memo, NamedKey, NodeId, Overlay, Reactive, ReactiveList, Rect,
    RectStyle, RwSignal, ShapeStyle, Side, StyledContainer, SurfaceStyle, Text, TextWrap,
    amend_surface, box_item, children, effect,
    focus::{FocusId, Role},
    memo, signal, track_layout, untrack,
};

use crate::shared;
use crate::shared::popup;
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

/// What a menu's trigger is drawn at, resolved from its tokens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Geometry {
    pub radius: f32,
    pub pad_x: f32,
    pub border_width: f32,
    pub width: f32,
}

/// What a trigger shows and how it is shaped.
pub(crate) struct Face {
    pub label: Reactive<String>,
    /// The size of the control the trigger is.
    pub size: ControlSize,
    /// The color a bordered trigger is framed in.
    pub color: Option<Reactive<Color>>,
    pub bordered: bool,
    pub caret: bool,
    /// Read at the trigger's size wherever it is laid out or painted, so a theme that changes moves it.
    pub geometry: fn(ControlSize) -> Geometry,
    pub style: SurfaceStyle,
}

/// The button a panel drops from, pressed to toggle it and drawn held while `open`: the caller makes it the control it is.
pub(crate) fn trigger(
    face: Face,
    open: RwSignal<bool>,
    toggle: Handler,
) -> Result<StyledContainer, LayoutError> {
    let Face {
        label,
        size,
        color,
        bordered,
        caret,
        geometry,
        style: surface,
    } = face;
    // `NoWrap`: a trigger's label is the name of a control, and splitting `File` across two lines to make room for the caret beside it turns one word into two.
    let label_text = Text::declaring(
        move || label.get(),
        LayoutStyle::new().min_width(0.0),
        move |t| shared::control_text(size, t, 1.0).with_text_wrap(TextWrap::NoWrap),
    )?;
    // Free to shrink and clipped, so a label longer than the trigger is cut at its edge rather than widening the control or running under the caret.
    let label_text = ClippedItem::new(box_item(label_text), Clip::x());
    let paint = Rc::new(move |hovered: bool| {
        let face = Shown {
            bordered,
            open: open.get(),
            hovered,
        };
        amend_surface(trigger_rect_style(&color, face, geometry(size)), &surface)
    });
    let (rest, hover) = (paint.clone(), paint);
    let trigger_box = move || trigger_layout(size, geometry(size), caret);
    let mut children: Vec<Box<dyn LayoutItem>> = children![label_text];
    if caret {
        children.push(shared::mark(
            size,
            || shared::Mark::ChevronDown,
            |text| text.color.faded(shared::QUIET_ALPHA),
        )?);
    }
    Ok(
        StyledContainer::new(trigger_box(), move |_r| rest(false), children)?
            .styled_by(trigger_box)
            .hover_style(move |_r| hover(true))
            .on_press(toggle),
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

/// Keeps a panel on the dismiss stack while `open` holds, so Escape and the platform Back gesture reach it in the order things were opened. The stack is keyed by open and close rather than build order for exactly that reason.
pub(crate) fn dismissable(open: RwSignal<bool>, trigger: NodeId) {
    let close = Handler::from(move || open.set(false));
    let registered: std::cell::Cell<Option<DismissRegistration>> = std::cell::Cell::new(None);
    effect(move || {
        if open.get() {
            let held = registered
                .take()
                .unwrap_or_else(|| DismissRegistration::within(trigger, close.clone()));
            registered.set(Some(held));
        } else {
            drop(registered.take());
        }
    });
}

/// Where a panel drops from its trigger: under it, `offset` away, flipping above it where there is more room there. The offset is a memo, so a theme switched while the panel is open moves it.
pub(crate) fn below(
    trigger: NodeId,
    laid: RwSignal<Rect>,
    offset: Memo<f32>,
) -> Rc<dyn Fn() -> Anchoring> {
    Rc::new(move || {
        laid.get();
        Anchoring::new(
            telar::anchor_rect(trigger, &laid),
            Side::Below,
            popup::viewport(),
            telar::use_direction(),
        )
        .gap(offset.get())
    })
}

/// The width a panel opens at: its own, widened to its trigger's — a narrower list would read as a different control — but only ever widened, so a trigger narrowed by the room it has still opens a list its rows fit.
pub(crate) fn panel_width(own: f32, trigger: NodeId, laid: &RwSignal<Rect>) -> f32 {
    telar::anchor_rect(trigger, laid).width.max(own)
}

/// The trigger and the overlay holder under one column, which is the item the call places: [`Geometry::width`] as its [`shared::preferred_width`], or the label's own width when `fit`, and the trigger as wide as the column whatever it shows — sized from its label, it widened past a fixed row as soon as a longer choice was picked. The holder's placeholder takes no space in it, so only the trigger participates in flow layout.
pub(crate) fn root(
    trigger: StyledContainer,
    holder: ReactiveList,
    size: ControlSize,
    geometry: fn(ControlSize) -> Geometry,
    fit: bool,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let root_box = move || match fit {
        true => LayoutStyle::column(),
        false => shared::preferred_width(LayoutStyle::column(), geometry(size).width),
    };
    Ok(box_item(
        Container::new(root_box(), children![trigger, holder])?.styled_by(root_box),
    ))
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
pub(crate) fn list_box(props: ListBox, trigger: StyledContainer) -> Result<Opening, LayoutError> {
    let ListBox {
        size,
        rows,
        color,
        chosen,
        pick,
        width,
        offset,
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
    let list = crate::layout::list::list::ListContext::new(
        picked,
        highlighted,
        Some(chosen.clone()),
        color,
    );
    let open_list: RwSignal<Option<FocusId>> = signal(None);
    let handback = popup::Handback::default();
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
    // One handler on the trigger, which lives for the widget's whole life. The panel is rebuilt on every open and would lose a handler hung on it.
    let on_key = {
        let list = list.clone();
        let tabbing = Rc::clone(&tabbing);
        move |key: &Key| -> bool {
            let mods = telar::modifiers();
            // Ctrl or Meta makes a character a command rather than a query, so Ctrl+S must not walk to the first row starting with "s". Alt is left out, as everywhere here: on many layouts it is how a character is typed.
            let typed = |c: &char| !c.is_control() && !mods.is_ctrl && !mods.is_meta;
            if !open.peek() {
                if !trigger_focused.peek() {
                    return false;
                }
                match key {
                    Key::Named(NamedKey::ArrowDown | NamedKey::ArrowUp) => open_at(Landing::Chosen),
                    Key::Named(NamedKey::Home) => open_at(Landing::First),
                    Key::Named(NamedKey::End) => open_at(Landing::Last),
                    Key::Char(c) if typed(c) => open_at(Landing::Typed(*c)),
                    // Enter and Space fall through to the press, which opens it.
                    _ => return false,
                }
                return true;
            }
            match key {
                // `dispatch_overlays` only dismisses when nothing holds focus: right for a field, which blurs itself first, and wrong here, where the focused thing is the control the list belongs to.
                Key::Named(NamedKey::Escape) => open.set(false),
                Key::Named(NamedKey::ArrowUp) if mods.is_alt => choose_highlighted(),
                Key::Named(NamedKey::ArrowDown) => {
                    highlighted.set(list.step(highlighted.peek(), 1))
                }
                Key::Named(NamedKey::ArrowUp) => highlighted.set(list.step(highlighted.peek(), -1)),
                Key::Named(NamedKey::Home) => highlighted.set(list.edge(1)),
                Key::Named(NamedKey::End) => highlighted.set(list.edge(-1)),
                Key::Named(NamedKey::Tab) => {
                    tabbing.set(Some(mods.is_shift));
                    choose_highlighted();
                }
                // A space is a character only inside a query already under way, and confirms the row like Enter every other time.
                Key::Named(NamedKey::Space) if list.is_searching() => {
                    if let Some(index) = list.type_ahead(' ', highlighted.peek()) {
                        highlighted.set(Some(index));
                    }
                }
                Key::Named(NamedKey::Enter | NamedKey::Space) => choose_highlighted(),
                Key::Char(c) if typed(c) => {
                    if let Some(index) = list.type_ahead(*c, highlighted.peek()) {
                        highlighted.set(Some(index));
                    }
                }
                _ => return false,
            }
            // Taken, so the list the panel scrolls does not also answer an arrow by scrolling when it holds focus.
            true
        }
    };
    let trigger = {
        let list = list.clone();
        trigger
            .on_press(toggle)
            // A control, which is what makes every key above addressable; Enter and Space on a shut list fall through to the press, which opens it.
            .control(Role::ComboBox)
            .has_popup(HasPopup::ListBox)
            .expanded(move || open.get())
            .on_focus(move |now| trigger_focused.set(now))
            .on_key(on_key)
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
    list.held_by(trigger.focus_id().expect("a combobox is a control"));

    let remembering = handback.clone();
    let dropped_from = anchor.clone();
    let holder = while_open(open, move || {
        let (frame, frame_rect) = dropped_from.get();
        let overlay = Overlay::new(LayoutStyle::column(), || {
            // The registry is cleared first: this builder runs again on every open, and rows left over from the last would leave the keyboard walking positions that no longer exist.
            list.begin();
            let row_items = rows.build_with(list.clone())?;
            highlighted.set(match landing.get() {
                Landing::Chosen => untrack(|| chosen.get()),
                Landing::First => list.edge(1),
                Landing::Last => list.edge(-1),
                Landing::Typed(c) => {
                    let from = untrack(|| chosen.get());
                    list.type_ahead(c, from).or(from)
                }
            });
            let panel_width = panel_width(width(size), frame, &frame_rect);
            let row_column = Container::column(row_items)?;
            let cursor = {
                let list = list.clone();
                Rc::new(move || highlighted.get().and_then(|i| list.node_of(i)))
            };
            let placed = popup::Popup {
                anchoring: below(frame, frame_rect, memo(move || offset(size))),
                width: popup::Width::Exactly(panel_width),
                padding: shared::panel_pad(size),
                cursor,
                keyboard: popup::Keyboard::Stays,
                size,
                fill: Rc::new(shared::surface),
            };
            let opened = popup::popup(placed, box_item(row_column), |_r| panel_rect_style())?;
            // A stroke that starts on the panel is the panel's, not one away from it.
            let (panel, opened_list) = (opened.panel.holds_stroke(), opened.list);
            open_list.set(Some(opened_list));
            // A see-through sheet over the page, as a menu's: hover and presses do not bleed through to the page behind, and a press away closes the list as it goes down.
            let backdrop = StyledContainer::new(
                LayoutStyle::column().flex_grow(1.0),
                |_r| RectStyle::default(),
                children![panel],
            )?;
            let backdrop =
                shared::closed_by_stroke(backdrop, Handler::from(move || open.set(false)));
            Ok(children![backdrop])
        })?
        .owned_by(trigger_node);
        remembering.remember(overlay.content_node());
        Ok(box_item(overlay))
    })?;

    // Every way of closing comes through `open`, and each has to leave the keyboard on the field, where it was before the list opened, unless Tab takes it on.
    effect(move || {
        if !open.get() {
            handback.give_back();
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
    dismissable(open, trigger_node);
    Ok(Opening {
        trigger,
        holder,
        anchor,
    })
}

/// The trigger's box: as tall as every control of its `size`, padded by its tokens, and as wide as the root column it stands in.
///
/// A trigger sized by its root is as wide as the root column by cross-axis stretch, which a fitted root takes from the label. Growing it would grow it along that column's main axis, which is its height.
///
/// With a caret, `SPACE_BETWEEN` rather than a growing spacer: a spacer takes the free space before the label has claimed its own, and `File` came out wrapped to two letters a line. Without one the label is the whole face and stands centered, as a button's does: alone in a `SPACE_BETWEEN` row it sat at the start, and every pixel the trigger had beyond it showed as a gap after the label and none before.
fn trigger_layout(size: ControlSize, geometry: Geometry, with_caret: bool) -> LayoutStyle {
    let justify = if with_caret {
        JustifyContent::SPACE_BETWEEN
    } else {
        JustifyContent::CENTER
    };
    LayoutStyle::row()
        .align_items(AlignItems::CENTER)
        .justify_content(justify)
        .min_height(shared::control_height(size))
        .padding_horizontal(geometry.pad_x)
        .gap(shared::gap_sm(size))
}

/// What the trigger's face is showing.
#[derive(Clone, Copy)]
struct Shown {
    bordered: bool,
    open: bool,
    hovered: bool,
}

/// A menu is a button that happens to open a list, so it wears no border, as a field does: a bordered menu trigger reads as a field with the caret in it — or, sitting alone in a header, as a button stuck in its focused state. `bordered` is there for the caller who wants the other reading.
fn trigger_rect_style(
    color: &Option<Reactive<Color>>,
    face: Shown,
    geometry: Geometry,
) -> RectStyle {
    let rect = RectStyle::default().with_radius(BorderRadius::all(geometry.radius));
    if !face.bordered {
        return match (face.open, face.hovered) {
            (true, _) => rect.with_fill(shared::held_wash()),
            (false, true) => rect.with_fill(shared::hover_wash()),
            (false, false) => rect,
        };
    }
    let frame = shared::resolve(color, shared::control_border);
    rect.with_fill(shared::surface())
        .with_border(Border::uniform(frame, geometry.border_width))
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
