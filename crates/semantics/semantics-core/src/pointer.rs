/// What a box does with the pointer over it, as a document has to be told: it finds what a press lands on by itself, and a press the app gave to one box would otherwise also focus, follow or select what the document finds under it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum PointerReach {
    /// The box says nothing: the pointer finds it unless a box around it lets the pointer through.
    #[default]
    Inherited,
    /// The box takes the pointer, inside one that lets it through too.
    Taken,
    /// The box lets the pointer through to what is drawn under it, but over the boxes inside that take it.
    Passed,
    /// The pointer finds neither the box nor anything inside it.
    Closed,
}
