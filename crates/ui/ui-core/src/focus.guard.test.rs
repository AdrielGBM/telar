use std::sync::{Arc, Mutex};

use layout_core::{AvailableSpace, LayoutStyle};
use reactive_core::{RwSignal, signal};

use super::*;
use crate::context::{compute_layout, reset_layout_runtime, set_display};
use crate::{LayoutItem, StyledContainer};

#[derive(Clone, Default)]
struct WarningLog(Arc<Mutex<Vec<String>>>);

impl tracing::Subscriber for WarningLog {
    fn enabled(&self, metadata: &tracing::Metadata<'_>) -> bool {
        *metadata.level() == tracing::Level::WARN
    }

    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }

    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}

    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}

    fn event(&self, event: &tracing::Event<'_>) {
        struct Message(String);
        impl tracing::field::Visit for Message {
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                if field.name() == "message" {
                    self.0 = format!("{value:?}");
                }
            }
        }
        let mut message = Message(String::new());
        event.record(&mut message);
        self.0.lock().unwrap().push(message.0);
    }

    fn enter(&self, _: &tracing::span::Id) {}

    fn exit(&self, _: &tracing::span::Id) {}
}

fn control(off: RwSignal<bool>) -> (StyledContainer, FocusId) {
    clear();
    let control = StyledContainer::new(
        LayoutStyle::new().width(50.0).height(20.0),
        |_| renderer_core::RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_focus(|_| {})
    .inert(move || off.get());
    compute_layout(
        control.layout_node(),
        AvailableSpace::Definite(50.0),
        AvailableSpace::Definite(20.0),
    )
    .unwrap();
    focus_next();
    let id = current().expect("the control takes the keyboard");
    (control, id)
}

/// What the runtime warns of while `taken_away` runs.
fn warnings_while(taken_away: impl FnOnce()) -> Vec<String> {
    let log = WarningLog::default();
    tracing::subscriber::with_default(log.clone(), taken_away);
    log.0.lock().unwrap().clone()
}

#[test]
fn making_the_focused_control_inert_drops_the_keyboard_without_a_warning() {
    reset_layout_runtime();
    let off = signal(false);
    let (_control, id) = control(off);

    let warnings = warnings_while(|| off.set(true));

    assert_eq!(current(), None);
    assert_eq!(warnings, Vec::<String>::new());

    off.set(false);
    request(id);
    assert_eq!(current(), Some(id), "the guard still watches");
    off.set(true);
    assert_eq!(current(), None);
}

#[test]
fn hiding_the_focused_control_drops_the_keyboard_without_a_warning() {
    reset_layout_runtime();
    let (control, _) = control(signal(false));
    let node = control.layout_node();

    let warnings = warnings_while(|| {
        set_display(node, false);
        compute_layout(
            node,
            AvailableSpace::Definite(50.0),
            AvailableSpace::Definite(20.0),
        )
        .unwrap();
    });

    assert_eq!(current(), None);
    assert_eq!(warnings, Vec::<String>::new());
}

#[test]
fn dropping_the_focused_control_drops_the_keyboard_without_a_warning() {
    reset_layout_runtime();
    let (control, _) = control(signal(false));

    let warnings = warnings_while(|| drop(control));

    assert_eq!(current(), None);
    assert_eq!(warnings, Vec::<String>::new());
}
