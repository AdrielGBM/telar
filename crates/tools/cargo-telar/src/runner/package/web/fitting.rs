//! A page written for one reader, fitted to the others `[telar.web.prerender]` names, and what the build says of whatever no stylesheet can fit.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use platform_core::ColorScheme;
use renderer_dom::{Fitted, Lack, Misfit, Written, fit_to_readers};
use telar_protocol::{PageDocument, Preferences, PrerenderedPage, Reader, Surface};

/// The most misfits named one by one.
const MOST_NAMED: usize = 10;

/// Fits `page` to each reader as `shown` says they are shown it.
pub(super) fn fit(page: &PrerenderedPage, shown: &[(Reader, PageDocument)]) -> Fitted {
    let others: Vec<(renderer_dom::Reader, Written)> = shown
        .iter()
        .map(|(reader, document)| {
            let at = seen_by(&reader.surface, &reader.preferences);
            (at, written(document))
        })
        .collect();
    let own = seen_by(&page.state.surface, &page.state.preferences);
    fit_to_readers(written(&page.document), own, &others)
}

fn seen_by(surface: &Surface, preferences: &Preferences) -> renderer_dom::Reader {
    renderer_dom::Reader {
        scheme: preferences.color_scheme.unwrap_or(ColorScheme::Light),
        width: surface.width,
    }
}

fn written(document: &PageDocument) -> Written<'_> {
    Written {
        host_attributes: &document.host_attributes_html,
        head: &document.head,
        markup: &document.markup,
    }
}

/// What is said of the `misfits` of each page, once for what several pages share and the most shared first.
pub(super) fn told(misfits: &[(String, Vec<Misfit>)]) -> Vec<String> {
    let mut order: Vec<String> = Vec::new();
    let mut pages: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
    for (page, misfit) in misfits
        .iter()
        .flat_map(|(page, misfits)| misfits.iter().map(move |misfit| (page, misfit)))
    {
        let said = say(misfit);
        let on = pages.entry(said.clone()).or_default();
        if on.is_empty() {
            order.push(said);
        }
        on.insert(page);
    }
    if order.is_empty() {
        return Vec::new();
    }
    order.sort_by_key(|said| Reverse(pages[said].len()));
    let named = order.iter().take(MOST_NAMED).map(|said| {
        let on = &pages[said];
        let first = misfits.iter().find(|(page, _)| on.contains(page.as_str()));
        let page = first.map_or("", |(page, _)| page);
        match on.len() - 1 {
            0 => format!("  {page}: {said}"),
            more => format!("  {page}: {said} (and on {more} more page(s))"),
        }
    });
    let more = order.len().saturating_sub(MOST_NAMED);
    let rest = (more > 0).then(|| format!("  and {more} more"));
    let head = "until the app runs, some readers see what is written for another:".to_string();
    [head].into_iter().chain(named).chain(rest).collect()
}

fn say(misfit: &Misfit) -> String {
    let element = &misfit.element;
    let lack = match &misfit.lack {
        Lack::Missing => "is not there".to_string(),
        Lack::Replaced => "is there in place of what the app shows".to_string(),
        Lack::Moved => "stands elsewhere".to_string(),
        Lack::Words => "says other words".to_string(),
        Lack::Drawing => "is a drawing no stylesheet can redraw".to_string(),
        Lack::Attribute(name) => format!("has another `{name}`"),
    };
    format!("{element} {lack}, {}", whom(&misfit.readers))
}

/// The readers a misfit is for, by their widths and, where it is one scheme's alone, the scheme.
fn whom(readers: &[renderer_dom::Reader]) -> String {
    let widths: BTreeSet<u32> = readers.iter().map(|reader| reader.width).collect();
    let widths: Vec<String> = widths.iter().map(ToString::to_string).collect();
    let is_shared = |scheme| readers.iter().any(|reader| reader.scheme == scheme);
    let scheme = match ColorScheme::ALL.map(is_shared) {
        [false, true] => " in the dark scheme",
        [true, false] => " in the light scheme",
        _ => "",
    };
    format!("at {} px{scheme}", widths.join(", "))
}

#[cfg(test)]
#[path = "fitting.test.rs"]
mod tests;
