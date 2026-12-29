use std::collections::HashSet;
use std::fmt::Debug;
use std::num::{NonZeroU32, NonZeroU64};
use std::sync::Arc;

use geometry_core::{Insets, Rect};
use wire_core::{Wire, WireError, decode, encode};

use crate::{
    AccessAction, AccessAudit, AccessId, AccessNode, AccessRule, AccessSeverity, AccessViolation,
    ActionSupport, ActivatedBy, AppAttention, AppId, Axis, ColorScheme, Connection, CurrentKind,
    Cursor, Delivery, Destination, DocumentSelection, DragActions, DragData, DragIcon, DragOutcome,
    DropAction, DropAnswer, DroppedData, ElementId, Event, FocusId, FollowedBy, FullscreenMode,
    HasPopup, HistoryStep, HistoryUpdate, Ime, ImeTarget, Key, KeyPosition, KeyPress,
    KeyboardConvention, Link, LinkOpening, LocalDate, Location, MimeType, ModifiersState, NamedKey,
    NumericValue, OutgoingDrag, PointerButton, PointerHover, PointerSource, PressCount, Role,
    ScrollDelta, SetPosition, SortDirection, SurfaceKey, SystemPreferences, TextDeletion, TextKind,
    TextPlace, TextScale, TextSelection, TextWay, Toggled, Value, WindowCommand, WindowConfig,
    WindowEdge, WindowPosition,
};

fn round_trip<T: Wire + PartialEq + Debug>(value: T) {
    assert_eq!(decode::<T>(&encode(&value)), Ok(value));
}

fn every_tag_decodes_to_a_value_of_its_own<T: Wire + PartialEq + Debug + Clone>(
    count: u8,
    of: &'static str,
) -> Vec<T> {
    let values: Vec<T> = (0..count).map(|tag| decode::<T>(&[tag]).unwrap()).collect();
    for (index, value) in values.iter().enumerate() {
        round_trip(value.clone());
        assert!(!values[..index].contains(value), "{value:?} has two tags");
    }
    assert_eq!(
        decode::<T>(&[count]),
        Err(WireError::Tag { of, tag: count })
    );
    values
}

fn modifiers() -> ModifiersState {
    ModifiersState {
        is_shift: true,
        is_ctrl: false,
        is_alt: true,
        is_meta: false,
    }
}

fn preferences() -> SystemPreferences {
    SystemPreferences {
        color_scheme: Some(ColorScheme::Dark),
        reduced_motion: Some(true),
        high_contrast: None,
        locales: vec![
            semantics_core::locale_tag!("es-CL"),
            semantics_core::locale_tag!("en"),
        ],
        regional: "ca-persian-fw-sat-hc-h23-nu-arabext"
            .parse()
            .expect("regional preferences"),
        text_scale: TextScale::new(1.25).expect("a scale above zero"),
        today: LocalDate::new(2024, 2, 29),
    }
}

fn history() -> Vec<Location> {
    vec![
        Location::root(),
        Location::from_segments(["docs"]).with_fragment("intro"),
    ]
}

