use std::cell::RefCell;
use std::rc::Rc;

use telar::{
    AvailableSpace, Event, SizeDimension, compute_layout, effect, new_leaf, reset_layout_runtime,
    signal, use_absolute_rect,
};

use super::*;
use crate::page::tests::Numbered;

struct TestPage {
    node: NodeId,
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

/// Records its route when dropped, so a test can observe which pages the host released.
struct DropPage {
    route: u8,
    node: NodeId,
    dropped: Rc<RefCell<Vec<u8>>>,
}

impl Drop for DropPage {
    fn drop(&mut self) {
        self.dropped.borrow_mut().push(self.route);
    }
}

impl Component for DropPage {
    fn view(&self) -> RenderNode {
        RenderNode::Empty
    }
}

impl LayoutItem for DropPage {
    fn layout_node(&self) -> NodeId {
        self.node
    }
}

/// A page built beside an effect, which belongs to the page's owner, so tearing the page down must release it.
struct EffectPage {
    node: NodeId,
}

impl Component for EffectPage {
    fn view(&self) -> RenderNode {
        RenderNode::Empty
    }
}

impl LayoutItem for EffectPage {
    fn layout_node(&self) -> NodeId {
        self.node
    }
}

struct Harness {
    built: Rc<RefCell<Vec<u8>>>,
    nodes: Rc<RefCell<Vec<(u8, NodeId)>>>,
}

fn build(transition: NavTransition) -> (NavHost<Numbered>, Navigator<Numbered>, Harness) {
    reset_layout_runtime();
    let built = Rc::new(RefCell::new(Vec::new()));
    let nodes = Rc::new(RefCell::new(Vec::new()));
    let nav = Navigator::new(Numbered(0));
    let factory = {
        let (built, nodes) = (built.clone(), nodes.clone());
        move |page: PageEntry<Numbered>| {
            let Numbered(route) = page.route();
            built.borrow_mut().push(route);
            let (node, _rect) = new_leaf(
                LayoutStyle::new()
                    .width(SizeDimension::Percent(1.0))
                    .height(SizeDimension::Percent(1.0)),
            )?;
            nodes.borrow_mut().push((route, node));
            Ok(Box::new(TestPage { node }) as Box<dyn LayoutItem>)
        }
    };
    let host = NavHost::new(
        nav,
        factory,
        HostSettings {
            transition,
            ..HostSettings::default()
        },
    )
    .unwrap();
    (host, nav, Harness { built, nodes })
}

fn keeping(policy: PagePolicy) -> HostSettings<Numbered, Unsectioned> {
    HostSettings {
        policy,
        ..HostSettings::default()
    }
}

fn tick(host: &mut NavHost<Numbered>) {
    host.on_event(&Event::CursorEntered);
}

fn node_of(h: &Harness, route: u8) -> NodeId {
    h.nodes
        .borrow()
        .iter()
        .find(|(r, _)| *r == route)
        .map(|(_, n)| *n)
        .unwrap()
}

#[test]
fn builds_root_lazily_and_caches_pages() {
    let (mut host, nav, h) = build(NavTransition::None);
    assert_eq!(
        *h.built.borrow(),
        vec![0],
        "only the root page is built up front"
    );
    assert_eq!(host.current(), Numbered(0));

    tick(&mut host);
    assert_eq!(*h.built.borrow(), vec![0]);

    nav.push(Numbered(1));
    tick(&mut host);
    assert_eq!(
        *h.built.borrow(),
        vec![0, 1],
        "the pushed route is built on first visit"
    );
    assert_eq!(host.current(), Numbered(1));

    nav.pop();
    tick(&mut host);
    assert_eq!(
        *h.built.borrow(),
        vec![0, 1],
        "returning to a route reuses its cached page"
    );
    assert_eq!(host.current(), Numbered(0));
}

#[test]
fn keep_alive_retains_pages_popped_past() {
    let (mut host, nav, h) = build(NavTransition::None);
    nav.push(Numbered(1));
    tick(&mut host);
    nav.pop();
    tick(&mut host);
    assert_eq!(host.built().len(), 2, "the popped page is still cached");
    nav.push(Numbered(1));
    tick(&mut host);
    assert_eq!(
        *h.built.borrow(),
        vec![0, 1],
        "revisiting reuses the cached page rather than rebuilding it"
    );
}

/// `KeepAlive` files a page under its route, so a stack naming the same route twice shares one page — one scroll position, one set of widget state — between both positions. That is what a persistent destination means, and the opposite of what a page stack does (see the `Transient` case below).
#[test]
fn keep_alive_shares_one_page_between_two_stack_entries() {
    let (mut host, nav, h) = build(NavTransition::None);
    nav.push(Numbered(1));
    tick(&mut host);
    nav.push(Numbered(0));
    tick(&mut host);
    assert_eq!(nav.depth(), 3);
    assert_eq!(
        *h.built.borrow(),
        vec![0, 1],
        "route 0 was not built a second time"
    );
    assert_eq!(host.built().len(), 2);
    let shared = node_of(&h, 0);
    assert!(host.built().iter().any(|page| page.built.node == shared));
}

/// `Transient` files a page under its stack entry, which is what makes it a real page stack: the same route pushed at two depths is two independent screens, and popping one releases only that one.
#[test]
fn transient_gives_each_stack_entry_its_own_page() {
    reset_layout_runtime();
    let built = Rc::new(RefCell::new(Vec::new()));
    let dropped: Rc<RefCell<Vec<u8>>> = Rc::new(RefCell::new(Vec::new()));
    let nav = Navigator::new(Numbered(0));
    let factory = {
        let (built, dropped) = (built.clone(), dropped.clone());
        move |page: PageEntry<Numbered>| {
            let Numbered(route) = page.route();
            built.borrow_mut().push(route);
            let (node, _rect) = new_leaf(LayoutStyle::new())?;
            Ok(Box::new(DropPage {
                route,
                node,
                dropped: dropped.clone(),
            }) as Box<dyn LayoutItem>)
        }
    };
    let mut host = NavHost::new(nav, factory, keeping(PagePolicy::Transient)).unwrap();

    nav.push(Numbered(1));
    tick(&mut host);
    nav.push(Numbered(0));
    tick(&mut host);
    assert_eq!(
        *built.borrow(),
        vec![0, 1, 0],
        "the repeated route was built again for its own entry"
    );
    assert_eq!(host.built().len(), 3);
    assert!(dropped.borrow().is_empty(), "nothing has been dropped yet");

    nav.pop();
    tick(&mut host);
    assert_eq!(
        *dropped.borrow(),
        vec![0],
        "only the popped entry's page was released"
    );
    assert_eq!(
        host.built().len(),
        2,
        "the root's own page for route 0 is untouched"
    );
    assert_eq!(host.current(), Numbered(1));
}

/// A `replace` reuses the top stack slot for a different route, so the entry-keyed page filed under that slot must be released rather than left behind for a screen the user can no longer reach.
#[test]
fn transient_releases_a_replaced_entry() {
    reset_layout_runtime();
    let dropped: Rc<RefCell<Vec<u8>>> = Rc::new(RefCell::new(Vec::new()));
    let nav = Navigator::new(Numbered(0));
    let factory = {
        let dropped = dropped.clone();
        move |page: PageEntry<Numbered>| {
            let Numbered(route) = page.route();
            let (node, _rect) = new_leaf(LayoutStyle::new())?;
            Ok(Box::new(DropPage {
                route,
                node,
                dropped: dropped.clone(),
            }) as Box<dyn LayoutItem>)
        }
    };
    let mut host = NavHost::new(nav, factory, keeping(PagePolicy::Transient)).unwrap();

    nav.push(Numbered(1));
    tick(&mut host);
    nav.replace(Numbered(2));
    tick(&mut host);
    assert_eq!(host.current(), Numbered(2));
    assert_eq!(*dropped.borrow(), vec![1], "the replaced page was released");
}

#[test]
fn transient_drops_pages_popped_past_but_keeps_the_stack() {
    reset_layout_runtime();
    let built = Rc::new(RefCell::new(Vec::new()));
    let dropped: Rc<RefCell<Vec<u8>>> = Rc::new(RefCell::new(Vec::new()));
    let nav = Navigator::new(Numbered(0));
    let factory = {
        let (built, dropped) = (built.clone(), dropped.clone());
        move |page: PageEntry<Numbered>| {
            let Numbered(route) = page.route();
            built.borrow_mut().push(route);
            let (node, _rect) = new_leaf(LayoutStyle::new())?;
            Ok(Box::new(DropPage {
                route,
                node,
                dropped: dropped.clone(),
            }) as Box<dyn LayoutItem>)
        }
    };
    let mut host = NavHost::new(nav, factory, keeping(PagePolicy::Transient)).unwrap();

    nav.push(Numbered(1));
    tick(&mut host);
    nav.push(Numbered(2));
    tick(&mut host);
    assert!(
        dropped.borrow().is_empty(),
        "everything is still on the stack, so nothing is released"
    );

    nav.pop_to_root();
    tick(&mut host);
    let mut gone = dropped.borrow().clone();
    gone.sort();
    assert_eq!(gone, vec![1, 2], "only the popped pages were released");
    assert_eq!(host.built().len(), 1, "the root page is still built");
    assert_eq!(host.current(), Numbered(0));

    nav.push(Numbered(1));
    tick(&mut host);
    assert_eq!(*built.borrow(), vec![0, 1, 2, 1]);
}

#[test]
fn a_page_past_the_bound_leaves_the_layout_too() {
    reset_layout_runtime();
    let dropped = Rc::new(RefCell::new(Vec::new()));
    let nodes = Rc::new(RefCell::new(Vec::new()));
    let nav = Navigator::new(Numbered(0));
    let factory = {
        let (dropped, nodes) = (dropped.clone(), nodes.clone());
        move |page: PageEntry<Numbered>| {
            let Numbered(route) = page.route();
            let (node, _rect) = new_leaf(LayoutStyle::new())?;
            nodes.borrow_mut().push(node);
            Ok(Box::new(DropPage {
                route,
                node,
                dropped: dropped.clone(),
            }) as Box<dyn LayoutItem>)
        }
    };
    let policy = PagePolicy::KeepAlive(KeptPages::Last(1));
    let mut host = NavHost::new(nav, factory, keeping(policy)).unwrap();
    for route in 1..=2 {
        nav.push(Numbered(route));
        tick(&mut host);
        nav.pop();
        tick(&mut host);
    }

    assert_eq!(*dropped.borrow(), [1]);
    compute_layout(
        host.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();
    let stands = |node: &NodeId| use_absolute_rect(*node).is_some();
    let standing: Vec<bool> = nodes.borrow().iter().map(stands).collect();
    assert_eq!(standing, [true, false, true]);
}

#[test]
fn transient_teardown_releases_the_pages_effects() {
    reset_layout_runtime();
    let source = signal(0i32);
    let runs = Rc::new(RefCell::new(0usize));
    let nav = Navigator::new(Numbered(0));
    let factory = {
        let (source, runs) = (source, runs.clone());
        move |page: PageEntry<Numbered>| {
            let Numbered(route) = page.route();
            let (node, _rect) = new_leaf(LayoutStyle::new())?;
            // Only the pushed page owns an effect, so the counter tracks exactly that page's lifetime.
            if route == 1 {
                let (source, runs) = (source, runs.clone());
                effect(move || {
                    source.get();
                    *runs.borrow_mut() += 1;
                });
            }
            Ok(Box::new(EffectPage { node }) as Box<dyn LayoutItem>)
        }
    };
    let mut host = NavHost::new(nav, factory, keeping(PagePolicy::Transient)).unwrap();

    nav.push(Numbered(1));
    tick(&mut host);
    let after_mount = *runs.borrow();
    source.set(1);
    assert_eq!(
        *runs.borrow(),
        after_mount + 1,
        "the mounted page's effect re-runs on a source change"
    );

    nav.pop();
    tick(&mut host);
    let after_teardown = *runs.borrow();
    source.set(2);
    assert_eq!(
        *runs.borrow(),
        after_teardown,
        "dropping the page released its effect — the cascade navigate exists to get"
    );
}

/// **A page that replaces another keeps its own effects**, whether or not a scope was open when the host was built.
///
/// The incoming page is built during the reconcile the outgoing one is torn down by, and a reconcile can be reached from inside the page being left — so a page parented to whichever owner happened to be running became a *child* of the page about to be pruned, and `dispose_owner` uproots descendants. Its layout node survived, so it drew; its effects, signals and contexts were already gone. The window went on composing and painting at full rate, and its handlers went on reporting events as handled, while nothing they set was read by anybody. Nothing logs and nothing panics: the fault is visible only as a window that ignores its user.
///
/// Run both ways, a test each, because the two differ in what the host can capture, and the fix that serves one does not serve the other: an app root is mounted outside every scope, so a host that read the ambient owner there held `None` — and building under `None` pushes no frame at all, leaving the outgoing page current after all. Only the nested case would have passed.
///
/// Replacing rather than pushing is what makes the two pages share a slot, so the outgoing one is pruned in the same breath the incoming one is built — the narrowest form of the case.
#[test]
fn the_page_that_replaces_another_under_an_owner_keeps_its_own_effects() {
    replacing_a_page_keeps_its_effects(Nesting::UnderAnOwner);
}

/// [`the_page_that_replaces_another_under_an_owner_keeps_its_own_effects`] for a host built outside every scope.
#[test]
fn the_page_that_replaces_another_under_no_owner_keeps_its_own_effects() {
    replacing_a_page_keeps_its_effects(Nesting::UnderNone);
}

enum Nesting {
    UnderAnOwner,
    UnderNone,
}

fn replacing_a_page_keeps_its_effects(nesting: Nesting) {
    reset_layout_runtime();
    let source = signal(0i32);
    let runs = Rc::new(RefCell::new(0usize));
    let nav = Navigator::new(Numbered(0));
    let factory = {
        let (source, runs) = (source, runs.clone());
        move |page: PageEntry<Numbered>| {
            let Numbered(route) = page.route();
            let (node, _rect) = new_leaf(LayoutStyle::new())?;
            // Every page owns one, so what the counter tracks is whichever page is up.
            {
                let (source, runs) = (source, runs.clone());
                effect(move || {
                    source.get();
                    if route == 2 {
                        *runs.borrow_mut() += 1;
                    }
                });
            }
            Ok(Box::new(EffectPage { node }) as Box<dyn LayoutItem>)
        }
    };
    let mut host = match nesting {
        Nesting::UnderAnOwner => {
            let held = owner_scope();
            let host = NavHost::new(nav, factory, keeping(PagePolicy::Transient)).unwrap();
            drop(held);
            host
        }
        Nesting::UnderNone => NavHost::new(nav, factory, keeping(PagePolicy::Transient)).unwrap(),
    };

    // Reconciled from inside the page being left, which is the situation this is about: a tick from a neutral owner does not reproduce it, since the incoming page is only parented to the outgoing one while it runs.
    let leaving = host.built()[0].built.owner;
    nav.replace(Numbered(2));
    with_owner(Some(leaving), || tick(&mut host));

    let mounted = *runs.borrow();
    source.set(1);
    assert_eq!(
        *runs.borrow(),
        mounted + 1,
        "the page that arrived still answers a source it reads — it was not uprooted with the one it replaced"
    );
}
#[test]
fn sync_reconciles_without_an_event() {
    let (host, nav, h) = build(NavTransition::None);
    nav.push(Numbered(1));
    host.sync();
    assert_eq!(*h.built.borrow(), vec![0, 1]);
    assert_eq!(host.current(), Numbered(1));

    assert!(!host.sync(), "a second sync has nothing left to reconcile");
    assert_eq!(*h.built.borrow(), vec![0, 1]);
}

#[test]
fn displays_only_the_active_page() {
    let (mut host, nav, h) = build(NavTransition::None);
    nav.push(Numbered(1));
    tick(&mut host);
    compute_layout(
        host.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(100.0),
    )
    .ok();
    let active = use_absolute_rect(node_of(&h, 1))
        .map(|r| r.width)
        .unwrap_or(0.0);
    let hidden = use_absolute_rect(node_of(&h, 0))
        .map(|r| r.width)
        .unwrap_or(0.0);
    assert!(active > 0.0, "the active page fills the host");
    assert_eq!(hidden, 0.0, "the inactive page is collapsed out of layout");
}

#[test]
fn a_slide_wraps_the_incoming_page_in_a_transform_while_animating() {
    let (mut host, nav, _h) = build(NavTransition::SlideHorizontal);
    assert!(
        matches!(host.view(), RenderNode::Empty),
        "nothing is built before the first sync"
    );

    nav.push(Numbered(1));
    tick(&mut host);
    assert!(
        matches!(host.view(), RenderNode::Transform { .. }),
        "a slide transition wraps the page in a transform"
    );
}

#[test]
fn a_fade_wraps_the_incoming_page_in_a_layer_while_animating() {
    let (mut host, nav, _h) = build(NavTransition::Fade);
    nav.push(Numbered(1));
    tick(&mut host);
    assert!(
        matches!(host.view(), RenderNode::Layer { .. }),
        "a fade transition wraps the page in a layer"
    );
}

/// Reconciled from inside the page being left, as in [`replacing_a_page_keeps_its_effects`]: the entrance belongs to the host that plays it, not to the page released on the way.
#[test]
fn a_page_that_replaces_the_one_reconciling_it_still_plays_its_entrance() {
    reset_layout_runtime();
    let nav = Navigator::new(Numbered(0));
    let factory = |_: PageEntry<Numbered>| {
        let (node, _rect) = new_leaf(LayoutStyle::new())?;
        Ok(Box::new(TestPage { node }) as Box<dyn LayoutItem>)
    };
    let mut host = NavHost::new(
        nav,
        factory,
        HostSettings {
            transition: NavTransition::Fade,
            ..keeping(PagePolicy::Transient)
        },
    )
    .unwrap();

    let leaving = host.built()[0].built.owner;
    nav.replace(Numbered(1));
    with_owner(Some(leaving), || tick(&mut host));

    assert!(matches!(host.view(), RenderNode::Layer { .. }));
}

#[test]
fn a_host_dropped_mid_entrance_takes_the_animation_with_it() {
    let (mut host, nav, _h) = build(NavTransition::Fade);
    nav.push(Numbered(1));
    tick(&mut host);
    assert!(telar::motion::has_active());

    drop(host);

    assert!(!telar::motion::has_active());
}

struct BrokenBuild {
    builds: Rc<RefCell<usize>>,
    effect_runs: Rc<RefCell<usize>>,
    source: telar::RwSignal<i32>,
}

/// A factory that builds route 0 normally and fails route 1 after the half-built page already registered an effect.
fn failing_factory(
    broken: &BrokenBuild,
) -> impl Fn(PageEntry<Numbered>) -> Result<Box<dyn LayoutItem>, LayoutError> + use<> {
    let (builds, runs, source) = (
        broken.builds.clone(),
        broken.effect_runs.clone(),
        broken.source,
    );
    move |page: PageEntry<Numbered>| {
        let Numbered(route) = page.route();
        if route == 0 {
            let (node, _rect) = new_leaf(LayoutStyle::new())?;
            return Ok(Box::new(EffectPage { node }) as Box<dyn LayoutItem>);
        }
        *builds.borrow_mut() += 1;
        let runs = runs.clone();
        effect(move || {
            source.get();
            *runs.borrow_mut() += 1;
        });
        Err(LayoutError::Engine("the page cannot be built".into()))
    }
}

fn broken_build() -> BrokenBuild {
    reset_layout_runtime();
    BrokenBuild {
        builds: Rc::new(RefCell::new(0)),
        effect_runs: Rc::new(RefCell::new(0)),
        source: signal(0),
    }
}

#[test]
fn a_page_that_fails_to_build_is_reported_as_not_moved_and_the_previous_page_stays() {
    let broken = broken_build();
    let nav = Navigator::new(Numbered(0));
    let host = NavHost::new(
        nav,
        failing_factory(&broken),
        keeping(PagePolicy::default()),
    )
    .unwrap();

    nav.push(Numbered(1));
    assert!(!host.sync(), "a failed build did not move the user");
    assert_eq!(host.current(), Numbered(0));
}

#[test]
fn a_page_that_fails_to_build_is_not_rebuilt_on_every_event() {
    let broken = broken_build();
    let nav = Navigator::new(Numbered(0));
    let mut host = NavHost::new(
        nav,
        failing_factory(&broken),
        keeping(PagePolicy::default()),
    )
    .unwrap();

    nav.push(Numbered(1));
    for _ in 0..3 {
        tick(&mut host);
    }
    assert_eq!(*broken.builds.borrow(), 1);

    nav.pop();
    tick(&mut host);
    nav.push(Numbered(1));
    tick(&mut host);
    assert_eq!(
        *broken.builds.borrow(),
        2,
        "navigating there again is a new attempt"
    );
}

#[test]
fn a_page_that_fails_to_build_leaves_no_effect_running() {
    let broken = broken_build();
    let nav = Navigator::new(Numbered(0));
    let mut host = NavHost::new(
        nav,
        failing_factory(&broken),
        keeping(PagePolicy::default()),
    )
    .unwrap();

    nav.push(Numbered(1));
    tick(&mut host);
    let after_failure = *broken.effect_runs.borrow();
    broken.source.set(1);
    assert_eq!(*broken.effect_runs.borrow(), after_failure);
}

#[test]
fn a_host_whose_first_page_fails_to_build_frees_its_container() {
    let broken = broken_build();
    let before = telar::testing::live_node_count();
    let nav = Navigator::new(Numbered(1));

    assert!(
        NavHost::new(
            nav,
            failing_factory(&broken),
            keeping(PagePolicy::default())
        )
        .is_err()
    );
    assert_eq!(telar::testing::live_node_count(), before);
}
