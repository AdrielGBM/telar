use crate::Lines;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use geometry_core::{Insets, Rect, Size};
use i18n_core::Direction;
use i18n_core::{Catalog, Entry, Message};
use layout_core::{AvailableSpace, LayoutError, LayoutStyle, SizeDimension};
use platform_core::{
    ConsumedKeys, Delivery, DragActions, DragData, DragOffer, DragOutcome, DropAction, DroppedData,
    Event, Key, KeyPress, MimeType, ModifiersState, NamedKey, OutgoingDrag, PointerButton,
    PointerSource, WindowCommand,
};
use reactive_core::{RwSignal, effect, signal};
use renderer_core::{Color, DrawCommand, RectStyle, ShapeStyle};
use ui_tree::ComponentList;

use super::*;
use crate::annotation::Accessible;
use crate::dismiss::{self, DismissRegistration};
use crate::test_support::{Ran, bound};
use crate::{
    CommandScope, CommandTable, CommandTables, Container, Overlay, StyledContainer, WindowRoot,
    compute_layout, relayout_if_dirty, reset_layout_runtime, use_safe_area_insets,
    use_surface_size,
};

const WINDOW: f32 = 400.0;
const FRAME: Rect = Rect {
    x: 30.0,
    y: 50.0,
    width: 200.0,
    height: 100.0,
};

fn fill() -> LayoutStyle {
    LayoutStyle::new()
        .width(SizeDimension::Percent(1.0))
        .height(SizeDimension::Percent(1.0))
}

fn boxed(item: impl LayoutItem + 'static) -> Box<dyn LayoutItem> {
    Box::new(item)
}

fn press(x: f32, y: f32) -> Event {
    Event::PointerPressed {
        x: x as f64,
        y: y as f64,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        count: None,
    }
}

fn release(x: f32, y: f32) -> Event {
    Event::PointerReleased {
        x: x as f64,
        y: y as f64,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        delivery: Delivery::Direct,
    }
}

fn key(key: NamedKey, shift: bool) -> Event {
    Event::KeyPressed(
        KeyPress::typed(Key::Named(key)).with_modifiers(ModifiersState {
            is_shift: shift,
            ..ModifiersState::default()
        }),
    )
}

fn swatch(color: Color, style: LayoutStyle) -> Result<StyledContainer, LayoutError> {
    StyledContainer::new(
        style,
        move |_| RectStyle::default().with_fill(color),
        vec![],
    )
}

fn focusable(color: Color, focused: RwSignal<bool>) -> Box<dyn LayoutItem> {
    boxed(
        swatch(color, LayoutStyle::new().width(20.0).height(20.0))
            .unwrap()
            .on_focus(move |now| focused.set(now)),
    )
}

/// A window laid out the way a runner lays one out, with `frame` at [`FRAME`] and `before` and `after` beside it in the tab order.
struct Window {
    tree: ComponentList,
}

impl Window {
    fn new(
        frame: SurfaceFrame,
        before: Box<dyn LayoutItem>,
        after: Box<dyn LayoutItem>,
        on_press: impl Fn() + 'static,
    ) -> Self {
        let content = Container::new(fill().flex_column(), Self::rows(frame, before, after))
            .unwrap()
            .on_press(move |_| on_press());
        Self::of(boxed(content))
    }

    /// The window [`new`](Self::new) lays out, its whole content the box `table` is bound to.
    fn with_commands(
        frame: SurfaceFrame,
        before: Box<dyn LayoutItem>,
        after: Box<dyn LayoutItem>,
        table: impl Into<CommandTables>,
    ) -> Self {
        let content = StyledContainer::new(
            fill().flex_column(),
            |_| RectStyle::default(),
            Self::rows(frame, before, after),
        )
        .unwrap()
        .commands(table);
        Self::of(boxed(content))
    }

    fn rows(
        frame: SurfaceFrame,
        before: Box<dyn LayoutItem>,
        after: Box<dyn LayoutItem>,
    ) -> Vec<Box<dyn LayoutItem>> {
        let spacer = |width: f32, height: f32| {
            boxed(Container::new(LayoutStyle::new().width(width).height(height), vec![]).unwrap())
        };
        let row = Container::new(
            LayoutStyle::new().flex_row().height(FRAME.height),
            vec![spacer(FRAME.x, FRAME.height), boxed(frame)],
        )
        .unwrap();
        vec![spacer(10.0, FRAME.y), boxed(row), before, after]
    }

    fn of(content: Box<dyn LayoutItem>) -> Self {
        let root = content.layout_node();
        crate::set_surface_size(Size::new(WINDOW, WINDOW));
        let tree = ComponentList::new(WindowRoot::new(content));
        compute_layout(
            root,
            AvailableSpace::Definite(WINDOW),
            AvailableSpace::Definite(WINDOW),
        )
        .unwrap();
        let window = Self { tree };
        window.frame();
        window
    }

    /// One redraw: the runner lays out what changed, which is when every frame in the window keeps up, then composes.
    fn frame(&self) -> Vec<DrawCommand> {
        relayout_if_dirty();
        self.tree.commands().clone()
    }

    /// Routes an event as the runner does: the window's own overlay layer first, then the tree.
    fn send(&self, event: Event) {
        if crate::dispatch_overlays(&event) == EventResult::Ignored {
            self.tree.dispatch(&event);
        }
    }

    fn click(&self, x: f32, y: f32) {
        self.send(press(x, y));
        self.send(release(x, y));
    }
}

fn no_focusable() -> Box<dyn LayoutItem> {
    boxed(Container::new(LayoutStyle::new(), vec![]).unwrap())
}

/// Each fill drawn in the frame, with the rect it lands on in the window and the clip it is drawn under.
fn fills(commands: &[DrawCommand], color: Color) -> Vec<(Rect, Option<Rect>)> {
    let mut clips: Vec<Rect> = Vec::new();
    let mut found = Vec::new();
    renderer_core::for_each_with_matrix(commands, |command, matrix| match command {
        DrawCommand::PushClip { rect, .. } => {
            clips.push(renderer_core::transform_clip_rect(matrix, *rect))
        }
        DrawCommand::PopClip => {
            clips.pop();
        }
        DrawCommand::Rect { rect, style, .. } if style.fill == Some(color.into()) => found.push((
            renderer_core::transform_clip_rect(matrix, *rect),
            clips.last().copied(),
        )),
        _ => {}
    });
    found
}

struct Modal {
    open: RwSignal<bool>,
    hits: Rc<Cell<u32>>,
    behind: Rc<Cell<u32>>,
}

/// A page with a modal over it, which registers on the dismiss stack while open the way a dialog component does.
fn page_with_modal(modal: &Modal) -> impl FnOnce() -> Result<Box<dyn LayoutItem>, LayoutError> {
    let (open, hits, behind) = (modal.open, modal.hits.clone(), modal.behind.clone());
    move || {
        let page = swatch(Color::WHITE, fill())?.on_press(move |_| behind.set(behind.get() + 1));
        let overlay = crate::Region::new(LayoutStyle::column(), move || open.get(), {
            let hits = hits.clone();
            move |open: bool| -> Result<Box<dyn LayoutItem>, LayoutError> {
                if !open {
                    return Ok(boxed(Container::new(
                        LayoutStyle::new().width(0.0).height(0.0),
                        vec![],
                    )?));
                }
                let hits = hits.clone();
                let scrim =
                    swatch(Color::BLACK, fill())?.on_press(move |_| hits.set(hits.get() + 1));
                Ok(boxed(Overlay::new(LayoutStyle::new(), || {
                    Ok(vec![boxed(scrim)])
                })?))
            }
        })?;
        let held: RefCell<Option<DismissRegistration>> = RefCell::new(None);
        effect(move || {
            if open.get() {
                held.borrow_mut().get_or_insert_with(|| {
                    DismissRegistration::new(move |_: crate::CloseRequest| open.set(false))
                });
            } else {
                held.borrow_mut().take();
            }
        });
        Ok(boxed(Container::new(
            fill(),
            vec![boxed(page), boxed(overlay)],
        )?))
    }
}

fn modal() -> Modal {
    Modal {
        open: signal(false),
        hits: Rc::new(Cell::new(0)),
        behind: Rc::new(Cell::new(0)),
    }
}

