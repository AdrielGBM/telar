//! Which box decides the pointer's shape: the innermost one being dragged, else the innermost one hovered, else nobody and the default.

use std::cell::Cell;

use platform_core::{Cursor, WindowCommand};

use crate::surface_context::HomeSurface;

#[derive(Clone, Copy)]
struct Claim {
    id: u64,
    depth: u32,
    /// The shape it asks for; `None` leaves the shape to the boxes around it.
    cursor: Option<Cursor>,
    hovered: bool,
    dragging: bool,
}

struct Cursors {
    claims: Vec<Claim>,
    shown: Cursor,
}

impl Cursors {
    fn new() -> Self {
        Self {
            claims: Vec::new(),
            shown: Cursor::Default,
        }
    }

    fn wanted(&self) -> Cursor {
        let deepest = |pick: fn(&Claim) -> bool| {
            self.claims
                .iter()
                .filter(|claim| pick(claim))
                .filter_map(|claim| Some((claim.depth, claim.cursor?)))
                .max_by_key(|(depth, _)| *depth)
        };
        deepest(|claim| claim.dragging)
            .or_else(|| deepest(|claim| claim.hovered))
            .map_or(Cursor::Default, |(_, cursor)| cursor)
    }
}

reactive_core::surface_local! {
    /// Per surface, because each window shows its own pointer shape.
    slot CURSORS: Cursors = Cursors::new();
    access with_cursors, with_cursors_ref;
    context CursorContext;
}

reactive_core::dropless_thread_local! {
    static DEPTH: Cell<u32> = const { Cell::new(0) };
    // Per thread rather than per surface: a claim can outlive its surface, and an id another surface also minted would withdraw a stranger's claim.
    static NEXT_CLAIM: Cell<u64> = const { Cell::new(0) };
}

/// How many boxes deep the event being dispatched is. Only its order along one path matters: a child always reads more than its parent.
pub(crate) fn depth() -> u32 {
    DEPTH.with(Cell::get)
}

/// Runs `dispatch` one level deeper, so the boxes it reaches rank above the one dispatching.
pub(crate) fn nested<R>(dispatch: impl FnOnce() -> R) -> R {
    let _deeper = Deeper::enter();
    dispatch()
}

/// One level of [`nested`], given back even when the dispatch unwinds.
struct Deeper;

impl Deeper {
    fn enter() -> Self {
        DEPTH.with(|d| d.set(d.get() + 1));
        Self
    }
}

impl Drop for Deeper {
    fn drop(&mut self) {
        DEPTH.with(|d| d.set(d.get().saturating_sub(1)));
    }
}

/// One box's say in the pointer's shape, withdrawn when dropped from the record of the surface it was made on, whichever surface is active then.
pub(crate) struct CursorClaim {
    id: u64,
    home: HomeSurface,
}

impl CursorClaim {
    pub(crate) fn new(cursor: impl Into<Option<Cursor>>) -> Self {
        let cursor = cursor.into();
        let id = NEXT_CLAIM.with(|next| {
            next.set(next.get() + 1);
            next.get()
        });
        with_cursors(|c| {
            c.claims.push(Claim {
                id,
                depth: 0,
                cursor,
                hovered: false,
                dragging: false,
            })
        });
        Self {
            id,
            home: HomeSurface::here(),
        }
    }

    pub(crate) fn id(&self) -> CursorId {
        CursorId(self.id)
    }

    pub(crate) fn hover(&self, depth: u32, hovered: bool) {
        self.id().edit(|claim| {
            claim.depth = depth;
            claim.hovered = hovered;
        });
    }

    pub(crate) fn drag(&self, depth: u32, dragging: bool) {
        self.id().drag(depth, dragging);
    }
}

impl Drop for CursorClaim {
    fn drop(&mut self) {
        let id = self.id;
        self.home.with_entered(|| {
            with_cursors(|c| c.claims.retain(|claim| claim.id != id));
            publish();
        });
    }
}

/// A handle to a claim that outlives nothing: once the claim is dropped, edits through it do nothing.
#[derive(Clone, Copy)]
pub(crate) struct CursorId(u64);

impl CursorId {
    pub(crate) fn set_shape(self, cursor: impl Into<Option<Cursor>>) {
        let cursor = cursor.into();
        self.edit(|claim| claim.cursor = cursor);
    }

    pub(crate) fn drag(self, depth: u32, dragging: bool) {
        self.edit(|claim| {
            if dragging {
                claim.depth = depth;
            }
            claim.dragging = dragging;
        });
    }

    fn edit(self, f: impl FnOnce(&mut Claim)) {
        let changed = with_cursors(|c| {
            let Some(claim) = c.claims.iter_mut().find(|claim| claim.id == self.0) else {
                return false;
            };
            let before = *claim;
            f(claim);
            before.hovered != claim.hovered
                || before.dragging != claim.dragging
                || before.cursor != claim.cursor
                || before.depth != claim.depth
        });
        if changed {
            publish();
        }
    }
}

/// Requests the shape the claims now call for, if it is not the one already requested.
fn publish() {
    let changed = with_cursors(|c| {
        let wanted = c.wanted();
        (wanted != c.shown).then(|| {
            c.shown = wanted;
            wanted
        })
    });
    if let Some(cursor) = changed {
        platform_core::push_window_command(WindowCommand::SetCursor(cursor));
    }
}

/// The shape last requested on the active surface.
pub fn requested_cursor() -> Cursor {
    with_cursors_ref(|c| c.shown)
}

pub(crate) fn reset() {
    with_cursors(|c| {
        c.claims.clear();
        c.shown = Cursor::Default;
    });
    DEPTH.with(|d| d.set(0));
}

#[cfg(test)]
#[path = "cursor.test.rs"]
mod tests;
