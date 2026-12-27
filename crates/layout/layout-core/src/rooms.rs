//! [`Rooms`]: where a box may be set when it has the choice of two places of different shapes.

use geometry_core::Size;

/// How far past a room a box still stands in it: the grid of physical pixels rounds a box capped to its room up by less than one.
const ROUNDED: f32 = 1.0;

/// The rooms a box may be laid out in ([`LayoutStyle::max_size_within`](crate::LayoutStyle::max_size_within)): one, or one and another it takes where the first does not hold it. A box that fits neither takes the one that shows the most of it, and is capped to that.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rooms {
    asked: Size,
    other: Option<Size>,
}

impl From<Size> for Rooms {
    fn from(asked: Size) -> Self {
        Self { asked, other: None }
    }
}

impl Rooms {
    /// These, with `other` where the first does not hold the box.
    pub fn or(self, other: Size) -> Self {
        Self {
            other: Some(other),
            ..self
        }
    }

    /// The other room, where a box of `size` takes it over the first.
    pub fn other_for(&self, size: Size) -> Option<Size> {
        let other = self.other?;
        let takes_other = match (holds(self.asked, size), holds(other, size)) {
            (true, _) => false,
            (false, true) => true,
            (false, false) => shown(other, size) > shown(self.asked, size),
        };
        takes_other.then_some(other)
    }

    /// The least box covering every room, which a box is first laid out in to learn the size it asks for.
    pub(crate) fn widest(&self) -> Size {
        let other = self.other.unwrap_or(self.asked);
        Size::new(
            self.asked.width.max(other.width),
            self.asked.height.max(other.height),
        )
    }

    /// The room a box of `size` laid out in the [`widest`](Self::widest) has to be laid out in again, or `None` where it fits one as it is.
    pub(crate) fn capping(&self, size: Size) -> Option<Size> {
        let room = self.other_for(size).unwrap_or(self.asked);
        (!holds(room, size)).then_some(room)
    }

    pub(crate) fn is_choice(&self) -> bool {
        self.other.is_some()
    }
}

fn holds(room: Size, size: Size) -> bool {
    size.width <= room.width + ROUNDED && size.height <= room.height + ROUNDED
}

/// How much of a box of `size` `room` shows, in square pixels.
fn shown(room: Size, size: Size) -> f32 {
    size.width.min(room.width) * size.height.min(room.height)
}
