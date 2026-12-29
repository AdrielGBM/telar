//! [`Image`]: a picture and the words that stand for it, with the theme's loading placeholder while it loads and the words themselves where it could not; [`Bitmap`] is the leaf that draws a picture at hand.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use geometry_core::{ObjectFit, Rect};
use layout_core::{AlignItems, JustifyContent, LayoutError, LayoutStyle, NodeId, SizeDimension};
use platform_core::Event;
use reactive_core::{IntoReactive, ReactiveSource};
use remote_core::RemoteState;
use renderer_core::{
    BorderRadius, DrawCommand, ImageData, ImageFill, ImageSlice, Picture, PictureFit, Raster,
    RectStyle, ShapeStyle, TextWrap,
};
use theme_core::{ControlSize, use_theme_tokens};
use ui_tree::{Component, EventResult, RenderNode};

use crate::annotation::Accessible;
use crate::impl_leaf_widget;
use crate::inherit::use_inherited_text_style;
use crate::input_region::control_height;
use crate::layout_item::{Clip, ClippedItem, LayoutItem, box_item};
use crate::layout_leaf::{LayoutLeaf, PictureBox};
use crate::loading::Loading;
use crate::region::Region;
use crate::styled_container::StyledContainer;
use crate::text::Text;

/// How much smaller than the text around it the words of a picture that could not be had are drawn.
const CAPTION_RATIO: f32 = 0.85;
/// How much of its ink a caption keeps: the least that still reads at 4.5:1 on the quiet surface it sits on.
const QUIET_ALPHA: f32 = 0.7;

/// Where an [`Image`]'s picture is: still on its way, here, or not coming.
///
/// A decoded picture converts into one, so a picture at hand is handed as it is; so is the state of one that is asked for, by an asset loader or as remote data.
#[derive(Clone, Debug, Default)]
pub enum ImageSource {
    #[default]
    /// The picture has been requested and has not arrived.
    Loading,
    /// The decoded picture.
    Ready(Arc<ImageData>),
    /// The picture could not be loaded or decoded.
    Failed,
}

impl From<Arc<ImageData>> for ImageSource {
    fn from(data: Arc<ImageData>) -> Self {
        Self::Ready(data)
    }
}

impl From<ImageData> for ImageSource {
    fn from(data: ImageData) -> Self {
        Self::Ready(Arc::new(data))
    }
}

/// A picture nobody asked for is one that has not arrived.
impl<E> From<RemoteState<Arc<ImageData>, E>> for ImageSource {
    fn from(state: RemoteState<Arc<ImageData>, E>) -> Self {
        match state {
            RemoteState::Idle | RemoteState::Loading => Self::Loading,
            RemoteState::Ready(data) => Self::Ready(data),
            RemoteState::Failed(_) => Self::Failed,
        }
    }
}

/// A decoded picture handed to a prop that follows where a picture stands is that picture, ready.
impl IntoReactive<ImageSource> for Arc<ImageData> {
    fn into_source(self) -> ReactiveSource<ImageSource> {
        ReactiveSource::Constant(ImageSource::Ready(self))
    }
}

/// A decoded picture handed to a prop that follows where a picture stands is that picture, ready.
impl IntoReactive<ImageSource> for ImageData {
    fn into_source(self) -> ReactiveSource<ImageSource> {
        ReactiveSource::Constant(ImageSource::from(self))
    }
}

/// The state of a load handed to a prop that follows where a picture stands is where its load stands.
impl<E> IntoReactive<ImageSource> for RemoteState<Arc<ImageData>, E> {
    fn into_source(self) -> ReactiveSource<ImageSource> {
        ReactiveSource::Constant(ImageSource::from(self))
    }
}

/// Two pictures are equal when their pixels are, which their id stands for.
impl PartialEq for ImageSource {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Ready(data), Self::Ready(other)) => data.id() == other.id(),
            (Self::Loading, Self::Loading) | (Self::Failed, Self::Failed) => true,
            _ => false,
        }
    }
}

impl ImageSource {
    /// The size the image is when nothing places it: the picture's own, or a control's height square while there is none.
    fn natural_size(&self) -> (f32, f32) {
        match self {
            Self::Ready(data) if data.width() > 0 && data.height() > 0 => {
                (data.width() as f32, data.height() as f32)
            }
            _ => {
                let side = control_height(ControlSize::Regular);
                (side, side)
            }
        }
    }
}

/// How the picture is drawn, which the builder methods set after [`Image::new`] built what it shows, so each leaf reads it as it draws.
#[derive(Default)]
struct Look {
    radius: Option<Rc<dyn Fn() -> BorderRadius>>,
    priority: bool,
    slice: Option<Rc<dyn Fn() -> ImageSlice>>,
    raster: Option<Rc<dyn Fn() -> Raster>>,
}

