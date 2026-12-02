use telar::preview::{Axis, Layout, Matrix, PreviewEntry, by_role, preview};
use telar::{
    AlignItems, BorderRadius, Children, Container, ControlSize, Direction, LayoutError, LayoutItem,
    LayoutStyle, MarkupCall, RectStyle, Role, ShapeStyle, StyledContainer, box_item, external,
    markup, provide_theme, signal, use_theme_tokens,
};

use super::sample;
use crate::shared::declared_rows::Rows;
use crate::shared::{gap_lg, gap_md, radius_surface};
use crate::{
    AccordionItemProps, AccordionProps, CheckboxProps, GlyphProps, LinkProps, Mark, MarkTokens,
    OptionProps, SelectProps, TagProps, TextInputProps, accordion, accordion_item, checkbox, glyph,
    link, option, select, tag, text_input,
};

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

fn icon_marks() -> EditorTheme {
    EditorTheme {
        marks: MarkTokens::from([
            (Mark::Check, telar::icon!("lucide:check")),
            (Mark::Dash, telar::icon!("lucide:minus")),
            (Mark::Plus, telar::icon!("lucide:plus")),
            (Mark::ChevronDown, telar::icon!("lucide:chevron-down")),
            (Mark::ChevronUp, telar::icon!("lucide:chevron-up")),
            (Mark::ChevronForward, telar::icon!("lucide:chevron-right")),
            (Mark::ChevronBack, telar::icon!("lucide:chevron-left")),
            (Mark::Close, telar::icon!("lucide:x")),
            (Mark::Search, telar::icon!("lucide:search")),
            (Mark::External, telar::icon!("lucide:external-link")),
        ]),
    }
}

fn formats() -> Rows<&'static str> {
    markup(|rows| {
        for format in ["PNG", "SVG", "PDF"] {
            MarkupCall::call(
                rows,
                OptionProps::props().value(format).label(format).build(),
                option,
            )?;
        }
        Ok(())
    })
}

fn row(children: Vec<Box<dyn LayoutItem>>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let row = Container::new(
        LayoutStyle::row()
            .align_items(AlignItems::CENTER)
            .gap(gap_lg(ControlSize::Regular)),
        children,
    )?;
    Ok(box_item(row))
}

fn editor_panel() -> Result<Box<dyn LayoutItem>, LayoutError> {
    let choices = row(vec![
        checkbox(
            CheckboxProps::props()
                .label("Snap to grid")
                .selected(signal(true))
                .build(),
        )?,
        checkbox(
            CheckboxProps::props()
                .label("Export all layers")
                .indeterminate(true)
                .build(),
        )?,
    ])?;
    let filters = row(vec![
        tag(TagProps::props()
            .label("Frames")
            .selected(signal(true))
            .build())?,
        tag(TagProps::props()
            .label("Components")
            .selected(signal(false))
            .build())?,
    ])?;
    let export = select(
        SelectProps::props()
            .value(signal(Some("PNG")))
            .children(formats())
            .build(),
    )?;
    let layers = accordion(
        AccordionProps::props()
            .children(Children::new(|| {
                Ok(vec![
                    accordion_item(
                        AccordionItemProps::props()
                            .title("Fill")
                            .open(signal(true))
                            .children(sample::paragraph("Solid, 100%"))
                            .build(),
                    )?,
                    accordion_item(
                        AccordionItemProps::props()
                            .title("Stroke")
                            .children(sample::paragraph("Inside, 1 px"))
                            .build(),
                    )?,
                ])
            }))
            .build(),
    )?;
    let search = text_input(
        TextInputProps::props()
            .label("Search layers")
            .leading(Children::one(|| {
                glyph(GlyphProps::props().shape(Mark::Search).build())
            }))
            .on_clear(|| {})
            .value(signal("Logo".to_string()))
            .build(),
    )?;
    let docs = link(
        LinkProps::props()
            .label("Open in browser")
            .to(external("https://example.com/prototype"))
            .build(),
    )?;
    let panel = StyledContainer::new(
        LayoutStyle::new()
            .flex_column()
            .align_items(AlignItems::START)
            .gap(gap_md(ControlSize::Regular))
            .padding_all(gap_lg(ControlSize::Regular)),
        |_| {
            RectStyle::default()
                .with_fill(use_theme_tokens().surface())
                .with_radius(BorderRadius::all(radius_surface()))
        },
        vec![choices, filters, export, layers, search, docs],
    )?;
    Ok(box_item(panel))
}

pub(crate) fn previews() -> Vec<PreviewEntry> {
    vec![
        preview!(marks, "Drawn as icons", |_p| {
            provide_theme(icon_marks(), editor_panel).map(box_item)
        })
        .title("Theming/Marks")
        .layout(Layout::Padded)
        .matrix(Matrix::Axes(&[
            Axis::RegisteredModes,
            Axis::Dir(&[Direction::Ltr, Direction::Rtl]),
        ]))
        .play(|canvas| {
            canvas.expect_toggled(by_role(Role::CheckBox).named("Snap to grid"), true)?;
            canvas.expect_toggled(by_role(Role::Button).named("Frames"), true)?;
            canvas.expect_toggled(by_role(Role::Disclosure).containing("Stroke"), false)?;
            canvas.expect_accessible()
        }),
    ]
}