fn every_event() -> Vec<Event> {
    vec![
        Event::WindowResized {
            width: 800,
            height: 600,
        },
        Event::FocusChanged { is_focused: true },
        Event::CursorEntered,
        Event::CursorLeft,
        Event::ScaleFactorChanged { scale_factor: 1.25 },
        Event::KeyPressed(
            KeyPress::typed(Key::Char('†'))
                .with_modifiers(modifiers())
                .with_unmodified(Key::Char('t'))
                .with_position(KeyPosition::KeyT)
                .repeated(),
        ),
        Event::KeyPressed(
            KeyPress::typed(Key::Named(NamedKey::NumpadEnter))
                .with_delivery(Delivery::Document)
                .through_alt_graph(),
        ),
        Event::KeyReleased {
            key: Key::Named(NamedKey::Escape),
            modifiers: modifiers(),
        },
        Event::Ime(Ime::Enabled),
        Event::Ime(Ime::Preedit {
            text: "かな".into(),
            cursor: Some(0..3),
        }),
        Event::Ime(Ime::Preedit {
            text: String::new(),
            cursor: None,
        }),
        Event::Ime(Ime::Commit("仮名".into())),
        Event::Ime(Ime::Disabled),
        Event::ModifiersChanged {
            modifiers: modifiers(),
        },
        Event::PointerMoved {
            x: 1.5,
            y: -2.5,
            source: PointerSource::Mouse,
        },
        Event::PointerPressed {
            x: 3.0,
            y: 4.0,
            button: PointerButton::Primary,
            source: PointerSource::Touch { id: 7 },
            count: None,
        },
        Event::PointerPressed {
            x: 3.0,
            y: 4.0,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            count: Some(PressCount::TWO),
        },
        Event::PointerReleased {
            x: 3.0,
            y: 4.0,
            button: PointerButton::Auxiliary,
            source: PointerSource::Mouse,
            delivery: Delivery::Direct,
        },
        Event::PointerReleased {
            x: 3.0,
            y: 4.0,
            button: PointerButton::Primary,
            source: PointerSource::Touch { id: 7 },
            delivery: Delivery::Document,
        },
        Event::Scrolled {
            delta: ScrollDelta::Lines { x: 0.0, y: -1.0 },
            x: 10.0,
            y: 20.0,
            delivery: Delivery::Direct,
        },
        Event::Scrolled {
            delta: ScrollDelta::Pixels { x: 4.5, y: 0.0 },
            x: 0.0,
            y: 0.0,
            delivery: Delivery::Document,
        },
        Event::BoxScrolled {
            box_id: ElementId(42),
            x: 0.0,
            y: 120.0,
        },
        Event::ScrollEnded { x: 5.0, y: 6.0 },
        Event::BoxFocused {
            box_id: ElementId(3),
        },
        Event::FocusLeftBoxes,
        Event::BoxActivated {
            box_id: ElementId(4),
            followed_by: FollowedBy::App(LinkOpening::InPlace),
            by: ActivatedBy::Pointer(PressCount::THREE),
        },
        Event::BoxActivated {
            box_id: ElementId(4),
            followed_by: FollowedBy::App(LinkOpening::InPlace),
            by: ActivatedBy::Key,
        },
        Event::BoxActivated {
            box_id: ElementId(4),
            followed_by: FollowedBy::App(LinkOpening::InPlace),
            by: ActivatedBy::Reader,
        },
        Event::RunActivated {
            box_id: ElementId(5),
            run: 2,
            followed_by: FollowedBy::Surface,
        },
        Event::RunFocused {
            box_id: ElementId(5),
            run: 2,
        },
        Event::InSurface {
            surface: key(9),
            event: Box::new(Event::InSurface {
                surface: key(10),
                event: Box::new(Event::AccessAction {
                    id: own(11),
                    action: AccessAction::Activate,
                }),
            }),
        },
        Event::AccessAction {
            id: own(12),
            action: AccessAction::Focus,
        },
        Event::AccessAction {
            id: own(13),
            action: AccessAction::Increment,
        },
        Event::AccessAction {
            id: own(13),
            action: AccessAction::Decrement,
        },
        Event::AccessAction {
            id: own(14),
            action: AccessAction::SetValue(Value::Text("añil".into())),
        },
        Event::AccessAction {
            id: own(14),
            action: AccessAction::ScrollIntoView,
        },
        Event::AccessAction {
            id: own(14),
            action: AccessAction::SetSelection(TextSelection {
                anchor: 4,
                focus: 1,
            }),
        },
        Event::SelectionMoved {
            selection: TextSelection {
                anchor: 2,
                focus: 2,
            },
        },
        Event::Paste {
            text: "line one\nline two".into(),
        },
        Event::Delete {
            deletion: TextDeletion::Word(TextWay::Back),
        },
        Event::Delete {
            deletion: TextDeletion::Selection,
        },
        Event::DocumentSelected { selection: None },
        Event::DocumentSelected {
            selection: Some(DocumentSelection {
                start: TextPlace {
                    box_id: ElementId(5),
                    byte: Some(3),
                },
                end: TextPlace {
                    box_id: ElementId(6),
                    byte: None,
                },
            }),
        },
        Event::Copy,
        Event::SafeAreaChanged {
            insets: Insets::new(44.0, 0.0, 34.0, 0.0),
        },
        Event::SystemPreferencesChanged {
            preferences: preferences(),
        },
        Event::PointerHoverChanged {
            hover: PointerHover::Available,
        },
        Event::PointerHoverChanged {
            hover: PointerHover::Unavailable,
        },
        Event::AppAttentionChanged {
            attention: AppAttention::Visible,
        },
        Event::ConnectionChanged {
            connection: Connection::Offline,
        },
        Event::LocationChanged { history: history() },
        Event::DragOver {
            x: 12.5,
            y: 40.0,
            offer: outgoing_drag().offer(),
        },
        Event::DragLeft,
        Event::Dropped {
            x: 3.0,
            y: 4.0,
            data: DroppedData {
                mime: MimeType::TEXT_PLAIN_UTF8,
                bytes: Arc::from(b"p\xc3\xa1rrafo".as_slice()),
                action: DropAction::Copy,
            },
        },
        Event::DragEnded {
            outcome: DragOutcome::NotStarted,
        },
        Event::DragEnded {
            outcome: DragOutcome::Canceled,
        },
        Event::DragEnded {
            outcome: DragOutcome::Dropped(DropAction::Move),
        },
    ]
}