#[test]
fn a_modal_opened_inside_a_frame_stays_inside_its_bounds_and_its_surface() {
    reset_layout_runtime();
    let modal = modal();
    let canvas = Rc::new(NestedCanvas::new(Size::new(1.0, 1.0), page_with_modal(&modal)).unwrap());
    let window_hits = Rc::new(Cell::new(0));
    let window = Window::new(
        SurfaceFrame::filling(
            Rc::clone(&canvas),
            LayoutStyle::new().width(FRAME.width).height(FRAME.height),
        )
        .unwrap(),
        no_focusable(),
        no_focusable(),
        {
            let window_hits = window_hits.clone();
            move || window_hits.set(window_hits.get() + 1)
        },
    );

    modal.open.set(true);
    let drawn = fills(&window.frame(), Color::BLACK);
    assert_eq!(
        drawn,
        [(FRAME, Some(FRAME))],
        "the scrim fills the frame, not the window, and is drawn under the frame's clip"
    );

    assert_eq!(
        dismiss::peek_dismiss_depth(),
        0,
        "the window's dismiss stack knows nothing of it"
    );
    canvas.with_entered(|| {
        assert_eq!(
            dismiss::peek_dismiss_depth(),
            1,
            "the frame's surface holds the modal"
        );
    });
    assert_eq!(
        crate::dispatch_overlays(&press(100.0, 100.0)),
        EventResult::Ignored,
        "the window's overlay layer has no modal to route to"
    );

    window.click(100.0, 100.0);
    assert_eq!(
        modal.hits.get(),
        1,
        "a press inside the frame reaches the modal"
    );
    assert_eq!(modal.behind.get(), 0, "and not the page behind it");
    assert_eq!(window_hits.get(), 0, "nor the window around the frame");

    window.click(300.0, 300.0);
    assert_eq!(
        window_hits.get(),
        1,
        "the modal blocks nothing outside the frame"
    );
    assert_eq!(modal.hits.get(), 1);

    window.send(key(NamedKey::Escape, false));
    assert!(
        modal.open.get(),
        "Escape pressed while the window holds the keyboard is not the frame's"
    );

    window.click(100.0, 100.0);
    window.send(key(NamedKey::Escape, false));
    assert!(
        !modal.open.get(),
        "Escape pressed while the frame holds the keyboard closes its modal"
    );
    assert!(fills(&window.frame(), Color::BLACK).is_empty());
}

#[test]
fn pointer_events_reach_the_frame_in_its_own_coordinates_and_scale() {
    reset_layout_runtime();
    let pressed = signal(0u32);
    let moved_to = Rc::new(Cell::new(None));
    let canvas = {
        let moved_to = moved_to.clone();
        Rc::new(
            NestedCanvas::new(Size::new(50.0, 40.0), move || {
                let target = swatch(Color::BLACK, LayoutStyle::new().width(20.0).height(20.0))?
                    .on_press(move |_| pressed.set(pressed.get() + 1));
                Ok(boxed(Probe {
                    inner: boxed(Container::new(fill().pad(10.0), vec![boxed(target)])?),
                    moved_to,
                }))
            })
            .unwrap(),
        )
    };
    canvas.set_scale(2.0);
    let window = Window::new(
        SurfaceFrame::sized(Rc::clone(&canvas), LayoutStyle::new()).unwrap(),
        no_focusable(),
        no_focusable(),
        || {},
    );
    window.frame();

    assert_eq!(
        fills(&window.frame(), Color::BLACK),
        [(
            Rect::new(50.0, 70.0, 40.0, 40.0),
            Some(Rect::new(30.0, 50.0, 100.0, 80.0))
        )],
        "a 20×20 box at (10, 10) in a 50×40 surface shown at 2× from (30, 50)"
    );

    window.click(45.0, 60.0);
    assert_eq!(
        pressed.get(),
        0,
        "(45, 60) is the surface's (7.5, 5), beside the box"
    );
    window.click(60.0, 80.0);
    assert_eq!(
        pressed.get(),
        1,
        "(60, 80) is the surface's (15, 15), on it"
    );

    window.send(Event::PointerMoved {
        x: 70.0,
        y: 90.0,
        source: PointerSource::Mouse,
    });
    assert_eq!(moved_to.get(), Some((20.0, 20.0)));
    window.send(Event::PointerMoved {
        x: 300.0,
        y: 300.0,
        source: PointerSource::Mouse,
    });
    assert_eq!(
        moved_to.get(),
        None,
        "a pointer leaving the frame reaches it as leaving, not as a move it would hit-test"
    );
}

/// Records where pointer moves land inside the surface, and that the pointer left it.
struct Probe {
    inner: Box<dyn LayoutItem>,
    moved_to: Rc<Cell<Option<(f64, f64)>>>,
}

impl Component for Probe {
    fn view(&self) -> RenderNode {
        self.inner.view()
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        match event {
            Event::PointerMoved { x, y, .. } => self.moved_to.set(Some((*x, *y))),
            Event::CursorLeft => self.moved_to.set(None),
            _ => {}
        }
        self.inner.on_event(event)
    }
}

impl LayoutItem for Probe {
    fn layout_node(&self) -> NodeId {
        self.inner.layout_node()
    }
}

/// Records where a scroll gesture ended inside the surface.
struct ScrollEndProbe {
    inner: Box<dyn LayoutItem>,
    ended_at: Rc<Cell<Option<(f64, f64)>>>,
}

impl Component for ScrollEndProbe {
    fn view(&self) -> RenderNode {
        self.inner.view()
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        if let Event::ScrollEnded { x, y } = event {
            self.ended_at.set(Some((*x, *y)));
        }
        self.inner.on_event(event)
    }
}

impl LayoutItem for ScrollEndProbe {
    fn layout_node(&self) -> NodeId {
        self.inner.layout_node()
    }
}

#[test]
fn an_overlay_inside_a_frame_hears_a_scroll_end_in_the_frames_coordinates() {
    reset_layout_runtime();
    let ended_at = Rc::new(Cell::new(None));
    let canvas = {
        let ended_at = ended_at.clone();
        Rc::new(
            NestedCanvas::new(Size::new(50.0, 40.0), move || {
                let panel = ScrollEndProbe {
                    inner: boxed(swatch(Color::BLACK, fill())?),
                    ended_at,
                };
                let overlay = Overlay::new(LayoutStyle::new(), || Ok(vec![boxed(panel)]))?;
                Ok(boxed(Container::new(fill(), vec![boxed(overlay)])?))
            })
            .unwrap(),
        )
    };
    canvas.set_scale(2.0);
    let window = Window::new(
        SurfaceFrame::sized(Rc::clone(&canvas), LayoutStyle::new()).unwrap(),
        no_focusable(),
        no_focusable(),
        || {},
    );

    window.send(Event::ScrollEnded { x: 70.0, y: 90.0 });
    assert_eq!(
        ended_at.get(),
        Some((20.0, 20.0)),
        "(70, 90) is the surface's (20, 20), mapped as a wheel turn there would be"
    );

    ended_at.set(None);
    window.send(Event::ScrollEnded { x: 300.0, y: 300.0 });
    assert_eq!(
        ended_at.get(),
        None,
        "a gesture ending outside the frame is not its own"
    );
}

/// A window with `before` and `after` after a frame at [`FRAME`] whose canvas holds what `content` builds.
fn focus_window(
    content: impl FnOnce() -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
    before: Box<dyn LayoutItem>,
    after: Box<dyn LayoutItem>,
) -> Window {
    let canvas = Rc::new(NestedCanvas::new(Size::new(1.0, 1.0), content).unwrap());
    Window::new(
        SurfaceFrame::filling(
            canvas,
            LayoutStyle::new().width(FRAME.width).height(FRAME.height),
        )
        .unwrap(),
        before,
        after,
        || {},
    )
}

fn row_of(
    focused: Vec<RwSignal<bool>>,
) -> impl FnOnce() -> Result<Box<dyn LayoutItem>, LayoutError> {
    move || {
        let boxes = focused
            .into_iter()
            .map(|focused| focusable(Color::BLACK, focused))
            .collect();
        Ok(boxed(Container::new(fill().flex_row(), boxes)?))
    }
}

