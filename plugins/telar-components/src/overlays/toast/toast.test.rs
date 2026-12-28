use std::sync::mpsc;
use std::time::Duration;

use telar::ShapeStyle;
use telar::backend::{drain_tasks, set_surface_size};
use telar::focus::Role;
use telar::testing::{advance_time, center, finger_tap, live_node_count, moved, route, texts};
use telar::{
    BorderRadius, Color, ComponentList, Container, ControlSize, Event, Handler, LayoutError,
    LayoutItem, LayoutStyle, PointerHover, RectStyle, RwSignal, Size, Template, Text, Tone, answer,
    box_item, children, dispose_owner, owner_scope, relayout_if_dirty, signal,
};
use web_time::Instant;

use crate::{
    ButtonProps, Toast, ToastClosed, ToastPlacement, ToastTokens, ToasterProps, Toasts, button,
    show_toast, toaster, toasts,
};

/// How far short of the moment its time runs out a notice is checked as still there.
const STEP: Duration = Duration::from_millis(1);

const SURFACE: Size = Size {
    width: 800.0,
    height: 600.0,
};

struct Mounted {
    tree: telar::testing::Scoped<ComponentList>,
    queue: Toasts,
}

impl Mounted {
    fn new(placement: ToastPlacement, max_visible: u32) -> Self {
        Self::mount(placement, max_visible, Ok)
    }

    /// A toaster beside a dialog's layer, up while the signal handed back reads true.
    fn beside_a_modal_layer() -> (Self, RwSignal<bool>) {
        let open = std::cell::OnceCell::new();
        let mounted = Self::mount(ToastPlacement::BottomEnd, 3, |toaster| {
            let up = *open.get_or_init(|| signal(false));
            let layer = telar::ReactiveList::new(
                LayoutStyle::new().flex_column(),
                move || vec![up.get()],
                |up: &bool| *up,
                |up| -> Result<Box<dyn LayoutItem>, LayoutError> {
                    if !up.peek() {
                        return Ok(box_item(Container::new(
                            LayoutStyle::new().width(0.0).height(0.0),
                            vec![],
                        )?));
                    }
                    let dialog = Container::new(
                        LayoutStyle::new().width(200.0).height(100.0),
                        children![Text::declaring(
                            || "Accept the terms".to_string(),
                            LayoutStyle::new(),
                            |t| t,
                        )?],
                    )?
                    .role(Role::Dialog);
                    Ok(box_item(telar::Overlay::new(LayoutStyle::new(), || {
                        Ok(children![dialog])
                    })?))
                },
            )?;
            Ok(box_item(Container::column(vec![toaster, box_item(layer)])?))
        });
        (mounted, *open.get().expect("the layer was built"))
    }

    fn mount(
        placement: ToastPlacement,
        max_visible: u32,
        around: impl FnOnce(Box<dyn LayoutItem>) -> Result<Box<dyn LayoutItem>, LayoutError>,
    ) -> Self {
        crate::test_support::fresh_layout_runtime();
        telar::set_locale(telar::locale_tag!("en"));
        telar::focus::clear();
        set_surface_size(SURFACE);
        let queue = Toasts::new();
        let tree = telar::testing::scoped(|| {
            let item = toaster(
                ToasterProps::props()
                    .toasts(queue)
                    .placement(placement)
                    .max_visible(max_visible)
                    .build(),
            )
            .unwrap();
            ComponentList::new(telar::WindowRoot::new(around(item).unwrap()))
        });
        let mut mounted = Self { tree, queue };
        mounted.settle();
        mounted
    }

    fn nodes(&self) -> Vec<telar::AccessNode> {
        telar::inspect::snapshot(&self.tree.commands())
    }

    /// The role of the node a reader hears by `name`, and of the nearest node it sits in that has a role.
    fn heard(&self, name: &str) -> Option<(Role, Option<Role>)> {
        let nodes = self.nodes();
        nodes.iter().find(|node| node.name == name).map(|node| {
            (
                node.role.clone(),
                node.parent.map(|parent| nodes[parent].role.clone()),
            )
        })
    }

    fn settle(&mut self) {
        telar::testing::settle_motion();
        relayout_if_dirty();
        let _ = self.tree.commands();
        relayout_if_dirty();
    }

    fn send(&mut self, event: Event) {
        route(&mut self.tree, &event);
        self.settle();
    }

    fn after(&mut self, elapsed: Duration) {
        advance_time(elapsed);
        self.settle();
    }

    /// Lets the clock reach `moment`, which what the test did since must not have played past, running what came due on the way.
    fn at(&mut self, moment: Instant) {
        let left = moment
            .checked_duration_since(telar::clock_now())
            .expect("the clock has not passed the moment yet");
        self.after(left);
    }

    fn drawn(&self) -> Vec<String> {
        texts(&self.tree)
    }

