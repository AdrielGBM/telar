use std::cell::RefCell;
use std::rc::Rc;

use telar::{
    AvailableSpace, LayoutStyle, SizeDimension, compute_layout, new_leaf, reset_layout_runtime,
    signal, use_absolute_rect,
};

use super::*;
use crate::page::tests::Numbered;

/// Which screen a page is: the tab it belongs to, and the route within that tab's stack.
type PageId = (u8, u8);
type PageLog = Rc<RefCell<Vec<PageId>>>;
type NodeLog = Rc<RefCell<Vec<(PageId, NodeId)>>>;

/// Records its (tab, route) when built and when dropped, so a test can observe exactly which screens the host constructed and which it released.
struct TestPage {
    id: PageId,
    node: NodeId,
    dropped: PageLog,
}

impl Drop for TestPage {
    fn drop(&mut self) {
        self.dropped.borrow_mut().push(self.id);
    }
}

impl Component for TestPage {
    fn view(&self) -> RenderNode {
        RenderNode::Empty
    }
}

impl LayoutItem for TestPage {
    fn layout_node(&self) -> NodeId {
        self.node
    }
}

struct Harness {
    built: PageLog,
    dropped: PageLog,
    nodes: NodeLog,
}

/// Three tabs (`0`, `1`, `2`), each rooted at the route equal to its own index.
fn build() -> (TabHost<u8, Numbered>, TabStacks<u8, Numbered>, Harness) {
    build_framed(None)
}

/// The three tabs of [`build`], each shown inside what `frame` builds around its pages.
fn build_framed(
    frame: Option<Rc<TabFrame<u8>>>,
) -> (TabHost<u8, Numbered>, TabStacks<u8, Numbered>, Harness) {
    reset_layout_runtime();
    let built = Rc::new(RefCell::new(Vec::new()));
    let dropped = Rc::new(RefCell::new(Vec::new()));
    let nodes = Rc::new(RefCell::new(Vec::new()));
    let stacks = TabStacks::new(signal(0u8), &[0, 1, 2], |tab| {
        Navigator::new(Numbered(*tab))
    });
    let factory = {
        let (built, dropped, nodes) = (built.clone(), dropped.clone(), nodes.clone());
        move |tab: &u8, page: PageEntry<Numbered>| {
            let id = (*tab, page.route().0);
            built.borrow_mut().push(id);
            let (node, _rect) = new_leaf(
                LayoutStyle::new()
                    .width(SizeDimension::Percent(1.0))
                    .height(SizeDimension::Percent(1.0)),
            )?;
            nodes.borrow_mut().push((id, node));
            Ok(Box::new(TestPage {
                id,
                node,
                dropped: dropped.clone(),
            }) as Box<dyn LayoutItem>)
        }
    };
    let host = TabHost::new(
        stacks.clone(),
        factory,
        TabSettings {
            frame,
            policy: PagePolicy::Transient,
            ..TabSettings::default()
        },
    )
    .unwrap();
    (
        host,
        stacks,
        Harness {
            built,
            dropped,
            nodes,
        },
    )
}

fn tick(host: &mut TabHost<u8, Numbered>) {
    host.on_event(&Event::CursorEntered);
}

fn node_of(h: &Harness, id: PageId) -> NodeId {
    h.nodes
        .borrow()
        .iter()
        .find(|(i, _)| *i == id)
        .map(|(_, n)| *n)
        .unwrap()
}

#[test]
fn builds_only_the_tab_you_visit() {
    let (host, stacks, h) = build();
    assert_eq!(
        *h.built.borrow(),
        vec![(0, 0)],
        "only the active tab's root is built at construction"
    );

    stacks.select(2);
    assert!(host.sync(), "the first sync builds the tab you land on");
    assert_eq!(*h.built.borrow(), vec![(0, 0), (2, 2)]);
    assert_eq!(host.current_tab(), 2);
    assert!(
        h.dropped.borrow().is_empty(),
        "leaving a tab tears nothing down"
    );

    assert_eq!(
        h.built.borrow().len(),
        2,
        "tab 1 was never visited, so it was never built"
    );
}

