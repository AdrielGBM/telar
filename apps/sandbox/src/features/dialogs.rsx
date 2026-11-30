[logic]
use crate::shared::components::card::{CardProps, card};
use crate::shared::components::code_line::{CodeLineProps, code_line};
use crate::shared::components::doc_header::{DocHeaderProps, doc_header};
use crate::shared::components::example::{ExampleProps, example};

const CONFIRM: OverlayName = OverlayName::new("confirm");
const NAV: OverlayName = OverlayName::new("nav");

[view]
col gap:20
    doc_header kicker:"OVERLAYS" title:"Dialogs" desc:"Dialog, drawer and tooltip — high-level widgets built on the overlay primitive (a top-layer portal that escapes clipping and blocks the page). Each renders its content only while open, so a closed overlay costs nothing and never eats a background click."
    example title:"Dialog — an opaque card centered over a dimming scrim; the scrim or Close dismisses"
        card gap:10
            text "Naming the dialog is what removes the signal(bool) per overlay: anything can open it by name — a menu item, a shortcut, a deep link — without the state being threaded down to it." font_size:13 color:$theme.muted
            button label:"Open dialog" on_press:(|| open_overlay(CONFIRM))
            dialog control:CONFIRM title:"Confirm"
                text "Body content here" font_size:14 color:$theme.ink
        code_line code:"dialog control:CONFIRM  >  …      open_overlay(CONFIRM)  from anywhere on this surface"
    example title:"Drawer — a full-height side panel pinned to an edge, over the same scrim"
        card gap:10
            button label:"Open drawer" on_press:(|| open_overlay(NAV))
            drawer control:NAV side:end title:"Navigation"
                text "Drawer content" color:$theme.ink
        code_line code:"drawer control:NAV side:end title:\"Navigation\"  >  text \"Drawer content\""
    example title:"Tooltip — a hover popup anchored just below its trigger"
        card gap:10
            tooltip text:"Helpful hint"
                button label:"Hover me"
        code_line code:"tooltip text:\"Helpful hint\"  >  button label:\"Hover me\""
