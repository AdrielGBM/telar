use platform_core::{DragActions, DragData, DropAction, DroppedData, KeyPress, MimeType};

use super::*;

const SOURCE: SurfaceId = SurfaceId(1);
const TARGET: SurfaceId = SurfaceId(2);

fn token() -> MimeType {
    MimeType::from_static("application/x-token")
}

fn outgoing() -> OutgoingDrag {
    OutgoingDrag::new(
        DragData::new()
            .with(token(), b"t".as_slice())
            .with_text("words"),
        DragActions::Copy,
    )
}

/// The events `seat` has for `surface`, where nobody closes a window.
fn take(seat: &HeadlessSeat, surface: SurfaceId) -> Vec<Event> {
    let taken = seat.take_events(surface).into_iter();
    taken
        .map(|event| match event {
            SeatEvent::Event(event) => event,
            SeatEvent::CloseRequest => panic!("nobody closed {surface:?}"),
        })
        .collect()
}

fn names(events: &[Event]) -> Vec<&'static str> {
    events
        .iter()
        .map(|event| match event {
            Event::PointerMoved { .. } => "moved",
            Event::PointerPressed { .. } => "pressed",
            Event::PointerReleased { .. } => "released",
            Event::CursorLeft => "cursor-left",
            Event::DragOver { .. } => "drag-over",
            Event::DragLeft => "drag-left",
            Event::Dropped { .. } => "dropped",
            Event::DragEnded { .. } => "drag-ended",
            _ => "other",
        })
        .collect()
}

#[test]
fn without_a_drag_the_pointer_reaches_the_surface_it_is_over() {
    let seat = HeadlessSeat::new();
    seat.script([
        PointerStep::Press {
            surface: SOURCE,
            x: 1.0,
            y: 1.0,
            button: PointerButton::Primary,
            count: None,
        },
        PointerStep::Release,
    ]);
    assert_eq!(names(&take(&seat, SOURCE)), ["moved", "pressed"]);
    assert_eq!(names(&take(&seat, SOURCE)), ["released"]);
    assert!(take(&seat, SOURCE).is_empty());
    assert!(!seat.is_busy());
}

#[test]
fn a_drag_needs_the_button_still_held_on_the_surface_that_starts_it() {
    let seat = HeadlessSeat::new();
    assert!(!seat.start_drag(SOURCE, outgoing()));
    seat.script([PointerStep::Press {
        surface: SOURCE,
        x: 1.0,
        y: 1.0,
        button: PointerButton::Primary,
        count: None,
    }]);
    take(&seat, SOURCE);
    assert!(!seat.start_drag(TARGET, outgoing()));
    assert!(seat.start_drag(SOURCE, outgoing()));
    assert!(seat.is_dragging());
}

#[test]
fn a_drop_on_a_surface_that_answered_delivers_the_answered_type_and_tells_the_source() {
    let seat = HeadlessSeat::new();
    seat.script([PointerStep::Press {
        surface: SOURCE,
        x: 5.0,
        y: 5.0,
        button: PointerButton::Primary,
        count: None,
    }]);
    take(&seat, SOURCE);
    assert!(seat.start_drag(SOURCE, outgoing()));
    seat.script([
        PointerStep::Move {
            surface: TARGET,
            x: 20.0,
            y: 30.0,
        },
        PointerStep::Release,
    ]);
    assert_eq!(names(&take(&seat, SOURCE)), ["drag-over"]);
    assert_eq!(names(&take(&seat, SOURCE)), ["drag-left"]);
    let over = take(&seat, TARGET);
    assert_eq!(names(&over), ["drag-over"]);
    seat.answer_drag(
        TARGET,
        Some(DropAnswer {
            mime: MimeType::TEXT_PLAIN_UTF8,
            action: DropAction::Copy,
        }),
    );
    take(&seat, SOURCE);
    let dropped = take(&seat, TARGET);
    assert_eq!(
        dropped,
        [Event::Dropped {
            x: 20.0,
            y: 30.0,
            data: DroppedData {
                mime: MimeType::TEXT_PLAIN_UTF8,
                bytes: std::sync::Arc::from(b"words".as_slice()),
                action: DropAction::Copy,
            },
        }]
    );
    assert_eq!(
        take(&seat, SOURCE),
        [Event::DragEnded {
            outcome: DragOutcome::Dropped(DropAction::Copy),
        }]
    );
    assert!(!seat.is_dragging());
}

#[test]
fn a_drop_over_nothing_that_answered_cancels_the_drag() {
    let seat = HeadlessSeat::new();
    seat.script([PointerStep::Press {
        surface: SOURCE,
        x: 5.0,
        y: 5.0,
        button: PointerButton::Primary,
        count: None,
    }]);
    take(&seat, SOURCE);
    assert!(seat.start_drag(SOURCE, outgoing()));
    seat.script([PointerStep::Leave, PointerStep::Release]);
    assert_eq!(names(&take(&seat, SOURCE)), ["drag-over"]);
    assert_eq!(names(&take(&seat, SOURCE)), ["drag-left"]);
    assert_eq!(
        take(&seat, SOURCE),
        [Event::DragEnded {
            outcome: DragOutcome::Canceled,
        }]
    );
}

