//! What the markup of a component that lists its rows itself declares, a list's, a menu's or a table's: written down once, as [`Piece`]s, and followed from then on, so a row stays the one it is while what it says changes.

use std::any::Any;
use std::cell::{Cell, OnceCell, RefCell};
use std::hash::Hash;
use std::rc::Rc;

use telar::__markup::{Leased, lease_branch, lease_rows, without_state};
use telar::{
    LayoutError, Memo, OwnerId, ReadSignal, RowItem, RowSource, RwSignal, memo, owner_in_force,
    owner_within, running_tasks, signal, untrack, with_owner,
};

/// Why what a component's markup declares could not be listed, as the markup's author is told it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Refused(LayoutError);

impl Refused {
    pub(crate) fn new(why: impl Into<String>) -> Self {
        Self(LayoutError::Engine(why.into()))
    }
}

impl From<Refused> for LayoutError {
    fn from(refused: Refused) -> Self {
        refused.0
    }
}

impl From<LayoutError> for Refused {
    fn from(error: LayoutError) -> Self {
        Self(error)
    }
}

/// What `list` makes of a component's markup, listed again whenever what it reads changes: an error where the first listing is refused, for whoever builds the component. One refused later has nobody to be handed to and happens to a person using the application, as where two items of a loop come to share a key, so what was listed last goes on being shown and the log says why.
pub(crate) fn last_listed<T: Clone + PartialEq + 'static>(
    list: impl Fn() -> Result<T, Refused> + 'static,
) -> Result<Memo<T>, LayoutError> {
    let listing = memo(list);
    let last = RefCell::new(untrack(|| listing.get())?);
    Ok(memo(move || {
        match listing.get() {
            Ok(listed) => {
                last.replace(listed);
            }
            Err(Refused(why)) => {
                tracing::error!(
                    "the last rows declared are refused, and those before them stay: {why}"
                );
            }
        }
        last.borrow().clone()
    }))
}

/// One thing a component's markup writes, in order: a declaration `D`, or what holds more of them as they are now.
pub(crate) enum Piece<D: 'static> {
    One(D),
    /// A loop with a `key`: a block per item.
    Loop(Memo<Vec<Leased<Block<D>>>>),
    Region {
        /// Whether the places in it can change from one listing to the next.
        shifting: bool,
        held: Region<D>,
    },
}

/// What a branch, or a loop written without a `key`, holds.
pub(crate) enum Region<D: 'static> {
    /// What nothing it read can change.
    Fixed(Leased<Block<D>>),
    Following(Memo<Leased<Block<D>>>),
}

impl<D: 'static> Region<D> {
    /// The block it holds now, followed where it can change.
    pub(crate) fn taken(&self) -> Leased<Block<D>> {
        match self {
            Self::Fixed(taken) => taken.clone(),
            Self::Following(taken) => taken.get(),
        }
    }
}

/// What the body of a loop declared for one item, or a branch for as long as it is the one taken.
pub(crate) struct Block<D: 'static> {
    /// The item's number among those its loop has had, which stays the item's as others come and go: 0 for a branch.
    pub(crate) serial: usize,
    declared: Result<Vec<Piece<D>>, Refused>,
}

impl<D> Block<D> {
    fn new(serial: usize, declared: Result<Vec<Piece<D>>, LayoutError>) -> Self {
        Self {
            serial,
            declared: declared.map_err(Refused::from),
        }
    }

    pub(crate) fn pieces(&self) -> Result<&[Piece<D>], Refused> {
        self.declared.as_deref().map_err(Clone::clone)
    }
}

