use std::sync::Arc;

use telar::preview::{Play, PlayError, PlayResult, Query};
use telar::{Border, BorderRadius, Children, ImageData, RectStyle, ShapeStyle, StyledContainer};
use telar::{LayoutError, LayoutItem, LayoutStyle, Reactive, Text, box_item};

/// A sunset in bands, worked out rather than loaded, so a preview needs no file.
pub(crate) fn sunset() -> Arc<ImageData> {
    let (width, height) = (96u32, 64u32);
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let t = y as f32 / height as f32;
            let sun = ((x as f32 - 60.0).powi(2) + (y as f32 - 40.0).powi(2)).sqrt() < 12.0;
            let (r, g, b) = if sun {
                (255.0, 214.0, 102.0)
            } else if t < 0.62 {
                (40.0 + 200.0 * t, 60.0 + 80.0 * t, 140.0 - 60.0 * t)
            } else {
                (30.0, 40.0 + 30.0 * (1.0 - t), 70.0)
            };
            pixels.extend([r as u8, g as u8, b as u8, 255]);
        }
    }
    Arc::new(ImageData::new(pixels, width, height).expect("the loop writes every pixel"))
}

pub(super) fn text(content: &'static str) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let text = Text::declaring(move || content.to_string(), LayoutStyle::new(), |t| t)?;
    Ok(box_item(text))
}

pub(super) fn paragraph(content: &'static str) -> Children {
    Children::one(move || text(content))
}

pub(super) fn text_of(content: Reactive<String>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let text = Text::declaring(move || content.get(), LayoutStyle::new(), |t| t)?;
    Ok(box_item(text))
}

pub(super) fn tile(label: Reactive<String>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let text = text_of(label)?;
    let tile = StyledContainer::new(
        LayoutStyle::new()
            .padding_horizontal(12.0)
            .padding_vertical(6.0),
        |_| {
            let tokens = telar::use_theme_tokens();
            RectStyle::default()
                .with_fill(tokens.surface_alt())
                .with_border(Border::uniform(tokens.border(), 1.0))
                .with_radius(BorderRadius::all(tokens.radius()))
        },
        vec![text],
    )?;
    Ok(box_item(tile))
}

/// That the nodes `query` matches are named `names`, in reading order: the order a reader meets a list in after it was rearranged.
pub(super) fn expect_names(canvas: &mut Play, query: &Query, names: &[&str]) -> PlayResult {
    let read: Vec<String> = canvas
        .find_all(query)
        .into_iter()
        .map(|node| node.name)
        .collect();
    if read == names {
        Ok(())
    } else {
        Err(PlayError::new(format!(
            "expected {query} to read {names:?}, but it reads {read:?}"
        )))
    }
}

/// Hands an optional arg to its prop's setter only while the control holds a value, so an unset control leaves the prop as the component defaults it.
pub(super) trait Given: Sized {
    fn given<T>(self, value: Option<T>, set: impl FnOnce(Self, T) -> Self) -> Self {
        match value {
            Some(value) => set(self, value),
            None => self,
        }
    }
}

impl<B> Given for B {}
