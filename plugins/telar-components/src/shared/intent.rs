//! [`Intent`]: what a tone says about a notice, the same for every component that tells the person something.

use telar::Tone;
use telar::focus::Role;

use crate::shared::Mark;
use crate::strings;

/// What a notice's tone says beyond its color: the mark drawn before what it says, the word a reader hears before it, and whether it interrupts what a reader is saying.
///
/// The four tones of a status each say all three: [`Tone::Info`] and [`Tone::Success`] are heard when the reader is next quiet, [`Tone::Warning`] and [`Tone::Danger`] at once, as alerts. Every other tone, [`Tone::Neutral`], [`Tone::Accent`], [`Tone::Ink`] or a color of the caller's, names no intent: no mark, no word, and heard when the reader is next quiet. Of those, [`Tone::Accent`] and a color of the caller's are still a color the notice is in, drawn as a stripe along its start edge, where [`Tone::Neutral`] and [`Tone::Ink`] draw nothing.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Intent {
    /// The mark drawn before what the notice says, in the tone's color; `None` draws none.
    pub(crate) mark: Option<Mark>,
    /// Whether a stripe in the tone's color runs along the notice's start edge, for a color that names no status and so has no mark.
    pub(crate) stripe: bool,
    /// The key of the word a reader hears before the notice; `None` says none.
    word: Option<&'static str>,
    /// The role the notice takes: [`Role::Alert`], announced at once over what a reader is saying, or `None` for one heard when the reader is next quiet.
    pub(crate) role: Option<Role>,
}

impl Intent {
    /// What `tone` says about a notice.
    pub(crate) fn of(tone: Tone) -> Self {
        let (mark, word, role) = match tone {
            Tone::Info => (Some(Mark::Info), Some(strings::INFORMATION), None),
            Tone::Success => (Some(Mark::Success), Some(strings::SUCCESS), None),
            Tone::Warning => (
                Some(Mark::Warning),
                Some(strings::WARNING),
                Some(Role::Alert),
            ),
            Tone::Danger => (Some(Mark::Danger), Some(strings::ERROR), Some(Role::Alert)),
            Tone::Neutral | Tone::Accent | Tone::Ink | Tone::Color(_) => (None, None, None),
        };
        Self {
            mark,
            stripe: matches!(tone, Tone::Accent | Tone::Color(_)),
            word,
            role,
        }
    }

    /// The word a reader hears before the notice, in the locale in force; `None` for a tone that names no intent.
    pub(crate) fn word(&self) -> Option<String> {
        self.word.map(strings::text)
    }

    /// What a reader hears for a notice saying `message` under `title`: the tone's word, then the title and the message, or those alone for a tone that names no intent.
    pub(crate) fn spoken(&self, title: Option<&str>, message: &str) -> String {
        match (self.word(), title) {
            (Some(tone), Some(title)) => strings::text_with(
                strings::TITLED_NOTICE,
                &[("tone", &tone), ("title", title), ("message", message)],
            ),
            (Some(tone), None) => {
                strings::text_with(strings::NOTICE, &[("tone", &tone), ("message", message)])
            }
            (None, Some(title)) => strings::text_with(
                strings::TITLED_MESSAGE,
                &[("title", title), ("message", message)],
            ),
            (None, None) => message.to_string(),
        }
    }

    /// The live region a notice that speaks as it appears is: its alert, or a status heard when the reader is next quiet.
    pub(crate) fn live_role(&self) -> Role {
        self.role.clone().unwrap_or(Role::Status)
    }
}
