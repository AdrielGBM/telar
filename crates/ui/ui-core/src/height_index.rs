//! [`HeightIndex`]: where each row of a variable-height list starts, kept as a Fenwick tree so a lookup and an update both cost `O(log n)`.

/// The heights of a column of rows and the running sums over them: which row sits at an offset, where a row starts, and how tall the whole column is, each answered in `O(log n)` however long the list.
///
/// A variable-height [`VirtualList`](crate::VirtualList) asks this on every scroll tick and corrects one row's height every time a row is measured; a plain array of offsets would answer the first in `O(log n)` but pay `O(n)` for the second, which on a hundred thousand rows is what scrolling a freshly built list would cost.
///
/// Sums are kept in `f64`: a hundred thousand rows add up to millions of pixels, where `f32` can no longer tell a row's top from the next pixel down.
#[derive(Clone, Debug, Default)]
pub struct HeightIndex {
    heights: Vec<f32>,
    tree: Vec<f64>,
}

impl HeightIndex {
    /// An index over `heights`, built in `O(n)`. A negative height counts as zero.
    pub fn new(heights: impl IntoIterator<Item = f32>) -> Self {
        let heights: Vec<f32> = heights.into_iter().map(|h| h.max(0.0)).collect();
        let mut tree = vec![0.0f64; heights.len() + 1];
        for (at, &height) in heights.iter().enumerate() {
            let node = at + 1;
            tree[node] += f64::from(height);
            let parent = node + lowest_bit(node);
            if parent < tree.len() {
                tree[parent] += tree[node];
            }
        }
        Self { heights, tree }
    }

    /// `count` rows of `height` each.
    pub fn uniform(count: usize, height: f32) -> Self {
        Self::new(std::iter::repeat_n(height, count))
    }

    /// How many rows there are.
    pub fn len(&self) -> usize {
        self.heights.len()
    }

    /// Whether there are no rows at all.
    pub fn is_empty(&self) -> bool {
        self.heights.is_empty()
    }

    /// The height of row `index`, or `0.0` past the end.
    pub fn height(&self, index: usize) -> f32 {
        self.heights.get(index).copied().unwrap_or(0.0)
    }

    /// Makes row `index` `height` tall, answering how far every row after it moved. Past the end it changes nothing and answers `0.0`.
    pub fn set(&mut self, index: usize, height: f32) -> f32 {
        let Some(slot) = self.heights.get_mut(index) else {
            return 0.0;
        };
        let height = height.max(0.0);
        let delta = height - *slot;
        if delta == 0.0 {
            return 0.0;
        }
        *slot = height;
        let mut node = index + 1;
        while node < self.tree.len() {
            self.tree[node] += f64::from(delta);
            node += lowest_bit(node);
        }
        delta
    }

    /// Replaces the `remove` rows starting at `at` with rows of the heights in `insert`, the rows after them shifting to fit. Both are clamped to the end.
    ///
    /// Only the sums from `at` onward are worked out again, and a replacement of as many rows as it removes touches just those rows, so an edit near the end of a long list costs a fraction of building the index over.
    pub fn splice(&mut self, at: usize, remove: usize, insert: impl IntoIterator<Item = f32>) {
        let at = at.min(self.len());
        let end = at.saturating_add(remove).min(self.len());
        let insert: Vec<f32> = insert.into_iter().map(|h| h.max(0.0)).collect();
        let levels = (usize::BITS - self.len().leading_zeros()) as usize;
        if insert.len() == end - at && insert.len() * levels < self.len() - at {
            for (offset, height) in insert.into_iter().enumerate() {
                self.set(at + offset, height);
            }
            return;
        }
        self.heights.splice(at..end, insert);
        self.tree.resize(self.heights.len() + 1, 0.0);
        for node in at + 1..self.tree.len() {
            let mut sum = f64::from(self.heights[node - 1]);
            let mut child = 1;
            while child < lowest_bit(node) {
                sum += self.tree[node - child];
                child <<= 1;
            }
            self.tree[node] = sum;
        }
    }

    /// Where row `index` starts: the combined height of every row before it. `index == len()` is the end of the last row; anything past it is clamped there.
    pub fn offset_of(&self, index: usize) -> f32 {
        self.prefix(index) as f32
    }

    /// The combined height of rows `start..end`, summed before it is rounded to `f32` so a span deep in a long list is as exact as one at its top.
    pub fn span(&self, start: usize, end: usize) -> f32 {
        (self.prefix(end) - self.prefix(start)).max(0.0) as f32
    }

    /// The combined height of every row.
    pub fn total(&self) -> f32 {
        self.offset_of(self.len())
    }

