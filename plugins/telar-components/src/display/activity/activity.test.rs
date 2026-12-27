use telar::focus::Role;
use telar::testing::{center, press, release, route};
use telar::{
    AccessNode, ComponentList, DrawCommand, LayoutItem, LoadingMotion, Paint, Reactive, RwSignal,
    ThemeTokens, relayout_if_dirty, signal,
};

use crate::{
    ActivityItemProps, ActivityProps, CollapsibleProps, MenuProps, WorkStatus, activity,
    activity_item, collapsible, menu,
};

/// The built-in theme, its loading placeholders and shimmering words moving as `motion` says.
#[derive(Clone, Copy)]
struct Moving(LoadingMotion);

impl ThemeTokens for Moving {
    fn loading_motion(&self) -> LoadingMotion {
        self.0
    }
}

struct Mounted {
    tree: telar::testing::Scoped<ComponentList>,
}

impl Mounted {
    fn new(build: impl FnOnce() -> Result<Box<dyn LayoutItem>, telar::LayoutError>) -> Self {
        crate::test_support::fresh_layout_runtime();
        telar::set_locale(telar::locale_tag!("en"));
        telar::focus::clear();
        let tree = telar::testing::scoped(|| {
            let item = build().unwrap();
            telar::testing::lay_out(item.layout_node(), 480.0, 400.0);
            ComponentList::new(item)
        });
        let mounted = Self { tree };
        mounted.settle();
        mounted
    }

    fn settle(&self) {
        for _ in 0..3 {
            relayout_if_dirty();
            let _ = self.tree.commands();
        }
    }

    fn nodes(&self) -> Vec<AccessNode> {
        telar::inspect::snapshot(&self.tree.commands())
    }

    /// What a reader is told, in reading order: each node's role and name.
    fn read(&self) -> Vec<(Role, String)> {
        self.nodes()
            .into_iter()
            .map(|node| (node.role, node.name))
            .collect()
    }

    fn live_regions(&self) -> Vec<(Role, String)> {
        self.read()
            .into_iter()
            .filter(|(role, _)| role.live().is_some())
            .collect()
    }

    fn heard(&self, name: &str) -> AccessNode {
        self.nodes()
            .into_iter()
            .find(|node| node.name == name)
            .unwrap_or_else(|| panic!("nothing heard as {name:?}: {:?}", self.read()))
    }

    fn click(&mut self, name: &str) {
        let (x, y) = center(self.heard(name).rect);
        route(&mut self.tree, &press(x, y));
        route(&mut self.tree, &release(x, y));
        self.settle();
    }

    /// The paint each text is drawn in, in the order drawn.
    fn inks(&self) -> Vec<Paint> {
        self.tree
            .commands()
            .iter()
            .filter_map(|command| match command {
                DrawCommand::Text { style, .. } => Some(style.color),
                _ => None,
            })
            .collect()
    }
}

fn labeled(label: &'static str) -> ActivityItemProps {
    ActivityItemProps::props().label(label).build()
}

fn item(
    label: &'static str,
    status: WorkStatus,
) -> Result<Box<dyn LayoutItem>, telar::LayoutError> {
    activity_item(
        ActivityItemProps::props()
            .label(label)
            .status(status)
            .build(),
    )
}

#[test]
fn an_item_on_its_own_is_words_named_by_its_label_and_described_by_its_detail() {
    let mounted = Mounted::new(|| {
        activity_item(
            ActivityItemProps::props()
                .label("Read “Poster.fig”")
                .detail("+12 −3")
                .build(),
        )
    });
    assert_eq!(
        mounted.read(),
        vec![(Role::Label, "Read “Poster.fig”".to_string())]
    );
    assert_eq!(
        mounted.heard("Read “Poster.fig”").description.as_deref(),
        Some("+12 −3")
    );
    telar::focus::focus_next();
    mounted.settle();
    assert!(mounted.nodes().iter().all(|node| !node.focused));
}