fn outgoing_drag() -> OutgoingDrag {
    OutgoingDrag::new(
        DragData::new()
            .with(
                MimeType::from_static("application/x-token"),
                b"\x01\x02".as_slice(),
            )
            .with_text("p\u{e1}rrafo"),
        DragActions::CopyOrMove,
    )
    .with_icon(
        DragIcon::new(vec![0u8, 1, 2, 3], 1, 1)
            .unwrap()
            .at_scale(2)
            .held_at(-1, 3),
    )
}

#[test]
fn every_event_round_trips() {
    let events = every_event();
    let mut tags = HashSet::new();
    for event in events {
        tags.insert(encode(&event)[0]);
        round_trip(event);
    }
    assert_eq!(tags.len(), 37);
    assert_eq!(
        decode::<Event>(&[38]),
        Err(WireError::Tag {
            of: "Event",
            tag: 38
        })
    );
}

#[test]
fn every_named_key_has_a_tag_of_its_own() {
    every_tag_decodes_to_a_value_of_its_own::<NamedKey>(57, "NamedKey");
}

#[test]
fn every_key_position_has_a_tag_of_its_own() {
    every_tag_decodes_to_a_value_of_its_own::<KeyPosition>(47, "KeyPosition");
}

#[test]
fn every_pointer_button_hover_and_cursor_has_a_tag_of_its_own() {
    every_tag_decodes_to_a_value_of_its_own::<PointerButton>(3, "PointerButton");
    every_tag_decodes_to_a_value_of_its_own::<PointerHover>(2, "PointerHover");
    every_tag_decodes_to_a_value_of_its_own::<Cursor>(15, "Cursor");
}

#[test]
fn every_attention_and_connection_has_a_tag_of_its_own() {
    every_tag_decodes_to_a_value_of_its_own::<AppAttention>(3, "AppAttention");
    every_tag_decodes_to_a_value_of_its_own::<Connection>(3, "Connection");
}

#[test]
fn surface_conventions_round_trip() {
    round_trip(crate::SurfaceConventions::default());
    round_trip(crate::SurfaceConventions {
        grid: geometry_core::LayoutGrid::new(8.0, 16.0).expect("a positive, finite step"),
        keyboard: KeyboardConvention::Pc,
        smooth_wheel: false,
        reserved_keys: crate::ConsumedKeys::TAB.chord(crate::ChordModifiers::CTRL),
        focus_boundary: crate::FocusBoundary::Release,
        reads_elements: true,
        scrolls_content: false,
        selects_text: true,
    });
}

#[test]
fn system_preferences_round_trip_known_and_unknown() {
    round_trip(preferences());
    round_trip(SystemPreferences::default());
    round_trip(SystemPreferences {
        color_scheme: Some(ColorScheme::Light),
        ..SystemPreferences::default()
    });
}

