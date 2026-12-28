//! A name edited where it is shown: the [`Naming`] a host of named things keeps while one of them has a field in place of its label, and what the application is told of the name given.

use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use telar::{Binding, Handler, RwSignal, batch, signal};

/// What part of a name starts selected as its field opens, which the first letter typed replaces.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum NamePart {
    /// The whole of it.
    #[default]
    Whole,
    /// All of it but its extension, from its last dot on: `report` of `report.pdf`, and the whole of `Makefile` or `.gitignore`, which have none.
    Stem,
    /// All of it but this ending, for names that end in more than an extension: `chair` of `chair.part.ron` with `.part.ron`. The whole of a name that does not end so, or that is nothing else.
    Before(Arc<str>),
}

impl NamePart {
    /// The characters of `name` this part takes.
    pub(crate) fn of(&self, name: &str) -> Range<usize> {
        let before = match self {
            Self::Whole => None,
            Self::Stem => name.rfind('.').map(|dot| &name[..dot]),
            Self::Before(ending) => name.strip_suffix(&**ending),
        };
        let taken = before.filter(|before| !before.is_empty());
        0..taken.unwrap_or(name).chars().count()
    }
}

/// How a person came to give a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NameSource {
    /// They typed it.
    Typed,
    /// They took the name proposed for something new as it was, with Enter.
    Accepted,
    /// They left the field with the name proposed for something new untouched in it.
    Untouched,
}

/// A name a person gave, as the application is asked about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GivenName<T> {
    /// What it names.
    pub of: T,
    /// The name, never blank.
    pub name: String,
    /// How it was given.
    pub source: NameSource,
}

/// Something with its name being edited.
struct Edit<T> {
    of: T,
    proposed: Arc<str>,
    selected: Range<usize>,
    /// Whether it exists only once it is given a name, so the one proposed is given as well.
    is_new: bool,
}

/// What a person did with a field.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Done {
    Entered,
    Left,
}

/// Held while the application is asked about a name, let go of by an answer that panics too.
struct Asking(RwSignal<bool>);

impl Asking {
    fn begin(asking: RwSignal<bool>) -> Self {
        asking.set(true);
        Self(asking)
    }
}

impl Drop for Asking {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

/// The one name a host of named things has being edited, `T` being what it names them by and `K` what the application answers: the key the thing goes by from then on.
///
/// It asks the application about each name once: while it does, and of a name just refused, the field losing the keyboard, as to a dialog the application opens to answer, gives nothing.
pub(crate) struct Naming<T: 'static, K: 'static> {
    edit: RwSignal<Option<Rc<Edit<T>>>>,
    text: RwSignal<String>,
    typed: RwSignal<bool>,
    refusal: RwSignal<Option<String>>,
    asking: RwSignal<bool>,
    named: RwSignal<Option<K>>,
    name: Handler<fn(GivenName<T>) -> Result<K, String>>,
    refused: Handler<fn(GivenName<T>, String)>,
}

impl<T: 'static, K: 'static> Clone for Naming<T, K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: 'static, K: 'static> Copy for Naming<T, K> {}

impl<T: Clone + 'static, K: Clone + 'static> Naming<T, K> {
    #[track_caller]
    pub(crate) fn new(
        name: impl Fn(GivenName<T>) -> Result<K, String> + 'static,
        refused: impl Fn(GivenName<T>, String) + 'static,
    ) -> Self {
        Self {
            edit: signal(None),
            text: signal(String::new()),
            typed: signal(false),
            refusal: signal(None),
            asking: signal(false),
            named: signal(None),
            name: Handler::from(name),
            refused: Handler::from(refused),
        }
    }

    /// Opens the field of `of`, holding `proposed` with `part` of it selected, once whatever was being edited is left.
    pub(crate) fn open(&self, of: T, proposed: Arc<str>, part: NamePart, is_new: bool) {
        self.leave();
        batch(|| {
            self.text.set(proposed.to_string());
            self.typed.set(false);
            self.refusal.set(None);
            self.named.set(None);
            self.edit.set(Some(Rc::new(Edit {
                of,
                selected: part.of(&proposed),
                proposed,
                is_new,
            })));
        });
    }