#[test]
fn a_detail_known_only_once_the_work_is_done_is_drawn_and_heard_from_then_on() {
    let took = signal(None::<String>);
    let mounted = Mounted::new(|| {
        activity_item(
            ActivityItemProps::props()
                .label("Ran the export")
                .detail(took)
                .build(),
        )
    });
    assert_eq!(mounted.heard("Ran the export").description, None);
    let inks = mounted.inks().len();
    took.set(Some("2.1 s".to_string()));
    mounted.settle();
    let heard = mounted.heard("Ran the export").description;
    assert_eq!(heard.as_deref(), Some("2.1 s"));
    assert_eq!(mounted.inks().len(), inks + 1);
}

#[test]
fn an_item_drawn_as_an_icon_is_a_picture_named_by_its_label() {
    let mounted = Mounted::new(|| {
        activity_item(
            ActivityItemProps::props()
                .label("Synced")
                .icon(crate::Mark::Check)
                .build(),
        )
    });
    assert_eq!(mounted.read(), vec![(Role::Drawing, "Synced".to_string())]);
}

#[test]
fn a_done_a_pending_and_a_failed_item_are_no_live_region() {
    for status in [WorkStatus::Done, WorkStatus::Pending, WorkStatus::Failed] {
        let mounted = Mounted::new(|| item("Export “Poster”", status));
        assert!(mounted.live_regions().is_empty(), "{status:?}");
    }
}

#[test]
fn a_running_item_is_a_status_heard_once_by_its_label() {
    let mounted = Mounted::new(|| item("Running tests…", WorkStatus::Running));
    assert_eq!(
        mounted.read(),
        vec![(Role::Status, "Running tests…".to_string())]
    );
}

#[test]
fn an_item_that_starts_running_becomes_a_status_and_says_its_last_words_once_done() {
    let status = signal(WorkStatus::Pending);
    let label = signal("Run tests".to_string());
    let mounted = Mounted::new(move || {
        activity_item(
            ActivityItemProps::props()
                .label(Reactive::of(move || label.get()))
                .status(Reactive::of(move || status.get()))
                .build(),
        )
    });
    assert!(mounted.live_regions().is_empty());
    status.set(WorkStatus::Running);
    label.set("Running tests…".to_string());
    mounted.settle();
    assert_eq!(
        mounted.live_regions(),
        vec![(Role::Status, "Running tests…".to_string())]
    );
    status.set(WorkStatus::Done);
    label.set("Ran 42 tests".to_string());
    mounted.settle();
    assert_eq!(
        mounted.read(),
        vec![(Role::Status, "Ran 42 tests".to_string())]
    );
}

#[test]
fn a_running_button_is_heard_once_inside_a_status_that_says_nothing_of_its_own() {
    let mounted = Mounted::new(|| {
        activity_item(
            ActivityItemProps::props()
                .label("Thinking…")
                .status(WorkStatus::Running)
                .on_press(|_| {})
                .build(),
        )
    });
    assert_eq!(
        mounted.read(),
        vec![
            (Role::Status, String::new()),
            (Role::Button, "Thinking…".to_string()),
        ]
    );
}

#[test]
fn a_button_that_starts_running_keeps_the_keyboard_and_its_new_words_are_said_inside_the_status() {
    let status = signal(WorkStatus::Pending);
    let label = signal("Run tests".to_string());
    let mut mounted = Mounted::new(move || {
        activity_item(
            ActivityItemProps::props()
                .label(Reactive::of(move || label.get()))
                .status(Reactive::of(move || status.get()))
                .on_press(move |_| status.set(WorkStatus::Running))
                .build(),
        )
    });
    mounted.click("Run tests");
    label.set("Running tests…".to_string());
    mounted.settle();
    assert!(mounted.heard("Running tests…").focused);
    status.set(WorkStatus::Done);
    label.set("Ran 42 tests".to_string());
    mounted.settle();
    let held = mounted.heard("Ran 42 tests");
    assert!(held.focused);
    let region = mounted
        .nodes()
        .iter()
        .position(|node| node.role == Role::Status);
    assert_eq!(held.parent, region, "the words change inside the status");
    assert_eq!(
        mounted.read(),
        vec![
            (Role::Status, String::new()),
            (Role::Button, "Ran 42 tests".to_string()),
        ]
    );
}

