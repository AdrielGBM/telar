[logic]
use telar::Role;
use telar::preview::{by_role, by_text};

[previews "Built-in tags/overlay" layout:centered viewport:480x320]

[preview "Default" signals(open:true) matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
col
    button label:"Open" on_press:(move |_| open.set(true))
    if $open
        overlay align:center justify:center on_dismiss:(move |_| open.set(false))
            box role:dialog a11y_label:"Overlay" pad:24 radius:12 gap:12 fill:$theme.surface stroke:$theme.border stroke_width:1
                text "Overlay"
                button label:"Close" on_press:(move |_| open.set(false))

[play]
canvas.click(by_role(Role::Button).named("Close"))?;
canvas.expect_absent(by_text("Overlay"))?;