    fn prefix(&self, index: usize) -> f64 {
        let mut node = index.min(self.len());
        let mut sum = 0.0f64;
        while node > 0 {
            sum += self.tree[node];
            node -= lowest_bit(node);
        }
        sum
    }

    /// The row that `offset` falls inside, a row owning its top edge and not its bottom one. An offset above the first row is the first row, one below the last is the last, and an empty index answers `0`.
    pub fn row_at(&self, offset: f32) -> usize {
        let count = self.len();
        if count == 0 {
            return 0;
        }
        let mut remaining = f64::from(offset).max(0.0);
        let mut at = 0;
        let mut step = 1usize << (usize::BITS - 1 - count.leading_zeros());
        while step > 0 {
            let next = at + step;
            if next <= count && self.tree[next] <= remaining {
                at = next;
                remaining -= self.tree[next];
            }
            step >>= 1;
        }
        at.min(count - 1)
    }

    /// The rows worth building for a viewport `viewport_height` tall scrolled to `offset`, with `overscan` px built beyond each edge: a half-open `[first, last)`. The rows of no height right past either end are among them, since only a row that is built can tell that it takes room again.
    ///
    /// A viewport with no height answers no row.
    pub fn window(&self, offset: f32, viewport_height: f32, overscan: f32) -> (usize, usize) {
        let count = self.len();
        if viewport_height <= 0.0 || count == 0 {
            return (0, 0);
        }
        let overscan = overscan.max(0.0);
        let first = self.row_at(offset - overscan);
        let last = self.row_at(offset + viewport_height + overscan) + 1;
        let takes_none = |at: &usize| self.height(*at) <= 0.0;
        let before = (0..first).rev().take_while(takes_none).count();
        let after = (last..count).take_while(takes_none).count();
        (first - before, last + after)
    }
}

fn lowest_bit(node: usize) -> usize {
    node & node.wrapping_neg()
}

/// How tall the rows of a list stand, and so where each starts.
pub(crate) enum RowHeights {
    /// Every one of `count` rows this tall, so where a row starts is multiplied out and nothing is kept for any.
    Uniform { height: f32, count: usize },
    /// Each its own.
    Each(HeightIndex),
}

impl RowHeights {
    pub(crate) fn len(&self) -> usize {
        match self {
            Self::Uniform { count, .. } => *count,
            Self::Each(index) => index.len(),
        }
    }

    /// How tall row `index` is, `0.0` past the last.
    pub(crate) fn height(&self, index: usize) -> f32 {
        match self {
            Self::Uniform { height, count } if index < *count => *height,
            Self::Uniform { .. } => 0.0,
            Self::Each(heights) => heights.height(index),
        }
    }

    /// Where row `index` starts; the count, or anything past it, is where the last row ends.
    pub(crate) fn offset_of(&self, index: usize) -> f32 {
        match self {
            Self::Uniform { height, count } => index.min(*count) as f32 * height,
            Self::Each(heights) => heights.offset_of(index),
        }
    }

    /// The combined height of rows `start..end`.
    pub(crate) fn span(&self, start: usize, end: usize) -> f32 {
        match self {
            Self::Uniform { height, .. } => end.saturating_sub(start) as f32 * height,
            Self::Each(heights) => heights.span(start, end),
        }
    }

    /// Sets how tall row `index` is, answering by how much it grew: nothing where every row stands at one height.
    pub(crate) fn set(&mut self, index: usize, height: f32) -> f32 {
        match self {
            Self::Uniform { .. } => 0.0,
            Self::Each(heights) => heights.set(index, height),
        }
    }

    /// The row that `offset` falls inside, as [`HeightIndex::row_at`] answers it.
    pub(crate) fn row_at(&self, offset: f32) -> usize {
        match self {
            Self::Uniform { height, count } if *height > 0.0 => {
                ((offset / height).floor().max(0.0) as usize).min(count.saturating_sub(1))
            }
            Self::Uniform { .. } => 0,
            Self::Each(heights) => heights.row_at(offset),
        }
    }

    /// The rows worth building, as [`HeightIndex::window`] answers them; every row where they have no height, as there is no telling which show.
    pub(crate) fn window(&self, offset: f32, view: f32, overscan: f32) -> (usize, usize) {
        match self {
            Self::Uniform { count, .. } if view <= 0.0 || *count == 0 => (0, 0),
            Self::Uniform { height, count } if *height <= 0.0 => (0, *count),
            Self::Uniform { .. } => {
                let overscan = overscan.max(0.0);
                let first = self.row_at(offset - overscan);
                (first, self.row_at(offset + view + overscan) + 1)
            }
            Self::Each(heights) => heights.window(offset, view, overscan),
        }
    }
}

#[cfg(test)]
#[path = "height_index.test.rs"]
mod tests;