impl Look {
    /// The radius of each corner, none under zero: a negative corner is no shape the clip can answer.
    fn rounded(&self) -> BorderRadius {
        let Some(radius) = &self.radius else {
            return BorderRadius::default();
        };
        let radius = radius();
        BorderRadius {
            top_left: radius.top_left.max(0.0),
            top_right: radius.top_right.max(0.0),
            bottom_right: radius.bottom_right.max(0.0),
            bottom_left: radius.bottom_left.max(0.0),
        }
    }
}

/// A picture, named for a reader by `alt`: what it shows, in words, or nothing at all for a picture that only decorates, which a reader then steps over.
///
/// While the picture loads it is the theme's loading placeholder at the size it will take, moving as the theme's loading motion says; where it cannot be had, a quiet box that shows `alt` instead. Its size is the picture's, or a control's height square while there is no picture yet; a single side placed in pixels has the other worked out from the picture's proportions. Place its size before the picture arrives and the page does not move when it does.
pub struct Image {
    shown: Region,
    picture_box: Rc<PictureBox>,
    look: Rc<RefCell<Look>>,
}

impl Image {
    /// An image laid out by `layout_style` that draws what `source_fn` gives, described to a reader by `alt_fn` and scaled into its box as `fit_fn` says.
    pub fn new<S: Into<String>>(
        layout_style: LayoutStyle,
        source_fn: impl Fn() -> ImageSource + 'static,
        alt_fn: impl Fn() -> S + 'static,
        fit_fn: impl Fn() -> ObjectFit + 'static,
    ) -> Result<Self, LayoutError> {
        let source: Rc<dyn Fn() -> ImageSource> = Rc::new(source_fn);
        let alt: Rc<dyn Fn() -> String> = Rc::new(move || alt_fn().into());
        let fit: Rc<dyn Fn() -> ObjectFit> = Rc::new(fit_fn);
        let look = Rc::new(RefCell::new(Look::default()));
        let picture_box = {
            let source = Rc::clone(&source);
            PictureBox::new(layout_style, move || source().natural_size())
        };
        let shown = {
            let source = Rc::clone(&source);
            let look = Rc::clone(&look);
            // A new picture is a new leaf, since its fitted rect is worked out from the picture.
            Region::filled(
                picture_box.initial_style(),
                move || source(),
                move |shown| {
                    let item: Box<dyn LayoutItem> = match shown {
                        ImageSource::Ready(data) => box_item(Bitmap::new(
                            filling(),
                            data,
                            Rc::clone(&fit),
                            Rc::clone(&look),
                        )?),
                        ImageSource::Loading => stand_in(&alt, &look, false)?,
                        ImageSource::Failed => stand_in(&alt, &look, true)?,
                    };
                    Ok(named(item, &alt))
                },
            )?
        };
        picture_box.follow_picture(shown.layout_node());
        Ok(Self {
            shown,
            picture_box,
            look,
        })
    }

    /// Keeps the image's layout style, the one [`new`](Self::new) took, in step with the reactive state it was built from, as [`StyledContainer::styled_by`](crate::StyledContainer::styled_by) keeps a box's: a side it leaves out is still worked out from the picture.
    pub fn styled_by(self, style: impl Fn() -> LayoutStyle + 'static) -> Self {
        self.picture_box.styled_by(self.shown.layout_node(), style);
        self
    }

    /// Draws the picture nine-sliced across the whole box: its corners at their own size, its edges stretched along the sides and its middle over the rest, the way a frame or a panel skin is drawn. Takes the place of the fit, which has nothing left to place.
    pub fn slice(self, slice_fn: impl Fn() -> ImageSlice + 'static) -> Self {
        self.look.borrow_mut().slice = Some(Rc::new(slice_fn));
        self
    }

    /// Samples the picture as `raster_fn` says, re-read as it changes, in place of how what holds it says its text and its pictures are ([`Declared::raster`](renderer_core::Declared::raster)).
    pub fn raster(self, raster_fn: impl Fn() -> Raster + 'static) -> Self {
        self.look.borrow_mut().raster = Some(Rc::new(raster_fn));
        self
    }

    /// Marks the picture as wanted with the page, the way a hero or a cover is: a document fetches it first and at once rather than when it nears the view. Elsewhere the picture is in the binary and already there.
    pub fn priority(self) -> Self {
        self.look.borrow_mut().priority = true;
        self
    }

    /// Rounds the picture's own corners, and its stand-in's, each by its own radius, re-read as it changes.
    pub fn radius(self, radius: impl IntoReactive<BorderRadius>) -> Self {
        self.look.borrow_mut().radius = Some(radius.into_source().keep());
        self
    }
}

impl Component for Image {
    fn view(&self) -> RenderNode {
        self.shown.view()
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        self.shown.on_event(event)
    }

    fn debug_name(&self) -> &'static str {
        "Image"
    }
}

impl LayoutItem for Image {
    fn layout_node(&self) -> NodeId {
        self.shown.layout_node()
    }
}

/// What fills the image's box, which is always sized by whoever places it or by the picture: all of it, and nothing of its own, so a picture larger than its place never widens what holds it.
fn filling() -> LayoutStyle {
    let whole = SizeDimension::Percent(1.0);
    LayoutStyle::new().width(whole).height(whole)
}

