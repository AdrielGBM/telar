[logic]
fn reading(value: Option<bool>) -> String {
    match value {
        Some(true) => "less motion".to_string(),
        Some(false) => "full motion".to_string(),
        None => "unknown".to_string(),
    }
}

let system = memo(|| reading(telar::use_system_reduced_motion()));
let chosen = memo(|| match telar::use_reduced_motion_override() {
    None => "follow the system".to_string(),
    forced => reading(forced),
});
let effective = memo(|| reading(telar::use_reduced_motion()));

[view]
col gap:8
    text "system · {$system}" font_size:15 color:$theme.ink
    text "the app's choice · {$chosen}" font_size:15 color:$theme.ink
    text "in effect · {$effective}" font_size:15 color:$theme.primary
    row gap:8 wrap
        button label:"Follow the system" variant:ghost on_press:(|_| telar::set_reduced_motion_override(None))
        button label:"Less motion" variant:ghost on_press:(|_| telar::set_reduced_motion_override(Some(true)))
        button label:"Full motion" variant:ghost on_press:(|_| telar::set_reduced_motion_override(Some(false)))
