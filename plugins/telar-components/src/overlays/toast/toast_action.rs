use std::cell::Cell;
use std::rc::Rc;

use telar::{
    AlignItems, Children, Container, ControlSize, Handler, KeptTemplate, LayoutError, LayoutItem,
    LayoutStyle, Movable, OwnerId, TaskEvent, TaskRegistration, after_settle, box_item,
    dispose_owner, observe_tasks, on_cleanup, owner_is_alive, owner_scope, owner_within,
    running_tasks, with_owner,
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
            with_owner(toaster, || dispose_once_idle(owner));
        });
        Ok(box_item(outlet))
    })
}

/// The controls `action` builds, and an owner of their own that they and whatever they start belong to.
fn controls(
    action: &KeptTemplate<Handler>,
    dismiss: impl Fn() + 'static,
    size: ControlSize,
) -> Result<(Movable, OwnerId), LayoutError> {
    let scope = owner_scope();
    let owner = scope.id();
    let controls = Movable::new(|| -> Result<Box<dyn LayoutItem>, LayoutError> {
        let line = move || {
            LayoutStyle::new()
                .flex_row()
                .align(AlignItems::CENTER)
                .gap(shared::gap_sm(size))
        };
        let built = action.build(Handler::from(dismiss))?;
        Ok(box_item(Container::new(line(), built)?.styled_by(line)))
    });
    drop(scope);
    match controls {
        Ok(controls) => Ok((controls, owner)),
        Err(error) => {
            dispose_owner(owner);
            Err(error)
        }
    }
}

/// Lets go of the controls `owner` keeps, whose card is gone, once nothing they started runs.
fn dispose_once_idle(owner: OwnerId) {
    if !is_working(owner) {
        dispose_owner(owner);
        return;
    }
    let listening: Rc<Cell<Option<TaskRegistration>>> = Rc::default();
    let listener = Rc::clone(&listening);
    listening.set(Some(observe_tasks(move |event| {
        if !matches!(event, TaskEvent::Ended(..)) {
            return;
        }
        if !owner_is_alive(owner) {
            drop(listener.take());
            return;
        }
        let listener = Rc::clone(&listener);
        // Not at once, since a task may end inside the callback of another, which may still start more.
        after_settle(move || {
            if !is_working(owner) {
                drop(listener.take());
                dispose_owner(owner);
            }
        });
    })));
}

fn is_working(owner: OwnerId) -> bool {
    running_tasks()
        .iter()
        .filter_map(|task| task.owner)
        .any(|of| owner_within(of, owner))
}