fn named(item: Box<dyn LayoutItem>, alt: &Rc<dyn Fn() -> String>) -> Box<dyn LayoutItem> {
    let alt = Rc::clone(alt);
    box_item(item.a11y_decorative().a11y_label(move || alt()))
}

/// The box a picture stands in, filling the image: while it loads, the theme's loading placeholder; where it `failed`, a quiet box with its words in it, as a page shows an image it could not fetch.
fn stand_in(
    alt: &Rc<dyn Fn() -> String>,
    look: &Rc<RefCell<Look>>,
    failed: bool,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let content: Vec<Box<dyn LayoutItem>> = if failed && !alt().is_empty() {
        let alt = Rc::clone(alt);
        let words = Text::declaring(
            move || alt(),
            LayoutStyle::new().min_width(0.0).shrink(1.0),
            |inherited| {
                let size = inherited.font_size * CAPTION_RATIO;
                let caption = inherited.with_font_size(size);
                let ink = caption.color.faded(QUIET_ALPHA);
                caption.with_color(ink).with_text_wrap(TextWrap::NoWrap)
            },
        )?
        .a11y_hidden();
        vec![box_item(ClippedItem::new(box_item(words), Clip::both()))]
    } else {
        Vec::new()
    };
    let look = Rc::clone(look);
    let stand_in = StyledContainer::new(
        filling()
            .flex_row()
            .align(AlignItems::CENTER)
            .justify(JustifyContent::CENTER)
            .pad_x(use_theme_tokens().spacing_sm()),
        move |_| {
            RectStyle::default()
                .with_fill(use_theme_tokens().surface_alt())
                .with_radius(look.borrow().rounded())
        },
        content,
    )?;
    let stand_in = if failed {
        stand_in
    } else {
        stand_in.painted_loading(Loading::new(|| true))
    };
    Ok(box_item(stand_in))
}

/// The leaf that draws a picture at hand, sized by `object-fit` and clipped to its corner radius.
pub(crate) struct Bitmap {
    data: Arc<ImageData>,
    leaf: LayoutLeaf,
    fit: Rc<dyn Fn() -> ObjectFit>,
    look: Rc<RefCell<Look>>,
}

impl Bitmap {
    fn new(
        layout_style: LayoutStyle,
        data: Arc<ImageData>,
        fit: Rc<dyn Fn() -> ObjectFit>,
        look: Rc<RefCell<Look>>,
    ) -> Result<Self, LayoutError> {
        let leaf = LayoutLeaf::register(layout_style)?;
        Ok(Self {
            data,
            leaf,
            fit,
            look,
        })
    }
}

impl Component for Bitmap {
    fn view(&self) -> RenderNode {
        let r = self.leaf.rect.get();
        let r_local = Rect {
            x: 0.0,
            y: 0.0,
            width: r.width,
            height: r.height,
        };
        let data = &self.data;
        let fit = (self.fit)();
        let look = self.look.borrow();
        let raster = match &look.raster {
            Some(raster) => raster(),
            None => use_inherited_text_style(self.leaf.node).raster,
        };
        let picture = || {
            let source = data.linked_source()?.clone();
            let fit = match (&look.slice, fit) {
                (Some(_), _) => return None,
                (None, ObjectFit::Fill) => PictureFit::Fill,
                (None, ObjectFit::Contain) => PictureFit::Contain,
                (None, ObjectFit::Cover) => PictureFit::Cover,
                (None, ObjectFit::ContainInteger | ObjectFit::Tile { .. }) => return None,
            };
            Some(Picture {
                source,
                width: data.width(),
                height: data.height(),
                fit,
                raster,
                priority: look.priority,
            })
        };
        let ((content, clip), fill) = match (&look.slice, fit) {
            (Some(slice), _) => ((r_local, false), ImageFill::Slice(slice())),
            (None, fit) => (
                geometry_core::fit_rect((data.width() as f32, data.height() as f32), r_local, fit),
                match fit {
                    ObjectFit::Tile { scale } => ImageFill::Tile { scale },
                    _ => ImageFill::Stretch,
                },
            ),
        };
        let image = RenderNode::Primitive(DrawCommand::Image {
            data: data.clone(),
            rect: content,
            raster,
            fill,
        });
        // Cover overflows the box. The renderer maps clip rects through the active matrix, so a local (0,0,w,h) clip composes with this widget's transform and any scroll. A radius clips a `Contain` fit too.
        let radius = look.rounded();
        let node = if clip || !radius.is_zero() {
            RenderNode::clip(r_local, radius, [image])
        } else {
            image
        };
        self.leaf
            .picture_at_layout_position(picture, renderer_core::Role::Drawing, node)
    }

    fn on_event(&mut self, _event: &Event) -> EventResult {
        EventResult::Ignored
    }

    fn debug_name(&self) -> &'static str {
        "Image"
    }
}

impl_leaf_widget!(Bitmap);

#[cfg(test)]
#[path = "image.test.rs"]
mod tests;
