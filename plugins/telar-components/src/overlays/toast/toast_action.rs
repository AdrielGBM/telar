use std::cell::RefCell;
use std::rc::Rc;

use telar::{
    AlignItems, Children, Container, ControlSize, Handler, LayoutError, LayoutItem, LayoutStyle,
    Movable, OwnerId, TaskEvent, TaskRegistration, Template, after_settle, box_item, current_owner,
    observe_tasks, on_cleanup, owner_is_alive, owner_within, running_tasks, with_owner,
};

use crate::overlays::toast::toast::{Toast, ToastEnd};
use crate::shared;

/// What a notice's action builds, handed the handler that puts the notice away: nothing for a notice with no action.
///
/// It belongs to the `toaster` showing the notice rather than to the notice's card, which goes as the action is taken: once the card is gone it is kept out of view for as long as work started in it runs, so that work arrives and finds the state it writes.
pub(crate) fn action_of(
    toast: &Toast,
    dismiss: impl Fn() + Clone + 'static,
    toaster: Option<OwnerId>,
    size: ControlSize,
) -> Children {
    let ToastEnd::Action(action) = &toast.end else {
        return Children::default();
    };
    let action = action.clone();
    Children::one(move || {
        let (controls, owner) = with_owner(toaster, || controls(&action, dismiss.clone(), size))?;
        let outlet = controls.outlet(LayoutStyle::new())?;
        on_cleanup(move || {
            if let Some(owner) = owner {
                with_owner(toaster, || keep_while_working(controls, owner));
            }
        });
        Ok(box_item(outlet))
    })
}

/// The controls `action` builds, and the owner they and whatever they start belong to.
fn controls(
    action: &Template<Handler>,
    dismiss: impl Fn() + 'static,
    size: ControlSize,
) -> Result<(Movable, Option<OwnerId>), LayoutError> {
    let mut owner = None;
    let controls = Movable::new(|| -> Result<Box<dyn LayoutItem>, LayoutError> {
        owner = current_owner();
        let line = move || {
            LayoutStyle::new()
                .flex_row()
                .align_items(AlignItems::CENTER)
                .gap(shared::gap_sm(size))
        };
        let built = action.build(Handler::from(dismiss))?;
        Ok(box_item(Container::new(line(), built)?.styled_by(line)))
    })?;
    Ok((controls, owner))
}

/// Controls whose card is gone, let go of once nothing they started runs.
struct Kept {
    controls: RefCell<Option<Movable>>,
    owner: OwnerId,
    listening: RefCell<Option<TaskRegistration>>,
}

impl Kept {
    fn let_go(&self) {
        drop(self.listening.take());
        drop(self.controls.take());
    }
}

fn keep_while_working(controls: Movable, owner: OwnerId) {
    if !is_working(owner) {
        return;
    }
    let kept = Rc::new(Kept {
        controls: RefCell::new(Some(controls)),
        owner,
        listening: RefCell::new(None),
    });
    let listener = Rc::clone(&kept);
    let listening = observe_tasks(move |event| {
        if !matches!(event, TaskEvent::Ended(..)) {
            return;
        }
        if !owner_is_alive(listener.owner) {
            listener.let_go();
            return;
        }
        let kept = Rc::clone(&listener);
        // Not at once, since a task may end inside the callback of another, which may still start more.
        after_settle(move || {
            if !is_working(kept.owner) {
                kept.let_go();
            }
        });
    });
    kept.listening.replace(Some(listening));
}

fn is_working(owner: OwnerId) -> bool {
    running_tasks()
        .iter()
        .filter_map(|task| task.owner)
        .any(|of| owner_within(of, owner))
}
