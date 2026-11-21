/// Whether a document recolors what a box draws when its reader asks for forced colors.
///
/// A color swatch, the area a color is picked on and a picture are content: forcing their colors would make them say nothing, where a frame or a label has to follow the reader's palette. Every other target ignores it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum ForcedColors {
    /// The box is interface and takes the reader's palette.
    #[default]
    Adjust,
    /// The box and everything under it is color content and keeps the colors it was drawn in.
    Keep,
}
