[logic]
use crate::shared;
use telar::{ControlSize, EnterKey, Lines, RwSignal, TabKey, TextWrap};

/// How many lines `code` holds, the one after its last line break included.
fn lines_in(code: RwSignal<String>) -> Reactive<u32> {
    Reactive::of(move || code.with(|code| code.matches('\n').count() as u32 + 1))
}

[previews "Workbench/Line gutter" layout:padded]

[preview "Default" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
line_gutter line_count:12 first_line:1 size:regular

[preview "An excerpt"]
line_gutter line_count:3 first_line:998

[preview "Beside an input" values(code:signal("fn main() {\n    println!(\"hello\");\n}\n".to_string()))]
col stroke:(shared::control_border()) stroke_width:(shared::border_width()) radius:(shared::radius_item()) pad:8
    scroll height:160 a11y_label:"Editor"
        row gap:12
            line_gutter line_count:(lines_in(code))
            input value:code lines:(Lines::Several { wrap: TextWrap::NoWrap, tab_key: TabKey::Indents, enter_key: EnterKey::BreaksLine }) width:320
                    font_size:(ControlSize::Regular.text_scale())em a11y_label:"Code"
