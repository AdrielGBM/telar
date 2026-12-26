//! [`LinkWatch`]: how what holds a link hears that it was followed.

use platform_core::LinkOpening;
use services_core::{AsContext, Provided};

use crate::{Handler, use_context};

/// The context through which what holds links hears one of them followed, so a panel holding a way around the application goes once a page is picked from it.
///
/// Every link under it tells it, whatever component draws it and whether it is a box ([`StyledContainer::to`](crate::StyledContainer::to)) or words of a paragraph ([`TextRun::to`](crate::TextRun::to)), as it is activated: after the box's `on_press`, and before the link opens. A watch made under another tells that one too, so a panel opened from a panel puts both away.
#[derive(Clone, Copy)]
pub struct LinkWatch {
    heard: Handler<fn(LinkOpening)>,
}

impl Provided for LinkWatch {
    type Kind = AsContext;
}

impl LinkWatch {
    /// A watch that runs `heard` with how each link followed under it opens, then the watch it is made under, if any.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn new(heard: impl Fn(LinkOpening) + 'static) -> Self {
        let outer = use_context::<Self>();
        Self {
            heard: Handler::from(move |opening| {
                heard(opening);
                if let Some(outer) = outer {
                    outer.followed(opening);
                }
            }),
        }
    }

    pub(crate) fn followed(&self, opening: LinkOpening) {
        self.heard.run(opening);
    }
}

#[cfg(test)]
#[path = "link_watch.test.rs"]
mod tests;
