[logic]
use crate::handed::Citation;
use crate::view::drawing::Drawing;

/// The application's own piece in place of a link, on the line of the word before it and copied as the link's words.
pub(crate) struct Props {
    pub cited: Memo<Citation>,
    /// The number of the footnote that goes back to it, for the first reference to one.
    #[props(into)]
    pub note: Reactive<Option<usize>>,
    pub drawing: Drawing,
}

let drawing = props.drawing.clone();
let cited = props.cited;
let note = props.note.clone();

[view]
row align:center kept_with_word copies:(cited.with(|cited| cited.copied())) copied_as:(CopiedAs::Link($cited.destination))
    if let Some(number) = $note.filter(|_| !drawing.in_rows)
        box absolute inset_top:0 inset_start:0 page_anchor:(props.drawing.reference_name($number))
    children drawing.citations.template with:cited
