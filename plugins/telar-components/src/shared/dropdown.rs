//! What a control that drops a panel is made of — the overlay shown while it is open, the dismissal, the panel's place under it — shared by `menu`, `popover`, `select` and `combobox`, and the list box a `select` or a `combobox` opens.

use std::cell::Cell;
use std::rc::Rc;
use telar::{
    Anchored, Binding, Border, BorderRadius, Children, ChordModifiers, CloseRequest, ConsumedKeys,
    Container, Handler, HasPopup, Key, LayoutError, LayoutItem, LayoutStyle, Modality, NamedKey,
    NodeId, Overlay, Press, PressAway, Reactive, ReadSignal, Rect, RectStyle, Region, RwSignal,
    ShapeStyle, StyledContainer, Tone, box_item, children, effect,
    focus::{self, FocusId, Role},
    layout_signal, memo, signal, untrack,
};

use crate::collections::list::list::ListTokens;
use crate::collections::list::list_box::{Host, Options, Picking, Shape};
use crate::shared;
use crate::shared::collection::{CollectionState, Ends, KeyboardOn};
use crate::shared::declared_rows::RowCollection;
use crate::shared::popup;
use crate::shared::rows::{RowKey, RowPlaces};
use crate::shared::search::{self, Searched, Searching};
use crate::shared::selection::{Gesture, RowSelection, Selection};
use crate::shared::type_ahead::is_typed;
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

/// What the trailing edge of the frame of a control of `size` that drops a list holds: what its caller hands it in `trailing`, then the quiet chevron that says it drops one, which always stands last.
pub(crate) fn before_chevron(size: ControlSize, trailing: Children) -> Children {
    Children::new(move || {
        let mut built = trailing.build()?;
        built.push(shared::drawn_mark(
            size,
            shared::MarkBeside::Control,
            || shared::Mark::ChevronDown,
            |text| text.color.faded(shared::QUIET_ALPHA),
        )?);
        Ok(built)
    })
}

/// Builds `build`'s overlay while `open` holds, and nothing while it does not: modeled exactly like a reactive `if $open`. Building it lazily is what lets it attach to the layout root, since the page has been laid out by then.
pub(crate) fn while_open(
    open: RwSignal<bool>,
    build: impl Fn() -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
) -> Result<Region, LayoutError> {
    Region::new(
        LayoutStyle::column(),
        move || open.get(),
        move |is_open| match is_open {
            true => build(),
            // Closed: an empty placeholder, with no overlay registered, so nothing blocks the page.
            false => Ok(box_item(Container::new(LayoutStyle::new(), vec![])?)),
        },
    )
}

/// The width a panel opens at: its own, widened to its trigger's — a narrower list would read as a different control — but only ever widened, so a trigger narrowed by the room it has still opens a list its rows fit.
pub(crate) fn panel_width(own: f32, trigger: NodeId, laid: &ReadSignal<Rect>) -> f32 {
    telar::anchor_rect(trigger, laid).width.max(own)
}

/// The list box a control drops under its frame: the choices, the selection they bind, and what picking one does. It opens at least `width` wide and as wide as the frame it drops from, which a form row may widen (`width:100%`, `grow:1`).
pub(crate) struct Dropping<T: RowKey> {
    /// The size of the control: the panel's padding and offset, and the rows'.
    pub size: ControlSize,
    /// The choices, as the control's markup declares them now.
    pub rows: Rc<dyn Fn() -> RowCollection<T>>,
    /// What the rows are tinted with, as a [`select`](crate::select)'s `tone` says.
    pub tone: Reactive<Tone>,
    /// The choices held, which picking a row writes.
    pub selection: Selection<T>,
    pub picking: Picking<T>,
    /// The least width the panel opens at, at the control's size.
    pub width: fn(ControlSize) -> f32,
    pub offset: fn(ControlSize) -> f32,
}

/// What a list stands beside each time it opens: what it is searched with, and the control that holds the keyboard while it is open.
pub(crate) struct Beside {
    pub search: Option<popup::Search>,
    pub keyboard: FocusId,
}

