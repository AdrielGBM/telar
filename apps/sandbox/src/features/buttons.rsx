[logic]
use crate::shared::components::card::{CardProps, card};
use crate::shared::components::code_line::{CodeLineProps, code_line};
use crate::shared::components::doc_header::{DocHeaderProps, doc_header};
use crate::shared::components::example::{ExampleProps, example};
let clicks = signal(0i32);
let hovering = signal(false);
let keys = signal(0i32);

[style]
@center
    align: center
    justify: center

[view]
col gap:20
    doc_header kicker:"INTERACTION" title:"Buttons" desc:"button is a component (from the components feature, not a base tag): it takes a label, a variant, a color and an on_press closure. The variant says how the color is carried (Solid, Outline, Soft or Ghost); the color defaults to the theme's primary."
    example title:"Variants"
        card
            row gap:12 wrap align:center
                button label:"Solid"
                button label:"Outline" variant:outline
                button label:"Soft" variant:soft
                button label:"Ghost" variant:ghost
                button label:"Danger" tone:$theme.danger
                button label:"Success" tone:$theme.success
        code_line code:"button label:'Save' variant:outline tone:danger"
    example title:"on_press — every click runs a closure that mutates a signal"
        card gap:12
            text "Clicks · {$clicks}" font_size:18 color:$theme.ink
            row gap:10
                button label:"+1" on_press:(|| $clicks += 1)
                button label:"+10" on_press:(|| $clicks += 10)
                button label:"Reset" variant:ghost on_press:(|| clicks.set(0))
        code_line code:"button label:'+1' on_press:|| $clicks += 1      ($x += n desugars to .update)"
    example title:"A whole box is clickable — on_press works on any container, not just buttons"
        card gap:10
            box @center fill:$theme.surface_alt radius:10 pad:20 on_press:(|| $clicks += 1)
                text "Tap anywhere in this card · {$clicks}" font_size:14 color:$theme.ink
            text "The card itself takes on_press; a child button would still win its own taps." font_size:12 color:$theme.muted
        code_line code:"box on_press(|| $clicks += 1)      (paren form: delimited, order-independent)"
    example title:"hover — a container restyles while the pointer is over it (mouse only)"
        card gap:10
            row gap:10 wrap
                box @center fill:$theme.surface_alt radius:10 pad:16 hover_style(fill:$theme.primary) width:150 height:64
                    text "Fill on hover" font_size:13 color:$theme.ink
                box @center fill:$theme.surface_alt stroke:$theme.border radius:10 pad:16 hover_style(stroke:$theme.primary) width:150 height:64
                    text "Stroke + radius" font_size:13 color:$theme.ink
            text "Each box carries its own hover_style(...) — different hovers in one file, no signals." font_size:12 color:$theme.muted
        code_line code:"box fill:$theme.surface_alt hover_style(fill:$theme.primary)      (swap style while hovered)"
    example title:"Event callbacks — on_hover (a bool) and on_any_key (a shortcut wherever focus is)"
        card gap:10
            box fill:$theme.surface_alt radius:10 pad:16 on_hover:(|h| hovering.set(h))
                text "hover me — hovering: {$hovering}" font_size:14 color:$theme.ink
            col on_any_key:(|key: &Key| -> bool { let shortcut = *key == Key::Char('k'); if shortcut { keys.update(|count| *count += 1); } shortcut }) shortcut_keys:k
                text "K pressed anywhere: {$keys}" font_size:14 color:$theme.muted
            text "on_hover fires with true/false; on_any_key hears a key wherever focus is, once the focused control left it, and shortcut_keys keeps the keys it answers from the browser." font_size:12 color:$theme.muted
        code_line code:"box on_hover(|h| hovering.set(h))   ·   col on_any_key(|k| …) shortcut_keys:k"
