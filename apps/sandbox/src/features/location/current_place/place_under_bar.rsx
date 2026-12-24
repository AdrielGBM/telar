[logic]
const BAR: f32 = 44.0;

let view = use_scroll_viewport();
let here = memo(move || view.as_ref().and_then(|view| view.page_anchor_at(BAR)));
let shown = memo(move || {
    here.get()
        .map_or_else(|| "nothing".to_string(), |name| name.to_string())
});
let on_intro = memo(move || here.get().as_deref() == Some("place-intro"));
let on_usage = memo(move || here.get().as_deref() == Some("place-usage"));
let on_limits = memo(move || here.get().as_deref() == Some("place-limits"));

[style]
@place
    width: 100%
    height: 420
    pad: 16
    gap: 8

[view]
col width:100%
    row sticky inset_top:0 height:BAR width:100% gap:8 pad_x:12 align:center fill:$theme.surface stroke:$theme.border stroke_width_bottom:1 role:navigation a11y_label:"Places"
        box to:page_anchor("place-intro") current:$on_intro pad_x:10 pad_y:4 radius:6 fill:(if $on_intro { $theme.primary } else { $theme.surface_alt })
            text "Intro" font_size:13 color:(if $on_intro { $theme.on_primary } else { $theme.ink })
        box to:page_anchor("place-usage") current:$on_usage pad_x:10 pad_y:4 radius:6 fill:(if $on_usage { $theme.primary } else { $theme.surface_alt })
            text "Usage" font_size:13 color:(if $on_usage { $theme.on_primary } else { $theme.ink })
        box to:page_anchor("place-limits") current:$on_limits pad_x:10 pad_y:4 radius:6 fill:(if $on_limits { $theme.primary } else { $theme.surface_alt })
            text "Limits" font_size:13 color:(if $on_limits { $theme.on_primary } else { $theme.ink })
        text "under the bar: {$shown}" font_size:12 color:$theme.muted a11y:hidden
    col @place page_anchor:"place-intro" fill:$theme.surface_alt
        text "Intro" font_size:16 font_weight:600 color:$theme.ink
        text "Scroll this page: the bar sticks to the top of its view, and the link to the place under it is the current one." font_size:12 color:$theme.muted
    col @place page_anchor:"place-usage"
        text "Usage" font_size:16 font_weight:600 color:$theme.ink
        text "A link marked current: is announced as the current location of its set of links." font_size:12 color:$theme.muted
    col @place page_anchor:"place-limits" fill:$theme.surface_alt
        text "Limits" font_size:16 font_weight:600 color:$theme.ink
        text "Where two places meet at the line, the one below it is under it; of nested places, the innermost; a place in a scroll of its own counts only where that scroll shows it." font_size:12 color:$theme.muted