/// How a dropped list stands over the page.
#[derive(Clone, Copy)]
pub(crate) enum Layer {
    /// Over everything, which answers nothing else while it is open, shut by a press away from it, and opened from `owner`: a select's, whose trigger holds the keyboard.
    Modal { owner: NodeId },
    /// Beside the page, which keeps answering the pointer while it is open: a combobox's, whose field and tags stay in use, and which its control shuts as the field lets the keyboard go.
    Beside,
}

impl Layer {
    /// Where a list in this layer stands, floating where `anchored` reads as wide as `width` says: a modal one on a sheet `dismiss` puts away while the surface is narrow, and one beside the page always under the control it drops from, whose field is typed into while it is open.
    fn place(
        self,
        anchored: Rc<dyn Fn() -> Anchored>,
        width: popup::Width,
        dismiss: Handler,
    ) -> popup::Place {
        match self {
            Self::Modal { .. } => popup::Place::Opened {
                anchored,
                width,
                dismiss,
            },
            Self::Beside => popup::Place::Anchored { anchored, width },
        }
    }
}

/// The state of a list dropped under a control, which the control's handlers read: whether it is open, the list open now, rebuilt on every open, and the list's own control while it is open, which the control names as the one it controls.
pub(crate) struct Dropped<T: RowKey> {
    pub open: RwSignal<bool>,
    pub shown: RwSignal<Option<Rc<Options<T>>>>,
    pub list: RwSignal<Option<FocusId>>,
    tabbed: RwSignal<Option<Tabbed>>,
}

/// Which way Tab takes the keyboard on from a control whose list or menu it shut.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tabbed {
    Forward,
    Backward,
}

impl Tabbed {
    /// The way the Tab being answered goes: back with Shift.
    pub(crate) fn pressed() -> Self {
        match telar::modifiers().is_shift {
            true => Self::Backward,
            false => Self::Forward,
        }
    }

    /// Moves the keyboard that way once what is shutting has given it back to the control, since while it is up it holds Tab.
    pub(crate) fn go_on(self) {
        telar::after_settle(move || match self {
            Self::Backward => telar::focus::focus_previous(),
            Self::Forward => telar::focus::focus_next(),
        });
    }
}

impl<T: RowKey> Dropped<T> {
    /// A list shut.
    pub(crate) fn shut() -> Self {
        Self {
            open: signal(false),
            shown: signal(None),
            list: signal(None),
            tabbed: signal(None),
        }
    }

    /// Whether the list box is on screen, which is what a combobox says it is expanded by: with a search that finds nothing, what is open shows only the words saying so.
    pub(crate) fn shows_list(&self) -> bool {
        self.open.get()
            && self
                .shown
                .with(|options| options.as_ref().is_some_and(|options| options.shows_any()))
    }

    /// The list box while it is [on screen](Self::shows_list), which the control names as the one it controls.
    pub(crate) fn controlled(&self) -> Option<FocusId> {
        self.shows_list().then(|| self.list.get()).flatten()
    }

    /// Has the Tab being answered move the keyboard on once the open list is shut. The caller shuts it.
    pub(crate) fn tab_on(&self) {
        self.tabbed.set(Some(Tabbed::pressed()));
    }
}

impl<T: RowKey> Clone for Dropped<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: RowKey> Copy for Dropped<T> {}

/// The list box a `select` opens under its frame: the choices, the value they bind, and what picking one runs, as a [`Dropping`] says them.
pub(crate) struct ListBox<T: RowKey> {
    pub size: ControlSize,
    pub rows: Rc<dyn Fn() -> RowCollection<T>>,
    /// What the rows are tinted with, as a [`select`](crate::select)'s `tone` says.
    pub tone: Reactive<Tone>,
    /// The choice held, which picking a row writes.
    pub value: Binding<Option<T>>,
    /// Runs with the value picked, before the list closes.
    pub on_change: Option<Handler<fn(T)>>,
    pub width: fn(ControlSize) -> f32,
    pub offset: fn(ControlSize) -> f32,
    /// The field the rows are searched with, for a list searched by typing, which takes the keyboard while the list is open. `None` for a list walked from the trigger alone.
    pub search: Option<Searching>,
    /// Whether more choices are on their way: said under the rows, beside a spinner, while it reads true.
    pub loading: Reactive<bool>,
}

