use std::borrow::Cow;
use std::cell::RefCell;
use std::rc::Rc;

use platform_core::KeySequence;

use crate::{CommandBinding, CommandScope, DeclaredCommand, commands_from};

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