/// The whole reason nested stacks exist: a tab keeps its own depth while you are away from it.
#[test]
fn each_tab_keeps_its_own_stack_across_a_switch() {
    let (mut host, stacks, h) = build();
    stacks.push(Numbered(10));
    tick(&mut host);
    stacks.push(Numbered(11));
    tick(&mut host);
    assert_eq!(host.current_route(), Some(Numbered(11)));
    assert_eq!(stacks.depth(), 3);

    stacks.select(1);
    tick(&mut host);
    assert_eq!(host.current_tab(), 1);
    assert_eq!(
        stacks.depth(),
        1,
        "the tab you arrive at is at its own root, not the depth you left behind"
    );
    assert_eq!(host.current_route(), Some(Numbered(1)));

    stacks.select(0);
    tick(&mut host);
    assert_eq!(
        host.current_route(),
        Some(Numbered(11)),
        "coming back lands three screens deep, where you left it"
    );
    assert_eq!(stacks.depth(), 3);
    assert!(
        !h.dropped.borrow().contains(&(0, 11)),
        "the deep screen was never released: {:?}",
        h.dropped.borrow()
    );
    assert_eq!(
        *h.built.borrow(),
        vec![(0, 0), (0, 10), (0, 11), (1, 1)],
        "nothing was rebuilt on the way back"
    );
}

/// With tab history on, Back walks out of the active tab once its stack is at its root — the Android behavior — and only reports "nothing to do" when there is no tab left to return to either.
#[test]
fn tab_history_lets_back_walk_out_to_the_previous_tab() {
    reset_layout_runtime();
    let stacks = TabStacks::new(signal(0u8), &[0, 1, 2], |tab| {
        Navigator::new(Numbered(*tab))
    })
    .with_tab_history();
    let mut host = TabHost::new(
        stacks.clone(),
        |_: &u8, page: PageEntry<Numbered>| {
            let (node, _rect) = new_leaf(LayoutStyle::new())?;
            Ok(Box::new(TestPage {
                id: (0, page.route().0),
                node,
                dropped: Rc::new(RefCell::new(Vec::new())),
            }) as Box<dyn LayoutItem>)
        },
        TabSettings::default(),
    )
    .unwrap();

    stacks.select(1);
    tick(&mut host);
    stacks.select(2);
    tick(&mut host);
    stacks.push(Numbered(20));
    tick(&mut host);
    assert!(stacks.can_pop(), "the stack has somewhere to go back to");

    assert!(stacks.back(), "back walks within the tab");
    tick(&mut host);
    assert_eq!(host.current_tab(), 2);

    assert!(stacks.back(), "and again");
    tick(&mut host);
    assert_eq!(host.current_tab(), 1);
    assert!(stacks.back(), "and out to the previous tab");
    tick(&mut host);
    assert_eq!(host.current_tab(), 0);
    assert!(
        !stacks.back(),
        "nothing left to go back to, so the OS gesture can have it"
    );
    assert!(
        !stacks.can_pop(),
        "the first page of the first tab is the end of the line"
    );
}

/// Back never bounces: returning to a tab must not record the one being left, or two tabs would trade places forever instead of the history walking out.
#[test]
fn walking_back_through_tabs_does_not_record_the_tab_it_leaves() {
    reset_layout_runtime();
    let stacks = TabStacks::new(signal(0u8), &[0, 1], |tab| Navigator::new(Numbered(*tab)))
        .with_tab_history();
    stacks.select(1);
    assert!(
        stacks.back(),
        "walking back leaves the tab without recording it"
    );
    assert_eq!(stacks.peek_active(), 0);
    assert!(
        !stacks.back(),
        "the history is empty again, not holding tab 1"
    );
}

/// Without tab history (the default), Back is scoped to the active tab — it pops that stack rather than walking to the tab you came from, which is the iOS tab-bar model.
#[test]
fn back_pops_the_active_tab_and_never_switches_tabs() {
    let (mut host, stacks, _h) = build();
    stacks.push(Numbered(10));
    tick(&mut host);
    stacks.select(1);
    tick(&mut host);

    assert!(
        !stacks.back(),
        "tab 1 is at its root, so there is nothing to go back to — the OS gesture can have it"
    );
    assert_eq!(host.current_tab(), 1, "back did not return to tab 0");

    stacks.select(0);
    tick(&mut host);
    assert!(stacks.back(), "tab 0 still has its pushed screen to pop");
    tick(&mut host);
    assert_eq!(host.current_route(), Some(Numbered(0)));
}

/// Selecting the tab you are already on is the platform's "go home": it pops that tab to its root instead of doing nothing. It is also what replaces the per-route `KeepAlive` dance a single shared stack needed.
#[test]
fn reselecting_the_active_tab_pops_it_to_its_root() {
    let (mut host, stacks, h) = build();
    stacks.push(Numbered(10));
    tick(&mut host);
    stacks.push(Numbered(11));
    tick(&mut host);

    stacks.select(0);
    tick(&mut host);
    assert_eq!(host.current_route(), Some(Numbered(0)));
    assert_eq!(stacks.depth(), 1);
    let mut gone = h.dropped.borrow().clone();
    gone.sort();
    assert_eq!(
        gone,
        vec![(0, 10), (0, 11)],
        "the popped screens were released"
    );
}