#[test]
fn a_button_that_can_never_run_stands_in_no_status() {
    let mounted = Mounted::new(|| {
        activity_item(
            ActivityItemProps::props()
                .label("Restore to here")
                .on_press(|_| {})
                .build(),
        )
    });
    assert_eq!(
        mounted.read(),
        vec![(Role::Button, "Restore to here".to_string())]
    );
}

#[test]
fn an_item_that_goes_outside_the_application_is_named_an_external_link() {
    let mounted = Mounted::new(|| {
        activity_item(
            ActivityItemProps::props()
                .label("Brand guidelines")
                .to(telar::external("https://example.com/brand"))
                .build(),
        )
    });
    let read = mounted.read();
    assert!(
        matches!(read.as_slice(), [(Role::Link(_), name)] if name == "Brand guidelines (external link)"),
        "{read:?}"
    );
}

#[test]
fn in_a_collapsible_s_trigger_it_is_a_button_that_opens_what_it_holds() {
    let open: RwSignal<bool> = signal(false);
    let mut mounted = Mounted::new(move || {
        collapsible(
            CollapsibleProps::props()
                .open(open)
                .trigger(telar::Children::one(|| {
                    activity_item(labeled("Thought for 12 s"))
                }))
                .children(telar::Children::one(|| {
                    activity_item(labeled("Read the brief"))
                }))
                .build(),
        )
    });
    let trigger = mounted.heard("Thought for 12 s");
    assert_eq!(trigger.role, Role::Button);
    assert_eq!(trigger.expanded, Some(false));
    mounted.click("Thought for 12 s");
    assert!(open.get());
    assert_eq!(mounted.heard("Thought for 12 s").expanded, Some(true));
}

#[test]
fn in_a_menu_s_trigger_it_is_a_button_that_opens_a_menu() {
    let mounted = Mounted::new(|| {
        menu(
            MenuProps::props()
                .trigger(telar::Children::one(|| {
                    activity_item(labeled("Checkpoint"))
                }))
                .children(crate::test_support::menu_items(&["Restore to here"]))
                .build(),
        )
    });
    let trigger = mounted.heard("Checkpoint");
    assert_eq!(trigger.role, Role::Button);
    assert_eq!(trigger.has_popup, Some(telar::HasPopup::Menu));
}

#[test]
fn a_running_label_shimmers_while_the_theme_moves_and_rests_in_its_ink_once_done() {
    let status = signal(WorkStatus::Running);
    let mounted = Mounted::new(move || {
        telar::set_theme(Moving(LoadingMotion::Shimmer));
        activity_item(
            ActivityItemProps::props()
                .label("Searching the web…")
                .status(Reactive::of(move || status.get()))
                .build(),
        )
    });
    assert!(
        matches!(mounted.inks()[0], Paint::Gradient(_)),
        "{:?}",
        mounted.inks()
    );
    status.set(WorkStatus::Done);
    mounted.settle();
    assert!(matches!(mounted.inks()[0], Paint::Solid(_)));
}

#[test]
fn less_motion_holds_a_running_label_still_in_its_ink() {
    telar::set_reduced_motion_override(Some(true));
    let mounted = Mounted::new(|| {
        telar::set_theme(Moving(LoadingMotion::Shimmer));
        item("Searching the web…", WorkStatus::Running)
    });
    let ink = mounted.inks()[0];
    telar::set_reduced_motion_override(None);
    assert!(matches!(ink, Paint::Solid(_)), "{ink:?}");
}

