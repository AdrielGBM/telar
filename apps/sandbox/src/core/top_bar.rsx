[logic]
use crate::core::contents::Section;
use crate::core::navigation::{NavigationProps, navigation};
use crate::core::theme::SandboxTheme;

/// The bar across the top of the guide: its name, the theme and the language it is read in, and on a narrow surface the button that opens the contents in a drawer.
pub struct Props {
    pub wide: Memo<bool>,
    pub drawer_open: RwSignal<bool>,
    pub chosen: RwSignal<Option<Section>>,
}

/// What the drawer's panel spends around its body: its title row and its padding.
const DRAWER_CHROME: f32 = 120.0;

let wide = props.wide;
let chosen = props.chosen;
// The drawer scrolls its body as a whole, out of reach of the list revealing its own cursor; held to the surface's height, the list scrolls itself.
let contents_height = memo(|| (use_surface_height() - DRAWER_CHROME).max(DRAWER_CHROME));

// The selects keep what is chosen in signals of their own, which follow the mode and the locale wherever those change: the system's scheme and the address move them too.
let theme_choice = signal(use_mode());
effect(move || {
    let now = use_mode();
    if theme_choice.peek() != now {
        theme_choice.set(now);
    }
});
let language = signal(use_locale());
effect(move || {
    let now = use_locale();
    if language.peek() != now {
        language.set(now);
    }
});

[view]
row role:banner width:100% height:56 shrink:0 align:center gap:12 pad_x:16 fill:$theme.surface stroke:$theme.border stroke_width_bottom:1
    if !$wide
        drawer open:props.drawer_open side:start title:t!("shell.contents")
            button slot:"trigger" icon:"lucide:menu" label:t!("shell.menu") variant:ghost tone:ink
            col height:$contents_height
                navigation chosen:chosen
    row gap:8 align:center grow:1 min_width:0
        if $wide
            icon name:"lucide:triangle" icon_size:20 color:$theme.ink a11y:hidden
        text "Telar" font_size:18 font_weight:700 color:$theme.ink
        if $wide
            text "{t!(\"shell.subtitle\")}" font_size:14 color:$theme.muted max_lines:1 ellipsis
    select label:t!("shell.theme") label_hidden value:theme_choice size:small width:104 on_change:(|mode: ModeId| set_mode(&mode))
        for mode in registered_modes() key mode.clone()
            option value:(mode.peek()) label:(SandboxTheme::by_mode($mode.name()).name)
    select label:t!("shell.language") label_hidden value:language size:small width:104 on_change:(|locale: LocaleTag| set_locale(locale))
        option value:(locale_tag!("en")) label:"English"
        option value:(locale_tag!("es")) label:"Español"
        option value:(locale_tag!("ar")) label:"العربية"
