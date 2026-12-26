/// Said of each box a modal layer is made of: while it is drawn, the keyboard stays inside the layer and the rest of its surface is out of reach, for a reader as much as for Tab.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Modal {
    /// Names the layer, the same on every box it is made of: the id of the first of them.
    pub layer: crate::ElementId,
    /// The control the layer was opened from, which stays within reach while the layer is up: a select's combobox keeps the keyboard while its list is open, and a menu button still says its menu is expanded.
    pub opened_from: Option<crate::ElementId>,
}

/// Said of each box a layer drawn over the page is made of, while it is up: what the layer takes from the page around it. Either kind keeps the wheel turned over its own boxes, and a finger dragged across them, from scrolling the page.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LayerMark {
    /// Everything: the page is out of reach until the layer goes.
    Modal(Modal),
    /// Only what its own boxes cover: the page around them stays in use and is still read.
    Modeless,
}

impl LayerMark {
    /// What it says of a modal layer, or `None` for a modeless one.
    pub fn modal(self) -> Option<Modal> {
        match self {
            Self::Modal(modal) => Some(modal),
            Self::Modeless => None,
        }
    }
}