fn every_window_command() -> Vec<WindowCommand> {
    let mut commands = vec![
        WindowCommand::Drag,
        WindowCommand::SetDecorations(false),
        WindowCommand::Minimize,
        WindowCommand::ToggleMaximize,
        WindowCommand::SetMaximized(true),
        WindowCommand::Close,
        WindowCommand::HoldUnload(true),
        WindowCommand::SetBackHandled(true),
        WindowCommand::SetTitle("Título".into()),
        WindowCommand::Focus,
        WindowCommand::SetCursor(Cursor::Grabbing),
        WindowCommand::Navigate(HistoryUpdate {
            step: HistoryStep::Push(2),
            history: history(),
        }),
        WindowCommand::Navigate(HistoryUpdate {
            step: HistoryStep::Replace,
            history: Vec::new(),
        }),
        WindowCommand::Navigate(HistoryUpdate {
            step: HistoryStep::Back(1),
            history: history(),
        }),
        WindowCommand::Navigate(HistoryUpdate {
            step: HistoryStep::Stay,
            history: history(),
        }),
        WindowCommand::Navigate(HistoryUpdate {
            step: HistoryStep::Visit(2),
            history: history(),
        }),
    ];
    commands.extend([
        WindowCommand::StartDrag(outgoing_drag()),
        WindowCommand::StartDrag(OutgoingDrag::new(DragData::new(), DragActions::Move)),
        WindowCommand::AcceptDrop(DropAnswer {
            mime: MimeType::TEXT_MARKDOWN,
            action: DropAction::Copy,
        }),
        WindowCommand::ShowDragIcon(false),
    ]);
    commands.extend(WindowEdge::ALL.map(WindowCommand::DragResize));
    commands
}

#[test]
fn every_window_command_round_trips() {
    for command in every_window_command() {
        round_trip(command);
    }
}

fn window_configs() -> [WindowConfig; 3] {
    [
        WindowConfig::default(),
        WindowConfig {
            title: Some("Editor".into()),
            app_id: Some(AppId::parse("org.example.Editor").unwrap()),
            width: 1280,
            height: 720,
            min_size: Some((320, 240)),
            max_size: Some((4096, 2160)),
            is_resizable: false,
            has_decorations: false,
            is_transparent: true,
            fullscreen: FullscreenMode::Borderless,
            position: WindowPosition::At(-10, 20),
            is_always_on_top: true,
        },
        WindowConfig {
            fullscreen: FullscreenMode::Exclusive,
            ..WindowConfig::default()
        },
    ]
}

#[test]
fn a_window_config_round_trips_in_every_shape() {
    for config in window_configs() {
        let read = decode::<WindowConfig>(&encode(&config)).unwrap();
        assert_eq!(format!("{read:?}"), format!("{config:?}"));
    }
}

#[test]
fn the_field_taking_text_and_the_keyboard_convention_round_trip() {
    round_trip(ImeTarget {
        field: AccessId {
            surface: NonZeroU64::new(9).map(SurfaceKey),
            id: FocusId(77),
        },
        caret: Rect::new(10.0, 20.0, 1.0, 18.0),
        secret: true,
        kind: TextKind::Email,
        multiline: false,
    });
    round_trip(Some(ImeTarget {
        field: AccessId::own(FocusId(1)),
        caret: Rect::new(0.0, 0.0, 0.0, 0.0),
        secret: false,
        kind: TextKind::Number,
        multiline: true,
    }));
    round_trip(None::<ImeTarget>);
    round_trip(KeyboardConvention::Mac);
    round_trip(KeyboardConvention::Pc);
}

fn own(id: u64) -> AccessId {
    AccessId::own(FocusId(id))
}

fn key(key: u64) -> SurfaceKey {
    SurfaceKey(std::num::NonZeroU64::new(key).unwrap())
}

