//! The mounted UI as the runner sees it, and the seam that lets the *app's own* runtime own it.
//!
//! An app's widgets, signals, layout nodes and overlays all live in thread-locals. In a normal build there is one copy of each and it does not matter who mounts the tree. Under hot reload the app is a dylib with its own copies: a tree mounted on the host's side would register its segment effects in the *host's* reactive runtime while `view()` reads the *dylib's* signals, so no subscription would ever be established and nothing would re-render on its own.
//!
//! So mounting belongs to the runtime the tree lives in: [`AppRuntime::mount`](crate::backend::AppRuntime::mount) hands the runner a [`UiTree`] it drives through this trait, and a dylib-backed app mounts a `HotTree` inside itself, the shape `telar-embed` uses for an embedded UI, for the same reason.

use std::cell::{Cell, Ref};
use std::ops::Deref;

use platform_core::{Event, WindowCommand, push_window_command};
use renderer_core::DrawCommand;
use ui_core::{ComponentList, EventResult, LayoutItem, OwnedBuild, WindowRoot};
use ui_tree::SegmentNodeInfo;

#[cfg(all(
    feature = "dev",
    not(target_os = "android"),
    not(target_arch = "wasm32")
))]
pub(crate) mod hot;

/// One composed frame: borrowed straight from the segment cache when the tree is in this process, owned when it was decoded from what a dylib lent.
pub enum Frame<'a> {
    /// A frame read in place from the tree's segment cache.
    Borrowed(Ref<'a, Vec<DrawCommand>>),
    /// A frame decoded from what a library lent, owned by the caller.
    Owned(Vec<DrawCommand>),
}

impl Deref for Frame<'_> {
    type Target = [DrawCommand];

    fn deref(&self) -> &[DrawCommand] {
        match self {
            Frame::Borrowed(r) => r,
            Frame::Owned(v) => v,
        }
    }
}

/// The mounted UI the runner drives: event dispatch, composition, and the dirtiness/generation gates it uses to decide whether a frame is worth rendering.
pub trait UiTree {
    /// Handles one event, reporting whether the tree took it.
    fn on_event(&mut self, event: &Event) -> EventResult;

    /// Hands the tree a hover the overlay layer took, the pointer's or a drag's, with everything in it covered; see [`ui_core::covered`].
    fn on_covered_event(&mut self, event: &Event);

    /// The composed draw commands for this frame.
    fn frame(&self) -> Frame<'_>;

    /// Whether the composition changed since the last frame — the runner's gate for skipping work.
    fn is_dirty(&self) -> bool;

    /// Content generation: two equal reads mean [`frame`](Self::frame) would return identical commands.
    fn generation(&self) -> u64;

    /// Pre-order walk for the devtools inspector.
    fn walk(&self, out: &mut Vec<SegmentNodeInfo>);

    /// Closes the frame for the input registries this tree's widgets read. A tree in this process shares the runner's, so the runner's own call covers it; one behind a dylib boundary has a second set of them.
    fn end_frame(&self) {}
}

/// A [`ComponentList`] that owns everything its root's build made, so dropping it frees the whole tree: the effects and signals the build created, the widgets those effects keep alive, focus registrations with them, and the layout nodes the tree is laid out on. A [`ComponentList`] alone frees nothing it did not create: a mounted tree lives as long as the owner it was built under. Without an owner of its own, a remount left the previous tree running in the surface's root owner until the surface closed. With only the owner, it left the previous tree's nodes behind with their rect signals freed.
struct OwnedTree {
    list: ComponentList,
    _build: OwnedBuild,
}

impl OwnedTree {
    /// Mounts what `build` returns on a [`WindowRoot`], the one way a window's tree is mounted on every target and on either side of a hot-reload boundary. What the build writes is settled once, when all of it stands: settled at each write, a page took time by the square of its length to mount.
    fn mount(build: impl FnOnce() -> Box<dyn LayoutItem>) -> Self {
        #[cfg(feature = "panels")]
        {
            crate::keys_panel::watch();
            crate::remote_panel::watch();
            crate::tasks_panel::watch();
        }
        let (list, built) = OwnedBuild::run(|| {
            crate::batch(|| {
                let list = ComponentList::new(WindowRoot::new(build()));
                report_back();
                list
            })
        });
        Self {
            list,
            _build: built,
        }
    }
}

/// Tells the window whether back has anything to answer in this tree, now and whenever that changes.
fn report_back() {
    let told = Cell::new(None);
    crate::effect(move || {
        let is_handled = crate::can_navigate_back();
        if told.replace(Some(is_handled)) != Some(is_handled) {
            push_window_command(WindowCommand::SetBackHandled(is_handled));
        }
    });
}

/// A tree mounted in this process, on top of a [`ComponentList`].
pub struct LocalTree(OwnedTree);

impl LocalTree {
    /// Builds the content with `build` and mounts it laid out against the window, as [`App::root`](crate::App::root) is, owning what the build made: dropping the tree frees all of it.
    pub fn new(build: impl FnOnce() -> Box<dyn LayoutItem>) -> Self {
        Self(OwnedTree::mount(build))
    }
}

impl UiTree for LocalTree {
    fn on_event(&mut self, event: &Event) -> EventResult {
        self.0.list.on_event(event)
    }

    fn on_covered_event(&mut self, event: &Event) {
        ui_core::covered(|| self.0.list.on_event(event));
    }

    fn frame(&self) -> Frame<'_> {
        Frame::Borrowed(self.0.list.commands())
    }

    fn is_dirty(&self) -> bool {
        self.0.list.is_dirty()
    }

    fn generation(&self) -> u64 {
        self.0.list.generation()
    }

    fn walk(&self, out: &mut Vec<SegmentNodeInfo>) {
        self.0.list.walk_tree(out);
    }
}

#[cfg(test)]
#[path = "tree.test.rs"]
mod tests;
