[logic]
let progress = motion::Keyframes::<f32>::new(0.0)
    .then(
        100.0,
        std::time::Duration::from_millis(1100),
        motion::Easing::EaseInOut,
    )
    .start(motion::Repeat::Once);
let drawn = progress.clone();
let bar = move |rect: Rect| {
    let t = crate::core::theme::theme();
    let done = (drawn.get() / 100.0).clamp(0.0, 1.0);
    RenderNode::group([
        RenderNode::rect(
            rect,
            RectStyle::filled(Color::rgba(t.muted.r, t.muted.g, t.muted.b, 0.25), 7.0),
        ),
        RenderNode::rect(
            Rect {
                x: rect.x,
                y: rect.y,
                width: rect.width * done,
                height: rect.height,
            },
            RectStyle::filled(t.primary, 7.0),
        ),
    ])
};

[view]
row gap:12 align:center wrap
    canvas paint:bar width:240 height:14 a11y:hidden
    text "{$progress.round()}%" font_size:12 color:$theme.muted
    button label:"Replay" on_press:(|_| progress.restart())