#[test]
fn tab_walks_the_frame_and_leaves_it_past_either_end() {
    reset_layout_runtime();
    let [before, after, first, second] = [(); 4].map(|_| signal(false));
    let window = focus_window(
        row_of(vec![first, second]),
        focusable(Color::BLACK, before),
        focusable(Color::WHITE, after),
    );

    window.click(35.0, 55.0);
    assert!(
        first.get(),
        "a press on the first box inside takes focus there"
    );
    window.send(key(NamedKey::Tab, false));
    assert!(second.get(), "Tab walks the focusables inside the frame");

    window.send(key(NamedKey::Tab, false));
    assert!(
        before.get(),
        "past the last one, Tab goes on to the window's next stop"
    );
    assert!(
        !first.get() && !second.get(),
        "leaving the frame clears focus inside it"
    );

    window.send(key(NamedKey::Tab, true));
    assert!(
        second.get() && !before.get(),
        "Shift+Tab back into the frame lands on its last focusable"
    );
    window.send(key(NamedKey::Tab, true));
    assert!(first.get(), "Shift+Tab walks back inside the frame");

    window.send(key(NamedKey::Tab, true));
    assert!(
        after.get(),
        "past the first one, Shift+Tab leaves the frame backwards, round to the window's last stop"
    );
    assert!(!first.get() && !second.get());

    window.send(key(NamedKey::Tab, false));
    assert!(
        first.get(),
        "Tab arriving at the frame hands the keyboard to the first focusable inside"
    );
}

#[test]
fn a_frame_with_nothing_focusable_inside_lets_tab_go_on() {
    reset_layout_runtime();
    let [before, after] = [(); 2].map(|_| signal(false));
    let window = focus_window(
        row_of(Vec::new()),
        focusable(Color::BLACK, before),
        focusable(Color::WHITE, after),
    );

    window.click(5.0, 165.0);
    assert!(before.get());
    window.send(key(NamedKey::Tab, false));
    window.send(key(NamedKey::Tab, false));
    assert!(
        !before.get() && !after.get(),
        "the frame is a stop of its own"
    );
    window.send(key(NamedKey::Tab, false));
    assert!(before.get(), "and Tab goes on from it");
    window.send(key(NamedKey::Tab, true));
    window.send(key(NamedKey::Tab, true));
    assert!(after.get(), "as Shift+Tab does");
}

#[test]
fn a_frame_that_is_the_windows_only_stop_wraps_inside_it() {
    reset_layout_runtime();
    let [first, second] = [(); 2].map(|_| signal(false));
    let window = focus_window(row_of(vec![first, second]), no_focusable(), no_focusable());

    window.click(35.0, 55.0);
    window.send(key(NamedKey::Tab, false));
    assert!(second.get());
    window.send(key(NamedKey::Tab, false));
    assert!(
        first.get(),
        "the window wraps round to the frame, which carries on from its first focusable"
    );
    window.send(key(NamedKey::Tab, true));
    assert!(second.get(), "and Shift+Tab from its last");
}

#[test]
fn a_modal_open_inside_a_frame_holds_tab_until_it_closes() {
    reset_layout_runtime();
    let [before, after, under, first, second] = [(); 5].map(|_| signal(false));
    let open = signal(true);
    let window = focus_window(
        move || {
            let dialog = crate::Region::new(
                LayoutStyle::column(),
                move || open.get(),
                move |open| -> Result<Box<dyn LayoutItem>, LayoutError> {
                    if !open {
                        return Ok(boxed(Container::new(
                            LayoutStyle::new().width(0.0).height(0.0),
                            vec![],
                        )?));
                    }
                    Ok(boxed(Overlay::new(LayoutStyle::new().flex_row(), || {
                        Ok(vec![
                            focusable(Color::BLACK, first),
                            focusable(Color::WHITE, second),
                        ])
                    })?))
                },
            )?;
            Ok(boxed(Container::new(
                fill().flex_column().pad_top(40.0),
                vec![focusable(Color::BLACK, under), boxed(dialog)],
            )?))
        },
        focusable(Color::BLACK, before),
        focusable(Color::WHITE, after),
    );

    window.click(35.0, 55.0);
    assert!(first.get(), "a press on the dialog's first box takes focus");
    for expected in [second, first, second] {
        window.send(key(NamedKey::Tab, false));
        assert!(expected.get(), "Tab wraps inside the open dialog");
        assert!(!before.get() && !after.get() && !under.get());
    }

    open.set(false);
    window.frame();
    window.send(key(NamedKey::Tab, false));
    assert!(under.get(), "closed, Tab reaches the page under it");
    window.send(key(NamedKey::Tab, false));
    assert!(before.get(), "and goes on out of the frame");
}

#[test]
fn the_window_hears_that_a_field_inside_the_frame_has_the_caret() {
    reset_layout_runtime();
    let canvas = Rc::new(
        NestedCanvas::new(Size::new(1.0, 1.0), || {
            Ok(boxed(Container::new(fill(), vec![])?))
        })
        .unwrap(),
    );
    let window = Window::new(
        SurfaceFrame::filling(
            Rc::clone(&canvas),
            LayoutStyle::new().width(FRAME.width).height(FRAME.height),
        )
        .unwrap(),
        no_focusable(),
        no_focusable(),
        || {},
    );
    let field = canvas.with_entered(|| {
        let field = focus::next_id();
        focus::register_as(field, focus::FocusKind::TextEntry);
        field
    });

    window.click(100.0, 100.0);
    assert!(!focus::text_entry_focused());
    canvas.with_entered(|| {
        focus::request(field);
    });
    assert!(
        focus::text_entry_focused(),
        "a shortcut table in the window must stand aside while the field inside has the caret"
    );
}

fn letter(c: char) -> Event {
    Event::KeyPressed(KeyPress::typed(Key::Char(c)))
}

/// A canvas whose control takes `x` while it holds focus, inside a box of the canvas's own with a command on `y`.
fn keyed_canvas(focused: RwSignal<bool>, ran: &Ran) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let control = swatch(Color::BLACK, LayoutStyle::new().width(20.0).height(20.0))?
        .on_focus(move |now| focused.set(now))
        .on_key(|key: &Key| *key == Key::Char('x'))
        .consumes_keys(|| ConsumedKeys::character('x'));
    let table = StyledContainer::new(fill(), |_| RectStyle::default(), vec![boxed(control)])?
        .commands(bound(CommandScope::Surface, "canvas y", "Y", ran));
    Ok(boxed(table))
}

#[test]
fn the_commands_around_a_frame_hear_only_the_keys_the_canvas_left() {
    reset_layout_runtime();
    let [inside, before] = [(); 2].map(|_| signal(false));
    let ran = Ran::default();
    let canvas = {
        let ran = Rc::clone(&ran);
        Rc::new(NestedCanvas::new(Size::new(1.0, 1.0), move || keyed_canvas(inside, &ran)).unwrap())
    };
    let window = Window::with_commands(
        SurfaceFrame::filling(
            canvas,
            LayoutStyle::new().width(FRAME.width).height(FRAME.height),
        )
        .unwrap(),
        focusable(Color::WHITE, before),
        no_focusable(),
        [("x", "X"), ("y", "Y"), ("z", "Z")]
            .map(|(name, keys)| CommandTable::from(bound(CommandScope::Surface, name, keys, &ran))),
    );

    window.click(35.0, 55.0);
    assert!(inside.get(), "the control inside the frame has the keys");
    for c in ['x', 'y', 'z'] {
        window.send(letter(c));
    }
    assert_eq!(
        *ran.borrow(),
        ["canvas y", "z"],
        "the control and the canvas's own commands keep what they take from those around"
    );

    window.click(5.0, 165.0);
    assert!(before.get(), "the keyboard is out in the window");
    window.send(letter('x'));
    assert_eq!(
        ran.borrow().last(),
        Some(&"x"),
        "a key the frame does not hold is the window's"
    );
}