fn node() -> AccessNode {
    AccessNode {
        role_description: Some(String::from("carousel")),
        id: Some(own(4)),
        origin: crate::AccessOrigin {
            surface: None,
            element: Some(semantics_core::ElementId(12)),
            part: crate::AccessPart::Whole,
            nth: 0,
        },
        parent: Some(0),
        role: Role::TreeItem,
        name: "Fila".into(),
        rect: Rect::new(1.0, 2.0, 3.0, 4.0),
        focused: true,
        enabled: false,
        toggled: Some(Toggled::Mixed),
        value: Some(Value::Number {
            reading: NumericValue::new(0.0..=10.0, 5.0).expect("a reading within its range"),
            text: Some("cinco".into()),
        }),
        description: Some("Abre la sección".into()),
        invalid: true,
        required: true,
        readonly: true,
        busy: true,
        lang: Some(semantics_core::locale_tag!("es")),
        direction: Some(semantics_core::Direction::Rtl),
        orientation: Some(Axis::Horizontal),
        expanded: Some(false),
        checked: Some(Toggled::On),
        position: Some(SetPosition {
            level: NonZeroU32::new(2).unwrap(),
            position: NonZeroU32::MIN,
            size: NonZeroU32::new(9).unwrap(),
        }),
        active_descendant: Some(own(6)),
        controls: Some(AccessId {
            surface: Some(key(2)),
            id: FocusId(7),
        }),
        has_popup: Some(HasPopup::Menu),
        keyboard_shortcut: Some("Control+Shift+Z".into()),
        sort: Some(SortDirection::Ascending),
        multiselectable: true,
        current: Some(CurrentKind::Page),
        modal: true,
        selection: Some(TextSelection {
            anchor: 3,
            focus: 0,
        }),
        line_starts: vec![5, 12],
        supports: ActionSupport {
            step: true,
            set_value: false,
            set_selection: true,
        },
        utterance: Some(crate::Utterance::from_count(7)),
        silent: true,
    }
}

fn audit() -> AccessAudit {
    AccessAudit {
        nodes: vec![
            AccessNode {
                role_description: None,
                id: None,
                origin: crate::AccessOrigin {
                    surface: None,
                    element: Some(semantics_core::ElementId(12)),
                    part: crate::AccessPart::Whole,
                    nth: 0,
                },
                parent: None,
                role: Role::Label,
                name: String::new(),
                rect: Rect::new(0.0, 0.0, 10.0, 10.0),
                focused: false,
                enabled: true,
                toggled: None,
                value: None,
                description: None,
                invalid: false,
                required: false,
                readonly: false,
                busy: false,
                lang: None,
                direction: None,
                orientation: None,
                expanded: None,
                checked: None,
                position: None,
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
            },
            node(),
            AccessNode {
                role: Role::Link(Link::to(Destination::page_anchor("intro"))),
                current: Some(CurrentKind::Location),
                ..node()
            },
        ],
        violations: AccessRule::ALL
            .into_iter()
            .map(|rule| AccessViolation::new(rule, format!("{rule} found"), None))
            .chain([AccessViolation::new(
                AccessRule::Contrast,
                "low",
                Some(Rect::new(1.0, 1.0, 2.0, 2.0)),
            )])
            .collect(),
    }
}

#[test]
fn an_access_audit_round_trips_with_every_rule() {
    round_trip(audit());
    round_trip(AccessAudit::default());
    round_trip(AccessSeverity::Warning);
    round_trip(AccessSeverity::Error);
}

fn put_each<T: Wire>(bytes: &mut Vec<u8>, values: impl IntoIterator<Item = T>) {
    for value in values {
        bytes.extend(encode(&value));
    }
}