    /// Every solid color a box of the stack is filled with.
    fn fills(&self) -> Vec<Color> {
        self.tree
            .commands()
            .iter()
            .filter_map(|command| match command {
                telar::DrawCommand::Rect { style, .. } => match style.fill {
                    Some(telar::Paint::Solid(color)) => Some(color),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }

    fn shows(&self, text: &str) -> bool {
        self.drawn().iter().any(|drawn| drawn == text)
    }

    fn buttons(&self, name: &str) -> Vec<telar::AccessNode> {
        self.nodes()
            .into_iter()
            .filter(|node| node.role == Role::Button && node.name == name)
            .collect()
    }

    fn button(&self, name: &str) -> (f64, f64) {
        let node = self.buttons(name).into_iter().next();
        center(node.unwrap_or_else(|| panic!("a `{name}` button")).rect)
    }

    fn press(&mut self, name: &str) {
        let (x, y) = self.button(name);
        for event in finger_tap(x, y) {
            self.send(event);
        }
    }

    fn button_id(&self, name: &str) -> telar::focus::FocusId {
        let node = self.buttons(name).into_iter().next();
        let node = node.unwrap_or_else(|| panic!("a `{name}` button"));
        node.id.expect("a button holds focus").id
    }

    /// How opaque the button a reader hears by `name` is drawn.
    fn opacity_of(&self, name: &str) -> Option<f32> {
        let node = telar::focus::node_of(self.button_id(name))?;
        telar::testing::drawn_opacity(&self.tree.commands(), node)
    }

    fn focused(&self) -> Option<String> {
        self.nodes()
            .into_iter()
            .find(|node| node.focused)
            .map(|node| node.name)
    }

    /// The middle of the notice a reader hears as `spoken`.
    fn notice(&self, spoken: &str) -> (f64, f64) {
        let node = self.nodes().into_iter().find(|node| node.name == spoken);
        center(
            node.unwrap_or_else(|| panic!("a reader hears `{spoken}`"))
                .rect,
        )
    }

    /// Delivers what background work answered, as a frame of the runner would.
    fn answered(&mut self) {
        drain_tasks();
        self.settle();
    }
}

#[test]
fn the_keyboard_on_the_stack_holds_every_clock() {
    let mut mounted = Mounted::new(ToastPlacement::BottomEnd, 3);
    mounted
        .queue
        .push(Toast::new("Read me").lasting(Duration::from_secs(1)));
    mounted
        .queue
        .push(Toast::new("And me").lasting(Duration::from_secs(1)));
    mounted.settle();
    telar::focus::request(mounted.button_id("Dismiss"));
    mounted.settle();

    mounted.after(Duration::from_secs(5));
    assert!(mounted.shows("Read me") && mounted.shows("And me"));

    telar::focus::clear();
    mounted.settle();
    mounted.after(Duration::from_secs(5));
    assert!(!mounted.shows("Read me") && !mounted.shows("And me"));
}

/// Whatever box the app's root is, the stack stands in the corner of the surface it is placed against, its padding off the surface's edges.
#[test]
fn a_notice_sits_at_the_surface_s_corner_whatever_box_the_app_s_root_is() {
    let mut mounted = Mounted::mount(ToastPlacement::BottomEnd, 3, |toaster| {
        Ok(box_item(Container::new(
            LayoutStyle::new().width(200.0).height(100.0),
            vec![toaster],
        )?))
    });
    mounted.queue.push(Toast::new("Saved").until_dismissed());
    mounted.settle();
    let stack = mounted
        .nodes()
        .into_iter()
        .find(|node| node.role == Role::Status)
        .expect("the stack is announced")
        .rect;
    let pad = crate::shared::gap_xl(ControlSize::Regular);
    assert_eq!(
        (stack.x + stack.width, stack.y + stack.height),
        (SURFACE.width - pad, SURFACE.height - pad),
        "{stack:?}"
    );
}

/// On a window with bars and a notch, the stack stands its padding inside what they leave, in whichever corner or edge it is placed against.
#[test]
fn a_stack_stands_inside_what_the_bars_leave_of_the_surface() {
    use crate::test_support::{KEPT, inside, safe_area};
    let safe = safe_area(SURFACE.width, SURFACE.height, KEPT);
    let pad = crate::shared::gap_xl(ControlSize::Regular);
    for placement in [
        ToastPlacement::TopStart,
        ToastPlacement::TopCenter,
        ToastPlacement::TopEnd,
        ToastPlacement::BottomStart,
        ToastPlacement::BottomCenter,
        ToastPlacement::BottomEnd,
    ] {
        let mut mounted = Mounted::new(placement, 3);
        telar::backend::set_safe_area_insets(KEPT);
        mounted.queue.push(Toast::new("Saved").until_dismissed());
        mounted.settle();
        let stack = mounted
            .nodes()
            .into_iter()
            .find(|node| node.role == Role::Status)
            .expect("the stack is announced")
            .rect;
        assert!(inside(stack, safe), "{placement:?}: {stack:?} in {safe:?}");
        let off_its_edge = match placement {
            ToastPlacement::TopStart | ToastPlacement::TopCenter | ToastPlacement::TopEnd => {
                stack.y - safe.y
            }
            _ => safe.y + safe.height - (stack.y + stack.height),
        };
        assert_eq!(off_its_edge, pad, "{placement:?}: {stack:?}");
    }
}

/// On a phone narrower than a notice's own width, each notice narrows to what the window leaves between its padding and the bars, rather than running off its edges.
#[test]
fn on_a_window_narrower_than_a_notice_the_notices_narrow_to_fit() {
    use crate::test_support::{KEPT, inside, safe_area};
    let narrow = Size::new(320.0, 640.0);
    let pad = crate::shared::gap_xl(ControlSize::Regular);
    assert!(
        ToastTokens::current().width(ControlSize::Regular) > narrow.width,
        "precondition: a notice is wider than the window"
    );
    let mut mounted = Mounted::new(ToastPlacement::BottomCenter, 3);
    set_surface_size(narrow);
    telar::backend::set_safe_area_insets(KEPT);
    mounted
        .queue
        .push(Toast::new("Every change to “Poster” is in the cloud.").until_dismissed());
    mounted.settle();
    let notice = mounted
        .nodes()
        .into_iter()
        .find(|node| node.role == Role::Status)
        .expect("the stack is announced")
        .rect;
    let room = safe_area(narrow.width, narrow.height, KEPT);
    assert!(inside(notice, room), "{notice:?} in {room:?}");
    assert_eq!(notice.width, room.width - 2.0 * pad, "{notice:?}");
}

#[test]
fn dismissing_the_notice_the_keyboard_is_on_lets_the_others_clocks_run() {
    let mut mounted = Mounted::new(ToastPlacement::BottomEnd, 3);
    let focused = mounted.queue.push(Toast::new("Going").until_dismissed());
    mounted
        .queue
        .push(Toast::new("Read me").lasting(Duration::from_secs(1)));
    mounted.settle();
    telar::focus::request(mounted.button_id("Dismiss"));
    mounted.settle();
    mounted.after(Duration::from_secs(5));
    assert!(mounted.shows("Read me"));

    telar::focus::pointer_took_over();
    mounted.queue.dismiss(focused);
    mounted.settle();
    mounted.after(Duration::from_secs(2));
    assert!(!mounted.shows("Read me"));
}

#[test]
fn the_pointer_resting_on_the_stack_holds_every_clock() {
    let mut mounted = Mounted::new(ToastPlacement::BottomEnd, 3);
    let posted = telar::clock_now();
    mounted
        .queue
        .push(Toast::new("Read me").lasting(Duration::from_secs(1)));
    mounted
        .queue
        .push(Toast::new("And me").lasting(Duration::from_secs(1)));
    mounted.settle();
    mounted.at(posted + Duration::from_millis(600));

    let over = mounted.button("Dismiss");
    let rested = telar::clock_now();
    mounted.send(moved(over.0, over.1));
    mounted.after(Duration::from_secs(5));
    assert!(mounted.shows("Read me") && mounted.shows("And me"));

    let left = telar::clock_now();
    mounted.send(moved(10.0, 10.0));
    let runs_out = left + (posted + Duration::from_secs(1) - rested);
    mounted.at(runs_out - STEP);
    assert!(
        mounted.shows("Read me") && mounted.shows("And me"),
        "the time the pointer rested there does not count"
    );
    mounted.at(runs_out);
    assert!(!mounted.shows("Read me") && !mounted.shows("And me"));
}

#[test]
fn a_finger_pressed_on_the_stack_holds_every_clock_until_it_presses_elsewhere() {
    let mut mounted = Mounted::new(ToastPlacement::BottomEnd, 3);
    mounted
        .queue
        .push(Toast::new("Read me").lasting(Duration::from_secs(1)));
    mounted
        .queue
        .push(Toast::new("And me").lasting(Duration::from_secs(1)));
    mounted.settle();

    let (x, y) = mounted.notice("Read me");
    for event in finger_tap(x, y) {
        mounted.send(event);
    }
    mounted.after(Duration::from_secs(5));
    assert!(mounted.shows("Read me") && mounted.shows("And me"));

    for event in finger_tap(10.0, 10.0) {
        mounted.send(event);
    }
    mounted.after(Duration::from_secs(1));
    assert!(!mounted.shows("Read me") && !mounted.shows("And me"));
}

#[test]
fn a_notice_arriving_under_a_resting_pointer_waits_too() {
    let mut mounted = Mounted::new(ToastPlacement::BottomEnd, 3);
    mounted.queue.push(Toast::new("First").until_dismissed());
    mounted.settle();
    let over = mounted.button("Dismiss");
    mounted.send(moved(over.0, over.1));

    mounted
        .queue
        .push(Toast::new("Second").lasting(Duration::from_secs(1)));
    mounted.settle();
    mounted.after(Duration::from_secs(5));
    assert!(mounted.shows("Second"));
}

#[test]
fn a_modal_layer_up_holds_every_clock() {
    let (mut mounted, layer) = Mounted::beside_a_modal_layer();
    let posted = telar::clock_now();
    mounted
        .queue
        .push(Toast::new("Read me").lasting(Duration::from_secs(1)));
    mounted.settle();
    mounted.at(posted + Duration::from_millis(600));

    let raised = telar::clock_now();
    layer.set(true);
    mounted.settle();
    mounted.after(Duration::from_secs(5));
    assert!(mounted.shows("Read me"));

    layer.set(false);
    mounted.settle();
    let lowered = telar::clock_now();
    let runs_out = lowered + (posted + Duration::from_secs(1) - raised);
    mounted.at(runs_out - STEP);
    assert!(
        mounted.shows("Read me"),
        "the time the layer was up does not count"
    );
    mounted.at(runs_out);
    assert!(!mounted.shows("Read me"));
}

#[test]
fn a_notice_arriving_behind_a_modal_layer_is_announced_and_its_buttons_are_out_of_reach() {
    let (mut mounted, layer) = Mounted::beside_a_modal_layer();
    layer.set(true);
    mounted.settle();
    mounted.queue.push(Toast::new("Saved").tone(Tone::Success));
    mounted.settle();

    assert_eq!(
        mounted.heard("Success: Saved").map(|(_, within)| within),
        Some(Some(Role::Status))
    );
    assert!(
        mounted.nodes().iter().all(|node| node.role != Role::Button),
        "the dialog holds the keyboard"
    );

    layer.set(false);
    mounted.settle();
    assert_eq!(mounted.buttons("Dismiss").len(), 1);
}

#[test]
fn an_update_keeps_the_notice_s_place_in_the_stack() {
    let mut mounted = Mounted::new(ToastPlacement::BottomEnd, 3);
    mounted.queue.push(Toast::new("One").until_dismissed());
    let middle = mounted.queue.push(Toast::new("Two").until_dismissed());
    mounted.queue.push(Toast::new("Three").until_dismissed());
    mounted.settle();

    mounted
        .queue
        .update(middle, Toast::new("Two, again").until_dismissed());
    mounted.settle();
    let order: Vec<String> = mounted
        .drawn()
        .into_iter()
        .filter(|text| ["One", "Two", "Two, again", "Three"].contains(&text.as_str()))
        .collect();
    assert_eq!(order, ["One", "Two, again", "Three"]);
}

#[test]
fn an_update_to_an_error_interrupts_as_a_new_error_would() {
    let mut mounted = Mounted::new(ToastPlacement::BottomEnd, 3);
    let id = mounted.queue.push(Toast::new("Exporting").loading());
    mounted.settle();
    assert_eq!(
        mounted.heard("Exporting").map(|(_, within)| within),
        Some(Some(Role::Status))
    );

    mounted
        .queue
        .update(id, Toast::new("The disk is full.").tone(Tone::Danger));
    mounted.settle();
    assert_eq!(
        mounted
            .heard("Error: The disk is full.")
            .map(|(role, _)| role),
        Some(Role::Alert)
    );
    assert!(!mounted.shows("Exporting"));
}

#[test]
fn an_update_starts_the_clock_afresh_by_its_new_end() {
    let mut mounted = Mounted::new(ToastPlacement::BottomEnd, 3);
    let posted = telar::clock_now();
    let id = mounted
        .queue
        .push(Toast::new("Brief").lasting(Duration::from_secs(1)));
    mounted.settle();
    mounted.at(posted + Duration::from_millis(800));

    let updated = telar::clock_now();
    mounted
        .queue
        .update(id, Toast::new("Longer").lasting(Duration::from_secs(1)));
    mounted.settle();
    mounted.at(updated + Duration::from_secs(1) - STEP);
    assert!(mounted.shows("Longer"), "the first clock no longer counts");
    mounted.at(updated + Duration::from_secs(1));
    assert!(!mounted.shows("Longer"));
}

#[test]
fn updating_a_notice_already_gone_does_nothing() {
    let mut mounted = Mounted::new(ToastPlacement::BottomEnd, 3);
    let gone = mounted.queue.push(Toast::new("Gone").until_dismissed());
    mounted.queue.dismiss(gone);
    assert!(!mounted.queue.update(gone, "Back again"));
    mounted.settle();
    assert!(mounted.queue.is_empty());
    assert!(!mounted.shows("Back again"));
}

#[test]
fn the_newest_notice_shows_at_once_and_the_oldest_steps_out_of_view() {
    let mut mounted = Mounted::new(ToastPlacement::BottomEnd, 2);
    mounted.queue.push(Toast::new("One").until_dismissed());
    mounted.queue.push(Toast::new("Two").until_dismissed());
    mounted.queue.push(Toast::new("Three").until_dismissed());
    mounted.settle();
    assert!(mounted.shows("Two") && mounted.shows("Three"));
    assert!(!mounted.shows("One"));
    assert_eq!(mounted.heard("One"), None, "out of view, out of hearing");
    assert_eq!(
        mounted.queue.len(),
        3,
        "stepping out of view dismisses nothing"
    );
}

#[test]
fn a_notice_out_of_view_comes_back_in_its_place_once_another_goes() {
    let mut mounted = Mounted::new(ToastPlacement::BottomEnd, 2);
    mounted.queue.push(Toast::new("One").until_dismissed());
    mounted.queue.push(Toast::new("Two").until_dismissed());
    let newest = mounted.queue.push(Toast::new("Three").until_dismissed());
    mounted.settle();

    mounted.queue.dismiss(newest);
    mounted.settle();
    let order: Vec<String> = mounted
        .drawn()
        .into_iter()
        .filter(|text| ["One", "Two", "Three"].contains(&text.as_str()))
        .collect();
    assert_eq!(order, ["One", "Two"]);
}

#[test]
fn a_notice_out_of_view_keeps_the_time_it_had_left() {
    let mut mounted = Mounted::new(ToastPlacement::BottomEnd, 2);
    let posted = telar::clock_now();
    mounted
        .queue
        .push(Toast::new("Brief").lasting(Duration::from_secs(1)));
    mounted.settle();
    mounted.at(posted + Duration::from_millis(600));
    let hidden = telar::clock_now();
    mounted.queue.push(Toast::new("Two").until_dismissed());
    let newest = mounted.queue.push(Toast::new("Three").until_dismissed());
    mounted.settle();
    mounted.after(Duration::from_secs(5));
    assert_eq!(mounted.queue.len(), 3, "its time does not run out of view");

    let back = telar::clock_now();
    mounted.queue.dismiss(newest);
    mounted.settle();
    let runs_out = back + (posted + Duration::from_secs(1) - hidden);
    mounted.at(runs_out - STEP);
    assert!(mounted.shows("Brief"));
    mounted.at(runs_out);
    assert!(!mounted.shows("Brief"));
}

#[test]
fn the_newest_notice_is_the_one_nearest_the_edge() {
    let order = |placement| {
        let mut mounted = Mounted::new(placement, 3);
        mounted.queue.push(Toast::new("Older").until_dismissed());
        mounted.queue.push(Toast::new("Newer").until_dismissed());
        mounted.settle();
        mounted
            .drawn()
            .into_iter()
            .filter(|text| text == "Older" || text == "Newer")
            .collect::<Vec<_>>()
    };
    assert_eq!(order(ToastPlacement::BottomEnd), ["Older", "Newer"]);
    assert_eq!(order(ToastPlacement::TopCenter), ["Newer", "Older"]);
}

#[test]
fn show_toast_posts_to_the_one_shared_queue() {
    crate::test_support::fresh_layout_runtime();
    let shared = toasts();
    shared.clear();
    let id = show_toast("Hello");
    assert_eq!(toasts().len(), 1);
    toasts().dismiss(id);
    assert!(shared.is_empty());
}

#[test]
fn work_posted_with_its_notice_ends_it_as_a_success_or_an_error() {
    let mut mounted = Mounted::new(ToastPlacement::BottomEnd, 3);
    let (finish, finished) = answer::<Result<u32, String>>();
    let (fail, failed) = answer::<Result<u32, String>>();
    let done = |count: u32| format!("{count} images uploaded");
    let broke = |error: String| Toast::new(error).titled("Export failed");
    mounted.queue.push_task(
        "Uploading 3 images…",
        async move { finished.await.unwrap() },
        done,
        broke,
    );
    mounted.queue.push_task(
        "Exporting “Poster”…",
        async move { failed.await.unwrap() },
        done,
        broke,
    );
    mounted.settle();
    assert!(mounted.shows("Uploading 3 images…") && mounted.shows("Exporting “Poster”…"));
    mounted.after(Toast::DEFAULT_DURATION * 10);
    assert!(
        mounted.shows("Uploading 3 images…"),
        "a loading notice keeps no clock"
    );

    finish.send(Ok(3));
    mounted.answered();
    assert!(mounted.shows("3 images uploaded"));
    assert_eq!(
        mounted
            .heard("Success: 3 images uploaded")
            .map(|(_, within)| within),
        Some(Some(Role::Status))
    );
    fail.send(Err("The disk is full.".to_string()));
    mounted.answered();
    assert!(mounted.shows("The disk is full."));
    assert_eq!(
        mounted
            .heard("Error: Export failed. The disk is full.")
            .map(|(role, _)| role),
        Some(Role::Alert)
    );
}

#[test]
fn work_posted_with_its_notice_ends_it_after_the_page_that_started_it_is_gone() {
    let mut mounted = Mounted::new(ToastPlacement::BottomEnd, 3);
    let (finish, finished) = answer::<Result<u32, String>>();
    let page = owner_scope();
    let left = page.id();
    mounted.queue.push_task(
        "Uploading 3 images…",
        async move { finished.await.unwrap() },
        |count: u32| format!("{count} images uploaded"),
        |error: String| error,
    );
    drop(page);
    dispose_owner(left);

    finish.send(Ok(3));
    mounted.answered();
    assert!(mounted.shows("3 images uploaded"));
}

/// A toast whose "Undo" says it is busy in a signal of its own, does what it does on another thread, writes `restored` with what comes of it and puts the notice away.
fn undoing(restored: RwSignal<u32>) -> Toast {
    Toast::new("Layer deleted").with_action(Template::one(move |dismiss: Handler| {
        let busy = signal(false);
        button(
            ButtonProps::props()
                .label("Undo")
                .loading(busy)
                .on_press(move |_| {
                    busy.set(true);
                    telar::spawn_task(
                        || 1u32,
                        move |layers| {
                            busy.set(false);
                            restored.update(|restored| *restored += layers);
                        },
                    );
                    dismiss.run();
                })
                .build(),
        )
    }))
}

/// Presses "Undo" and lets its card go, with the work it started still to arrive.
fn undone_with_its_card_gone(mounted: &mut Mounted) {
    mounted.settle();
    mounted.press("Undo");
    assert!(mounted.queue.is_empty());
    mounted.after(Toast::DEFAULT_DURATION);
    assert!(mounted.buttons("Undo").is_empty(), "the card is gone");
    assert_eq!(telar::running_tasks().len(), 1);
}

fn until_nothing_runs(mounted: &mut Mounted) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !telar::running_tasks().is_empty() {
        assert!(Instant::now() < deadline, "the work never ended");
        std::thread::sleep(Duration::from_millis(1));
        drain_tasks();
    }
    mounted.settle();
}

#[test]
fn work_a_notice_s_action_starts_arrives_and_writes_the_action_s_own_state_though_its_card_is_gone()
{
    let mut mounted = Mounted::new(ToastPlacement::BottomEnd, 3);
    let restored = signal(0u32);
    mounted.settle();
    let before = live_node_count();
    for undone in 1..=3 {
        mounted.queue.push(undoing(restored));
        undone_with_its_card_gone(&mut mounted);
        until_nothing_runs(&mut mounted);
        assert_eq!(restored.get(), undone);
    }
    assert_eq!(
        live_node_count(),
        before,
        "what the action built is let go of"
    );
}

/// The first of an action's two tasks to arrive cancels the other and starts a third, which is the only one to say what came of it.
#[test]
fn work_started_by_what_an_action_s_work_arrives_with_arrives_too() {
    let mut mounted = Mounted::new(ToastPlacement::BottomEnd, 3);
    let restored = signal(0u32);
    let retry = Template::one(move |dismiss: Handler| {
        let tried = signal(0u32);
        button(
            ButtonProps::props()
                .label("Undo")
                .on_press(move |_| {
                    let (never, waits) = mpsc::channel::<()>();
                    let slow = telar::spawn_task(move || waits.recv().is_ok(), |_| {}).id();
                    telar::spawn_task(
                        || (),
                        move |()| {
                            telar::cancel_task(slow);
                            drop(never);
                            tried.set(1);
                            telar::spawn_task(|| 1u32, move |by| restored.set(tried.get() + by));
                        },
                    );
                    dismiss.run();
                })
                .build(),
        )
    });
    mounted
        .queue
        .push(Toast::new("Layer deleted").with_action(retry));
    mounted.settle();
    mounted.press("Undo");
    mounted.after(Toast::DEFAULT_DURATION);
    assert!(mounted.buttons("Undo").is_empty(), "the card is gone");
    until_nothing_runs(&mut mounted);
    assert_eq!(restored.get(), 2);
}

/// A dialog's "Delete" offers the notice as it closes, so whoever wrote the action is gone before it is even shown.
#[test]
fn a_notice_offered_by_what_closed_with_it_does_its_action_all_the_same() {
    let mut mounted = Mounted::new(ToastPlacement::BottomEnd, 3);
    let restored = signal(0u32);
    let dialog = owner_scope();
    let closed = dialog.id();
    mounted.queue.push(undoing(restored));
    drop(dialog);
    dispose_owner(closed);
    undone_with_its_card_gone(&mut mounted);
    until_nothing_runs(&mut mounted);
    assert_eq!(restored.get(), 1);
}

/// What the action runs is a handler of the page that posted the notice, which leaves while the notice is still up.
#[test]
fn an_action_that_keeps_a_handler_of_the_page_runs_it_after_the_page_is_gone() {
    let mut mounted = Mounted::new(ToastPlacement::BottomEnd, 3);
    let restored = signal(0u32);
    let page = owner_scope();
    let left = page.id();
    let undo = Handler::from(move || restored.set(1)).keep();
    mounted
        .queue
        .push(
            Toast::new("Layer deleted").with_action(Template::one(move |dismiss: Handler| {
                let undo = undo.clone();
                let props = ButtonProps::props().label("Undo").on_press(move |_| {
                    undo.run();
                    dismiss.run();
                });
                button(props.build())
            })),
        );
    drop(page);
    mounted.settle();
    dispose_owner(left);
    mounted.settle();

    mounted.press("Undo");

    assert_eq!(restored.get(), 1);
    assert!(mounted.queue.is_empty());
}

#[test]
fn a_toaster_that_goes_takes_along_the_work_of_the_actions_it_showed() {
    let mut mounted = Mounted::new(ToastPlacement::BottomEnd, 3);
    let restored = signal(0u32);
    mounted.queue.push(undoing(restored));
    undone_with_its_card_gone(&mut mounted);
    drop(mounted);
    assert!(telar::running_tasks().is_empty());
}

/// A toaster on a surface whose pointer can hover or not, showing one notice that waits to be dismissed.
fn one_notice_on(hover: PointerHover) -> Mounted {
    telar::backend::set_pointer_hover(hover);
    let mut mounted = Mounted::new(ToastPlacement::BottomEnd, 3);
    mounted.queue.push(Toast::new("Saved").until_dismissed());
    mounted.settle();
    mounted
}

#[test]
fn the_dismiss_button_is_hidden_at_rest_yet_heard_and_reached_by_tab() {
    let mut mounted = one_notice_on(PointerHover::Available);
    assert_eq!(mounted.opacity_of("Dismiss"), Some(0.0));
    assert_eq!(mounted.buttons("Dismiss").len(), 1, "a reader hears it");

    telar::focus::focus_next();
    mounted.settle();
    assert_eq!(
        mounted.focused().as_deref(),
        Some("Dismiss"),
        "Tab reaches it"
    );
    assert_eq!(
        mounted.opacity_of("Dismiss"),
        Some(1.0),
        "and draws it as the keyboard arrives"
    );
}

#[test]
fn the_dismiss_button_is_drawn_while_the_pointer_is_over_the_notice() {
    let mut mounted = one_notice_on(PointerHover::Available);
    let (x, y) = mounted.notice("Saved");

    mounted.send(moved(x, y));
    assert_eq!(mounted.opacity_of("Dismiss"), Some(1.0));
    mounted.send(moved(10.0, 10.0));
    assert_eq!(mounted.opacity_of("Dismiss"), Some(0.0));
}

#[test]
fn the_dismiss_button_is_drawn_once_a_finger_presses_the_notice_until_the_mouse_moves() {
    let mut mounted = one_notice_on(PointerHover::Available);
    let (x, y) = mounted.notice("Saved");

    for event in finger_tap(x, y) {
        mounted.send(event);
    }
    assert_eq!(mounted.opacity_of("Dismiss"), Some(1.0));
    mounted.send(moved(10.0, 10.0));
    assert_eq!(mounted.opacity_of("Dismiss"), Some(0.0));
}

#[test]
fn the_dismiss_button_is_always_drawn_where_the_pointer_cannot_hover() {
    let mounted = one_notice_on(PointerHover::Unavailable);
    assert_eq!(mounted.opacity_of("Dismiss"), Some(1.0));
}

/// A toaster showing one notice, built after the caller installed its theme.
fn one_notice(props: ToasterProps, queue: Toasts) -> telar::testing::Scoped<ComponentList> {
    crate::test_support::fresh_layout_runtime();
    set_surface_size(SURFACE);
    let mut tree = telar::testing::scoped(|| ComponentList::new(toaster(props).unwrap()));
    queue.push(Toast::new("Saved").until_dismissed());
    telar::testing::settle_motion();
    for _ in 0..2 {
        relayout_if_dirty();
        let _ = tree.commands();
    }
    route(&mut tree, &moved(0.0, 0.0));
    tree
}

/// The notice's card: the last box drawn over the whole of the stack a reader is told about.
fn card(tree: &ComponentList) -> RectStyle {
    let nodes = telar::inspect::snapshot(&tree.commands());
    let stack = nodes
        .iter()
        .find(|node| node.role == Role::Status)
        .expect("the stack is announced");
    crate::test_support::painted_at(tree, stack.rect)
}

#[test]
fn a_notice_is_rounded_by_the_surface_role_until_the_tokens_name_a_radius() {
    let queue = Toasts::new();
    crate::test_support::assert_panel_corner_follows_its_role(
        crate::test_support::PanelRole::Surface,
        || one_notice(ToasterProps::props().toasts(queue).build(), queue),
        |tree| card(tree).radius,
        BorderRadius::all,
        |radius| crate::NoticeTokens {
            radius: Some(radius),
            ..crate::NoticeTokens::default()
        },
    );
}

#[test]
fn a_style_amendment_restyles_every_notice() {
    let ink = Color::rgb(0.2, 0.6, 0.3);
    let queue = Toasts::new();
    let tree = one_notice(
        ToasterProps::props()
            .toasts(queue)
            .style(move |paint: RectStyle, _: telar::Rect| paint.with_fill(ink))
            .build(),
        queue,
    );
    let paint = card(&tree);
    assert_eq!(paint.fill, Some(ink.into()));
    assert!(paint.border.is_some(), "the notice's own frame is kept");
}

#[test]
fn the_width_tokens_scale_with_the_text_of_the_size() {
    let tokens = ToastTokens {
        width: Some(300.0),
        ..ToastTokens::default()
    };
    for size in [ControlSize::Small, ControlSize::Regular, ControlSize::Large] {
        assert_eq!(
            tokens.width(size),
            (300.0 * size.text_scale()).round(),
            "{size:?}"
        );
    }
}

#[test]
fn a_notice_whose_tone_names_no_intent_is_heard_with_no_word_when_the_reader_is_next_quiet() {
    let mut mounted = Mounted::new(ToastPlacement::BottomEnd, 3);
    mounted
        .queue
        .push(Toast::new("Moved to Archive").tone(Tone::Neutral));
    mounted
        .queue
        .push(Toast::new("Shared with the team").tone(Color::rgba(0.5, 0.2, 0.8, 1.0)));
    mounted.settle();

    for said in ["Moved to Archive", "Shared with the team"] {
        assert_eq!(
            mounted.heard(said).map(|(_, within)| within),
            Some(Some(Role::Status)),
            "\"{said}\" is heard in the stack's status, as it stands"
        );
    }
}

#[test]
fn a_new_notice_names_no_intent_and_is_heard_with_no_word() {
    let mut mounted = Mounted::new(ToastPlacement::BottomEnd, 3);
    mounted.queue.push(Toast::new("Moved to Archive"));
    mounted.settle();

    assert_eq!(
        mounted.heard("Moved to Archive").map(|(_, within)| within),
        Some(Some(Role::Status))
    );
}

#[test]
fn a_notice_in_the_accent_or_a_color_of_its_own_is_marked_by_a_stripe_of_it() {
    let brand = Color::rgba(0.5, 0.2, 0.8, 1.0);
    let accent = crate::shared::accent();
    let mut mounted = Mounted::new(ToastPlacement::BottomEnd, 3);
    let plain = mounted
        .queue
        .push(Toast::new("Moved to Archive").until_dismissed());
    mounted.settle();
    assert!(
        !mounted.fills().contains(&accent),
        "a neutral notice draws nothing in the accent"
    );
    mounted.queue.dismiss(plain);

    mounted.queue.push(
        Toast::new("Shared with the team")
            .tone(brand)
            .until_dismissed(),
    );
    mounted.queue.push(
        Toast::new("Ada joined")
            .tone(Tone::Accent)
            .until_dismissed(),
    );
    mounted.settle();
    let fills = mounted.fills();
    assert!(fills.contains(&brand), "the caller's color");
    assert!(fills.contains(&accent), "the accent");
}

/// Presses at the middle of the notice heard as `spoken`, moves by `across` and `down` px and lets go after resting there.
fn stroke(mounted: &mut Mounted, spoken: &str, across: f64, down: f64) {
    let (x, y) = mounted.notice(spoken);
    let [pressed, _] = finger_tap(x, y);
    let [_, released] = finger_tap(x + across, y + down);
    mounted.send(pressed);
    for step in 1..=4 {
        advance_time(Duration::from_millis(200));
        let share = f64::from(step) / 4.0;
        mounted.send(finger_moved(x + across * share, y + down * share));
    }
    advance_time(Duration::from_millis(200));
    mounted.send(released);
}

fn finger_moved(x: f64, y: f64) -> Event {
    Event::PointerMoved {
        x,
        y,
        source: telar::PointerSource::Touch { id: 0 },
    }
}

type Heard = std::rc::Rc<std::cell::RefCell<Vec<ToastClosed>>>;

/// A notice saying `message` that stays until dismissed, and what it hears took it down.
fn listening(message: &str) -> (Toast, Heard) {
    let heard = Heard::default();
    let into = std::rc::Rc::clone(&heard);
    let toast = Toast::new(message)
        .until_dismissed()
        .on_close(move |cause| into.borrow_mut().push(cause));
    (toast, heard)
}

#[test]
fn a_notice_swiped_to_either_side_goes_and_one_moved_a_little_or_down_stays() {
    for across in [250.0, -250.0] {
        let mut mounted = Mounted::new(ToastPlacement::BottomEnd, 3);
        let (toast, heard) = listening("Swiped");
        mounted.queue.push(toast);
        mounted.settle();
        stroke(&mut mounted, "Swiped", 20.0, 0.0);
        stroke(&mut mounted, "Swiped", 0.0, -250.0);
        assert!(mounted.shows("Swiped"));
        assert!(heard.borrow().is_empty());
        stroke(&mut mounted, "Swiped", across, 0.0);
        assert!(!mounted.shows("Swiped"), "{across}");
        assert_eq!(*heard.borrow(), [ToastClosed::Swiped]);
    }
}

#[test]
fn a_notice_hears_once_what_took_it_down() {
    let mut mounted = Mounted::new(ToastPlacement::BottomEnd, 5);
    let (pressed, by_press) = listening("Pressed");
    mounted.queue.push(pressed);
    mounted.settle();
    mounted.press("Dismiss");
    assert_eq!(*by_press.borrow(), [ToastClosed::Dismissed]);

    let (timed, by_time) = listening("Timed");
    mounted.queue.push(timed.lasting(Duration::from_secs(1)));
    mounted.send(moved(1.0, 1.0));
    mounted.after(Duration::from_secs(2));
    assert_eq!(*by_time.borrow(), [ToastClosed::TimedOut]);

    let (acted, by_action) = listening("Acted");
    mounted
        .queue
        .push(acted.with_action(Template::one(|dismiss: Handler| {
            button(
                ButtonProps::props()
                    .label("Undo")
                    .on_press(move |_| dismiss.run())
                    .build(),
            )
        })));
    mounted.settle();
    mounted.press("Undo");
    assert_eq!(*by_action.borrow(), [ToastClosed::Acted]);

    let (dismissed, by_app) = listening("Dismissed");
    let (cleared, by_clearing) = listening("Cleared");
    let id = mounted.queue.push(dismissed);
    mounted.queue.push(cleared);
    mounted.queue.dismiss(id);
    mounted.queue.dismiss(id);
    mounted.queue.clear();
    assert_eq!(*by_app.borrow(), [ToastClosed::Withdrawn]);
    assert_eq!(*by_clearing.borrow(), [ToastClosed::Withdrawn]);
}

#[test]
fn an_update_takes_no_notice_down() {
    let mounted = Mounted::new(ToastPlacement::BottomEnd, 3);
    let (first, by_first) = listening("Uploading");
    let (second, by_second) = listening("Uploaded");
    let id = mounted.queue.push(first);
    mounted.queue.update(id, second);
    mounted.queue.dismiss(id);
    assert!(by_first.borrow().is_empty());
    assert_eq!(*by_second.borrow(), [ToastClosed::Withdrawn]);
}

/// A toaster beside a button of the page that holds the keyboard.
fn beside_a_focused_button() -> Mounted {
    let mut mounted = Mounted::mount(ToastPlacement::BottomEnd, 3, |toaster| {
        let page = button(ButtonProps::props().label("Page").build())?;
        Ok(box_item(Container::column(vec![page, toaster])?))
    });
    telar::focus::request(mounted.button_id("Page"));
    mounted.settle();
    mounted
}

/// What the notice whose dismiss button holds the keyboard says.
fn notice_with_keyboard(mounted: &Mounted) -> Option<String> {
    let nodes = mounted.nodes();
    let focused = nodes
        .iter()
        .find(|node| node.focused && node.name == "Dismiss")?;
    let height = |node: &telar::AccessNode| center(node.rect).1;
    let apart = |node: &telar::AccessNode| (height(node) - height(focused)).abs();
    nodes
        .iter()
        .filter(|node| ["One", "Two", "Three"].contains(&node.name.as_str()))
        .min_by(|a, b| apart(a).total_cmp(&apart(b)))
        .map(|node| node.name.clone())
}

#[test]
fn the_keyboard_reaches_the_newest_notice_and_goes_on_through_the_stack_and_back_to_the_page() {
    let mut mounted = beside_a_focused_button();
    for message in ["One", "Two", "Three"] {
        mounted.queue.push(Toast::new(message).until_dismissed());
    }
    mounted.settle();
    let f8 = || telar::testing::named(telar::NamedKey::F8);
    let enter = || telar::testing::named(telar::NamedKey::Enter);
    mounted.send(f8());
    assert_eq!(notice_with_keyboard(&mounted).as_deref(), Some("Three"));
    mounted.send(f8());
    assert_eq!(mounted.focused().as_deref(), Some("Page"));
    mounted.send(f8());
    mounted.send(enter());
    assert!(!mounted.shows("Three"));
    assert_eq!(notice_with_keyboard(&mounted).as_deref(), Some("Two"));
    mounted.send(enter());
    assert_eq!(notice_with_keyboard(&mounted).as_deref(), Some("One"));
    mounted.send(enter());
    assert_eq!(mounted.focused().as_deref(), Some("Page"));
    mounted.send(f8());
    assert_eq!(
        mounted.focused().as_deref(),
        Some("Page"),
        "none is left to go to"
    );
}

#[test]
fn a_notice_dismissed_with_a_press_gives_the_keyboard_back_rather_than_to_the_next() {
    let mut mounted = beside_a_focused_button();
    mounted.queue.push(Toast::new("One").until_dismissed());
    mounted.queue.push(Toast::new("Two").until_dismissed());
    mounted.settle();
    mounted.press("Dismiss");
    assert_eq!(mounted.buttons("Dismiss").len(), 1);
    assert_eq!(mounted.focused().as_deref(), Some("Page"));
}

#[test]
fn an_application_nobody_can_see_holds_every_clock() {
    let mut mounted = Mounted::new(ToastPlacement::BottomEnd, 3);
    mounted
        .queue
        .push(Toast::new("Read me").lasting(Duration::from_secs(1)));
    mounted.settle();
    telar::backend::set_app_attention(telar::AppAttention::Hidden);
    mounted.after(Duration::from_secs(5));
    assert!(mounted.shows("Read me"));
    telar::backend::set_app_attention(telar::AppAttention::Visible);
    mounted.after(Duration::from_secs(2));
    assert!(!mounted.shows("Read me"));
    telar::backend::set_app_attention(telar::AppAttention::Focused);
}

#[test]
fn a_theme_keeps_the_dismiss_button_of_every_notice_in_view() {
    telar::set_theme(crate::test_support::TokensTheme {
        role: 0.0,
        tokens: Some(ToastTokens {
            close_always_shown: Some(true),
            ..ToastTokens::default()
        }),
    });
    let mounted = one_notice_on(PointerHover::Available);
    assert_eq!(mounted.opacity_of("Dismiss"), Some(1.0));
}
