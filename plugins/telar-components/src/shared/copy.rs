//! [`CopyTokens`]: the timing every control that copies to the clipboard shares.

use std::time::Duration;

/// The timing every control that copies words to the clipboard shares, which an application's theme supplies through a `#[theme(extension)]` field: `code_view`'s Copy, a chat's Copy and a plugin's own copy control say they have copied for as long as each other.
///
/// Every field left `None` takes the time named beside it.
#[derive(Clone, Copy, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct CopyTokens {
    /// How long a control that has copied shows it, by its label and its tick, before it goes back: long enough to be read after the press, short enough that the next press finds it ready again. `None` is 1.5 s.
    #[token(or = || Duration::from_millis(1500))]
    pub feedback: Option<Duration>,
}