/// Where the cursor lands as a shut list opens.
#[derive(Clone, Copy)]
pub(crate) enum Landing {
    /// On the first row chosen, or nowhere while none is.
    Chosen,
    First,
    Last,
    /// For a character typed on a shut select: in its search field's query, or on the first row from the one chosen whose label starts with it.
    Typed(char),
}

/// What [`list_box`] makes of a trigger: the trigger, now the combobox that opens the list; the holder of the list while it is open, which stands anywhere beside the trigger; and the box the list drops from and lines up under, named once it is built.
pub(crate) struct Opening {
    pub trigger: StyledContainer,
    pub holder: Region,
    pub anchor: Anchor,
}

/// The box a list drops from, as [`Anchor::set`] names it.
#[derive(Clone, Default)]
pub(crate) struct Anchor(Rc<Cell<Option<(NodeId, ReadSignal<Rect>)>>>);

impl Anchor {
    /// Names the box the list drops from and is as wide as: the frame round the trigger.
    pub(crate) fn set(&self, node: NodeId) {
        let laid = layout_signal(node).expect("the anchor is a laid-out node");
        self.0.set(Some((node, laid)));
    }

    fn get(&self) -> (NodeId, ReadSignal<Rect>) {
        self.0.get().expect("a list opens once its anchor is built")
    }
}

/// What a dropdown's trigger keeps while its list is `open` or shut: the vertical arrows, Home, End, Enter, Space and the characters it finds a row by either way; shut, Alt+Down, which opens it; open, Alt+Up, which chooses the row under the cursor, Escape, which shuts it, and Tab, which chooses that row and moves on.
fn trigger_keys(open: bool) -> ConsumedKeys {
    let either = ConsumedKeys::VERTICAL_ARROWS
        | ConsumedKeys::EDGES
        | ConsumedKeys::ACTIVATION
        | ConsumedKeys::CHARACTERS;
    match open {
        true => {
            either
                | ConsumedKeys::ARROW_UP.chord(ChordModifiers::ALT)
                | ConsumedKeys::ESCAPE
                | ConsumedKeys::TAB
        }
        false => either | ConsumedKeys::ARROW_DOWN.chord(ChordModifiers::ALT),
    }
}

/// Moves the cursor of the open list `options` as `key` asks, and answers whether it did: the vertical arrows step, going round at either end, Home and End go to the ends, all of them pressed plain, and, in a list with no search field, a character typed finds a row by how its label starts, a space only inside a query under way.
pub(crate) fn steer<T: RowKey>(options: &Options<T>, key: &Key) -> bool {
    if super::walk_chord(key, telar::modifiers()) {
        return false;
    }
    let rows = options.shown();
    let at = options
        .state
        .cursor()
        .and_then(|cursor| rows.position(&cursor.row));
    let typing_ahead = options.state.query().is_none();
    let target = match key {
        Key::Named(NamedKey::ArrowDown) => rows.step(at, true, Ends::Wrap),
        Key::Named(NamedKey::ArrowUp) if at.is_none() => rows.last(),
        Key::Named(NamedKey::ArrowUp) => rows.step(at, false, Ends::Wrap),
        Key::Named(NamedKey::Home) => rows.first(),
        Key::Named(NamedKey::End) => rows.last(),
        Key::Named(NamedKey::Space) if typing_ahead && options.state.is_searching() => {
            options.state.sought(' ', &rows, at)
        }
        Key::Char(c) if typing_ahead && is_typed(*c) => options.state.sought(*c, &rows, at),
        _ => return false,
    };
    if let Some(i) = target {
        options.state.move_to(&rows, i);
    }
    true
}

