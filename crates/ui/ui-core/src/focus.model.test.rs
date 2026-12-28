use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use layout_core::LayoutStyle;
use reactive_core::{RwSignal, signal};
use renderer_core::RectStyle;
use test_generated::{Just, Strategy, any, collection, law, prop_oneof};

use super::*;
use crate::context::{compute_layout, relayout_if_dirty, reset_layout_runtime};
use crate::disposal::OwnedBuild;
use crate::layout_item::{LayoutItem, box_item};
use crate::styled_container::StyledContainer;
use crate::{Modality, Overlay, PressAway, ReactiveList};

const CASES: u32 = 1_000;

/// A stop, by the number it was made with.
type Stop = u32;

#[derive(Clone, Copy, Debug)]
enum Step {
    Tab { back: bool },
    Focus(usize),
    Add(usize),
    Remove(usize),
    Disable(usize),
    Enable(usize),
    Open(u32),
    Close,
}

/// The stops of the page and of each layer over it, the last of them the one Tab is held in.
#[derive(Clone, Default)]
struct Model {
    layers: Vec<Vec<Stop>>,
    off: BTreeSet<Stop>,
    made: Stop,
}

impl Model {
    fn make(&mut self) -> Stop {
        self.made += 1;
        self.made
    }

    fn top(&self) -> &[Stop] {
        self.layers.last().expect("the page is always there")
    }

    fn reachable(&self) -> Vec<Stop> {
        let on = |stop: &&Stop| !self.off.contains(stop);
        self.top().iter().filter(on).copied().collect()
    }
}

struct Layer {
    stops: RwSignal<Vec<Stop>>,
    /// Where the keyboard was as it opened.
    from: Option<Stop>,
    _held: Box<dyn std::any::Any>,
    _owned: OwnedBuild,
}

struct World {
    layers: Vec<Layer>,
    off: RwSignal<BTreeSet<Stop>>,
    ids: Rc<RefCell<HashMap<Stop, FocusId>>>,
}

impl World {
    fn new(page: Vec<Stop>) -> Self {
        reset_layout_runtime();
        clear();
        let mut world = Self {
            layers: Vec::new(),
            off: signal(BTreeSet::new()),
            ids: Rc::default(),
        };
        let stops = signal(page);
        let (page, owned) = OwnedBuild::run(|| world.list(stops));
        let node = page.layout_node();
        let space = layout_core::AvailableSpace::Definite(400.0);
        compute_layout(node, space, space).expect("the page is laid out");
        world.layers.push(Layer {
            stops,
            from: None,
            _held: Box::new(page),
            _owned: owned,
        });
        world
    }

    fn list(&self, stops: RwSignal<Vec<Stop>>) -> ReactiveList {
        let (off, ids) = (self.off, Rc::clone(&self.ids));
        ReactiveList::new(
            LayoutStyle::column(),
            move || stops.get(),
            |stop: &Stop| *stop,
            move |stop| {
                let stop = stop.peek();
                let control = StyledContainer::new(
                    LayoutStyle::new().width(20.0).height(10.0),
                    |_| RectStyle::default(),
                    vec![],
                )?
                .stop(Role::Button)
                .on_press(|_| {})
                .disabled(move || off.with(|off| off.contains(&stop)));
                let id = control.focus_id().expect("a stop");
                ids.borrow_mut().insert(stop, id);
                Ok(box_item(control))
            },
        )
        .expect("the stops are built")
    }

    fn focused(&self) -> Option<Stop> {
        let at = current()?;
        let ids = self.ids.borrow();
        let stop = ids.iter().find(|(_, id)| **id == at);
        Some(*stop.expect("nothing but the stops takes focus").0)
    }

    fn focus(&self, stop: Stop) {
        let id = self.ids.borrow()[&stop];
        request(id);
    }

    fn open(&mut self, held: Vec<Stop>) {
        let from = self.focused();
        let stops = signal(held);
        let (overlay, owned) = OwnedBuild::run(|| {
            Overlay::dismissable(
                LayoutStyle::new(),
                |_: crate::CloseRequest| {},
                Modality::Modal,
                PressAway::DismissesOnRelease,
                || Ok(vec![box_item(self.list(stops))]),
            )
            .expect("the layer is built")
        });
        self.layers.push(Layer {
            stops,
            from,
            _held: Box::new(overlay),
            _owned: owned,
        });
    }

    fn settle(&self) {
        reactive_core::batch(|| {});
        relayout_if_dirty();
    }
}

