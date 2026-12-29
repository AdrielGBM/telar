use std::borrow::Cow;
use std::cell::RefCell;
use std::rc::Rc;

use geometry_core::Size;
use layout_core::LayoutStyle;
use platform_core::{
    Chord, ConsumedKeys, Event, Key, KeyPress, KeySequence, KeyboardConvention, ModifiersState,
    NamedKey,
};
use renderer_core::RectStyle;

use crate::context::reset_layout_runtime;
use crate::focus::{self, FocusId, Role};
use crate::{
    CommandBinding, CommandScope, ComponentList, DeclaredCommand, EventResult, LayoutItem,
    StyledContainer, WindowRoot, box_item, commands_from, set_surface_size,
};

#[derive(Clone, PartialEq)]
/// A command made as a test runs, with one shortcut.
pub(crate) struct Named {
    pub(crate) name: &'static str,
    pub(crate) keys: &'static str,
}

impl DeclaredCommand for Named {
    fn name(&self) -> Cow<'static, str> {
        self.name.into()
    }

    fn label(&self) -> String {
        self.name.to_string()
    }

    fn keys(&self) -> Vec<KeySequence> {
        vec![KeySequence::parse(self.keys).expect("the keys of a test")]
    }
}

/// The commands that ran, by name, in the order they did.
pub(crate) type Ran = Rc<RefCell<Vec<&'static str>>>;

/// The command `name` on `keys`, bound with `scope`, which says in `ran` that it ran.
pub(crate) fn bound(
    scope: CommandScope,
    name: &'static str,
    keys: &'static str,
    ran: &Ran,
) -> CommandBinding<Named> {
    let ran = Rc::clone(ran);
    commands_from(
        scope,
        move || vec![Named { name, keys }],
        move |command: Named| ran.borrow_mut().push(command.name),
    )
}

const SIDE: f32 = 200.0;

pub(crate) fn boxed(children: Vec<Box<dyn LayoutItem>>) -> StyledContainer {
    StyledContainer::new(
        LayoutStyle::new().flex_column(),
        |_| RectStyle::default(),
        children,
    )
    .unwrap()
}

/// A button, and the id it holds focus by.
pub(crate) fn button() -> (Box<dyn LayoutItem>, FocusId) {
    let button = StyledContainer::new(
        LayoutStyle::new().width(40.0).height(20.0),
        |_| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .stop(Role::Button);
    let id = button.focus_id().expect("a button holds focus");
    (box_item(button), id)
}

pub(crate) fn fresh() -> Ran {
    reset_layout_runtime();
    focus::clear();
    Ran::default()
}

/// `content` as the whole of a window, laid out.
pub(crate) fn window(content: StyledContainer) -> ComponentList {
    set_surface_size(Size::new(SIDE, SIDE));
    let mut tree = ComponentList::new(WindowRoot::new(box_item(content)));
    tree.on_event(&Event::WindowResized {
        width: SIDE as u32,
        height: SIDE as u32,
    });
    crate::relayout_if_dirty();
    tree
}

/// Offers `press` to the window as its runner does, the layers over the page first.
pub(crate) fn send(tree: &mut ComponentList, press: KeyPress) -> EventResult {
    let event = Event::KeyPressed(press);
    match crate::dispatch_overlays(&event) {
        EventResult::Ignored => tree.on_event(&event),
        handled => handled,
    }
}

pub(crate) fn letter(c: char) -> KeyPress {
    KeyPress::typed(Key::Char(c))
}

pub(crate) fn ctrl(c: char) -> KeyPress {
    letter(c).with_modifiers(ModifiersState {
        is_ctrl: true,
        ..ModifiersState::default()
    })
}

pub(crate) fn named(key: NamedKey) -> KeyPress {
    KeyPress::typed(Key::Named(key))
}

pub(crate) fn taken(ran: &Ran) -> Vec<&'static str> {
    std::mem::take(&mut ran.borrow_mut())
}

pub(crate) fn keys_of(text: &str) -> ConsumedKeys {
    text.parse::<Chord>()
        .expect("a chord")
        .consumed_keys(KeyboardConvention::Pc)
}