#[test]
fn size_and_safe_area_reach_readers_inside_the_frame() {
    reset_layout_runtime();
    let size_read = Rc::new(Cell::new(Size::new(0.0, 0.0)));
    let insets_read = Rc::new(Cell::new(Insets::default()));
    let canvas = {
        let (size_read, insets_read) = (size_read.clone(), insets_read.clone());
        Rc::new(
            NestedCanvas::new(Size::new(1.0, 1.0), move || {
                effect(move || size_read.set(use_surface_size()));
                effect(move || insets_read.set(use_safe_area_insets()));
                Ok(boxed(Container::new(fill(), vec![])?))
            })
            .unwrap(),
        )
    };
    canvas.set_scale(0.5);
    let window = Window::new(
        SurfaceFrame::filling(
            Rc::clone(&canvas),
            LayoutStyle::new().width(FRAME.width).height(FRAME.height),
        )
        .unwrap(),
        no_focusable(),
        no_focusable(),
        || {},
    );
    window.frame();
    assert_eq!(
        size_read.get(),
        Size::new(400.0, 200.0),
        "a 200×100 frame at half scale shows a 400×200 surface"
    );
    assert_eq!(
        crate::peek_surface_size(),
        Size::new(WINDOW, WINDOW),
        "the window keeps its own size"
    );

    let notch = Insets::new(44.0, 0.0, 34.0, 0.0);
    canvas.set_safe_area(notch);
    assert_eq!(insets_read.get(), notch);
    assert_eq!(
        use_safe_area_insets(),
        Insets::default(),
        "the window's own safe area is untouched"
    );
}

#[test]
fn readers_inside_a_frame_see_the_window_scale_factor_times_the_frame_zoom() {
    reset_layout_runtime();
    crate::set_surface_scale_factor(2.0);
    let factor_read = Rc::new(Cell::new(0.0));
    let canvas = {
        let factor_read = factor_read.clone();
        Rc::new(
            NestedCanvas::new(Size::new(1.0, 1.0), move || {
                effect(move || factor_read.set(crate::use_surface_scale_factor()));
                Ok(boxed(Container::new(fill(), vec![])?))
            })
            .unwrap(),
        )
    };
    canvas.set_scale(0.5);
    let window = Window::new(
        SurfaceFrame::filling(
            Rc::clone(&canvas),
            LayoutStyle::new().width(FRAME.width).height(FRAME.height),
        )
        .unwrap(),
        no_focusable(),
        no_focusable(),
        || {},
    );
    window.frame();
    assert_eq!(factor_read.get(), 1.0, "a half zoom on a 2× window");

    canvas.set_scale(1.5);
    assert_eq!(factor_read.get(), 3.0);
    crate::set_surface_scale_factor(1.0);
    assert_eq!(factor_read.get(), 1.5, "the window moved to a 1× display");
    assert_eq!(
        crate::use_surface_scale_factor(),
        1.0,
        "the window keeps its own factor"
    );
}

#[test]
fn a_sized_frame_takes_the_box_of_its_surface_at_its_scale() {
    reset_layout_runtime();
    let canvas = Rc::new(
        NestedCanvas::new(Size::new(400.0, 800.0), || {
            Ok(boxed(Container::new(fill(), vec![])?))
        })
        .unwrap(),
    );
    canvas.set_scale(0.25);
    let frame = SurfaceFrame::sized(Rc::clone(&canvas), LayoutStyle::new()).unwrap();
    let rect = frame.leaf.rect;
    let window = Window::new(frame, no_focusable(), no_focusable(), || {});
    assert_eq!((rect.get().width, rect.get().height), (100.0, 200.0));

    canvas.resize(Size::new(800.0, 400.0));
    window.frame();
    assert_eq!(
        (rect.get().width, rect.get().height),
        (200.0, 100.0),
        "turning the device turns the frame"
    );
}

const LEAD: Color = Color::rgba(0.9, 0.2, 0.2, 1.0);
const LEAD_WIDTH: f32 = 40.0;

/// A surface whose first box starts the row, wherever the direction in force says a row starts, and which records the direction its effects read.
fn leading_swatch(read: Rc<RefCell<Vec<Direction>>>) -> NestedCanvas {
    NestedCanvas::new(Size::new(1.0, 1.0), move || {
        effect(move || read.borrow_mut().push(crate::use_direction()));
        let lead = swatch(LEAD, LayoutStyle::new().width(LEAD_WIDTH).height(20.0))?;
        Ok(boxed(Container::new(fill().flex_row(), vec![boxed(lead)])?))
    })
    .unwrap()
}

fn lead_x(window: &Window) -> f32 {
    let drawn = fills(&window.frame(), LEAD);
    assert_eq!(drawn.len(), 1, "the frame draws its leading box once");
    drawn[0].0.x
}

#[test]
fn a_direction_set_on_a_frame_lays_out_inside_it_and_never_reaches_the_window() {
    reset_layout_runtime();
    crate::set_direction(Direction::Ltr);
    let read = Rc::new(RefCell::new(Vec::new()));
    let canvas = Rc::new(leading_swatch(read.clone()));
    let frame = SurfaceFrame::filling(
        Rc::clone(&canvas),
        LayoutStyle::new().width(FRAME.width).height(FRAME.height),
    )
    .unwrap();
    let placed = frame.leaf.rect;
    let window = Window::new(frame, no_focusable(), no_focusable(), || {});
    assert_eq!(lead_x(&window), FRAME.x);

    canvas.set_direction(Some(Direction::Rtl));
    assert_eq!(canvas.direction(), Some(Direction::Rtl));
    assert_eq!(
        lead_x(&window),
        FRAME.x + FRAME.width - LEAD_WIDTH,
        "the row inside the frame starts at its right edge"
    );
    assert_eq!(
        placed.get().x,
        FRAME.x,
        "the window still lays out left to right"
    );
    assert_eq!(crate::peek_direction(), Direction::Ltr);
    assert_eq!(read.borrow().last(), Some(&Direction::Rtl));

    canvas.set_direction(None);
    assert_eq!(
        lead_x(&window),
        FRAME.x,
        "cleared, the frame follows the window's direction again"
    );
    assert_eq!(read.borrow().last(), Some(&Direction::Ltr));
}

#[test]
fn a_frame_kept_left_to_right_stays_so_inside_a_right_to_left_window() {
    reset_layout_runtime();
    crate::set_direction(Direction::Rtl);
    let read = Rc::new(RefCell::new(Vec::new()));
    let canvas = Rc::new(leading_swatch(read.clone()));
    canvas.set_direction(Some(Direction::Ltr));
    let frame = SurfaceFrame::filling(
        Rc::clone(&canvas),
        LayoutStyle::new().width(FRAME.width).height(FRAME.height),
    )
    .unwrap();
    let placed = frame.leaf.rect;
    let window = Window::new(frame, no_focusable(), no_focusable(), || {});
    let mirrored_x = WINDOW - FRAME.x - FRAME.width;
    assert_eq!(
        placed.get().x,
        mirrored_x,
        "the window lays out right to left"
    );
    assert_eq!(lead_x(&window), mirrored_x, "and the frame left to right");
    assert_eq!(read.borrow().last(), Some(&Direction::Ltr));
    crate::set_direction(Direction::Ltr);
}

#[test]
fn a_frame_without_a_direction_of_its_own_follows_the_window() {
    reset_layout_runtime();
    crate::set_direction(Direction::Ltr);
    let read = Rc::new(RefCell::new(Vec::new()));
    let canvas = Rc::new(leading_swatch(read.clone()));
    let frame = SurfaceFrame::filling(
        Rc::clone(&canvas),
        LayoutStyle::new().width(FRAME.width).height(FRAME.height),
    )
    .unwrap();
    let placed = frame.leaf.rect;
    let window = Window::new(frame, no_focusable(), no_focusable(), || {});
    assert_eq!(lead_x(&window), FRAME.x);

    crate::set_direction(Direction::Rtl);
    let mirrored_x = WINDOW - FRAME.x - FRAME.width;
    assert_eq!(lead_x(&window), mirrored_x + FRAME.width - LEAD_WIDTH);
    assert_eq!(placed.get().x, mirrored_x);
    assert_eq!(*read.borrow(), vec![Direction::Ltr, Direction::Rtl]);
    crate::set_direction(Direction::Ltr);
}

static CATALOG: Catalog = Catalog {
    locales: &[i18n_core::locale_tag!("en"), i18n_core::locale_tag!("es")],
    default_locale: i18n_core::locale_tag!("en"),
    entries: &[
        Entry {
            key: "farewell",
            messages: &[
                (i18n_core::locale_tag!("en"), Message::Plain("Bye")),
                (i18n_core::locale_tag!("es"), Message::Plain("Adiós")),
            ],
        },
        Entry {
            key: "greeting",
            messages: &[
                (i18n_core::locale_tag!("en"), Message::Plain("Hello")),
                (i18n_core::locale_tag!("es"), Message::Plain("Hola")),
            ],
        },
    ],
};