impl<D: 'static> Piece<D> {
    /// The loop over what `source` reads, each item's block declared once by `declare`, which is handed a reading of the item and its `key`.
    pub(crate) fn each<T: RowItem, K: Hash + 'static>(
        source: impl RowSource<T>,
        key: impl Fn(&T) -> K + 'static,
        declare: impl Fn(ReadSignal<T>, K) -> Result<Vec<Self>, LayoutError> + 'static,
    ) -> Self {
        let key = Rc::new(key);
        let named = Rc::clone(&key);
        let numbered = Cell::new(0);
        Self::Loop(lease_rows(
            source,
            move |item| key(item),
            move |item| {
                let serial = numbered.replace(numbered.get() + 1);
                Block::new(serial, declare(item, item.with(|item| named(item))))
            },
        ))
    }

    /// What `declare` writes for the branch `source` answers, again whenever it answers another. `shifting` says, from whether `source` reads any state, whether the places in it can change.
    pub(crate) fn region<Which: Hash + 'static, Value: RowItem>(
        shifting: impl FnOnce(bool) -> bool,
        source: impl Fn() -> (Which, Value) + 'static,
        declare: impl Fn(ReadSignal<Value>) -> Result<Vec<Self>, LayoutError> + 'static,
    ) -> Self {
        let (held, reads) = match without_state(&source) {
            None => {
                let following = lease_branch(source, move |value| Block::new(0, declare(value)));
                (Region::Following(following), true)
            }
            Some((_, value)) => {
                let fixed = Leased::new(|| Block::new(0, declare(signal(value).read_only())));
                (Region::Fixed(fixed), false)
            }
        };
        Self::Region {
            shifting: shifting(reads),
            held,
        }
    }
}

/// The markup of some content, and what it declares now: worked out the first time it is asked for, under the owner it was written in, and again as what the markup itself reads changes.
pub(crate) struct Written<D: 'static> {
    recipe: Rc<dyn Fn() -> Result<Vec<Piece<D>>, LayoutError>>,
    owner: Option<OwnerId>,
    declared: OnceCell<Declared<D>>,
}

struct Declared<D: 'static> {
    again: RwSignal<u32>,
    block: Memo<Leased<Block<D>>>,
}

impl<D: 'static> Written<D> {
    pub(crate) fn new(
        recipe: impl Fn() -> Result<Vec<Piece<D>>, LayoutError> + 'static,
    ) -> Rc<Self> {
        Rc::new(Self {
            recipe: Rc::new(recipe),
            owner: owner_in_force(),
            declared: OnceCell::new(),
        })
    }

    /// What the markup writes, declared anew under the owner in force for whoever holds it as a part of its own.
    pub(crate) fn pieces(&self) -> Result<Vec<Piece<D>>, LayoutError> {
        (self.recipe)()
    }

    /// What it declares now, followed.
    pub(crate) fn taken(&self) -> Leased<Block<D>> {
        self.declared
            .get_or_init(|| with_owner(self.owner, || Declared::of(Rc::clone(&self.recipe))))
            .block
            .get()
    }

    /// Declares it anew where it was declared before, for what its markup reads and nothing follows.
    pub(crate) fn refresh(&self) {
        if let Some(declared) = self.declared.get() {
            declared
                .again
                .update(|times| *times = times.wrapping_add(1));
        }
    }
}

impl<D: 'static> Declared<D> {
    fn of(recipe: Rc<dyn Fn() -> Result<Vec<Piece<D>>, LayoutError>>) -> Self {
        let again = signal(0);
        let kept: RefCell<Vec<Leased<Block<D>>>> = RefCell::default();
        let block = memo(move || {
            again.get();
            let block = Leased::following(|| Block::new(0, recipe()));
            // The work a row started ends with the block declaring the row, so a block still working is kept.
            let mut kept = kept.borrow_mut();
            kept.retain(is_working);
            kept.push(block.clone());
            block
        });
        Self { again, block }
    }
}

fn is_working<T>(lease: &Leased<T>) -> bool {
    let within = |owner| owner_within(owner, lease.owner());
    running_tasks()
        .iter()
        .any(|task| task.owner.is_some_and(within))
}

/// The blocks a listed row stands in, innermost first, which last for as long as anyone holds the row, its exit included.
pub(crate) struct Within<D: 'static>(Option<Rc<Held<D>>>);

struct Held<D: 'static> {
    _block: Leased<Block<D>>,
    _outer: Within<D>,
}

impl<D> Within<D> {
    pub(crate) fn nothing() -> Self {
        Self(None)
    }

    /// Inside `block`, which stands in these.
    pub(crate) fn inside(&self, block: &Leased<Block<D>>) -> Self {
        Self(Some(Rc::new(Held {
            _block: block.clone(),
            _outer: self.clone(),
        })))
    }

    /// What holds them, for a row that lasts as long and says nothing of what they declare.
    pub(crate) fn held(&self) -> Option<Rc<dyn Any>> {
        let held = self.0.clone()?;
        Some(held)
    }
}

impl<D> Clone for Within<D> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}
