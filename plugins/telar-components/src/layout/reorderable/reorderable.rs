//! [`reorderable`]: a single list whose items are dragged, or stepped with the keyboard, into a different order.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use telar::{
    ChildrenSink, ControlSize, DragSession, DropPlace, Handler, LayoutError, LayoutItem, Markup, MarkupCall,
    MarkupEach, Props, Reactive, memo,
};

use crate::layout::reorder_zones::reorder_zones::{
    DropPreview, ItemBuilder, Reach, ReorderGroup, ReorderZoneProps, Slot,
};
use crate::shared::rows::RowKey;

/// A list of items the user can drag into a different order.
///
/// The widget owns the *interaction* and nothing else: the items, their identity and what happens to them stay with the caller — [`on_move`](Self::on_move) is called with the two positions and writes nothing itself.
#[derive(Props)]
pub struct ReorderableProps<K: RowKey> {
    /// What the list holds, the name a reader hears it by: "Tabs", "Playlist".
    #[props(into)]
    pub label: Reactive<String>,
    /// The items, written in a `for … key` loop: one per element of what the loop reads, built the first time its key is there and kept under it while it moves.
    #[props(default)]
    pub children: ReorderItems<K>,
    /// The drop landed: move the item stored at `from` into slot `to`, counting slots in the list *before* the move. [`telar::apply_move`] is that rule over a `Vec`, if the caller's storage is one.
    #[props(default = Handler::from(|_: usize, _: usize| {}))]
    pub on_move: Handler<fn(usize, usize)>,
    /// Lay the items out along the horizontal axis. A column otherwise.
    #[props(default)]
    pub row: bool,
    #[props(default)]
    pub gap: f32,
    /// How far the pointer must travel before a press counts as a drag rather than a click on the item. [`telar::DRAG_THRESHOLD`] by default, as every drag a person starts.
    #[props(default = telar::DRAG_THRESHOLD)]
    pub drag_threshold: f32,
    /// How large the items are drawn: their padding and their least height, as a list's rows of that size.
    #[props(default)]
    pub size: ControlSize,
    /// How the slot the item in hand would land in is shown.
    #[props(default = DropPreview::Gap)]
    pub drop_preview: DropPreview,
}

/// A list whose items are reordered in place: a [`ReorderGroup`] of one container in a session of its own, whose moves are reported as positions in that container.
///
/// The list is announced as a list under its [`label`](ReorderableProps::label) and each item as a list item that takes focus. An item is dragged along the list's axis, never past its ends, and Escape mid-drag puts it back. From the keyboard, Alt with an arrow along the list moves the focused item one place earlier or later (Alt+← and Alt+→ in a row, mirrored right to left; Alt+↑ and Alt+↓ in a column), and Alt+Home and Alt+End to the first or last place.
pub fn reorderable<K: RowKey>(props: ReorderableProps<K>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let ReorderableProps {
        label,
        children,
        on_move,
        row,
        gap,
        drag_threshold,
        drop_preview,
        size,
    } = props;
    let (items, item) = children.listed()?;
    ReorderGroup::new(&DragSession::new(), Some)
        .reach(Reach::OwnZone)
        .drop_preview(drop_preview)
        .size(size)
        .drag_threshold(drag_threshold)
        .on_drop(move |from: Slot, to| {
            if let DropPlace::Between(to) = to {
                on_move.run(from.index, to.index);
            }
        })
        .zone(
            ReorderZoneProps::props()
                .items(items)
                .item(item)
                .label(label)
                .row(row)
                .gap(gap)
                .build(),
        )
}

/// What builds one item.
type Build = Rc<dyn Fn() -> Result<Box<dyn LayoutItem>, LayoutError>>;

/// One loop's items as it reads them now: each key with what builds its item.
type Listing<K> = Rc<dyn Fn() -> Vec<(K, Build)>>;

type Recipe<K> = dyn Fn(&mut ReorderSink<K>) -> Result<(), LayoutError>;

