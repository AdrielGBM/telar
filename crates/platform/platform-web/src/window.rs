//! The browser surface, as a window.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use platform_core::{Cursor, Window};

use crate::dom;
use crate::platform::{Listener, listen};

struct Inner {
    host: web_sys::HtmlElement,
    /// CSS pixels — which are the logical pixels layout works in, so nothing is converted.
    width: Cell<u32>,
    height: Cell<u32>,
    scale: Cell<f64>,
    /// Listened to only while there is work to lose: a page that always listens is never kept to come back to at once.
    unload: RefCell<Option<Listener>>,
}

/// One element of a page, presented as a window.
///
/// Its logical size is the element's own, in CSS pixels: a Telar layout and a CSS layout agree on what a pixel is, so an app mounted in a 900-pixel column lays out to 900 whether the page put that column there with a media query or a flex rule.
///
/// [`Window::width`] and [`Window::height`], though, report **device** pixels — the same contract every other backend keeps, because what asks for them is a renderer sizing its backing store. What lays out asks for the logical size instead, through the resize event.
#[derive(Clone)]
pub struct WebWindow {
    inner: Rc<Inner>,
}

impl WebWindow {
    /// A window filling `host`, measured once on creation.
    pub fn new(host: web_sys::HtmlElement) -> Self {
        let window = Self {
            inner: Rc::new(Inner {
                host,
                width: Cell::new(0),
                height: Cell::new(0),
                scale: Cell::new(1.0),
                unload: RefCell::default(),
            }),
        };
        window.measure();
        window
    }

    /// The element this app fills, for a renderer that needs to put something inside it.
    pub fn host(&self) -> &web_sys::HtmlElement {
        &self.inner.host
    }

    /// Re-reads the host's size and the device pixel ratio, reporting what changed.
    pub fn measure(&self) -> Measured {
        let rect = self.inner.host.get_bounding_client_rect();
        // A host with no height of its own — a bare `<body>` — would lay out to nothing, so it takes the viewport instead. Width is safe to read as-is: a block element always has one.
        let viewport = dom::window();
        let width = rect.width().max(1.0).round() as u32;
        // While the document scrolls the page the host is as tall as the content, and the surface is the part of it the viewport shows: its layout viewport, which unlike `innerHeight` holds still while a mobile address bar slides away, so scrolling never relays the page out.
        let height = if self.scrolls_the_document() {
            dom::document()
                .document_element()
                .map_or(0, |root| root.client_height())
                .max(1) as u32
        } else if rect.height() >= 1.0 {
            rect.height().round() as u32
        } else {
            viewport
                .inner_height()
                .ok()
                .and_then(|v| v.as_f64())
                .unwrap_or(600.0)
                .max(1.0)
                .round() as u32
        };
        let scale = viewport.device_pixel_ratio().max(0.5);
        let measured = Measured {
            size: self.inner.width.get() != width || self.inner.height.get() != height,
            scale: self.inner.scale.get() != scale,
        };
        self.inner.width.set(width);
        self.inner.height.set(height);
        self.inner.scale.set(scale);
        measured
    }

    /// Where a client-space point sits on the surface, in the logical pixels layout uses.
    ///
    /// While the document scrolls the page, the app already adds the page's offset to find the content under a point, so the document's own scroll is taken back out here.
    pub fn to_local(&self, client_x: f64, client_y: f64) -> (f64, f64) {
        let rect = self.inner.host.get_bounding_client_rect();
        let (scroll_x, scroll_y) = if self.scrolls_the_document() {
            let window = dom::window();
            (
                window.scroll_x().unwrap_or_default(),
                window.scroll_y().unwrap_or_default(),
            )
        } else {
            (0.0, 0.0)
        };
        (
            client_x - rect.left() - scroll_x,
            client_y - rect.top() - scroll_y,
        )
    }

    /// Whether the surface's primary scroll is the document's own scroll, which the document backend says on the host.
    fn scrolls_the_document(&self) -> bool {
        self.inner
            .host
            .has_attribute(platform_core::primary_scroll::DOCUMENT_SCROLL_ATTRIBUTE)
    }

    /// The host's size in CSS pixels — what lays out.
    pub fn logical_size(&self) -> (u32, u32) {
        (self.inner.width.get(), self.inner.height.get())
    }

    fn device_pixels(&self, css: u32) -> u32 {
        (css as f64 * self.inner.scale.get()).round().max(1.0) as u32
    }
}

impl Window for WebWindow {
    fn width(&self) -> u32 {
        self.device_pixels(self.inner.width.get())
    }

    fn height(&self) -> u32 {
        self.device_pixels(self.inner.height.get())
    }

    fn request_redraw(&self) {
        crate::platform::request_frame();
    }

    fn now(&self) -> web_time::Instant {
        web_time::Instant::now()
    }

    fn wall_now(&self) -> web_time::SystemTime {
        web_time::SystemTime::now()
    }

    /// The device pixel ratio. A renderer drawing pixels multiplies by it to fill the backing store; one drawing DOM ignores it, because the browser has already applied it.
    fn scale_factor(&self) -> f64 {
        self.inner.scale.get()
    }

    fn set_title(&self, title: &str) {
        dom::document().set_title(title);
    }

    /// Has the browser ask before it closes, reloads or leaves the page, in words of its own.
    fn hold_unload(&self, is_held: bool) {
        let listener = is_held.then(|| {
            listen(dom::window().as_ref(), "beforeunload", false, |event| {
                event.prevent_default();
                // What a browser that takes no notice of the default prevented reads.
                let _ = js_sys::Reflect::set(&event, &"returnValue".into(), &"unsaved".into());
            })
        });
        *self.inner.unload.borrow_mut() = listener;
    }

    fn set_tab_leaves(&self, leaves: platform_core::TabLeaves) {
        crate::platform::set_tab_leaves(leaves);
    }

    fn set_consumed_keys(&self, kept: platform_core::SurfaceConsumedKeys) {
        crate::platform::set_consumed_keys(kept);
    }

    fn set_cursor(&self, cursor: Cursor) {
        let name = match cursor {
            Cursor::Default => "default",
            Cursor::Pointer => "pointer",
            Cursor::Crosshair => "crosshair",
            Cursor::Grab => "grab",
            Cursor::Grabbing => "grabbing",
            Cursor::ColResize => "col-resize",
            Cursor::RowResize => "row-resize",
            Cursor::EwResize => "ew-resize",
            Cursor::NsResize => "ns-resize",
            Cursor::NwseResize => "nwse-resize",
            Cursor::NeswResize => "nesw-resize",
            Cursor::Move => "move",
            Cursor::Text => "text",
            Cursor::NotAllowed => "not-allowed",
            Cursor::Wait => "wait",
        };
        let _ = self.inner.host.style().set_property("cursor", name);
    }

    /// None: a frame is requested through `requestAnimationFrame`, whose callback belongs to the thread that registered it. The platform installs a process-global waker instead, which reaches the same loop.
    fn redraw_waker(&self) -> Option<std::sync::Arc<dyn Fn() + Send + Sync>> {
        None
    }
}

/// What a [`WebWindow::measure`] found had moved since the last one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Measured {
    /// Whether the logical size changed.
    pub size: bool,
    /// Whether the device pixel ratio changed.
    pub scale: bool,
}