#[test]
fn a_failed_item_is_drawn_in_the_error_ink_and_a_pending_one_muted() {
    let ink_of = |status| Mounted::new(move || item("Export “Poster”", status)).inks()[0];
    let done = ink_of(WorkStatus::Done);
    let failed = ink_of(WorkStatus::Failed);
    let pending = ink_of(WorkStatus::Pending);
    assert_eq!(failed, Paint::Solid(crate::shared::error_ink()));
    assert_eq!(pending, Paint::Solid(crate::shared::muted()));
    assert_ne!(done, failed);
}

fn steps(labels: &'static [&'static str]) -> telar::Children {
    telar::Children::new(move || {
        labels
            .iter()
            .map(|label| activity_item(labeled(label)))
            .collect()
    })
}

#[test]
fn an_activity_adds_nothing_a_reader_hears_beside_its_items() {
    let mounted = Mounted::new(|| {
        activity(
            ActivityProps::props()
                .children(steps(&["Read the brief", "Grouped the layers"]))
                .build(),
        )
    });
    assert_eq!(
        mounted.read(),
        vec![
            (Role::Label, "Read the brief".to_string()),
            (Role::Label, "Grouped the layers".to_string()),
        ]
    );
}

#[test]
fn an_announced_activity_is_a_log_holding_its_items() {
    let mounted = Mounted::new(|| {
        activity(
            ActivityProps::props()
                .announced(true)
                .children(steps(&["Read the brief", "Grouped the layers"]))
                .build(),
        )
    });
    let nodes = mounted.nodes();
    let log = nodes
        .iter()
        .position(|node| node.role == Role::Log)
        .expect("a log");
    let held: Vec<&str> = nodes
        .iter()
        .filter(|node| node.parent == Some(log))
        .map(|node| node.name.as_str())
        .collect();
    assert_eq!(held, ["Read the brief", "Grouped the layers"]);
}

#[test]
fn an_activity_opened_from_an_item_is_read_after_it_inside_what_it_opens() {
    let mounted = Mounted::new(|| {
        activity(
            ActivityProps::props()
                .children(telar::Children::one(|| {
                    collapsible(
                        CollapsibleProps::props()
                            .open(signal(true))
                            .trigger(telar::Children::one(|| {
                                activity_item(labeled("Explored 2 files"))
                            }))
                            .children(telar::Children::one(|| {
                                activity(
                                    ActivityProps::props()
                                        .children(steps(&["Read “Poster.fig”", "Read “Logo.svg”"]))
                                        .build(),
                                )
                            }))
                            .build(),
                    )
                }))
                .build(),
        )
    });
    assert_eq!(
        mounted.read(),
        vec![
            (Role::Button, "Explored 2 files".to_string()),
            (Role::Group, "Read “Poster.fig” Read “Logo.svg”".to_string()),
        ]
    );
}

#[test]
fn a_disabled_button_is_heard_disabled_takes_no_press_and_is_muted() {
    let pressed = std::rc::Rc::new(std::cell::Cell::new(0));
    let counted = std::rc::Rc::clone(&pressed);
    let mut mounted = Mounted::new(move || {
        activity_item(
            ActivityItemProps::props()
                .label("Restore to here")
                .on_press(move |_| counted.set(counted.get() + 1))
                .disabled(true)
                .build(),
        )
    });
    let restore = mounted.heard("Restore to here");
    assert_eq!(restore.role, Role::Button);
    assert!(!restore.enabled);
    mounted.click("Restore to here");
    assert_eq!(pressed.get(), 0);
    assert_eq!(mounted.inks()[0], Paint::Solid(crate::shared::muted()));
}

#[test]
fn a_disabled_item_of_words_reads_and_is_drawn_as_ever() {
    let words = |disabled: bool| {
        let mounted = Mounted::new(move || {
            activity_item(
                ActivityItemProps::props()
                    .label("Read the brief")
                    .disabled(disabled)
                    .build(),
            )
        });
        (mounted.read(), mounted.inks())
    };
    assert_eq!(words(true), words(false));
}
