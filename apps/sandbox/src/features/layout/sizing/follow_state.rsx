[logic]
let large = signal(false);
let side = memo(move || if large.get() { 72.0f32 } else { 36.0 });

fn disc(rect: Rect) -> RenderNode {
    RenderNode::rect(
        Rect::new(0.0, 0.0, rect.width, rect.height),
        RectStyle::filled(crate::core::theme::theme().success, rect.width / 2.0),
    )
}

[view]
col gap:12
    row gap:12 align:center height:80
        svg src:"badge.svg" a11y_label:"Badge" width:$side
        image src:"dot.png" alt:"Dot" width:$side radius:($side / 4.0)
        path d:"M4,12 A8,8 0 0 1 20,12 L20,20" view_box:"0 0 24 24" stroke:$theme.primary stroke_width:2 a11y_label:"Hook" width:$side
        canvas paint:disc a11y_label:"Disc" width:$side height:$side
        mask a11y_label:"Tile" width:$side height:$side
            box fill:$theme.ink radius:8 width:100% height:100%
            box fill:linear(horizontal, $theme.primary, $theme.purple) width:100% height:100%
        lazy when:true width:$side height:$side
            box fill:$theme.danger radius:8 width:100% height:100% role:(Role::Drawing) a11y_label:"Panel"
    button label:"Change the size" variant:ghost on_press:(|_| large.toggle())
