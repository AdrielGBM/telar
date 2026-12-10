[style]
pub @mono
    font_family: crate::workbench::use_workbench_tokens().mono_family
    font_size: crate::workbench::use_workbench_tokens().mono_size

pub @muted
    color: crate::workbench::use_workbench_tokens().text_muted

pub @card
    stroke: crate::workbench::use_workbench_tokens().border_subtle
    stroke_width: $theme.border_width
    radius: $theme.radius_control
