[logic]
use crate::document::Picture;
use crate::strings;
use crate::view::drawing::Drawing;
use crate::view::picture_face::{PictureFaceProps, picture_face};
use crate::view::words::{link_to, words_for};
use telar::Destination;

/// A picture the application fetches, in the place of its words and copied as them: a link where the text makes it one.
pub(crate) struct Props {
    #[props(into)]
    pub picture: Reactive<Picture>,
    /// Whether it stands among words, so the place it will take is no taller than they are.
    #[props(default)]
    pub among_words: bool,
    pub drawing: Drawing,
}

let drawing = props.drawing.clone();
let among_words = props.among_words;
let picture = {
    let picture = props.picture.clone();
    memo(move || picture.get())
};
let pictures = drawing.pictures;
let source = memo(move || picture.with(|picture| pictures.source(picture)));
let name = memo(move || {
    picture.with(|picture| match &*picture.description {
        "" => strings::text(strings::PICTURE),
        words => words.to_owned(),
    })
});
let to: Memo<Option<Destination>> = {
    let drawing = drawing.clone();
    memo(move || picture.with(|picture| drawing.destination(picture.link.as_ref()?)))
};
let copied_to = {
    let drawing = drawing.clone();
    move || {
        picture
            .with(|picture| drawing.destination(&link_to(picture)))
            .map(CopiedAs::Link)
    }
};

[view]
row align:start min_width:0 max_width:100% copies:(picture.with(|picture| words_for(picture).text)) copied_as:(copied_to())
    if let Some(destination) = $to
        row align:start shrink:1 min_width:0 max_width:100% to:$destination a11y_label:$name
            row align:start shrink:1 min_width:0 max_width:100% a11y:hidden
                picture_face source:$source name:$name among_words:among_words
    else
        picture_face source:$source name:$name among_words:among_words