/// Takes `step` in both, and answers the stop focus has to be on after it, `None` when any that is reachable will do.
fn take(step: Step, model: &mut Model, world: &mut World) -> Option<Stop> {
    let at = world.focused();
    let reachable = model.reachable();
    let count = model.top().len();
    let stays = |model: &Model| at.filter(|stop| model.reachable().contains(stop));
    let retold = |model: &Model, world: &World| {
        let top = world.layers.last().expect("the page");
        top.stops.set(model.top().to_vec());
    };
    let expected = match step {
        Step::Tab { back } => {
            match back {
                true => focus_previous(),
                false => focus_next(),
            }
            let place = at.and_then(|at| reachable.iter().position(|&stop| stop == at));
            place.map(|place| {
                let on = if back { reachable.len() - 1 } else { 1 };
                reachable[(place + on) % reachable.len()]
            })
        }
        Step::Focus(which) if !reachable.is_empty() => {
            let stop = reachable[which % reachable.len()];
            world.focus(stop);
            Some(stop)
        }
        Step::Add(place) => {
            let stop = model.make();
            let top = model.layers.last_mut().expect("the page");
            top.insert(place % (count + 1), stop);
            retold(model, world);
            stays(model)
        }
        Step::Remove(which) if count > 0 => {
            let top = model.layers.last_mut().expect("the page");
            top.remove(which % count);
            retold(model, world);
            stays(model)
        }
        Step::Disable(which) if count > 0 => {
            model.off.insert(model.top()[which % count]);
            world.off.set(model.off.clone());
            stays(model)
        }
        Step::Enable(which) if count > 0 => {
            let stop = model.top()[which % count];
            model.off.remove(&stop);
            world.off.set(model.off.clone());
            stays(model)
        }
        Step::Open(holding) => {
            let stops: Vec<Stop> = (0..holding).map(|_| model.make()).collect();
            model.layers.push(stops.clone());
            world.open(stops);
            None
        }
        Step::Close if model.layers.len() > 1 => {
            model.layers.pop();
            let closed = world.layers.pop().expect("a layer is open");
            let from = closed.from;
            drop(closed);
            from.filter(|stop| model.reachable().contains(stop))
        }
        _ => at,
    };
    world.settle();
    expected
}

fn steps() -> impl Strategy<Value = (u32, Vec<Step>)> {
    let which = || 0..12usize;
    let step = prop_oneof![
        6 => any::<bool>().prop_map(|back| Step::Tab { back }),
        2 => which().prop_map(Step::Focus),
        2 => which().prop_map(Step::Add),
        2 => which().prop_map(Step::Remove),
        2 => which().prop_map(Step::Disable),
        1 => which().prop_map(Step::Enable),
        2 => (0..4u32).prop_map(Step::Open),
        2 => Just(Step::Close),
    ];
    (0..6u32, collection::vec(step, 1..20))
}

fn started(page: u32) -> (Model, World) {
    let mut model = Model::default();
    let stops: Vec<Stop> = (0..page).map(|_| model.make()).collect();
    model.layers.push(stops.clone());
    (model, World::new(stops))
}

#[test]
fn focus_is_on_a_stop_that_can_be_reached_and_goes_back_as_a_layer_closes() {
    law(CASES, steps(), |(page, steps)| {
        let (mut model, mut world) = started(page);
        for step in steps {
            let expected = take(step, &mut model, &mut world);
            let (at, reachable) = (world.focused(), model.reachable());
            if let Some(expected) = expected {
                assert_eq!(at, Some(expected), "after {step:?}");
            }
            if let Some(at) = at {
                assert!(reachable.contains(&at), "{at} after {step:?}");
            }
            if matches!(step, Step::Tab { .. }) {
                assert_eq!(at.is_some(), !reachable.is_empty(), "after {step:?}");
            }
        }

        let reachable = model.reachable();
        let mut walked: Vec<Option<Stop>> = Vec::new();
        for _ in &reachable {
            take(Step::Tab { back: false }, &mut model, &mut world);
            walked.push(world.focused());
        }
        walked.sort_unstable();
        let mut every: Vec<Option<Stop>> = reachable.into_iter().map(Some).collect();
        every.sort_unstable();
        assert_eq!(walked, every, "what Tab walks");
    });
}

#[test]
#[should_panic(expected = "does not hold for this input")]
fn a_model_that_walks_disabled_stops_is_refuted() {
    law(CASES, steps(), |(page, steps)| {
        let (mut model, mut world) = started(page);
        for step in steps {
            take(step, &mut model, &mut world);
        }
        for &stop in &model.top().to_vec() {
            world.focus(stop);
            assert_eq!(world.focused(), Some(stop));
        }
    });
}

#[test]
fn the_steps_generated_close_layers_the_keyboard_was_given_from() {
    let (given, stranded) = (Cell::new(0), Cell::new(0));
    law(CASES, steps(), |(page, steps)| {
        let (mut model, mut world) = started(page);
        for step in steps {
            let before = world.focused();
            let expected = take(step, &mut model, &mut world);
            let closed = matches!(step, Step::Close) && expected.is_some() && before != expected;
            given.set(given.get() + u32::from(closed));
            let gone = matches!(step, Step::Disable(_) | Step::Remove(_)) && expected.is_none();
            stranded.set(stranded.get() + u32::from(gone && before.is_some()));
        }
    });
    assert!(given.get() > CASES / 20, "{} given back", given.get());
    assert!(stranded.get() > CASES / 20, "{} stranded", stranded.get());
}
