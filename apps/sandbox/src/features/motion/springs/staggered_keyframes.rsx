[logic]
let bars: Vec<motion::Keyframes<f32>> = (0..6u64)
    .map(|i| {
        motion::Keyframes::<f32>::new(8.0)
            .hold(std::time::Duration::from_millis(i * 110))
            .then(
                48.0,
                std::time::Duration::from_millis(300),
                motion::Easing::EaseInOut,
            )
            .start(motion::Repeat::PingPong)
    })
    .collect();
let equalizer = move |rect: Rect| {
    let t = crate::core::theme::theme();
    let palette = [t.primary, t.success, t.warning, t.danger, t.purple, t.cyan];
    let (bar_w, gap) = (24.0f32, 8.0f32);
    let baseline = rect.y + rect.height;
    let render: Vec<RenderNode> = bars
        .iter()
        .enumerate()
        .map(|(i, kf)| {
            let h = kf.get();
            RenderNode::rect(
                Rect {
                    x: rect.x + i as f32 * (bar_w + gap),
                    y: baseline - h,
                    width: bar_w,
                    height: h,
                },
                RectStyle::filled(palette[i % palette.len()], 4.0),
            )
        })
        .collect();
    RenderNode::group(render)
};

[view]
canvas paint:equalizer width:196 height:56 a11y_label:"Six bars rising and falling in turn"
