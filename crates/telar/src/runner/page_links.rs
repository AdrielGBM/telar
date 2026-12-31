//! Where the links of a page written ahead of time go, for the build that writes it to say which lead nowhere.

use platform_core::{Destination, Location};
use renderer_core::{DrawCommand, SurfaceLinks, links_among};
use telar_protocol::{AnchorLink, PageLink};

use super::prerender::page_at;

/// The links of one page that go to this app.
#[derive(Default)]
pub(super) struct PageLinks {
    /// Those to an address no page of the app has.
    pub(super) dead: Vec<PageLink>,
    /// Those to a named place on a page.
    pub(super) anchored: Vec<AnchorLink>,
}

/// A link as the frame draws it, with what it says so far.
struct Drawn {
    destination: Destination,
    words: String,
    is_named: bool,
}

impl Drawn {
    fn say(&mut self, words: &str) {
        if self.is_named {
            return;
        }
        if !self.words.is_empty() {
            self.words.push(' ');
        }
        self.words.push_str(words);
    }
}

impl PageLinks {
    /// The links `commands` draw, those of a surface that keeps its links to itself left out.
    pub(super) fn of(commands: &[DrawCommand]) -> Self {
        let mut links = Self::default();
        for link in drawn(commands) {
            links.sort(link);
        }
        links
    }

    fn sort(&mut self, link: Drawn) {
        let page_link = PageLink {
            words: link.words,
            address: platform_core::address_of(&link.destination),
        };
        match &link.destination {
            Destination::Route(location) if !platform_core::location_has_page(location) => {
                self.dead.push(page_link);
            }
            Destination::Route(location) if location.params().is_empty() => {
                let Some(anchor) = location.fragment() else {
                    return;
                };
                self.anchored.push(AnchorLink {
                    link: page_link,
                    page: Some(page_at(&in_the_locale_shown(location))),
                    anchor: anchor.to_string(),
                });
            }
            Destination::PageAnchor(name) => self.anchored.push(AnchorLink {
                link: PageLink {
                    address: format!("#{name}"),
                    ..page_link
                },
                page: None,
                anchor: name.to_string(),
            }),
            Destination::Route(_) | Destination::Locale(_) | Destination::External(_) => {}
        }
    }
}

fn in_the_locale_shown(location: &Location) -> Location {
    match (location.locale(), platform_core::location_locale()) {
        (None, Some(locale)) => location.clone().with_locale(locale),
        _ => location.clone(),
    }
}

fn drawn(commands: &[DrawCommand]) -> Vec<Drawn> {
    let mut found: Vec<Drawn> = Vec::new();
    let mut boxes: Vec<Option<usize>> = Vec::new();
    let mut surfaces: Vec<SurfaceLinks> = Vec::new();
    for command in commands {
        match command {
            DrawCommand::PushSurface { links, .. } => surfaces.push(*links),
            DrawCommand::PopSurface => {
                surfaces.pop();
            }
            _ if surfaces.contains(&SurfaceLinks::Caught) => {}
            DrawCommand::PushElement { element } => {
                let semantics = &element.semantics;
                let link = semantics.role.link().filter(|_| !semantics.disabled);
                let destination = link.and_then(|link| link.destination.clone());
                boxes.push(destination.map(|destination| {
                    found.push(Drawn {
                        destination,
                        words: semantics.label.as_deref().unwrap_or_default().to_string(),
                        is_named: semantics.label.is_some(),
                    });
                    found.len() - 1
                }));
            }
            DrawCommand::PopElement => {
                boxes.pop();
            }
            DrawCommand::Text { text, spans, .. } => {
                for &at in boxes.iter().flatten() {
                    found[at].say(text);
                }
                for link in links_among(spans.as_deref().unwrap_or_default()) {
                    found.push(Drawn {
                        destination: link.destination.clone(),
                        words: text[link.words].to_string(),
                        is_named: true,
                    });
                }
            }
            _ => {}
        }
    }
    found
}
