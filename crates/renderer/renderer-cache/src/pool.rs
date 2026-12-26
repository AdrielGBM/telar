//! The buffers a frame is drawn through, kept from one frame to the next.

use crate::limits::SCRATCH_FRAMES;

/// Buffers taken by what they are, such as a size, and dropped once a few frames have gone by without them.
///
/// A frame that draws what the last one drew finds every buffer it needs here. One whose layers change size leaves those of the old size behind, and [`end_frame`](Self::end_frame) is what lets them go, so what is held follows what is drawn while the surface goes on drawing as much as when it stops.
///
/// ```
/// use telar_renderer_cache::ScratchPool;
///
/// let mut pool = ScratchPool::new();
/// for _ in 0..3 {
///     let buffer = pool.take(&64).unwrap_or_else(|| vec![0u8; 64]);
///     pool.give(64, buffer);
///     pool.end_frame();
/// }
/// assert_eq!(pool.len(), 1);
/// ```
pub struct ScratchPool<K, T> {
    // The last one given back is at the end.
    free: Vec<Scratch<K, T>>,
    lent: Vec<Scratch<K, T>>,
    frame: u64,
}

struct Scratch<K, T> {
    key: K,
    buffer: T,
    used_in: u64,
}

impl<K: PartialEq, T> ScratchPool<K, T> {
    /// An empty pool.
    pub const fn new() -> Self {
        Self {
            free: Vec::new(),
            lent: Vec::new(),
            frame: 0,
        }
    }

    /// A buffer given back under `key`, with whatever its last use left in it.
    ///
    /// The last one given back comes first, so when a frame needs fewer than an earlier one did, the same few go round and the others are left to be dropped.
    pub fn take(&mut self, key: &K) -> Option<T> {
        let at = self.free.iter().rposition(|scratch| scratch.key == *key)?;
        Some(self.free.remove(at).buffer)
    }

    /// Gives a buffer back, free for the rest of this frame too.
    pub fn give(&mut self, key: K, buffer: T) {
        self.free.push(Scratch {
            key,
            buffer,
            used_in: self.frame,
        });
    }

    /// Gives a buffer back for the next frame, for one that work already recorded has still to read.
    pub fn give_after_frame(&mut self, key: K, buffer: T) {
        self.lent.push(Scratch {
            key,
            buffer,
            used_in: self.frame,
        });
    }

    /// Begins a frame, freeing what was given back for it. Whether the last one was drawn or given up makes no difference: nothing recorded for it is still to run.
    pub fn begin_frame(&mut self) {
        self.free.append(&mut self.lent);
    }

    /// Ends a frame that was drawn, dropping what the last [`SCRATCH_FRAMES`] did not use. A frame that drew nothing says nothing about what the next one needs, so it is not ended.
    pub fn end_frame(&mut self) {
        self.frame += 1;
        self.free
            .retain(|scratch| self.frame - scratch.used_in <= SCRATCH_FRAMES);
    }

    /// Drops every buffer in the pool.
    pub fn clear(&mut self) {
        self.free = Vec::new();
        self.lent = Vec::new();
    }

    /// How many buffers it holds.
    pub fn len(&self) -> usize {
        self.free.len() + self.lent.len()
    }

    /// Whether it holds none.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl<K: PartialEq, T> Default for ScratchPool<K, T> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
#[path = "pool.test.rs"]
mod tests;
