[logic]
use crate::shared::{IconContent, MarkTokens, gap_lg, gap_md, radius_surface};
use telar::preview::by_role;
use telar::{
    Canvas, Children, ControlSize, LayoutStyle, RectStyle, RenderNode, Role, SizeDimension,
    external,
};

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

/// A drawing the application keeps as rows of pixels, a bit each.
type Pixels = [u8; 8];

const TICK: Pixels = [0, 1, 3, 6, 140, 216, 112, 32];
const HEART: Pixels = [0, 102, 255, 255, 126, 60, 24, 0];
const CHEVRON: Pixels = [0, 0, 129, 195, 102, 60, 24, 0];
const WHEEL: Pixels = [24, 26, 2, 129, 129, 64, 88, 24];

/// `pixels` filling the box it is set in, in the ink of the text around it, drawn again as they change.
fn pixel_art(pixels: RwSignal<Pixels>) -> IconContent {
    IconContent::drawn(Children::one(move || {
        let art = Canvas::declaring(
            LayoutStyle::new()
                .width(SizeDimension::Percent(1.0))
                .height(SizeDimension::Percent(1.0)),
            move |rect, text| {
                let (width, height) = (rect.width / 8.0, rect.height / 8.0);
                let rows = pixels.get();
                let on = (0..64).filter(|at| rows[at / 8] & (128 >> (at % 8)) != 0);
                RenderNode::group(on.map(|at| {
                    let (column, row) = ((at % 8) as f32, (at / 8) as f32);
                    RenderNode::rect(
                        Rect::new(column * width, row * height, width, height),
                        RectStyle::filled(text.color.solid_color(), 0.0),
                    )
                }))
            },
        )?;
        Ok(telar::box_item(art))
    }))
}

/// A theme whose marks are drawings of the application's, the check's one the person changes.
fn drawn_marks(check: RwSignal<Pixels>) -> EditorTheme {
    EditorTheme {
        marks: MarkTokens::from([
            (Mark::Check, pixel_art(check)),
            (Mark::ChevronDown, pixel_art(signal(CHEVRON))),
            (Mark::Arc, pixel_art(signal(WHEEL))),
            (Mark::Close, telar::icon!("lucide:trash").into()),
        ]),
    }
}

[previews "Display/Mark" layout:padded]
One of the catalog's marks as a component, in the ink of the text around it: a chevron, a check, the magnifying glass a search field leads with. A theme draws any of them as an icon of its own, or as content the application draws as it runs, through `MarkTokens`, and every control that wears the mark follows.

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

[preview "Drawn by the application" matrix:themes]
let check = signal(TICK)
col theme:(drawn_marks(check)) align:start gap:(gap_md(ControlSize::Regular)) pad:(gap_lg(ControlSize::Regular))
        fill:$theme.surface radius:(radius_surface())
    row align:center gap:(gap_lg(ControlSize::Regular))
        checkbox label:"Snap to grid" selected:(signal(true))
        checkbox label:"Export all layers" selected:(signal(false))
        tag label:"Frames" selected:(signal(true))
    row align:center gap:(gap_lg(ControlSize::Regular))
        select label:"Export format" label_hidden value:(signal(Some("PNG")))
            option value:"PNG" label:"PNG"
            option value:"SVG" label:"SVG"
        spinner label:"Exporting…"
    button label:"Draw a heart for a check" variant:outline on_press:(move |_| check.set(HEART))

[play]
canvas.expect_toggled(by_role(Role::CheckBox).named("Snap to grid"), true)?;
canvas.click(by_role(Role::Button).named("Draw a heart for a check"))?;
canvas.expect_toggled(by_role(Role::CheckBox).named("Snap to grid"), true)?;
canvas.expect(by_role(Role::ProgressBar).named("Exporting…"))?;
canvas.expect_accessible()?;