/// The items of a [`reorderable`], keyed by `K`, as its markup declares them: the rows of its `for … key` loops, each built only once its key is there and kept under it while it moves.
///
/// Written in a `.rsx`, they are a loop:
///
/// ```text
/// reorderable label:"Tabs" row on_move:(move |from, to| tabs.update(|tabs| { apply_move(tabs, from, to); }))
///     for tab in $tabs key tab.id.clone()
///         tab_pill title:(tab.title.clone())
/// ```
///
/// An item written outside a loop has no key to be kept under while it moves, so it is refused where it is written:
///
/// ```compile_fail
/// use telar::{Container, LayoutStyle, MarkupCall, markup};
/// use telar_components::ReorderItems;
///
/// let items: ReorderItems<u32> = markup(|list| {
///     MarkupCall::call(list, LayoutStyle::new(), |style| Container::new(style, Vec::new()))
/// });
/// ```
pub struct ReorderItems<K: 'static>(Option<Rc<Recipe<K>>>);

impl<K: 'static> Default for ReorderItems<K> {
    /// No items.
    fn default() -> Self {
        Self(None)
    }
}

impl<K: 'static> Clone for ReorderItems<K> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<K: RowKey> Markup for ReorderItems<K> {
    type Sink = ReorderSink<K>;

    fn from_recipe(recipe: impl Fn(&mut ReorderSink<K>) -> Result<(), LayoutError> + 'static) -> Self {
        Self(Some(Rc::new(recipe)))
    }
}

impl<K: RowKey> ReorderItems<K> {
    /// The keys of the items as their loops read them, followed reactively, and what builds the item of a key from what its loop last read.
    fn listed(&self) -> Result<(Reactive<Vec<K>>, ItemBuilder<K>), LayoutError> {
        let mut sink = ReorderSink { loops: Vec::new() };
        if let Some(recipe) = &self.0 {
            recipe(&mut sink)?;
        }
        let loops = sink.loops;
        let builds: Rc<RefCell<HashMap<K, Build>>> = Rc::default();
        let keys = {
            let builds = Rc::clone(&builds);
            memo(move || {
                let listed: Vec<(K, Build)> = loops.iter().flat_map(|listing| listing()).collect();
                let keys = listed.iter().map(|(key, _)| key.clone()).collect();
                *builds.borrow_mut() = listed.into_iter().collect();
                keys
            })
        };
        let item: ItemBuilder<K> = Rc::new(move |key: K| {
            let build = builds.borrow().get(&key).cloned();
            build.ok_or_else(|| {
                LayoutError::Engine("reorderable: an item's key is no longer listed".into())
            })?()
        });
        Ok((Reactive::of(move || keys.get()), item))
    }
}

/// What a [`reorderable`]'s markup declares its items into: the loops that write them.
pub struct ReorderSink<K: 'static> {
    loops: Vec<Listing<K>>,
}

impl<K: RowKey> MarkupEach<K> for ReorderSink<K> {
    type Row = ChildrenSink;

    fn each<T: 'static>(
        &mut self,
        source: impl Fn() -> Vec<T> + 'static,
        key: impl Fn(&T) -> K + 'static,
        row: impl Fn(&mut ChildrenSink, T) -> Result<(), LayoutError> + 'static,
        _: f32,
    ) -> Result<(), LayoutError> {
        let row = Rc::new(row);
        self.loops.push(Rc::new(move || {
            source()
                .into_iter()
                .map(|value| {
                    let named = key(&value);
                    let row = Rc::clone(&row);
                    let value = RefCell::new(Some(value));
                    let build: Build = Rc::new(move || {
                        let value = value.borrow_mut().take().ok_or_else(|| {
                            LayoutError::Engine("reorderable: an item was built twice".into())
                        })?;
                        ChildrenSink::row_item(|sink| row(sink, value))
                    });
                    (named, build)
                })
                .collect()
        }));
        Ok(())
    }
}

/// What a [`reorderable`]'s markup may write outside a loop: nothing, since an item is kept under its key while it moves.
#[diagnostic::on_unimplemented(
    message = "an item of a reorderable is written outside a `for … key` loop",
    label = "not inside a loop",
    note = "a reorderable keeps each item under its key while it moves: write its items as the rows of a `for … key` loop over what the list holds"
)]
pub trait ReorderPart {}

impl<K: RowKey, P: ReorderPart, Made> MarkupCall<P, Made> for ReorderSink<K> {
    fn call(
        &mut self,
        _: P,
        _: impl Fn(P) -> Result<Made, LayoutError> + 'static,
    ) -> Result<(), LayoutError> {
        Ok(())
    }
}

#[cfg(test)]
#[path = "reorderable.test.rs"]
mod tests;