fn translated(key: &'static str) -> Box<dyn LayoutItem> {
    boxed(
        crate::Text::declaring(
            move || i18n_core::translate(&CATALOG, key, &[]),
            LayoutStyle::new(),
            |text| text,
        )
        .unwrap(),
    )
}

fn texts(commands: &[DrawCommand]) -> Vec<String> {
    let mut found = Vec::new();
    renderer_core::for_each_with_matrix(commands, |command, _| {
        if let DrawCommand::Text { text, .. } = command {
            found.push(text.to_string());
        }
    });
    found.sort();
    found
}

#[test]
fn a_locale_set_on_a_frame_translates_the_text_inside_it_only() {
    reset_layout_runtime();
    i18n_core::set_locale(i18n_core::locale_tag!("en"));
    let canvas = Rc::new(
        NestedCanvas::new(Size::new(1.0, 1.0), || {
            Ok(boxed(Container::new(fill(), vec![translated("greeting")])?))
        })
        .unwrap(),
    );
    let window = Window::new(
        SurfaceFrame::filling(
            Rc::clone(&canvas),
            LayoutStyle::new().width(FRAME.width).height(FRAME.height),
        )
        .unwrap(),
        translated("farewell"),
        no_focusable(),
        || {},
    );
    assert_eq!(texts(&window.frame()), ["Bye", "Hello"]);

    canvas.set_locale(Some(&i18n_core::locale_tag!("es")));
    assert_eq!(canvas.locale(), Some(i18n_core::locale_tag!("es")));
    assert_eq!(
        texts(&window.frame()),
        ["Bye", "Hola"],
        "the frame speaks Spanish and the window around it does not"
    );
    assert_eq!(i18n_core::peek_locale(), Some(i18n_core::locale_tag!("en")));

    canvas.set_locale(None);
    assert_eq!(
        texts(&window.frame()),
        ["Bye", "Hello"],
        "cleared, the frame follows the window's locale again"
    );

    i18n_core::set_locale(i18n_core::locale_tag!("es"));
    assert_eq!(
        texts(&window.frame()),
        ["Adiós", "Hola"],
        "a frame with no locale of its own hears the window's change"
    );
    i18n_core::set_locale(i18n_core::locale_tag!("en"));
}

#[test]
fn high_contrast_set_on_a_frame_reaches_only_the_readers_inside_it() {
    reset_layout_runtime();
    preferences_core::set_high_contrast_override(None);
    let inside = Rc::new(RefCell::new(Vec::new()));
    let outside = Rc::new(RefCell::new(Vec::new()));
    let canvas = {
        let inside = inside.clone();
        Rc::new(
            NestedCanvas::new(Size::new(1.0, 1.0), move || {
                effect(move || {
                    inside
                        .borrow_mut()
                        .push(preferences_core::use_high_contrast())
                });
                Ok(boxed(Container::new(fill(), vec![])?))
            })
            .unwrap(),
        )
    };
    {
        let outside = outside.clone();
        effect(move || {
            outside
                .borrow_mut()
                .push(preferences_core::use_high_contrast())
        });
    }

    canvas.set_high_contrast(Some(true));
    assert_eq!(canvas.high_contrast(), Some(true));
    preferences_core::set_high_contrast_override(Some(false));
    canvas.set_high_contrast(None);
    assert_eq!(canvas.high_contrast(), None);

    assert_eq!(
        *inside.borrow(),
        vec![None, Some(true), Some(false)],
        "its own choice, deaf to the window's override, then the window's once cleared"
    );
    assert_eq!(
        *outside.borrow(),
        vec![None, Some(false)],
        "the window never sees the frame's choice"
    );
    preferences_core::set_high_contrast_override(None);
}

#[test]
fn a_modal_open_from_the_start_covers_its_frame_above_the_page() {
    reset_layout_runtime();
    let canvas = Rc::new(
        NestedCanvas::new(Size::new(1.0, 1.0), || {
            let scrim = swatch(Color::BLACK, fill())?;
            let modal = Overlay::new(LayoutStyle::new(), || Ok(vec![boxed(scrim)]))?;
            let declared_in = Container::new(
                LayoutStyle::new().width(40.0).height(20.0),
                vec![boxed(modal)],
            )?;
            let page = swatch(Color::WHITE, LayoutStyle::new().height(30.0))?;
            Ok(boxed(Container::new(
                fill().flex_column(),
                vec![boxed(page), boxed(declared_in)],
            )?))
        })
        .unwrap(),
    );
    let window = Window::new(
        SurfaceFrame::filling(
            Rc::clone(&canvas),
            LayoutStyle::new().width(FRAME.width).height(FRAME.height),
        )
        .unwrap(),
        no_focusable(),
        no_focusable(),
        || {},
    );

    let drawn = window.frame();
    assert_eq!(
        fills(&drawn, Color::BLACK),
        [(FRAME, Some(FRAME))],
        "the scrim spans the frame's surface, not the 40×20 box it was declared in"
    );
    let order = |color: Color| {
        drawn
            .iter()
            .position(|command| {
                matches!(command, DrawCommand::Rect { style, .. } if style.fill == Some(color.into()))
            })
            .unwrap()
    };
    assert!(
        order(Color::BLACK) > order(Color::WHITE),
        "the modal is drawn above the page"
    );
}

fn painted(
    read: fn(&dyn theme_core::ThemeTokens) -> Color,
    style: LayoutStyle,
) -> Box<dyn LayoutItem> {
    boxed(
        StyledContainer::new(
            style,
            move |_| RectStyle::default().with_fill(read(&*theme_core::use_theme_tokens())),
            vec![],
        )
        .unwrap(),
    )
}

fn framed_window(canvas: &Rc<NestedCanvas>, chrome: Box<dyn LayoutItem>) -> Window {
    Window::new(
        SurfaceFrame::filling(
            Rc::clone(canvas),
            LayoutStyle::new().width(FRAME.width).height(FRAME.height),
        )
        .unwrap(),
        chrome,
        no_focusable(),
        || {},
    )
}

#[test]
fn a_frame_in_the_dark_mode_paints_dark_defaults_inside_a_light_window() {
    reset_layout_runtime();
    let light_mode = theme_core::register_mode("light", || {});
    let dark_mode = theme_core::register_mode("dark", || {});
    theme_core::follow_system_scheme(&light_mode, &dark_mode);
    theme_core::set_scheme_preference(theme_core::SchemePreference::Light);
    let ink = |tokens: &dyn theme_core::ThemeTokens| tokens.ink();
    let canvas =
        Rc::new(NestedCanvas::new(Size::new(1.0, 1.0), move || Ok(painted(ink, fill()))).unwrap());
    let window = framed_window(
        &canvas,
        painted(ink, LayoutStyle::new().width(20.0).height(20.0)),
    );
    let (light, dark) = {
        let light = theme_core::use_theme_tokens().ink();
        theme_core::set_scheme_preference(theme_core::SchemePreference::Dark);
        let dark = theme_core::use_theme_tokens().ink();
        theme_core::set_scheme_preference(theme_core::SchemePreference::Light);
        (light, dark)
    };
    assert_ne!(light, dark);
    let inks =
        |commands: &[DrawCommand]| (fills(commands, light).len(), fills(commands, dark).len());
    assert_eq!(inks(&window.frame()), (2, 0));

    canvas.set_mode(Some(&dark_mode));
    assert_eq!(canvas.mode(), Some(dark_mode));
    let frame = window.frame();
    assert_eq!(
        inks(&frame),
        (1, 1),
        "the frame resolves the dark ink and the window keeps the light one"
    );
    assert_eq!(
        fills(&frame, dark)[0].1,
        Some(FRAME),
        "the dark ink is the frame's"
    );
    assert_eq!(theme_core::peek_thread_mode(), Some(light_mode));

    canvas.set_mode(None);
    assert_eq!(
        inks(&window.frame()),
        (2, 0),
        "cleared, the frame follows the window's mode again"
    );

    theme_core::set_scheme_preference(theme_core::SchemePreference::Dark);
    assert_eq!(
        inks(&window.frame()),
        (0, 2),
        "a frame with no mode of its own hears the window's switch"
    );
    theme_core::set_scheme_preference(theme_core::SchemePreference::System);
}