#[test]
fn the_bytes_of_every_platform_value_are_pinned_to_the_wire_version() {
    let mut bytes = Vec::new();
    put_each(&mut bytes, every_event());
    put_each(
        &mut bytes,
        [
            NamedKey::Enter,
            NamedKey::Backspace,
            NamedKey::Escape,
            NamedKey::Tab,
            NamedKey::Delete,
            NamedKey::Home,
            NamedKey::End,
            NamedKey::PageUp,
            NamedKey::PageDown,
            NamedKey::ArrowUp,
            NamedKey::ArrowDown,
            NamedKey::ArrowLeft,
            NamedKey::ArrowRight,
            NamedKey::F1,
            NamedKey::F2,
            NamedKey::F3,
            NamedKey::F4,
            NamedKey::F5,
            NamedKey::F6,
            NamedKey::F7,
            NamedKey::F8,
            NamedKey::F9,
            NamedKey::F10,
            NamedKey::F11,
            NamedKey::F12,
            NamedKey::F13,
            NamedKey::F14,
            NamedKey::F15,
            NamedKey::F16,
            NamedKey::F17,
            NamedKey::F18,
            NamedKey::F19,
            NamedKey::F20,
            NamedKey::F21,
            NamedKey::F22,
            NamedKey::F23,
            NamedKey::F24,
            NamedKey::Space,
            NamedKey::Insert,
            NamedKey::CapsLock,
            NamedKey::ContextMenu,
            NamedKey::Numpad0,
            NamedKey::Numpad1,
            NamedKey::Numpad2,
            NamedKey::Numpad3,
            NamedKey::Numpad4,
            NamedKey::Numpad5,
            NamedKey::Numpad6,
            NamedKey::Numpad7,
            NamedKey::Numpad8,
            NamedKey::Numpad9,
            NamedKey::NumpadAdd,
            NamedKey::NumpadSubtract,
            NamedKey::NumpadMultiply,
            NamedKey::NumpadDivide,
            NamedKey::NumpadDecimal,
            NamedKey::NumpadEnter,
        ],
    );
    put_each(
        &mut bytes,
        [
            Cursor::Default,
            Cursor::Pointer,
            Cursor::Crosshair,
            Cursor::Grab,
            Cursor::Grabbing,
            Cursor::ColResize,
            Cursor::RowResize,
            Cursor::EwResize,
            Cursor::NsResize,
            Cursor::NwseResize,
            Cursor::NeswResize,
            Cursor::Move,
            Cursor::Text,
            Cursor::NotAllowed,
            Cursor::Wait,
        ],
    );
    put_each(
        &mut bytes,
        [
            WindowEdge::North,
            WindowEdge::South,
            WindowEdge::East,
            WindowEdge::West,
            WindowEdge::NorthEast,
            WindowEdge::NorthWest,
            WindowEdge::SouthEast,
            WindowEdge::SouthWest,
        ],
    );
    put_each(
        &mut bytes,
        [
            AccessRule::UnnamedControl,
            AccessRule::SymbolOnlyName,
            AccessRule::UnnamedPicture,
            AccessRule::Contrast,
            AccessRule::TargetSize,
            AccessRule::HiddenFocusable,
            AccessRule::FocusOrder,
            AccessRule::MissingLang,
            AccessRule::UnnamedWidget,
            AccessRule::BoundaryContrast,
            AccessRule::FocusIndicator,
            AccessRule::MissingState,
            AccessRule::Structure,
            AccessRule::HeadingOrder,
            AccessRule::Landmark,
        ],
    );
    put_each(
        &mut bytes,
        [
            PointerButton::Primary,
            PointerButton::Secondary,
            PointerButton::Auxiliary,
        ],
    );
    put_each(&mut bytes, [ColorScheme::Light, ColorScheme::Dark]);
    put_each(
        &mut bytes,
        [
            FullscreenMode::Disabled,
            FullscreenMode::Borderless,
            FullscreenMode::Exclusive,
        ],
    );
    put_each(
        &mut bytes,
        [KeyboardConvention::Mac, KeyboardConvention::Pc],
    );
    put_each(&mut bytes, [AccessSeverity::Warning, AccessSeverity::Error]);
    put_each(&mut bytes, every_window_command());
    put_each(&mut bytes, window_configs());
    put_each(&mut bytes, [SystemPreferences::default(), preferences()]);
    put_each(
        &mut bytes,
        [
            Some(ImeTarget {
                field: AccessId {
                    surface: NonZeroU64::new(9).map(SurfaceKey),
                    id: FocusId(77),
                },
                caret: Rect::new(10.0, 20.0, 1.0, 18.0),
                secret: true,
                kind: TextKind::Text,
                multiline: false,
            }),
            None,
        ],
    );
    put_each(&mut bytes, [audit(), AccessAudit::default()]);
    wire_core::assert_golden!("src/wire_golden/platform.hex", &bytes);
}

