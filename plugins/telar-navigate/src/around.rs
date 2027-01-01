//! What stands around the pages of a host: the frame of a tab, and the sections its routes sit in.

use std::fmt::Debug;
use std::rc::{Rc, Weak};

use telar::{
    Children, Component, Event, EventResult, Handler, LayoutError, LayoutItem, NodeId, RenderNode,
    Template, untrack,
};

use crate::host::{Pages, filled};
use crate::page::PageIdentity;

/// What a host with no sections names them by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unsectioned;

/// One of the things around a page.
#[derive(Clone, PartialEq)]
pub(crate) enum Layer<S> {
    /// What stands around every page, and around what is shown while one waits.
    Frame,
    Section(S),
}

impl<S: Debug> Layer<S> {
    /// What the devtools call it.
    pub(crate) fn told(&self) -> String {
        match self {
            Self::Frame => "the frame".to_owned(),
            Self::Section(section) => format!("{section:?}"),
        }
    }
}

/// Builds a frame around the pages it is handed.
pub(crate) type Frame = dyn Fn(Children) -> Result<Box<dyn LayoutItem>, LayoutError>;

/// The sections of a host: which ones a route sits in, outermost first, and what builds one around what goes in it.
pub(crate) struct Sections<R, S> {
    pub(crate) of: Rc<dyn Fn(R) -> Vec<S>>,
    pub(crate) build: Rc<dyn Fn(S, Children) -> Result<Box<dyn LayoutItem>, LayoutError>>,
}

// Hand-written, because `#[derive]` would bound these on `R` and `S`, which the closures name and never store.
impl<R, S> Clone for Sections<R, S> {
    fn clone(&self) -> Self {
        Self {
            of: self.of.clone(),
            build: self.build.clone(),
        }
    }
}

impl<R: 'static, S: 'static> Sections<R, S> {
    /// The sections a host's props say, or `None` where one of the two is not set, which leaves the pages alone.
    pub(crate) fn of_props(
        of: Option<Handler<fn(R) -> Vec<S>>>,
        section: Template<(S, Children)>,
    ) -> Option<Self> {
        let of = of.filter(|_| section.is_handed())?;
        Some(Self {
            of: Rc::new(move |route| of.run(route)),
            build: Rc::new(move |name, inside| filled(section.build((name, inside))?)),
        })
    }
}

/// What a host puts around its pages, from the outside in: its frame, then the sections of each.
pub(crate) struct Around<R, S> {
    pub(crate) frame: Option<Rc<Frame>>,
    pub(crate) sections: Option<Sections<R, S>>,
}

impl<R, S> Default for Around<R, S> {
    fn default() -> Self {
        Self {
            frame: None,
            sections: None,
        }
    }
}

impl<R, S> Around<R, S> {
    /// What is around whatever the host shows, a page or not.
    pub(crate) fn always(&self) -> Vec<Layer<S>> {
        self.frame.iter().map(|_| Layer::Frame).collect()
    }

    /// What `layer` shows around `inside`.
    pub(crate) fn build(
        &self,
        layer: &Layer<S>,
        inside: Children,
    ) -> Result<Box<dyn LayoutItem>, LayoutError>
    where
        S: Clone,
    {
        match (layer, &self.frame, &self.sections) {
            (Layer::Frame, Some(frame), _) => frame(inside),
            (Layer::Section(name), _, Some(sections)) => (sections.build)(name.clone(), inside),
            _ => filled(inside.build()?),
        }
    }

    /// What is around the page of `route`, outermost first.
    pub(crate) fn of(&self, route: R) -> Vec<Layer<S>> {
        let sections = self.sections.as_ref();
        let named = sections.map(|sections| untrack(|| (sections.of)(route)));
        let sections = named.into_iter().flatten().map(Layer::Section);
        self.always().into_iter().chain(sections).collect()
    }
}

/// The path to an area is the layers around it, outermost first: none for the host's own.
pub(crate) type Path<S> = Vec<Layer<S>>;

/// The place inside a layer where its pages go: it shows the next layer in, or the page itself where there is none.
pub(crate) struct Area<R: PageIdentity, S: Clone + Debug + PartialEq + 'static> {
    pages: Weak<Pages<R, S>>,
    path: Path<S>,
    node: NodeId,
}

impl<R: PageIdentity, S: Clone + Debug + PartialEq + 'static> Area<R, S> {
    pub(crate) fn new(pages: Weak<Pages<R, S>>, path: Path<S>, node: NodeId) -> Self {
        Self { pages, path, node }
    }
}

impl<R: PageIdentity, S: Clone + Debug + PartialEq + 'static> Component for Area<R, S> {
    fn view(&self) -> RenderNode {
        let Some(pages) = self.pages.upgrade() else {
            return RenderNode::Empty;
        };
        pages.follow_moves();
        pages.view_in(&self.path, self.node)
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        let pages = self.pages.upgrade();
        pages.map_or(EventResult::Ignored, |pages| pages.offer(&self.path, event))
    }

    fn debug_name(&self) -> &'static str {
        "NavHost"
    }
}

impl<R: PageIdentity, S: Clone + Debug + PartialEq + 'static> LayoutItem for Area<R, S> {
    fn layout_node(&self) -> NodeId {
        self.node
    }
}
