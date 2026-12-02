[logic]
use crate::shared::components::card::{CardProps, card};
use crate::shared::components::code_line::{CodeLineProps, code_line};
use crate::shared::components::doc_header::{DocHeaderProps, doc_header};
use crate::shared::components::example::{ExampleProps, example};
let picked = signal(Some("small"));
let action = signal(String::from("none yet"));
// Driven from the switches below, so the disabled row and the ticked one can be seen changing.
let cant_redo = signal(false);
let ruler = signal(true);
let shade = signal(0usize);
let shade_name = Reactive::of(move || ["System", "Light", "Dark"][shade.get()].to_string());

[view]
col gap:20
    doc_header kicker:"INTERACTION" title:"Menus & Selects" desc:"select and menu are components (from the components feature, not base tags) built on the overlay anchor: a button opens a panel positioned next to it, and only that panel blocks clicks — taps elsewhere fall through and dismiss it."
    example title:"select — a field that keeps one of its choices"
        card gap:10
            select label:"Size" value:picked
                option value:"small" label:"Small"
                option value:"medium" label:"Medium"
                option value:"large" label:"Large"
            text "Value · {$picked.unwrap_or_default()}" font_size:14 color:$theme.muted
        code_line code:"select value:picked   >   option value:'small' label:'Small'"
    example title:"menu — a click-triggered list of one-shot actions"
        card gap:10
            menu on_activate:(move |key| action.set(key))
                button slot:"trigger" label:"Actions" variant:ghost
                item key:(String::from("rename")) label:"Rename"
                item key:(String::from("duplicate")) label:"Duplicate"
            text "Last action · {$action}" font_size:14 color:$theme.muted
        code_line code:"menu on_activate:run   >   button slot:'trigger' label:'Actions'   ·   item key:'rename' label:'Rename'"
    example title:"A menu is a compound component — its rows are markup, not a list of strings"
        card gap:10
            menu
                button slot:"trigger" label:"Edit" variant:outline
                item label:"Undo" shortcut:"Mod+Z"
                item label:"Redo" shortcut:"Mod+Shift+Z" disabled:cant_redo
                separator
                group label:"Clipboard"
                    item label:"Cut" shortcut:"Mod+X"
                    item label:"Show ruler" selected:ruler
            row gap:10 align:center
                switch selected:cant_redo label:"Disable Redo"
                switch selected:ruler label:"Ruler"
        code_line code:"item label:'Redo' shortcut:'Mod+Shift+Z' disabled:x   ·   group label:'Clipboard'   >   item label:'Cut'   ·   item selected:on"
    example title:"A row can open a submenu — its rows are its children"
        card gap:10
            menu
                button slot:"trigger" label:"View" variant:ghost
                submenu label:"Theme" hint:shade_name
                    item label:"System" selected:(shade.is(0)) radio
                    item label:"Light" selected:(shade.is(1)) radio
                    item label:"Dark" selected:(shade.is(2)) radio
                item label:"Show ruler" selected:ruler
            text "Theme · {$shade_name}" font_size:14 color:$theme.muted
        code_line code:"submenu label:'Theme' hint:name   >   item label:'Dark' selected:(shade.is(2)) radio"