/// Every desktop's handles cross as themselves, and a handle no host that loads a guest has crosses as none rather than failing the frame.
#[test]
fn raw_handles_cross_as_themselves_or_as_none() {
    use std::num::{NonZeroIsize, NonZeroU32};
    use std::ptr::NonNull;

    use raw_window_handle::{
        AppKitDisplayHandle, AppKitWindowHandle, DrmDisplayHandle, DrmWindowHandle,
        GbmDisplayHandle, GbmWindowHandle, RawDisplayHandle, RawWindowHandle, UiKitWindowHandle,
        WaylandDisplayHandle, WaylandWindowHandle, Win32WindowHandle, WinRtWindowHandle,
        WindowsDisplayHandle, XcbDisplayHandle, XcbWindowHandle, XlibDisplayHandle,
        XlibWindowHandle,
    };

    use crate::guest::RawHandles;

    let pointer = NonNull::<u64>::dangling().cast();
    let mut xlib = XlibWindowHandle::new(42);
    xlib.visual_id = 7;
    let mut xcb = XcbWindowHandle::new(NonZeroU32::new(42).unwrap());
    xcb.visual_id = NonZeroU32::new(7);
    let mut win32 = Win32WindowHandle::new(NonZeroIsize::new(-3).unwrap());
    win32.hinstance = NonZeroIsize::new(9);
    let windows = [
        None,
        Some(RawWindowHandle::AppKit(AppKitWindowHandle::new(pointer))),
        Some(RawWindowHandle::Xlib(xlib)),
        Some(RawWindowHandle::Xcb(xcb)),
        Some(RawWindowHandle::Xcb(XcbWindowHandle::new(
            NonZeroU32::new(1).unwrap(),
        ))),
        Some(RawWindowHandle::Wayland(WaylandWindowHandle::new(pointer))),
        Some(RawWindowHandle::Drm(DrmWindowHandle::new(3))),
        Some(RawWindowHandle::Gbm(GbmWindowHandle::new(pointer))),
        Some(RawWindowHandle::Win32(win32)),
        Some(RawWindowHandle::WinRt(WinRtWindowHandle::new(pointer))),
    ];
    let displays = [
        None,
        Some(RawDisplayHandle::AppKit(AppKitDisplayHandle::new())),
        Some(RawDisplayHandle::Xlib(XlibDisplayHandle::new(
            Some(pointer),
            1,
        ))),
        Some(RawDisplayHandle::Xlib(XlibDisplayHandle::new(None, 0))),
        Some(RawDisplayHandle::Xcb(XcbDisplayHandle::new(
            Some(pointer),
            2,
        ))),
        Some(RawDisplayHandle::Wayland(WaylandDisplayHandle::new(
            pointer,
        ))),
        Some(RawDisplayHandle::Drm(DrmDisplayHandle::new(5))),
        Some(RawDisplayHandle::Gbm(GbmDisplayHandle::new(pointer))),
        Some(RawDisplayHandle::Windows(WindowsDisplayHandle::new())),
    ];
    for window in windows {
        for display in displays {
            round_trip(RawHandles { window, display });
        }
    }

    let phone = RawHandles {
        window: Some(RawWindowHandle::UiKit(UiKitWindowHandle::new(pointer))),
        display: None,
    };
    assert_eq!(
        decode::<RawHandles>(&encode(&phone)),
        Ok(RawHandles::default())
    );
}

#[test]
fn a_mime_type_that_is_not_type_slash_subtype_does_not_decode() {
    let mut w = wire_core::Writer::new();
    w.str("plain");
    assert_eq!(
        decode::<MimeType>(&w.into_vec()),
        Err(WireError::Invalid("MIME type"))
    );
}

#[test]
fn a_press_count_of_zero_does_not_decode() {
    assert_eq!(
        decode::<PressCount>(&encode(&0u8)),
        Err(WireError::Invalid("a press count of zero"))
    );
}

#[test]
fn every_drag_outcome_and_action_has_a_tag_of_its_own() {
    every_tag_decodes_to_a_value_of_its_own::<DropAction>(2, "DropAction");
    every_tag_decodes_to_a_value_of_its_own::<DragActions>(3, "DragActions");
}

#[test]
fn a_day_the_calendar_does_not_have_does_not_decode() {
    let mut w = wire_core::Writer::new();
    2023i32.put(&mut w);
    2u8.put(&mut w);
    29u8.put(&mut w);
    assert_eq!(
        decode::<LocalDate>(&w.into_vec()),
        Err(WireError::Invalid("a day the calendar does not have"))
    );
}

#[test]
fn an_event_sent_into_one_surface_after_another_without_end_is_refused() {
    let into = |event| Event::InSurface {
        surface: key(9),
        event: Box::new(event),
    };
    let event = (0..wire_core::MAX_DEPTH).fold(Event::CursorLeft, |event, _| into(event));
    round_trip(event.clone());
    assert_eq!(
        decode::<Event>(&encode(&into(event))),
        Err(WireError::TooDeep)
    );
    let spelled = encode(&into(Event::CursorLeft));
    let opened = &spelled[..spelled.len() - 1];
    assert_eq!(
        decode::<Event>(&opened.repeat(100_000)),
        Err(WireError::TooDeep)
    );
}