#[derive(Clone)]
struct Day;
impl theme_core::ThemeTokens for Day {
    fn primary(&self) -> Color {
        Color::WHITE
    }
}

#[derive(Clone)]
struct Night;
impl theme_core::ThemeTokens for Night {
    fn primary(&self) -> Color {
        Color::BLACK
    }
}

#[test]
fn a_frame_in_a_mode_registered_with_its_theme_restyles_inside_only() {
    reset_layout_runtime();
    let day = theme_core::register_mode_theme("day", Day);
    let night = theme_core::register_mode_theme("night", Night);
    theme_core::set_mode(&day);
    let primary = |tokens: &dyn theme_core::ThemeTokens| tokens.primary();
    let canvas = Rc::new(
        NestedCanvas::new(Size::new(1.0, 1.0), move || Ok(painted(primary, fill()))).unwrap(),
    );
    let window = framed_window(
        &canvas,
        painted(primary, LayoutStyle::new().width(20.0).height(20.0)),
    );
    let primaries = |commands: &[DrawCommand]| {
        (
            fills(commands, Color::WHITE).len(),
            fills(commands, Color::BLACK).len(),
        )
    };
    assert_eq!(primaries(&window.frame()), (2, 0));

    canvas.set_mode(Some(&night));
    let frame = window.frame();
    assert_eq!(
        primaries(&frame),
        (1, 1),
        "the frame takes the night theme, the window keeps the day one"
    );
    assert_eq!(fills(&frame, Color::BLACK)[0].1, Some(FRAME));

    theme_core::set_mode(&night);
    canvas.set_mode(Some(&day));
    assert_eq!(
        primaries(&window.frame()),
        (1, 1),
        "and the other way round"
    );
    assert_eq!(fills(&window.frame(), Color::WHITE)[0].1, Some(FRAME));

    canvas.set_mode(None);
    assert_eq!(
        primaries(&window.frame()),
        (0, 2),
        "cleared, the frame follows the window"
    );
}

fn word(text: &'static str, style: LayoutStyle) -> crate::Text {
    crate::Text::new(
        move || text.to_string(),
        style,
        || renderer_core::TextStyle::new(12.0, Color::BLACK),
    )
    .unwrap()
}

fn handle_of(canvas: &SurfaceCanvas) -> renderer_core::SurfaceKey {
    renderer_core::SurfaceKey(canvas.surface().handle().raw())
}

#[test]
fn a_frame_marks_the_surface_it_draws_in_the_window_stream() {
    reset_layout_runtime();
    let canvas = Rc::new(
        NestedCanvas::new(Size::new(1.0, 1.0), || {
            Ok(boxed(swatch(Color::BLACK, fill())?))
        })
        .unwrap(),
    );
    let window = framed_window(&canvas, no_focusable());
    let frame = window.frame();
    let opened = frame
        .iter()
        .position(|command| {
            matches!(command, DrawCommand::PushSurface { surface, .. } if *surface == handle_of(&canvas))
        })
        .expect("the frame's surface is marked");
    let closed = frame
        .iter()
        .rposition(|command| matches!(command, DrawCommand::PopSurface))
        .expect("and closed");
    assert_eq!(
        fills(&frame[opened + 1..closed], Color::BLACK).len(),
        1,
        "what the canvas drew sits between the markers"
    );
    assert!(
        !canvas
            .frame_commands()
            .iter()
            .any(|command| matches!(command, DrawCommand::PushSurface { .. })),
        "the canvas's own frame carries no marker of itself"
    );
}

/// The window and the canvas number their boxes from the same start, so the window's labeled box and the canvas's button share a node id; each is still read in its own world.
#[test]
fn a_reader_hears_a_frames_controls_by_their_own_names_where_the_frame_shows_them() {
    reset_layout_runtime();
    focus::clear();
    let inside = Rc::new(Cell::new(None));
    let built = Rc::clone(&inside);
    let canvas = Rc::new(
        NestedCanvas::new(Size::new(1.0, 1.0), move || {
            let button = StyledContainer::new(
                LayoutStyle::new().width(60.0).height(24.0),
                |_| RectStyle::default(),
                vec![boxed(word(
                    "Inside",
                    LayoutStyle::new().width(40.0).height(16.0),
                ))],
            )?
            .stop(focus::Role::Button)
            .on_press(|_| {});
            built.set(Some(button.layout_node()));
            let secret = StyledContainer::new(
                LayoutStyle::new().width(60.0).height(16.0),
                |_| RectStyle::default(),
                vec![boxed(word(
                    "Secret",
                    LayoutStyle::new().width(40.0).height(16.0),
                ))],
            )?
            .a11y_hidden();
            Ok(boxed(Container::new(
                fill().flex_column(),
                vec![boxed(button), boxed(secret)],
            )?))
        })
        .unwrap(),
    );
    let outside = Rc::new(Cell::new(None));
    let labeled = StyledContainer::new(
        LayoutStyle::new().width(60.0).height(24.0),
        |_| RectStyle::default(),
        vec![boxed(word(
            "Ignored",
            LayoutStyle::new().width(40.0).height(16.0),
        ))],
    )
    .unwrap()
    .a11y_label(|| "Window label");
    outside.set(Some(labeled.layout_node()));
    let window = framed_window(&canvas, boxed(labeled));
    assert_eq!(
        inside.get(),
        outside.get(),
        "the two boxes share an id, each in its own world"
    );

    let nodes = crate::accessibility::snapshot(&window.frame());
    assert_eq!(
        nodes
            .iter()
            .filter(|node| node.name == "Window label")
            .count(),
        1,
        "the window's label names its own box once: {nodes:#?}"
    );
    let button = nodes
        .iter()
        .find(|node| node.role == focus::Role::Button)
        .expect("the frame's button is announced");
    assert_eq!(button.name, "Inside");
    let window_ids: Vec<platform_core::AccessId> = focus::exposed()
        .iter()
        .map(|exposed| platform_core::AccessId::own(exposed.id))
        .collect();
    assert!(
        button.id.is_some_and(|id| !window_ids.contains(&id)),
        "its id is told apart from every id of the window's"
    );
    let (x, y) = (
        button.rect.x + button.rect.width / 2.0,
        button.rect.y + button.rect.height / 2.0,
    );
    assert!(
        FRAME.contains(x, y),
        "it is placed where the frame shows it: {:?}",
        button.rect
    );
    assert!(
        !nodes.iter().any(|node| node.name.contains("Secret")),
        "what the canvas hides stays hidden"
    );
}

#[test]
fn a_box_event_for_a_box_in_a_frame_reaches_it_in_the_frames_world() {
    reset_layout_runtime();
    focus::clear();
    let inner_focused = signal(false);
    let inner_node = Rc::new(Cell::new(None));
    let built = Rc::clone(&inner_node);
    let canvas = Rc::new(
        NestedCanvas::new(Size::new(1.0, 1.0), move || {
            let target = swatch(Color::BLACK, LayoutStyle::new().width(20.0).height(20.0))?
                .on_focus(move |now| inner_focused.set(now));
            built.set(Some(target.layout_node()));
            Ok(boxed(Container::new(fill(), vec![boxed(target)])?))
        })
        .unwrap(),
    );
    let window = framed_window(&canvas, no_focusable());
    let box_id = renderer_core::ElementId(inner_node.get().expect("the target was built").into());

    window.send(Event::InSurface {
        surface: renderer_core::SurfaceKey(handle_of(&canvas).0.checked_add(1).unwrap()),
        event: Box::new(Event::BoxFocused { box_id }),
    });
    window.frame();
    assert!(
        !inner_focused.get(),
        "a surface the frame does not draw is not its"
    );

    window.send(Event::InSurface {
        surface: handle_of(&canvas),
        event: Box::new(Event::BoxFocused { box_id }),
    });
    window.frame();
    assert!(
        inner_focused.get(),
        "the box the surface focused takes focus inside the frame"
    );
    assert!(
        focus::current().is_some(),
        "and the frame holds the window's focus, so the keys that follow reach it"
    );
}