/// Puts the cursor of the list `options` just opened where `landing` says.
pub(crate) fn land<T: RowKey>(options: &Options<T>, landing: Landing) {
    let rows = options.shown();
    let chosen = options
        .state
        .selection()
        .first_of(rows.iter().map(|row| &row.id))
        .and_then(|id| rows.position(&id));
    let go = |rows: &RowCollection<T>, to: Option<usize>| {
        if let Some(i) = to {
            options.state.move_to(rows, i);
        }
    };
    match (landing, options.state.query()) {
        (Landing::Chosen, _) => go(&rows, chosen),
        (Landing::First, _) => go(&rows, rows.first()),
        (Landing::Last, _) => go(&rows, rows.last()),
        (Landing::Typed(c), Some(query)) => {
            query.set(c.to_string());
            let found = options.shown();
            go(&found, found.first());
        }
        (Landing::Typed(c), None) => {
            go(&rows, chosen);
            options.state.seek(c, &rows, chosen);
        }
    }
}

/// Where the cursor of a list searched goes once what was typed is erased.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Erased {
    /// Onto the first row, as with any query: a search beside the choice, which the erasing leaves as it is.
    First,
    /// Onto none: the text is the choice, and erasing it asks for none, so Enter picks nothing.
    Nowhere,
}

/// Puts the cursor on the first row the query finds each time it changes after the list opens, so a list narrowed by typing always leads with its first match, and where `erased` says once nothing is typed.
pub(crate) fn follow_query<T: RowKey>(options: &Rc<Options<T>>, erased: Erased) {
    let Some(query) = options.state.query() else {
        return;
    };
    let options = options.clone();
    let opened = Cell::new(true);
    effect(move || {
        let typed = query.with(|query| !query.is_empty());
        if opened.replace(false) {
            return;
        }
        untrack(|| {
            if !typed && erased == Erased::Nowhere {
                options.state.lift_cursor();
                return;
            }
            let rows = options.shown();
            if let Some(first) = rows.first() {
                options.state.move_to(&rows, first);
            }
        });
    });
}

/// Drops the list `dropping` describes under the box `anchor` names while `dropped` is open, keeping the rest of `dropped` up to date, standing over the page as `layer` says: each time it opens, the rows are searched by what `query` hands out, if anything, stand beside what `beside` builds for them, at their row height and with the list's own control, and are handed to `opened` once they are shown.
pub(crate) fn drop_list<T: RowKey>(
    dropping: Dropping<T>,
    dropped: Dropped<T>,
    layer: Layer,
    anchor: Anchor,
    query: impl Fn() -> Option<RwSignal<String>> + 'static,
    beside: impl Fn(&Rc<Options<T>>, f32, RwSignal<Option<FocusId>>) -> Result<Beside, LayoutError>
    + 'static,
    opened: impl Fn(&Rc<Options<T>>) + 'static,
) -> Result<Region, LayoutError> {
    let Dropping {
        size,
        rows,
        tone,
        selection,
        picking,
        width,
        offset,
    } = dropping;
    let Picking {
        picked,
        gesture,
        create,
    } = picking;
    let Dropped {
        open,
        shown,
        list,
        tabbed,
    } = dropped;
    let multiselectable = matches!(selection, Selection::Many { .. });
    let (query, beside, opened) = (Rc::new(query), Rc::new(beside), Rc::new(opened));
    let holder = while_open(open, move || {
        let (frame, frame_rect) = anchor.get();
        let (rows, tone, picked, create, selection) =
            (Rc::clone(&rows), tone, picked, create, selection);
        let (query, beside, opened) = (Rc::clone(&query), Rc::clone(&beside), Rc::clone(&opened));
        let content = move || {
            let row_height = ListTokens::current().row_height(size);
            let mut made = None;
            let placed = popup::Popup {
                place: layer.place(
                    {
                        let gap = memo(move || offset(size));
                        Rc::new(move || Anchored::below(frame).gap(gap.get()))
                    },
                    popup::Width::Exactly(panel_width(width(size), frame, &frame_rect)),
                    Handler::from(move || open.set(false)),
                ),
                padding: shared::panel_pad(size),
                size,
                fill: Rc::new(|_| shared::surface().into()),
            };
            let built = popup::popup(
                placed,
                |viewport| {
                    let state = CollectionState::new(
                        {
                            let rows = Rc::clone(&rows);
                            move || rows()
                        },
                        RowSelection::new(selection),
                        |_| true,
                        RowPlaces::measured(viewport, size, row_height, false),
                        None,
                    );
                    let state = match query() {
                        Some(query) => state.searched(query, |rows, query| rows.search(query)),
                        None => state,
                    };
                    let options = Options::new(
                        state,
                        Host::Dropped(Picking {
                            picked,
                            gesture,
                            create,
                        }),
                        tone,
                        Shape::Options,
                    );
                    let rows = options.rows()?;
                    let Beside { search, keyboard } = beside(&options, row_height, list)?;
                    options
                        .state
                        .set_keyboard(Some(KeyboardOn::Driver(keyboard)));
                    let pointed = {
                        let options = options.clone();
                        move || options.state.cursor_control()
                    };
                    made = Some(options);
                    Ok(popup::Content {
                        rows: box_item(rows),
                        cursor: Rc::new(move || focus::node_of(pointed()?)),
                        keyboard: popup::Keyboard::Stays { multiselectable },
                        search,
                    })
                },
                |_r| panel_rect_style(),
            )?;
            let options = made.expect("a panel builds its content before it returns");
            list.set(Some(built.list));
            opened(&options);
            shown.set(Some(options));
            Ok(children![built.panel])
        };
        let overlay = match layer {
            Layer::Modal { owner } => Overlay::dismissable(
                LayoutStyle::column(),
                move |_: CloseRequest| open.set(false),
                Modality::Modal,
                PressAway::DismissesOnPress,
                content,
            )?
            .owned_by(owner),
            Layer::Beside => Overlay::click_through(LayoutStyle::column(), content)?,
        };
        Ok(box_item(overlay))
    })?;
    // Every way of closing comes through `open`, and each leaves the keyboard on the control, where it was before the list opened, unless Tab takes it on.
    effect(move || {
        if !open.get() {
            if let Some(way) = tabbed.peek() {
                tabbed.set(None);
                way.go_on();
            }
            if list.peek().is_some() {
                list.set(None);
            }
            if shown.peek_with(Option::is_some) {
                shown.set(None);
            }
        }
    });
    Ok(holder)
}

