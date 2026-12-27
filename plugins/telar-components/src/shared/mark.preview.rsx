[logic]
use crate::shared::{MarkTokens, gap_lg, gap_md, radius_surface};
use telar::preview::by_role;
use telar::{ControlSize, Role, external};

/// A theme that draws some marks as other icons: what an application whose controls wear its own supplies.
#[derive(Clone, telar::ThemeTokens)]
#[theme(default(
    primary,
    on_primary,
    radius,
    spacing,
    icon_size,
    muted,
    scrollbar,
    ink,
    surface,
    surface_alt,
    border,
    success,
    warning,
    error,
    on_error,
    info,
    highlight_low,
    highlight_med,
    highlight_high
))]
struct EditorTheme {
    #[theme(extension)]
    marks: MarkTokens,
}

fn other_marks() -> EditorTheme {
    EditorTheme {
        marks: MarkTokens::from([
            (Mark::Check, telar::icon!("lucide:star")),
            (Mark::ChevronDown, telar::icon!("lucide:plus")),
            (Mark::ChevronUp, telar::icon!("lucide:minus")),
            (Mark::Close, telar::icon!("lucide:trash")),
            (Mark::Search, telar::icon!("lucide:zoom-in")),
            (Mark::External, telar::icon!("lucide:copy")),
        ]),
    }
}

[previews "Display/Mark" layout:padded]
One of the catalog's marks as a component, in the ink of the text around it: a chevron, a check, the magnifying glass a search field leads with. A theme draws any of them as an icon of its own instead through `MarkTokens`, and every control that wears the mark follows.

[preview "Default" matrix:[(mode size) (mode (dir locale):[(ltr en) (rtl ar)])]]
mark name:Mark::Search size:regular

[preview "Drawn as other icons" matrix:themes]
col theme:(other_marks()) align:start gap:(gap_md(ControlSize::Regular)) pad:(gap_lg(ControlSize::Regular))
        fill:$theme.surface radius:(radius_surface())
    row align:center gap:(gap_lg(ControlSize::Regular))
        checkbox label:"Snap to grid" selected:(signal(true))
        checkbox label:"Export all layers" indeterminate
    row align:center gap:(gap_lg(ControlSize::Regular))
        tag label:"Frames" selected:(signal(true))
        tag label:"Components" selected:(signal(false))
    select label:"Export format" label_hidden value:(signal(Some("PNG")))
        option value:"PNG" label:"PNG"
        option value:"SVG" label:"SVG"
        option value:"PDF" label:"PDF"
    accordion
        accordion_item title:"Fill" open:(signal(true))
            text "Solid, 100%"
        accordion_item title:"Stroke"
            text "Inside, 1 px"
    text_input label:"Search layers" on_clear:(|| {}) value:(signal("Logo".to_string()))
        mark slot:"leading" name:Mark::Search
    link label:"Open in browser" to:(external("https://example.com/prototype"))

[play]
canvas.expect_toggled(by_role(Role::CheckBox).named("Snap to grid"), true)?;
canvas.expect_toggled(by_role(Role::Button).named("Frames"), true)?;
canvas.expect(by_role(Role::ComboBox).named("Export format"))?;
canvas.expect_toggled(by_role(Role::Disclosure).containing("Stroke"), false)?;
canvas.expect_accessible()?;