#[test]
fn a_box_event_reaches_a_frame_inside_an_overlay_of_a_frame() {
    reset_layout_runtime();
    focus::clear();
    let inner_focused = signal(false);
    let inner_node = Rc::new(Cell::new(None));
    let built = Rc::clone(&inner_node);
    let inner = Rc::new(
        NestedCanvas::new(Size::new(1.0, 1.0), move || {
            let target = swatch(Color::BLACK, LayoutStyle::new().width(20.0).height(20.0))?
                .on_focus(move |now| inner_focused.set(now));
            built.set(Some(target.layout_node()));
            Ok(boxed(Container::new(fill(), vec![boxed(target)])?))
        })
        .unwrap(),
    );
    let held = Rc::clone(&inner);
    let outer = Rc::new(
        NestedCanvas::new(Size::new(1.0, 1.0), move || {
            let frame = SurfaceFrame::filling(held, LayoutStyle::new().width(80.0).height(40.0))?;
            let overlay = Overlay::new(LayoutStyle::new(), || Ok(vec![boxed(frame)]))?;
            Ok(boxed(Container::new(
                fill(),
                vec![boxed(swatch(Color::WHITE, fill())?), boxed(overlay)],
            )?))
        })
        .unwrap(),
    );
    let window = framed_window(&outer, no_focusable());
    let box_id = renderer_core::ElementId(inner_node.get().expect("the target was built").into());

    window.send(Event::InSurface {
        surface: handle_of(&inner),
        event: Box::new(Event::BoxFocused { box_id }),
    });
    window.frame();
    assert!(
        inner_focused.get(),
        "the box takes focus in the frame the overlay holds"
    );
    let outer_focus = outer.with_entered(focus::current);
    assert!(
        outer_focus.is_some(),
        "and the overlay's frame holds the outer canvas's focus"
    );
}

#[test]
fn a_readers_action_on_a_control_in_a_frame_reaches_it_in_the_frames_world() {
    reset_layout_runtime();
    focus::clear();
    let presses = Rc::new(Cell::new(0));
    let pressed = Rc::clone(&presses);
    let canvas = Rc::new(
        NestedCanvas::new(Size::new(1.0, 1.0), move || {
            let button = StyledContainer::new(
                LayoutStyle::new().width(60.0).height(24.0),
                |_| RectStyle::default(),
                vec![boxed(word(
                    "Inside",
                    LayoutStyle::new().width(40.0).height(16.0),
                ))],
            )?
            .stop(focus::Role::Button)
            .on_press(move |_| pressed.set(pressed.get() + 1));
            Ok(boxed(Container::new(fill(), vec![boxed(button)])?))
        })
        .unwrap(),
    );
    let window = framed_window(&canvas, no_focusable());
    let button = crate::accessibility::snapshot(&window.frame())
        .into_iter()
        .find(|node| node.role == focus::Role::Button)
        .and_then(|node| node.id)
        .expect("the frame's button is announced");
    let inner_focus = || canvas.with_entered(focus::current);

    crate::accessibility::perform_action(button, platform_core::AccessAction::Focus, |event| {
        window.send(event.clone())
    });
    window.frame();
    assert!(
        inner_focus().is_some(),
        "the button takes focus inside the frame"
    );
    assert!(
        focus::current().is_some(),
        "and the frame holds the window's focus, so the keys that follow reach it"
    );
    assert_eq!(presses.get(), 0, "moving to a control does not press it");

    crate::accessibility::perform_action(button, platform_core::AccessAction::Activate, |event| {
        window.send(event.clone())
    });
    window.frame();
    assert_eq!(presses.get(), 1, "activating it presses it once");
}

#[test]
fn the_windows_walk_lists_a_frames_components_where_the_frame_shows_them() {
    reset_layout_runtime();
    let canvas = Rc::new(
        NestedCanvas::new(Size::new(1.0, 1.0), || {
            let padded = StyledContainer::new(
                LayoutStyle::new().width(40.0).height(20.0).pad(4.0),
                |_| RectStyle::default().with_fill(Color::BLACK),
                vec![],
            )?;
            Ok(boxed(Container::new(
                fill().pad(10.0),
                vec![boxed(padded)],
            )?))
        })
        .unwrap(),
    );
    let window = framed_window(&canvas, no_focusable());
    window.frame();
    let mut walked = Vec::new();
    window.tree.walk_tree(&mut walked);

    let mut own = Vec::new();
    canvas.walk(&mut own);
    let filled = own
        .iter()
        .find(|node| node.padding == Insets::all(4.0))
        .expect("the canvas walks its padded box");
    assert_eq!(filled.rect, Rect::new(10.0, 10.0, 40.0, 20.0));

    let placed = walked
        .iter()
        .find(|node| node.padding == Insets::all(4.0))
        .expect(
            "the window's walk reaches into the frame, its box model read in the frame's world",
        );
    assert_eq!(
        placed.rect,
        Rect::new(FRAME.x + 10.0, FRAME.y + 10.0, 40.0, 20.0),
        "in window coordinates"
    );
}

/// **The input method composes where the field is on the window.** A field inside a frame reports its caret in the canvas's coordinates; the window has to hear it where the frame put the canvas, and the composition it sends has to reach the field.
#[test]
fn a_field_inside_the_frame_composes_where_the_window_shows_it() {
    reset_layout_runtime();
    let value = signal(String::from("ab"));
    let canvas = Rc::new(
        NestedCanvas::new(Size::new(1.0, 1.0), move || {
            let field = crate::Input::new(
                value,
                Lines::One,
                LayoutStyle::new().width(100.0).height(20.0),
                || renderer_core::TextStyle::new(14.0, Color::BLACK),
            )?;
            Ok(boxed(Container::new(fill(), vec![boxed(field)])?))
        })
        .unwrap(),
    );
    let window = Window::new(
        SurfaceFrame::filling(
            Rc::clone(&canvas),
            LayoutStyle::new().width(FRAME.width).height(FRAME.height),
        )
        .unwrap(),
        no_focusable(),
        no_focusable(),
        || {},
    );
    window.click(FRAME.x + 90.0, FRAME.y + 10.0);
    window.frame();
    let caret = crate::peek_ime_target()
        .expect("the window hears the field inside the frame")
        .caret;
    assert!(
        FRAME.contains(caret.x, caret.y) && caret.x > FRAME.x,
        "the caret is on the frame, after the text: {caret:?}"
    );

    window.send(Event::Ime(platform_core::Ime::Commit("c".into())));
    assert_eq!(value.get(), "abc", "and the commit reaches it");
}

#[test]
fn focus_moved_inside_by_the_app_brings_the_frame_the_keys() {
    reset_layout_runtime();
    let [before, after, first, second] = [(); 4].map(|_| signal(false));
    let canvas =
        Rc::new(NestedCanvas::new(Size::new(1.0, 1.0), row_of(vec![first, second])).unwrap());
    let window = Window::new(
        SurfaceFrame::filling(
            Rc::clone(&canvas),
            LayoutStyle::new().width(FRAME.width).height(FRAME.height),
        )
        .unwrap(),
        focusable(Color::BLACK, before),
        focusable(Color::WHITE, after),
        || {},
    );
    window.click(35.0, 55.0);
    window.send(key(NamedKey::Tab, false));
    window.send(key(NamedKey::Tab, false));
    assert!(before.get(), "the keyboard is out in the window");

    canvas.with_entered(|| {
        focus::focus_next();
    });
    assert!(first.get());
    assert!(
        !before.get(),
        "the window's stop gives the keyboard up to the frame"
    );
    window.send(key(NamedKey::Tab, false));
    assert!(
        second.get(),
        "so the keys that follow reach the box that shows the focus"
    );
}