#[test]
fn displays_only_the_active_tab() {
    let (mut host, stacks, h) = build();
    stacks.select(1);
    tick(&mut host);
    compute_layout(
        host.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(100.0),
    )
    .ok();
    let active = use_absolute_rect(node_of(&h, (1, 1)))
        .map(|r| r.width)
        .unwrap_or(0.0);
    let hidden = use_absolute_rect(node_of(&h, (0, 0)))
        .map(|r| r.width)
        .unwrap_or(0.0);
    assert!(active > 0.0, "the active tab fills the host");
    assert_eq!(hidden, 0.0, "the tab you left is collapsed out of layout");
}

/// A stack pushed while its tab was off screen is reconciled when the tab comes back in, so a deep link or a redirect into a background tab lands on the right screen rather than the one it left.
#[test]
fn a_background_tabs_stack_is_reconciled_on_the_way_in() {
    let (mut host, stacks, _h) = build();
    stacks.select(1);
    tick(&mut host);
    stacks.select(0);
    stacks.navigator_for(&1).unwrap().push(Numbered(42));
    tick(&mut host);
    stacks.select(1);
    tick(&mut host);
    assert_eq!(host.current_route(), Some(Numbered(42)));
}

#[test]
fn an_active_tab_outside_the_set_falls_back_to_the_first() {
    reset_layout_runtime();
    let active = signal(9u8);
    let stacks = TabStacks::new(active, &[0, 1], |tab| Navigator::new(Numbered(*tab)));
    assert_eq!(active.peek(), 0);
    assert_eq!(stacks.peek_active(), 0);
    assert!(
        stacks.navigator_for(&9).is_none(),
        "there is no tab 9 to navigate"
    );
}

#[test]
fn tabs_are_reported_in_declaration_order() {
    reset_layout_runtime();
    let stacks = TabStacks::new(signal(1u8), &[2, 1, 0], |tab| {
        Navigator::new(Numbered(*tab))
    });
    assert_eq!(stacks.tabs().copied().collect::<Vec<_>>(), vec![2, 1, 0]);
    assert_eq!(
        stacks.peek_active(),
        1,
        "an active tab already in the set is left alone"
    );
}

/// Tab 1's pages cannot be built; every other tab builds normally.
type BrokenTabs = (
    TabHost<u8, Numbered>,
    TabStacks<u8, Numbered>,
    Rc<RefCell<usize>>,
);

fn build_with_a_broken_tab() -> BrokenTabs {
    reset_layout_runtime();
    let attempts = Rc::new(RefCell::new(0usize));
    let stacks = TabStacks::new(signal(0u8), &[0, 1, 2], |tab| {
        Navigator::new(Numbered(*tab))
    });
    let factory = {
        let attempts = attempts.clone();
        move |tab: &u8, _page: PageEntry<Numbered>| {
            if *tab == 1 {
                *attempts.borrow_mut() += 1;
                return Err(LayoutError::Engine("the tab cannot be built".into()));
            }
            let (node, _rect) = new_leaf(LayoutStyle::new())?;
            Ok(Box::new(TestPage {
                id: (*tab, 0),
                node,
                dropped: Rc::new(RefCell::new(Vec::new())),
            }) as Box<dyn LayoutItem>)
        }
    };
    let host = TabHost::new(stacks.clone(), factory, TabSettings::default()).unwrap();
    (host, stacks, attempts)
}

#[test]
fn a_tab_that_fails_to_build_is_reported_as_not_moved_and_the_previous_tab_stays() {
    let (host, stacks, _attempts) = build_with_a_broken_tab();

    stacks.select(1);
    assert!(!host.sync());
    assert_eq!(host.current_tab(), 0);
}

#[test]
fn a_tab_that_fails_to_build_is_not_retried_on_every_event_and_leaks_nothing() {
    let (mut host, stacks, attempts) = build_with_a_broken_tab();
    let before = telar::testing::live_node_count();

    stacks.select(1);
    for _ in 0..3 {
        tick(&mut host);
    }
    assert_eq!(*attempts.borrow(), 1);
    assert_eq!(telar::testing::live_node_count(), before);

    stacks.select(2);
    assert!(host.sync(), "another tab still opens");
    stacks.select(0);
    host.sync();
    stacks.select(1);
    host.sync();
    assert_eq!(*attempts.borrow(), 2, "selecting it again is a new attempt");
}

