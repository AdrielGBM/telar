[logic]
use crate::shared::components::card::{CardProps, card};
use crate::shared::components::code_line::{CodeLineProps, code_line};
use crate::shared::components::doc_header::{DocHeaderProps, doc_header};
use crate::shared::components::example::{ExampleProps, example};
use telar_components::SelectOption;
let picked = signal(Some("small"));
let sizes = vec![
    SelectOption::new("small", "Small"),
    SelectOption::new("medium", "Medium"),
    SelectOption::new("large", "Large"),
];
let action = signal(0usize);
// Driven from the switches below, so the disabled row and the ticked one can be seen changing.
let cant_redo = signal(false);
let ruler = signal(true);
let shade = signal(0usize);
let shade_name = Reactive::of(move || ["System", "Light", "Dark"][shade.get()].to_string());
let on_system = Reactive::of(move || shade.get() == 0);
let on_light = Reactive::of(move || shade.get() == 1);
let on_dark = Reactive::of(move || shade.get() == 2);

[view]
col gap:20
    doc_header kicker:"INTERACTION" title:"Menus & Selects" desc:"select and menu are components (from the components feature, not base tags) built on the overlay anchor: a trigger button opens a panel positioned next to it, and only that panel blocks clicks — taps elsewhere fall through and dismiss it."
    example title:"select — a field that keeps one of its choices"
        card gap:10
            select label:"Size" value:picked options:sizes
            text "Value · {$picked.unwrap_or_default()}" font_size:14 color:$theme.muted
        code_line code:"select value:picked options:(vec![SelectOption::new('small', 'Small'), …])"
    example title:"menu — a click-triggered list of one-shot actions"
        card gap:10
            menu label:"Actions" on_select:(|i| action.set(i))
                item label:"Rename"
                item label:"Duplicate"
            text "Last action index · {$action}" font_size:14 color:$theme.muted
        code_line code:"menu label:'Actions'   >   item label:'Rename'"
    example title:"A menu is a compound component — its rows are markup, not a list of strings"
        card gap:10
            menu label:"Edit" bordered
                item label:"Undo" shortcut:"Mod+Z"
                item label:"Redo" shortcut:"Mod+Shift+Z" disabled:cant_redo
                separator
                group label:"Clipboard"
                item label:"Cut" shortcut:"Mod+X"
                item label:"Show ruler" checked:ruler on_press:(|| ruler.set(!ruler.get()))
            row gap:10 align:center
                switch selected:cant_redo label:"Disable Redo"
                switch selected:ruler label:"Ruler"
        code_line code:"item label:'Redo' shortcut:'Mod+Shift+Z' disabled:x   ·   separator   ·   group label:'…'   ·   item checked:on"
    example title:"A row can open a submenu — its rows are its children"
        card gap:10
            menu label:"View"
                submenu label:"Theme" hint:shade_name
                    item label:"System" checked:on_system radio on_press:(|| shade.set(0))
                    item label:"Light" checked:on_light radio on_press:(|| shade.set(1))
                    item label:"Dark" checked:on_dark radio on_press:(|| shade.set(2))
                item label:"Show ruler" checked:ruler on_press:(|| ruler.set(!ruler.get()))
            text "Theme · {$shade_name}" font_size:14 color:$theme.muted
        code_line code:"submenu label:'Theme' hint:name   >   item label:'Dark' checked:on radio"