/// What acts on a canvas as a person would is no person: the keyboard stays where it was, while the canvas goes on showing what was left focused there, and a reader hears of one focus alone.
#[test]
fn a_canvas_driven_from_outside_shows_its_focus_and_leaves_the_keyboard_where_it_was() {
    reset_layout_runtime();
    let [before, after, first, second] = [(); 4].map(|_| signal(false));
    let canvas =
        Rc::new(NestedCanvas::new(Size::new(1.0, 1.0), row_of(vec![first, second])).unwrap());
    let window = Window::new(
        SurfaceFrame::filling(
            Rc::clone(&canvas),
            LayoutStyle::new().width(FRAME.width).height(FRAME.height),
        )
        .unwrap(),
        focusable(Color::BLACK, before),
        focusable(Color::WHITE, after),
        || {},
    );
    let told_inside = || {
        let commands = canvas.frame_commands();
        canvas.with_entered(|| {
            let nodes = crate::accessibility::snapshot(&commands);
            nodes.iter().filter(|node| node.focused).count()
        })
    };
    window.click(35.0, 55.0);
    window.send(key(NamedKey::Tab, false));
    window.send(key(NamedKey::Tab, false));
    assert!(before.get(), "the keyboard is out in the window");
    window.frame();

    canvas.drive_from_outside(|| {
        canvas.with_entered(|| {
            focus::focus_next();
            focus::focus_next();
        });
        assert_eq!(told_inside(), 1, "what drives it is told of its focus");
    });
    assert!(before.get(), "the window's stop has the keyboard");
    assert!(second.get(), "and the box inside goes on showing its own");
    assert_eq!(told_inside(), 0);

    window.send(key(NamedKey::Tab, true));
    assert!(!before.get() && second.get(), "the keyboard lands on it");
    assert_eq!(told_inside(), 1);
    window.send(key(NamedKey::Tab, false));
    assert!(before.get() && !second.get(), "and leaves it as any other");
}

#[test]
fn a_canvas_driven_from_outside_with_the_keyboard_nowhere_leaves_it_nowhere() {
    reset_layout_runtime();
    let first = signal(false);
    let canvas = Rc::new(NestedCanvas::new(Size::new(1.0, 1.0), row_of(vec![first])).unwrap());
    let _window = Window::new(
        SurfaceFrame::filling(
            Rc::clone(&canvas),
            LayoutStyle::new().width(FRAME.width).height(FRAME.height),
        )
        .unwrap(),
        no_focusable(),
        no_focusable(),
        || {},
    );
    canvas.drive_from_outside(|| {
        canvas.with_entered(|| {
            focus::focus_next();
        })
    });
    assert_eq!(focus::current(), None);
    assert!(first.get());
}

#[test]
fn a_press_inside_a_frame_gives_the_window_focus_without_a_ring() {
    reset_layout_runtime();
    let [before, after, first, second] = [(); 4].map(|_| signal(false));
    let window = focus_window(
        row_of(vec![first, second]),
        focusable(Color::BLACK, before),
        focusable(Color::WHITE, after),
    );
    let window_ring = || focus::current().is_some_and(focus::is_focus_visible);

    window.click(35.0, 55.0);
    assert!(first.get());
    assert!(
        !window_ring(),
        "the window's focus, on the frame, shows no ring for a press inside it"
    );

    window.send(key(NamedKey::Tab, false));
    window.send(key(NamedKey::Tab, false));
    assert!(before.get());
    assert!(window_ring(), "Tab out of the frame shows the ring");
}

#[test]
fn a_press_on_nothing_inside_a_frame_lets_the_keyboard_inside_go() {
    reset_layout_runtime();
    let [first, second] = [(); 2].map(|_| signal(false));
    let window = focus_window(row_of(vec![first, second]), no_focusable(), no_focusable());

    window.click(35.0, 55.0);
    assert!(first.get());
    window.click(FRAME.x + 150.0, FRAME.y + 80.0);
    assert!(
        !first.get() && !second.get(),
        "a press on nothing focusable inside the frame clears focus inside it"
    );
}

fn a_file() -> DragData {
    DragData::new().with(MimeType::URI_LIST, b"file:///a.png".as_slice())
}

fn drag_over(x: f64, y: f64) -> Event {
    Event::DragOver {
        x,
        y,
        offer: DragOffer::of(&a_file(), DragActions::Copy),
    }
}

/// The part of what the window was asked that concerns drags.
fn drag_commands() -> Vec<WindowCommand> {
    platform_core::take_window_commands()
        .into_iter()
        .filter(|command| {
            matches!(
                command,
                WindowCommand::AcceptDrop(_) | WindowCommand::StartDrag(_)
            )
        })
        .collect()
}

/// A frame zoomed to twice its size whose whole surface takes files, writing down what it hears.
fn window_with_a_drop_target(log: &Rc<RefCell<Vec<String>>>) -> Window {
    let (hovers, drops) = (log.clone(), log.clone());
    let canvas = Rc::new(
        NestedCanvas::new(Size::new(50.0, 40.0), move || {
            let target = swatch(Color::BLACK, fill())?.drop_target(
                crate::DropTarget::new([MimeType::URI_LIST]),
                move |at| hovers.borrow_mut().push(format!("hover {at:?}")),
                move |data, x, y| {
                    let text = String::from_utf8_lossy(&data.bytes).into_owned();
                    drops.borrow_mut().push(format!("{text} at {x},{y}"))
                },
            );
            Ok(boxed(target))
        })
        .unwrap(),
    );
    canvas.set_scale(2.0);
    Window::new(
        SurfaceFrame::sized(canvas, LayoutStyle::new()).unwrap(),
        no_focusable(),
        no_focusable(),
        || {},
    )
}

#[test]
fn a_file_dragged_in_from_outside_reaches_what_takes_it_inside_the_frame() {
    reset_layout_runtime();
    platform_core::take_window_commands();
    let log = Rc::new(RefCell::new(Vec::new()));
    let window = window_with_a_drop_target(&log);

    window.send(drag_over(5.0, 5.0));
    assert!(
        log.borrow().is_empty(),
        "a drag beside the frame is not told"
    );

    window.send(drag_over(50.0, 70.0));
    assert!(
        matches!(drag_commands()[..], [WindowCommand::AcceptDrop(_)]),
        "the window hears that the drop would be taken"
    );
    window.send(drag_over(5.0, 5.0));
    assert!(drag_commands().is_empty());
    window.send(drag_over(50.0, 70.0));
    window.send(Event::DragLeft);
    window.send(drag_over(50.0, 70.0));
    window.send(Event::Dropped {
        x: 60.0,
        y: 80.0,
        data: DroppedData {
            mime: MimeType::URI_LIST,
            bytes: b"file:///a.png".as_slice().into(),
            action: DropAction::Copy,
        },
    });
    assert_eq!(
        *log.borrow(),
        [
            "hover Some((10.0, 10.0))",
            "hover None",
            "hover Some((10.0, 10.0))",
            "hover None",
            "hover Some((10.0, 10.0))",
            "hover None",
            "file:///a.png at 15,15",
        ]
    );
}

#[test]
fn a_drag_under_something_the_window_draws_over_the_frame_has_left_it() {
    reset_layout_runtime();
    let log = Rc::new(RefCell::new(Vec::new()));
    let window = window_with_a_drop_target(&log);

    window.send(drag_over(50.0, 70.0));
    crate::covered(|| window.send(drag_over(50.0, 70.0)));
    assert_eq!(*log.borrow(), ["hover Some((10.0, 10.0))", "hover None"]);
}

#[test]
fn a_drag_begun_inside_a_frame_is_the_windows_and_its_end_is_told_inside() {
    reset_layout_runtime();
    platform_core::take_window_commands();
    let ended = Rc::new(RefCell::new(Vec::new()));
    let canvas = {
        let ended = ended.clone();
        Rc::new(
            NestedCanvas::new(Size::new(50.0, 40.0), move || {
                let source = swatch(Color::BLACK, fill())?.drag_source(
                    || Some(OutgoingDrag::new(a_file(), DragActions::Copy)),
                    move |outcome| ended.borrow_mut().push(outcome),
                );
                Ok(boxed(source))
            })
            .unwrap(),
        )
    };
    let window = Window::new(
        SurfaceFrame::sized(canvas, LayoutStyle::new()).unwrap(),
        no_focusable(),
        no_focusable(),
        || {},
    );

    window.send(press(35.0, 55.0));
    window.send(Event::PointerMoved {
        x: 70.0,
        y: 55.0,
        source: PointerSource::Mouse,
    });
    assert!(matches!(drag_commands()[..], [WindowCommand::StartDrag(_)]));
    window.send(Event::DragEnded {
        outcome: DragOutcome::Canceled,
    });
    assert_eq!(*ended.borrow(), [DragOutcome::Canceled]);
}
