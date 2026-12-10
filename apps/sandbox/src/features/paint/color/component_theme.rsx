[logic]
use crate::features::paint::color::themed_panel::{
    ThemedPanelContext, ThemedPanelProps, themed_panel,
};

[view]
themed_panel mode:"midnight"
    text "Nested at the call site, drawn in {$theme.name}" font_size:14 color:$theme.ink
    text "and inside the panel's context: {use_context::<ThemedPanelContext>().map(|panel| panel.mode).unwrap_or_default()}" font_size:12 color:$theme.muted
