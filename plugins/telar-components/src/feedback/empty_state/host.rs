//! Where a collection says that it has nothing: the `status` it holds there all along, the membership through which an [`empty_state`](crate::empty_state) shown in its place hands that status its title, and [`EmptyContent`], the one empty state a caller writes for it.

use std::rc::Rc;

use telar::__markup::{Markup, MarkupCall, MarkupCallKeys};
use telar::{
    Accessible, Children, Container, LayoutError, LayoutItem, LayoutStyle, Membership, Reactive,
    RwSignal, box_item, focus::Role, on_cleanup, signal, untrack, use_membership,
};

use crate::feedback::empty_state::empty_state::{EmptyStateProps, empty_state};
use crate::shared;
use telar::ControlSize;

/// The membership a collection builds what stands in place of its rows with: an [`empty_state`](crate::empty_state) built inside it hands its title to the collection's status, which says it, and draws it for the eye alone.
#[derive(Clone, Membership)]
pub(crate) struct EmptyStateHost(RwSignal<Option<Reactive<String>>>);

impl EmptyStateHost {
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

    /// Builds the empty state written here, else the one `fallback` describes, after `adjust` has set what the component showing it decides of it.
    pub(crate) fn build(
        &self,
        fallback: impl FnOnce() -> EmptyStateProps,
        adjust: impl FnOnce(&mut EmptyStateProps),
    ) -> Result<Box<dyn LayoutItem>, LayoutError> {
        let written = match &self.0 {
            Some(recipe) => recipe()?,
            None => None,
        };
        let (mut props, keys) = match written {
            Some(Written { props, keys }) => (props, keys),
            None => (fallback(), None),
        };
        adjust(&mut props);
        let item = empty_state(props)?;
        match keys {
            Some(keys) => keys(item),
            None => Ok(item),
        }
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

/// What a collection of `size` with nothing in it shows: the `status` it says so in, there all along so a reader hears it as the last row goes, beside the empty state `empty` holds while `nothing` reads true, else one titled by the localized `telar_components.nothing_to_show`. The status says the title of the empty state shown, and nothing while there is none.
pub(crate) fn hosted(
    size: ControlSize,
    nothing: impl Fn() -> bool + 'static,
    empty: EmptyContent,
) -> Result<(Box<dyn LayoutItem>, Box<dyn LayoutItem>), LayoutError> {
    let words: RwSignal<Option<Reactive<String>>> = signal(None);
    let host = EmptyStateHost(words);
    let shown = shared::shown_while(nothing, LayoutStyle::column(), move || {
        let empty = empty.clone();
        let content = Children::one(move || {
            empty.build(
                || {
                    EmptyStateProps::props()
                        .title(Reactive::of(|| {
                            crate::strings::text(crate::strings::NOTHING_TO_SHOW)
                        }))
                        .size(size)
                        .build()
                },
                |_| {},
            )
        })
        .build_with_membership(host.clone())?;
        let message = Container::new(LayoutStyle::column(), content)?;
        Ok(box_item(message))
    })?;
    let status = Container::new(LayoutStyle::column().absolute(), Vec::new())?
        .role(Role::Status)
        .a11y_label(move || words.get().map(|title| title.get()).unwrap_or_default());
    Ok((box_item(status), shown))
}