/// Makes `trigger` the combobox that opens `props`' list: a press opens and shuts it, and the keys the select-only combobox pattern gives it. Shut, Down, Up, Alt+Down, Enter and Space open it on the choice held, Home and End on the first and last row, and a character on the first row it starts. Open, the arrows and the edges move the cursor without choosing, a character finds a row, Enter, Space, Alt+Up and Tab choose the row under the cursor (Tab moving on, as a field keeps what was typed when it is left), and Escape shuts it with nothing chosen.
///
/// A list searched by typing opens with the keyboard in its field, which a character typed on the shut trigger starts the search in: the same keys walk and choose from there, but for a space, which is typed.
pub(crate) fn list_box<T: RowKey>(
    props: ListBox<T>,
    trigger: StyledContainer,
) -> Result<Opening, LayoutError> {
    let ListBox {
        size,
        rows,
        tone,
        value,
        on_change,
        width,
        offset,
        search,
        loading,
    } = props;
    let dropped = Dropped::shut();
    let Dropped { open, shown, .. } = dropped;
    let landing = Rc::new(Cell::new(Landing::Chosen));
    let picked = Handler::from(move |key: T| {
        if let Some(on_change) = &on_change {
            on_change.run(key);
        }
        open.set(false);
    });
    let anchor = Anchor::default();

    let open_at = {
        let landing = landing.clone();
        move |at: Landing| {
            landing.set(at);
            open.set(true);
        }
    };
    let toggle = {
        let open_at = open_at.clone();
        move |_: Press| match open.peek() {
            true => open.set(false),
            false => open_at(Landing::Chosen),
        }
    };
    let press_cursor = move |key: ConsumedKeys| {
        let row = shown
            .peek()
            .as_ref()
            .and_then(|options| options.state.cursor_control());
        match row {
            Some(row) => {
                focus::press_with_key(row, key);
            }
            None => open.set(false),
        }
    };
    // One handler on the trigger, which lives for the widget's whole life. The panel is rebuilt on every open and would lose a handler hung on it; a search field over it answers the same keys through it.
    let on_key: Rc<dyn Fn(&Key) -> bool> = {
        Rc::new(move |key: &Key| -> bool {
            let mods = telar::modifiers();
            let options = shown.peek().filter(|_| open.peek());
            let Some(options) = options else {
                if open.peek() {
                    return false;
                }
                match key {
                    Key::Named(NamedKey::ArrowDown) if mods.is_plain() || mods == shared::ALT => {
                        open_at(Landing::Chosen)
                    }
                    Key::Named(NamedKey::ArrowUp) if mods.is_plain() => open_at(Landing::Chosen),
                    Key::Named(NamedKey::Home) if mods.is_plain() => open_at(Landing::First),
                    Key::Named(NamedKey::End) if mods.is_plain() => open_at(Landing::Last),
                    Key::Char(c) if is_typed(*c) => open_at(Landing::Typed(*c)),
                    // Enter and Space fall through to the press, which opens it.
                    _ => return false,
                }
                return true;
            };
            match key {
                // `dispatch_overlays` only dismisses when nothing holds focus: right for a field, which blurs itself first, and wrong here, where the focused thing is the control the list belongs to.
                Key::Named(NamedKey::Escape) => open.set(false),
                Key::Named(NamedKey::ArrowUp) if mods == shared::ALT => {
                    press_cursor(ConsumedKeys::ENTER)
                }
                key if steer(&options, key) => {}
                Key::Named(NamedKey::Tab) => {
                    dropped.tab_on();
                    press_cursor(ConsumedKeys::ENTER);
                }
                Key::Named(NamedKey::Enter) => press_cursor(ConsumedKeys::ENTER),
                Key::Named(NamedKey::Space) if options.state.query().is_none() => {
                    press_cursor(ConsumedKeys::SPACE)
                }
                _ => return false,
            }
            // Taken, so the list the panel scrolls does not also answer an arrow by scrolling when it holds focus.
            true
        })
    };
    let trigger = {
        let on_key = Rc::clone(&on_key);
        trigger
            .on_press(toggle)
            // A control, which is what makes every key above addressable; Enter and Space on a shut list fall through to the press, which opens it.
            .stop(Role::ComboBox)
            .has_popup(HasPopup::ListBox)
            .expanded(move || dropped.shows_list())
            .on_key(move |key: &Key| on_key(key))
            .consumes_keys(move || trigger_keys(open.get()))
            .controls(move || dropped.controlled())
            // A select keeps the keyboard while its list is open, so it is what points a reader at the row the cursor is on.
            .active_descendant(move || {
                open.get()
                    .then(|| shown.with(|options| options.as_ref()?.state.cursor_control()))
                    .flatten()
            })
    };
    let trigger_node = trigger.layout_node();
    let trigger_id = trigger.focus_id().expect("a combobox is a control");
    focus::set_pressed_as_it_goes_down(trigger_id);

    let holder = drop_list(
        Dropping {
            size,
            rows,
            tone,
            selection: Selection::One(value),
            picking: Picking {
                picked,
                gesture: Gesture::Only,
                create: None,
            },
            width,
            offset,
        },
        dropped,
        Layer::Modal {
            owner: trigger_node,
        },
        anchor.clone(),
        {
            let searched = search.is_some();
            move || searched.then(|| signal(String::new()))
        },
        move |options, row_height, list| {
            let field = signal(None);
            let matches: Rc<dyn Fn() -> bool> = {
                let options = options.clone();
                Rc::new(move || options.shows_any())
            };
            let lead: Rc<dyn Fn() -> f32> = {
                let options = options.clone();
                Rc::new(move || options.lead(size))
            };
            let status = match (&search, options.state.query()) {
                (Some(searching), Some(query)) => search::head(
                    Searched {
                        query,
                        matches,
                        pointed: {
                            let options = options.clone();
                            Rc::new(move || options.state.cursor_control())
                        },
                        lead,
                        row_height,
                        loading,
                    },
                    searching,
                    size,
                    Rc::clone(&on_key),
                    list,
                    field,
                )?,
                _ => search::loading(loading, matches, lead, row_height, size)?,
            };
            Ok(Beside {
                search: Some(status),
                keyboard: field.peek().unwrap_or(trigger_id),
            })
        },
        {
            let landing = landing.clone();
            move |options| {
                land(options, landing.get());
                follow_query(options, Erased::First);
            }
        },
    )?;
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
