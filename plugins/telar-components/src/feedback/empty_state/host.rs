//! Where a collection says that it has nothing: the `status` it holds there all along, the membership through which an [`empty_state`](crate::empty_state) shown in its place hands that status its title, and [`EmptyContent`], the one empty state a caller writes for it.

use std::rc::Rc;

use telar::__markup::{Markup, MarkupCall, MarkupCallKeys};
use telar::{
    LayoutError, LayoutItem, Membership, Reactive, RwSignal, on_cleanup, untrack, use_membership,
};

use crate::feedback::empty_state::empty_state::{EmptyStateProps, empty_state};
use telar::ControlSize;

/// The membership a collection builds what stands in place of its rows with: an [`empty_state`](crate::empty_state) built inside it hands its title to the collection's status, which says it, and draws it for the eye alone.
#[derive(Clone, Copy, Membership)]
pub(crate) struct EmptyStateHost(RwSignal<Option<Reactive<String>>>);

impl EmptyStateHost {
    /// The host whose status says `words`.
    pub(crate) fn new(words: RwSignal<Option<Reactive<String>>>) -> Self {
        Self(words)
    }

    /// The host the component being built stands in, if any.
    pub(crate) fn find() -> Option<Self> {
        use_membership::<Self>()
    }

    /// Hands the host's status `title` to say, until the empty state saying it is cleaned up.
    pub(crate) fn says(&self, title: Reactive<String>) {
        let words = self.0;
        words.set(Some(title));
        on_cleanup(move || words.set(None));
    }
}

type Keys = dyn Fn(Box<dyn LayoutItem>) -> Result<Box<dyn LayoutItem>, LayoutError>;

/// The empty state an `empty` slot holds, as it was written: its props, and what the keys of its call do to the item it builds.
struct Written {
    props: EmptyStateProps,
    keys: Option<Rc<Keys>>,
}

type Recipe = dyn Fn() -> Result<Option<Written>, LayoutError>;

/// What a [`list`](crate::list), a [`table`](crate::table) or a [`tree_view`](crate::tree_view) shows while it has nothing, and what the search of a [`menu`](crate::menu), a [`select`](crate::select), a [`combobox`](crate::combobox) or the [`command_menu`](crate::command_menu) shows while it finds nothing: the one [`empty_state`](crate::empty_state) written in its `empty` slot, whose title a reader hears said as a status. Any other content written there is refused where it is written; with nothing written there the component shows its own, titled by the localized `telar_components.nothing_to_show` or, for a search, `telar_components.no_results`.
#[derive(Clone, Default)]
pub struct EmptyContent(Option<Rc<Recipe>>);

impl EmptyContent {
    /// The empty state `props` describes, built each time the component shows it: `EmptyContent::new(|| EmptyStateProps::props().title("No layers yet").build())`.
    pub fn new(props: impl Fn() -> EmptyStateProps + 'static) -> Self {
        Self(Some(Rc::new(move || {
            Ok(Some(Written {
                props: props(),
                keys: None,
            }))
        })))
    }

    /// Whether a caller wrote an empty state here.
    pub(crate) fn is_written(&self) -> bool {
        self.0.is_some()
    }

    /// Refuses what was written here where it breaks what the slot holds, as the component holding it is built rather than once it first has nothing.
    pub(crate) fn check(&self) -> Result<(), LayoutError> {
        match &self.0 {
            Some(recipe) => untrack(|| recipe().map(drop)),
            None => Ok(()),
        }
    }
}

/// What an [`empty_content`] shows.
#[derive(telar::Props)]
pub(crate) struct EmptyContentProps {
    /// What was written for it.
    pub empty: EmptyContent,
    /// The message titling the empty state shown where nothing was written, by its key.
    pub title: &'static str,
    /// Whether a reader hears its title as a status as it appears.
    #[props(default)]
    pub announced: bool,
    /// How large the empty state shown where nothing was written is drawn.
    pub size: ControlSize,
}

/// The empty state a component's `empty` slot holds, else one titled by `title`. Built in Rust, since what the slot holds is the item its recipe builds.
pub(crate) fn empty_content(props: EmptyContentProps) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let EmptyContentProps {
        empty,
        title,
        announced,
        size,
    } = props;
    let written = match &empty.0 {
        Some(recipe) => recipe()?,
        None => None,
    };
    let (mut shown, keys) = match written {
        Some(Written { props, keys }) => (props, keys),
        None => {
            let named = EmptyStateProps::props()
                .title(Reactive::of(move || crate::strings::text(title)))
                .size(size)
                .build();
            (named, None)
        }
    };
    shown.announced |= announced;
    let item = empty_state(shown)?;
    match keys {
        Some(keys) => keys(item),
        None => Ok(item),
    }
}

impl Markup for EmptyContent {
    type Sink = EmptySink;

    fn from_recipe(recipe: impl Fn(&mut EmptySink) -> Result<(), LayoutError> + 'static) -> Self {
        Self(Some(Rc::new(move || {
            let mut sink = EmptySink(None);
            recipe(&mut sink)?;
            Ok(sink.0)
        })))
    }
}

/// What an `empty` slot is written into: the one [`empty_state`](crate::empty_state) it holds, and no other component.
pub struct EmptySink(Option<Written>);

impl EmptySink {
    fn hold(&mut self, written: Written) -> Result<(), LayoutError> {
        if self.0.is_some() {
            return Err(LayoutError::Engine(
                "an `empty` slot holds one `empty_state`, what stands where there is nothing"
                    .into(),
            ));
        }
        self.0 = Some(written);
        Ok(())
    }
}

impl MarkupCall<EmptyStateProps, Box<dyn LayoutItem>> for EmptySink {
    fn call(
        &mut self,
        props: EmptyStateProps,
        _: impl Fn(EmptyStateProps) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.hold(Written { props, keys: None })
    }
}

impl MarkupCallKeys<EmptyStateProps, Box<dyn LayoutItem>> for EmptySink {
    fn call_with_keys(
        &mut self,
        props: EmptyStateProps,
        _: impl Fn(EmptyStateProps) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
        keys: impl Fn(Box<dyn LayoutItem>) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        self.hold(Written {
            props,
            keys: Some(Rc::new(keys)),
        })
    }
}
