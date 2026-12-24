[logic]
let scene = signal(0.0f32);
let colors = motion::Timeline::<Color>::builder(theme.get().primary)
    .then(
        theme.get().purple,
        std::time::Duration::from_millis(500),
        motion::Easing::Linear,
    )
    .then(
        theme.get().success,
        std::time::Duration::from_millis(500),
        motion::Easing::Linear,
    )
    .build();
let stage_color = memo(move || colors.sample(scene.get()));
let stage_scale = memo(move || 0.6 + 0.4 * scene.get());

[view]
scroll height:240 width:100%
    col width:100% gap:12
        text "Scroll: the stage holds still and plays as its track passes under it." font_size:12 color:$theme.muted
        col height:800 width:100% track_view_progress:scene view_range:contain
            box fill:$stage_color radius:10 height:160 width:100% sticky inset_top:40 align:center justify:center
                box scale:$stage_scale
                    text "p = {($scene * 100.0).round() / 100.0}" font_size:16 color:$theme.on_primary
        text "The track ended; so did the scene." font_size:12 color:$theme.muted
        box height:160 width:100%
