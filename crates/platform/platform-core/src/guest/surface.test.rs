use geometry_core::Rect;

use super::*;
use crate::{AccessId, ConsumedKeys, Delivery, FocusId, Key, ModifiersState, NamedKey, Role};

fn field_node(focused: bool) -> AccessNode {
    AccessNode {
        role_description: None,
        id: Some(AccessId::own(crate::FocusId(7))),
        origin: crate::AccessOrigin {
            surface: None,
            element: None,
            part: crate::AccessPart::Words,
            nth: 0,
        },
        parent: None,
        role: Role::Button,
        name: "Field".to_owned(),
        rect: Rect::new(1.0, 2.0, 30.0, 10.0),
        focused,
        enabled: true,
        toggled: None,
        value: None,
        description: None,
        invalid: false,
        required: false,
        readonly: false,
        busy: false,
        orientation: None,
        expanded: None,
        checked: None,
        position: None,
        lang: None,
        direction: None,
        active_descendant: None,
        controls: None,
        has_popup: None,
        keyboard_shortcut: None,
        sort: None,
        multiselectable: false,
        current: None,
        modal: false,
        selection: None,
        line_starts: Vec::new(),
        supports: Default::default(),
        utterance: None,
        silent: false,
    }
}

/// A surface with one control, which holds focus once it arrives and lets it go on the second Tab.
#[derive(Default)]
struct Field {
    focused: bool,
    tabs: u32,
    actions: Vec<(AccessId, AccessAction)>,
}

impl ReportsSurface for Field {
    fn access_snapshot(&self) -> Vec<AccessNode> {
        vec![field_node(self.focused)]
    }

    fn perform_access_action(&mut self, id: AccessId, action: AccessAction) {
        self.actions.push((id, action));
    }

    fn ime_target(&self) -> Option<ImeTarget> {
        self.focused.then_some(ImeTarget {
            field: AccessId::own(FocusId(7)),
            caret: Rect::new(3.0, 2.0, 1.0, 10.0),
            secret: false,
            kind: crate::TextKind::Text,
            multiline: false,
        })
    }

    fn arrive(&mut self, _backwards: bool) -> bool {
        self.focused = true;
        true
    }

    fn tab(&mut self, key: &Event) -> bool {
        assert!(matches!(
            key,
            Event::KeyPressed {
                key: Key::Named(NamedKey::Tab),
                ..
            }
        ));
        self.tabs += 1;
        self.focused = self.tabs < 2;
        !self.focused
    }

    fn blur(&mut self) {
        self.focused = false;
    }

    fn holds_focus(&self) -> bool {
        self.focused
    }

    fn text_entry_focused(&self) -> bool {
        self.focused
    }

    fn kept_keys(&self) -> ConsumedKeys {
        match self.focused {
            true => ConsumedKeys::ENTER,
            false => ConsumedKeys::EMPTY,
        }
    }

    fn shortcut_keys(&self) -> ConsumedKeys {
        match self.focused {
            true => ConsumedKeys::character('k').chord(crate::ChordModifiers::CTRL),
            false => ConsumedKeys::EMPTY,
        }
    }

    fn overlaid_boxes(&self) -> Vec<Rect> {
        vec![Rect::new(0.0, 60.0, 120.0, 40.0)]
    }
}

const SERVED: SurfaceReport<Field> = SurfaceReport::serving();

fn tab() -> Vec<u8> {
    wire_core::encode(&Event::KeyPressed {
        key: Key::Named(NamedKey::Tab),
        modifiers: ModifiersState::default(),
        unmodified: None,
        delivery: Delivery::Direct,
    })
}

fn asks(entry: impl FnOnce(*mut bool) -> CallOutcome) -> bool {
    let mut answer = false;
    assert_eq!(entry(&mut answer).status(), CallOutcome::RETURNED);
    answer
}

fn reads<T: wire_core::Wire>(entry: impl FnOnce(*mut LentBytes<T>) -> CallOutcome) -> T {
    let mut lent = LentBytes::EMPTY;
    assert_eq!(entry(&mut lent).status(), CallOutcome::RETURNED);
    unsafe { lent.decode() }.expect("the answer reads back")
}

#[test]
fn every_answer_crosses_as_what_the_surface_said() {
    let surface = Handle::new(Field::default());
    unsafe {
        assert!(!asks(|holds| (SERVED.holds_focus)(surface, holds)));
        assert_eq!(
            reads::<Option<ImeTarget>>(|input| (SERVED.ime_target)(surface, input)),
            None
        );
        assert!(asks(|took| (SERVED.arrive)(surface, false, took)));
        assert!(asks(|holds| (SERVED.holds_focus)(surface, holds)));
        assert!(asks(|typing| (SERVED.text_entry_focused)(surface, typing)));
        assert_eq!(
            reads::<ConsumedKeys>(|keys| (SERVED.kept_keys)(surface, keys)),
            ConsumedKeys::ENTER
        );
        assert_eq!(
            reads::<ConsumedKeys>(|keys| (SERVED.shortcut_keys)(surface, keys)),
            ConsumedKeys::character('k').chord(crate::ChordModifiers::CTRL)
        );
        assert_eq!(
            reads::<Vec<Rect>>(|boxes| (SERVED.overlaid_boxes)(surface, boxes)),
            vec![Rect::new(0.0, 60.0, 120.0, 40.0)]
        );
        let nodes: Vec<AccessNode> = reads(|nodes| (SERVED.access_snapshot)(surface, nodes));
        assert_eq!(nodes.len(), 1);
        assert!(nodes[0].focused);
        assert_eq!(
            reads::<Option<ImeTarget>>(|input| (SERVED.ime_target)(surface, input))
                .map(|input| input.caret),
            Some(Rect::new(3.0, 2.0, 1.0, 10.0))
        );

        let key = tab();
        assert!(!asks(|left| (SERVED.tab)(
            surface,
            LentBytes::lend(&key),
            left
        )));
        assert!(asks(|left| (SERVED.tab)(
            surface,
            LentBytes::lend(&key),
            left
        )));
        assert!(!asks(|holds| (SERVED.holds_focus)(surface, holds)));

        let action = AccessAction::SetValue(crate::Value::Text("42".into()));
        let nested = AccessId {
            surface: Some(crate::SurfaceKey(std::num::NonZeroU64::new(3).unwrap())),
            id: crate::FocusId(7),
        };
        (SERVED.access_action)(
            surface,
            nested.to_bits(),
            LentBytes::lend(&wire_core::encode(&action)),
        );
        (SERVED.blur)(surface);
        assert_eq!(
            surface.get().actions,
            [(nested, action)],
            "a control of a nested surface crosses as the same id"
        );
        surface.release();
    }
}

#[test]
fn the_report_is_hashed_entry_by_entry_with_what_each_takes() {
    assert_eq!(
        SURFACE_REPORT_LAYOUT.size,
        11 * std::mem::size_of::<unsafe extern "C" fn() -> CallOutcome>()
    );
    assert_eq!(SURFACE_REPORT_LAYOUT.fields.len(), 11);
    assert!(
        SURFACE_REPORT_LAYOUT
            .fields
            .iter()
            .all(|(field, _)| field.contains(": fn(Handle"))
    );
    assert!(
        SURFACE_REPORT_LAYOUT
            .fields
            .iter()
            .any(|(field, _)| *field == "kept_keys: fn(Handle, *mut LentBytes<ConsumedKeys>, )"),
        "each entry is hashed with the signature it is declared with"
    );
}
