[logic]
use std::sync::Arc;

use telar::{IconName, SvgData};

fn layers() -> Arc<SvgData> {
    match telar::icon!("lucide:layers") {
        IconName::Baked { svg, .. } => svg,
        IconName::Named(_) => unreachable!("an icon named by a literal is baked"),
    }
}

[previews "Built-in tags/svg" layout:centered]

[preview "Default" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
svg src:(layers()) color:$theme.ink a11y_label:"Svg" width:48 height:48

[preview "In the ink of the theme" matrix:themes]
row gap:16
    svg src:(layers()) color:$theme.ink a11y:hidden width:32 height:32
    svg src:(layers()) color:$theme.primary a11y:hidden width:32 height:32
    svg src:(layers()) color:$theme.muted a11y:hidden width:32 height:32

[preview "Strokes of another width"]
row gap:16
    svg src:(layers()) stroke_width:1 a11y:hidden width:48 height:48
    svg src:(layers()) stroke_width:3 a11y:hidden width:48 height:48