    /// `read` of what is being edited, reactively.
    pub(crate) fn editing<R>(&self, read: impl FnOnce(&T) -> R) -> Option<R> {
        self.edit
            .with(|edit| edit.as_ref().map(|edit| read(&edit.of)))
    }

    /// The characters of the name that start selected.
    pub(crate) fn selected(&self) -> Range<usize> {
        self.edit
            .peek_with(|edit| edit.as_ref().map_or(0..0, |edit| edit.selected.clone()))
    }

    /// The text of the field, for it to be typed into.
    pub(crate) fn text(&self) -> Binding<String> {
        let (typed, refusal) = (self.typed, self.refusal);
        Binding::from(self.text).on_set(move |_| {
            typed.set_if_changed(true);
            refusal.set_if_changed(None);
        })
    }

    /// Why the name in the field was refused, until it is typed into again.
    pub(crate) fn refusal(&self) -> RwSignal<Option<String>> {
        self.refusal
    }

    /// The key the application answered for the last name given, handed once: what the person was at until now, so none for something new named by leaving its field for something else.
    pub(crate) fn take_named(&self) -> Option<K> {
        let named = self.named.get();
        if named.is_some() {
            self.named.set(None);
        }
        named
    }

    /// Gives the name in the field, as Enter does, answering whether the field closed: a name refused leaves it open.
    pub(crate) fn enter(&self) -> bool {
        self.done(Done::Entered);
        self.edit.peek_with(Option::is_none)
    }

    /// Gives the name in the field as it is left, and closes it whatever the answer.
    pub(crate) fn leave(&self) {
        self.done(Done::Left);
    }

    /// Closes the field and gives nothing.
    pub(crate) fn cancel(&self) {
        if self.edit.peek_with(Option::is_some) {
            self.edit.set(None);
        }
    }

    fn done(&self, how: Done) {
        if self.asking.peek() {
            return;
        }
        let Some(edit) = self.edit.peek() else {
            return;
        };
        let given = self.given(&edit, how);
        let refused_already = how == Done::Left && self.refusal.peek_with(Option::is_some);
        let Some(given) = given.filter(|_| !refused_already) else {
            return self.cancel();
        };
        batch(|| {
            let answer = {
                let _asking = Asking::begin(self.asking);
                self.name.run(given.clone())
            };
            if !self.is_open(&edit) {
                return;
            }
            match (answer, how) {
                (Ok(key), how) => {
                    if how == Done::Entered || !edit.is_new {
                        self.named.set(Some(key));
                    }
                    self.cancel();
                }
                (Err(why), Done::Entered) => self.refusal.set(Some(why)),
                (Err(why), Done::Left) => {
                    self.cancel();
                    self.refused.run(given, why);
                }
            }
        });
    }

    /// The name `how` gives, or none for a blank one and for one that changes nothing.
    fn given(&self, edit: &Edit<T>, how: Done) -> Option<GivenName<T>> {
        let name = self.text.peek();
        if name.trim().is_empty() || (!edit.is_new && *name == *edit.proposed) {
            return None;
        }
        let source = match (self.typed.peek(), how) {
            (true, _) => NameSource::Typed,
            (false, Done::Entered) => NameSource::Accepted,
            (false, Done::Left) => NameSource::Untouched,
        };
        Some(GivenName {
            of: edit.of.clone(),
            name,
            source,
        })
    }

    fn is_open(&self, edit: &Rc<Edit<T>>) -> bool {
        self.edit
            .peek_with(|open| open.as_ref().is_some_and(|open| Rc::ptr_eq(open, edit)))
    }
}

#[cfg(test)]
#[path = "naming.test.rs"]
mod tests;