/// A rail beside the host, outside its subtree, whose items select a tab and leave the host alone: the shape of a shell whose rail a reader works, where no event reaches the host at all.
struct RailBesideHost {
    rail: Vec<telar::StyledContainer>,
    host: TabHost<u8, Numbered>,
}

impl Component for RailBesideHost {
    fn view(&self) -> RenderNode {
        let mut nodes: Vec<RenderNode> = self.rail.iter().map(Component::view).collect();
        nodes.push(self.host.view());
        RenderNode::group(nodes)
    }
}

const TAB_NAMES: [&str; 3] = ["Home", "Search", "Profile"];

fn titled_page(tab: &u8, _page: PageEntry<Numbered>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let title = format!("{} page", TAB_NAMES[usize::from(*tab)]);
    let text = telar::Text::declaring(move || title.clone(), LayoutStyle::new(), |t| t)?;
    Ok(telar::box_item(text))
}

fn rail_beside_host() -> telar::ComponentList {
    use telar::Accessible;
    reset_layout_runtime();
    let stacks = TabStacks::new(signal(0u8), &[0, 1, 2], |tab| {
        Navigator::new(Numbered(*tab))
    });
    let host = TabHost::new(stacks.clone(), titled_page, TabSettings::default()).unwrap();
    let rail = (0u8..3)
        .map(|tab| {
            let stacks = stacks.clone();
            telar::StyledContainer::new(
                LayoutStyle::new().width(80.0).height(40.0),
                |_| telar::RectStyle::default(),
                Vec::new(),
            )
            .unwrap()
            .stop(telar::Role::Button)
            .on_press(move |_| stacks.select(tab))
            .a11y_label(move || TAB_NAMES[usize::from(tab)])
        })
        .collect::<Vec<_>>();
    let mut nodes: Vec<NodeId> = rail.iter().map(LayoutItem::layout_node).collect();
    nodes.push(host.layout_node());
    let root = new_container(LayoutStyle::new().flex_column(), &nodes).unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(600.0),
    )
    .unwrap();
    telar::ComponentList::new(RailBesideHost { rail, host })
}

fn names_read(tree: &telar::ComponentList) -> Vec<String> {
    telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .map(|node| node.name)
        .collect()
}

/// A reader activating a rail item sends the window no event, so the host hears of the switch only through what its view reads; the page of the tab it selected is what the next frame shows.
#[test]
fn a_tab_a_reader_activates_from_outside_the_host_shows_its_page_without_another_event() {
    let tree = rail_beside_host();
    assert!(names_read(&tree).contains(&"Home page".to_string()));
    let search = telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.role == telar::Role::Button && node.name == "Search")
        .and_then(|node| node.id)
        .expect("the rail offers Search");

    assert!(telar::focus::perform(
        search.id,
        telar::focus::AccessAction::Activate
    ));
    telar::relayout_if_dirty();

    let read = names_read(&tree);
    assert!(read.contains(&"Search page".to_string()), "{read:?}");
    assert!(!read.contains(&"Home page".to_string()), "{read:?}");
}

/// A frame that records each build and keeps the pages it was handed, so a test can place them again.
struct FrameLog {
    builds: Rc<RefCell<Vec<u8>>>,
    pages: Rc<RefCell<Option<telar::Children>>>,
}

/// Frames `framed` alone: every other tab shows its pages bare.
fn framing(framed: u8, log: &FrameLog) -> Option<Rc<TabFrame<u8>>> {
    let (builds, kept) = (log.builds.clone(), log.pages.clone());
    Some(Rc::new(move |&tab: &u8, pages: telar::Children| {
        if tab != framed {
            return Ok(telar::box_item(telar::Container::new(
                LayoutStyle::new().flex_column().grow(1.0),
                pages.build()?,
            )?));
        }
        builds.borrow_mut().push(tab);
        *kept.borrow_mut() = Some(pages);
        let panel = telar::Text::declaring(|| "Explorer".to_string(), LayoutStyle::new(), |t| t)?;
        let mut items: Vec<Box<dyn LayoutItem>> = vec![telar::box_item(panel)];
        items.extend(pages.build()?);
        Ok(telar::box_item(telar::Container::new(
            LayoutStyle::new().flex_row().grow(1.0),
            items,
        )?))
    }))
}

