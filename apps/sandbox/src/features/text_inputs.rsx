[logic]
use crate::shared::components::card::{CardProps, card};
use crate::shared::components::code_line::{CodeLineProps, code_line};
use crate::shared::components::doc_header::{DocHeaderProps, doc_header};
use crate::shared::components::example::{ExampleProps, example};
let name = signal(String::new());
let query = signal(String::new());

[view]
col gap:20
    doc_header kicker:"INTERACTION" title:"Text input" desc:"text_input wraps the input primitive in a bordered, padded box (from the components catalog, not a base tag): an optional label stacks above it, and a muted placeholder shows while the bound value is empty."
    example title:"A labeled input and a placeholder-only input, both bound to their own signal"
        card gap:10
            text_input value:name label:"Name" placeholder:"Type your name"
            text_input value:query placeholder:"Search…"
            text "Hello, {$name}" font_size:14 color:$theme.muted
        code_line code:"text_input value:name label:'Name' placeholder:'Type your name'   (bordered box + label + muted placeholder while empty)"
