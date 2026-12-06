//! A draw list as bytes, for a guest that keeps its own allocator: the guest encodes into a buffer it owns and lends, and the host decodes into commands it owns.
//!
//! Two limits of what crosses, both by design. A link to a scheme the host's URI policy refuses arrives as no link, and the box or run that carried it still draws. An image whose pixels live in a GPU texture the guest made cannot cross, since the texture belongs to the guest's device, and arrives as an image of its size with no pixels.

mod fonts;
mod frame;
mod intern;
mod value;

pub use frame::{DrawList, FrameDecoder, FrameEncoder, Pixels};
pub use wire_core::{WIRE_VERSION, WireError};

/// Why a lent frame could not be decoded.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FrameError {
    /// The bytes are not a well-formed draw list.
    #[error(transparent)]
    Malformed(#[from] WireError),
    /// The bytes do not begin with the draw list marker.
    #[error("not a draw list")]
    NotAFrame,
    /// The frame was encoded for another wire version than [`WIRE_VERSION`].
    #[error("draw list version {found}, expected {WIRE_VERSION}")]
    Version {
        /// The version the frame carries.
        found: u16,
    },
    /// The frame refers to a payload slot that holds nothing.
    #[error("slot {slot} names nothing")]
    UnknownSlot {
        /// The slot the frame names.
        slot: usize,
    },
    /// The frame was built on a frame other than the one decoded just before it, so the payloads it names instead of sending may be missing.
    #[error("frame {found} follows {last:?}, which the encoder did not build it on")]
    OutOfStep {
        /// The number of the frame decoded last, or `None` when there is none.
        last: Option<u64>,
        /// The number of the frame that arrived.
        found: u64,
    },
    /// The guest lent no pixels for the image with this id.
    #[error("the guest lent no pixels for image {0:#x}")]
    MissingImage(u64),
    /// The pixels lent for the image with this id do not hash to it.
    #[error("the pixels lent for image {0:#x} do not hash to it")]
    ImageMismatch(u64),
}