#[test]
fn a_step_waits_until_every_surface_it_reached_has_handled_it() {
    let seat = HeadlessSeat::new();
    seat.script([
        PointerStep::Move {
            surface: TARGET,
            x: 1.0,
            y: 1.0,
        },
        PointerStep::Move {
            surface: SOURCE,
            x: 1.0,
            y: 1.0,
        },
    ]);
    assert!(take(&seat, SOURCE).is_empty());
    assert!(take(&seat, SOURCE).is_empty());
    assert_eq!(names(&take(&seat, TARGET)), ["moved"]);
    assert_eq!(names(&take(&seat, TARGET)), ["cursor-left"]);
    assert_eq!(names(&take(&seat, SOURCE)), ["moved"]);
}

#[test]
fn typed_text_comes_a_key_at_a_time_with_line_breaks_and_tabs_as_their_keys() {
    let seat = HeadlessSeat::new();
    seat.script([KeyStep::Type {
        surface: SOURCE,
        text: String::from("a\n\t"),
    }]);
    let pressed: Vec<Key> = take(&seat, SOURCE)
        .into_iter()
        .filter_map(|event| match event {
            Event::KeyPressed(KeyPress { key, .. }) => Some(key),
            _ => None,
        })
        .collect();
    assert_eq!(
        pressed,
        [
            Key::Char('a'),
            Key::Named(NamedKey::Enter),
            Key::Named(NamedKey::Tab)
        ]
    );
}

#[test]
fn a_key_goes_down_and_up_under_the_modifiers_held_until_they_are_let_go() {
    let shift = ModifiersState {
        is_shift: true,
        ..ModifiersState::default()
    };
    let press = KeyStep::Press {
        surface: SOURCE,
        key: Key::Char('A'),
    };
    let seat = HeadlessSeat::new();
    seat.script([
        KeyStep::Hold {
            surface: SOURCE,
            modifiers: shift,
        },
        press.clone(),
        KeyStep::Hold {
            surface: SOURCE,
            modifiers: ModifiersState::default(),
        },
        press,
    ]);
    let mut heard = Vec::new();
    while seat.is_busy() {
        heard.extend(take(&seat, SOURCE));
    }
    let key = Key::Char('A');
    let struck = |modifiers| {
        [
            Event::ModifiersChanged { modifiers },
            Event::KeyPressed(KeyPress::typed(key.clone()).with_modifiers(modifiers)),
            Event::KeyReleased {
                key: key.clone(),
                modifiers,
            },
        ]
    };
    let expected = [struck(shift), struck(ModifiersState::default())].concat();
    assert_eq!(format!("{heard:?}"), format!("{expected:?}"));
}

#[test]
fn a_finger_lifts_where_it_landed_beside_the_mouse() {
    let seat = HeadlessSeat::new();
    seat.script([
        SeatStep::from(FingerStep::Land {
            surface: SOURCE,
            x: 3.0,
            y: 4.0,
        }),
        PointerStep::Move {
            surface: SOURCE,
            x: 9.0,
            y: 9.0,
        }
        .into(),
        FingerStep::Lift.into(),
    ]);
    let mut heard = Vec::new();
    while seat.is_busy() {
        heard.extend(take(&seat, SOURCE));
    }
    assert_eq!(names(&heard), ["pressed", "moved", "released"]);
    assert!(
        matches!(
            heard[2],
            Event::PointerReleased {
                x: 3.0,
                y: 4.0,
                source: PointerSource::Touch { .. },
                ..
            }
        ),
        "{:?}",
        heard[2]
    );
}

#[test]
fn a_finger_slides_over_the_surface_it_landed_on() {
    let seat = HeadlessSeat::new();
    seat.script([
        FingerStep::Move { x: 1.0, y: 1.0 },
        FingerStep::Land {
            surface: SOURCE,
            x: 3.0,
            y: 4.0,
        },
        FingerStep::Move { x: 3.0, y: 40.0 },
        FingerStep::Lift,
    ]);
    let mut heard = Vec::new();
    while seat.is_busy() {
        heard.extend(take(&seat, SOURCE));
    }
    assert_eq!(names(&heard), ["pressed", "moved", "released"]);
    let slid = Event::PointerMoved {
        x: 3.0,
        y: 40.0,
        source: PointerSource::Touch { id: 0 },
    };
    assert_eq!(heard[1], slid);
    assert!(
        matches!(
            heard[2],
            Event::PointerReleased {
                x: 3.0,
                y: 40.0,
                ..
            }
        ),
        "{:?}",
        heard[2]
    );
}

#[test]
fn the_wheel_turns_where_it_is_said_and_moves_no_pointer() {
    let seat = HeadlessSeat::new();
    let delta = ScrollDelta::Lines { x: 0.0, y: -2.0 };
    seat.script([PointerStep::Turn {
        surface: SOURCE,
        x: 5.0,
        y: 6.0,
        delta: delta.clone(),
    }]);
    let turned = Event::Scrolled {
        delta,
        x: 5.0,
        y: 6.0,
        delivery: Delivery::Direct,
    };
    assert_eq!(take(&seat, SOURCE), [turned]);
}
