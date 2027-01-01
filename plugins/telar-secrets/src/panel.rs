//! What the devtools are told of the secrets a run asks for: which, and how that went, never what they are.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use telar::panels::{self, Entry, Kept, Log, Panel, PanelCell, PanelTone, View, Work};

use crate::SecretError;
use crate::secret::forget_key;
use crate::store::in_force;

/// What was asked of a secret.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Asked {
    Read,
    Keep,
    Forget,
}

impl Asked {
    pub(crate) fn task_name(self) -> &'static str {
        match self {
            Self::Read => "read a secret",
            Self::Keep => "keep a secret",
            Self::Forget => "forget a secret",
        }
    }

    fn told(self) -> &'static str {
        match self {
            Self::Read => "Read",
            Self::Keep => "Keep",
            Self::Forget => "Forget",
        }
    }
}

/// What is known of a secret from the last thing asked of it that was answered.
#[derive(Clone, Debug)]
enum Known {
    Asking,
    Kept,
    Nothing,
    Failed(SecretError),
}

impl Known {
    fn after(asked: Asked, error: Option<&SecretError>) -> Self {
        match (asked, error) {
            (Asked::Read | Asked::Keep, None) => Self::Kept,
            (Asked::Forget, None) | (_, Some(SecretError::NothingKept)) => Self::Nothing,
            (_, Some(error)) => Self::Failed(error.clone()),
        }
    }

    fn tone(&self) -> PanelTone {
        match self {
            Self::Asking => PanelTone::Info,
            Self::Kept => PanelTone::Success,
            Self::Nothing => PanelTone::Neutral,
            Self::Failed(SecretError::Refused) => PanelTone::Warning,
            Self::Failed(_) => PanelTone::Danger,
        }
    }

    fn told(&self) -> PanelCell {
        let said = match self {
            Self::Asking => "asking the system".to_owned(),
            Self::Kept => "kept".to_owned(),
            Self::Nothing => "nothing kept".to_owned(),
            Self::Failed(error) => error.to_string(),
        };
        PanelCell::state(said, self.tone())
    }
}

type Secrets = Rc<RefCell<BTreeMap<&'static str, Known>>>;

struct SecretsPanel {
    secrets: Kept<Secrets>,
}

impl Panel for SecretsPanel {
    fn title(&self) -> String {
        "Secrets".to_owned()
    }

    fn describe(&self, view: &mut View) {
        view.fact("Kept in", in_force().store.name());
        self.secrets.read(|secrets| {
            view.table(["Secret", "State"], |rows| {
                for (&key, known) in secrets.borrow().iter() {
                    rows.row(key, [key.into(), known.told()])
                        .button("Forget", move || drop(forget_key(key)))
                        .disabled(matches!(known, Known::Nothing));
                }
            });
        });
    }
}

#[derive(Clone)]
struct Registered {
    log: Log,
    secrets: Kept<Secrets>,
}

telar::dropless_thread_local! {
    static REGISTERED: released Option<Registered> = const { None };
}

fn registered() -> Registered {
    let known = REGISTERED.with(|registered| registered.borrow().clone());
    known.unwrap_or_else(|| {
        let secrets = Kept::new(Secrets::default);
        let panel = SecretsPanel {
            secrets: secrets.clone(),
        };
        let log = telar::detached(|| panels::register(move || panel));
        let made = Registered { log, secrets };
        REGISTERED.with(|registered| registered.replace(Some(made.clone())));
        made
    })
}

/// Something asked of a secret that the devtools show as under way.
pub(crate) struct Told {
    key: &'static str,
    asked: Asked,
    secrets: Kept<Secrets>,
    work: Work,
}

pub(crate) fn tell(key: &'static str, asked: Asked) -> Told {
    let Registered { log, secrets } = registered();
    secrets.read(|secrets| {
        secrets.borrow_mut().entry(key).or_insert(Known::Asking);
    });
    Told {
        key,
        asked,
        secrets,
        work: log.begin(|| Entry::new(asked.told()).with(key).about(key)),
    }
}

impl Told {
    pub(crate) fn ended(self, error: Option<&SecretError>) {
        let known = Known::after(self.asked, error);
        self.work.finish(known.tone());
        self.secrets.read(|secrets| {
            secrets.borrow_mut().insert(self.key, known);
        });
    }
}

#[cfg(test)]
#[path = "panel.test.rs"]
mod tests;