fn frame_log() -> FrameLog {
    FrameLog {
        builds: Rc::new(RefCell::new(Vec::new())),
        pages: Rc::new(RefCell::new(None)),
    }
}

#[test]
fn a_frame_is_built_once_and_outlives_navigation_inside_its_tab() {
    let log = frame_log();
    let (mut host, stacks, h) = build_framed(framing(1, &log));
    assert!(log.builds.borrow().is_empty(), "tab 1 is not visited yet");

    stacks.select(1);
    tick(&mut host);
    stacks.push(Numbered(10));
    tick(&mut host);
    stacks.push(Numbered(11));
    tick(&mut host);
    stacks.select(0);
    tick(&mut host);
    stacks.select(1);
    tick(&mut host);
    assert_eq!(host.current_route(), Some(Numbered(11)));
    assert_eq!(
        *log.builds.borrow(),
        vec![1],
        "one frame, for the life of the tab"
    );
    assert!(h.dropped.borrow().is_empty(), "{:?}", h.dropped.borrow());
}

#[test]
fn the_tab_on_screen_is_framed_as_the_host_is_built() {
    let log = frame_log();
    let (host, _stacks, h) = build_framed(framing(0, &log));
    assert_eq!(*log.builds.borrow(), vec![0]);
    assert_eq!(
        *h.built.borrow(),
        vec![(0, 0)],
        "the pages were moved into the frame, not built again"
    );
    compute_layout(
        host.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(100.0),
    )
    .ok();
    let page = use_absolute_rect(node_of(&h, (0, 0)))
        .map(|r| r.width)
        .unwrap_or(0.0);
    assert!(page > 0.0, "the page is laid out inside the frame");
}

#[test]
fn pages_a_frame_places_again_move_there_without_being_rebuilt() {
    let log = frame_log();
    let (mut host, stacks, h) = build_framed(framing(0, &log));
    stacks.push(Numbered(10));
    tick(&mut host);
    let pages = log.pages.borrow().expect("the frame was handed its pages");
    let elsewhere = telar::Container::new(
        LayoutStyle::new().flex_column().width(300.0).height(120.0),
        pages.build().unwrap(),
    )
    .unwrap();
    compute_layout(
        elsewhere.layout_node(),
        AvailableSpace::Definite(300.0),
        AvailableSpace::Definite(120.0),
    )
    .ok();
    let page = use_absolute_rect(node_of(&h, (0, 10))).map(|r| r.width);
    assert_eq!(
        page,
        use_absolute_rect(elsewhere.layout_node()).map(|r| r.width),
        "the page fills the placement that holds it now"
    );
    assert_eq!(
        *h.built.borrow(),
        vec![(0, 0), (0, 10)],
        "nothing was rebuilt"
    );
    assert!(h.dropped.borrow().is_empty());
    drop(elsewhere);
}

#[test]
fn tall_pages_leave_the_host_the_height_it_is_given() {
    reset_layout_runtime();
    let stacks = TabStacks::new(signal(0u8), &[0, 1], |tab| Navigator::new(Numbered(*tab)));
    let host: TabHost<_, _> = TabHost::new(
        stacks,
        |_tab: &u8, _page: PageEntry<Numbered>| {
            let (node, _rect) = new_leaf(
                LayoutStyle::new()
                    .width(SizeDimension::Percent(1.0))
                    .height(2000.0),
            )?;
            Ok(Box::new(TestPage {
                id: (0, 0),
                node,
                dropped: Rc::new(RefCell::new(Vec::new())),
            }) as Box<dyn LayoutItem>)
        },
        TabSettings::default(),
    )
    .unwrap();
    let host_node = host.layout_node();
    let column = telar::Container::new(
        LayoutStyle::new().flex_column().width(300.0).height(120.0),
        vec![Box::new(host) as Box<dyn LayoutItem>],
    )
    .unwrap();
    compute_layout(
        column.layout_node(),
        AvailableSpace::Definite(300.0),
        AvailableSpace::Definite(120.0),
    )
    .ok();
    assert_eq!(use_absolute_rect(host_node).map(|r| r.height), Some(120.0));
    drop(column);
}

#[test]
fn a_tab_host_dropped_mid_entrance_takes_the_animation_with_it() {
    let (host, stacks, ..) = build();
    let host = host.with_tab_transition(NavTransition::Fade);
    stacks.select(1);
    host.sync();
    assert!(telar::motion::has_active());

    drop(host);

    assert!(!telar::motion::has_active());
}
