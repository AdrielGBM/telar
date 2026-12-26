[logic]
use telar::Role;
use telar::preview::by_role;

[previews "Built-in tags/scroll" layout:centered]

[preview "Default" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
scroll width:240 height:160 a11y_label:"Scroll"
    col
        for number in 1..=12
            box pad_x:12 pad_y:8
                text "Layer {number}"

[preview "Fading where there is more"]
scroll width:240 height:160 fade_edges a11y_label:"Layers"
    col
        for number in 1..=12
            box pad_x:12 pad_y:8
                text "Layer {number}"

[preview "Coming to rest at each frame" signals(frame:0usize) matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
col gap:8 width:240
    scroll width:100% height:120 snap_x:start snapped:frame drag_scrolls wheel_scrolls_sideways a11y_label:"Frames"
        row
            for number in 1..=4
                box width:240 shrink:0 height:120 align:center justify:center radius:8 fill:$theme.surface_alt
                    text "Frame {number}"
    text "At frame {$frame + 1}" color:$theme.muted

[preview "Following its end" signals(lines:3usize following:true)]
col gap:8 width:280
    box role:log a11y_label:"Export log"
        scroll width:100% height:120 follow_end following:following
            col
                for number in 0..lines.get() key *number
                    text "Exported icon {$number + 1}"
    row gap:8
        button label:"Export another" variant:outline on_press:(move |_| lines.update(|n| *n += 1))
        button label:"Latest" variant:ghost tone:ink disabled:($following) on_press:(move |_| following.set(true))

[play]
for _ in 0..8 {
    canvas.click(by_role(Role::Button).named("Export another"))?;
}
canvas.expect_text("Exported icon 11")?;
canvas.expect_disabled(by_role(Role::Button).named("Latest"), true)?;

[preview "Headers that stay"]
scroll width:240 height:160 a11y_label:"Assets"
    col
        for kind in ["Icons", "Images", "Fonts"]
            col
                box pad_x:12 pad_y:8 fill:$theme.surface_alt sticky inset_top:0
                    text "{kind}" font_weight:semibold
                for number in 1..=4
                    box pad_x:12 pad_y:8
                        text "{kind} {number}"
