[logic]
use std::rc::Rc;

use crate::navigation::pagination::pages::{self, Slot};
use crate::navigation::pagination::pagination_control::{
    PaginationControlProps, hand_keyboard_to, pagination_control,
};
use crate::shared::{self, Mark};
use crate::strings;
use telar::focus::{self, FocusId};
use telar::{Binding, ControlSize, Handler, LinkOpening, LinkTarget, Press};

/// Where the link of a page goes, from the page's number counted from 1: the route that shows that page.
pub type PageTarget = Rc<dyn Fn(usize) -> LinkTarget>;

/// What a [`pagination`] draws.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, telar::PreviewArg)]
pub enum PaginationParts {
    /// Previous, the numbers and Next.
    #[default]
    All,
    /// The numbers alone, for a short set of pages.
    Numbers,
    /// Previous and Next alone, beside a count of what is shown or a choice of how many rows a page holds.
    Arrows,
}

/// The way through results a page at a time: Previous, the numbers of the pages and Next, worked out from the page shown, its `value`, and how many there are, `pages`, for search results, a list a server sends a page at a time or the rows of a table.
///
/// The numbers are the first page and the last, the page shown with `around` pages each side of it, and an ellipsis where pages are left out; always as many places wherever the page shown is, so the row barely moves under the pointer as it changes, and every page where they all fit. The page shown is framed, drawn in the theme's strong weight and announced as the current page. Previous is unavailable on the first page and Next on the last. With no `pages`, for a total nobody knows yet (a cursor the server hands back), no numbers are drawn and Next is available while `has_more` says there is more.
///
/// With `to`, every page is a link to the route it returns for it, pushed onto the application's history as the person follows it, and Previous and Next are links to the pages beside the one shown; without it they are buttons, and a press only moves `value`. Either way a press moves `value` to the page pressed and runs `on_change`.
///
/// On a surface narrower than the theme's `breakpoint_narrow`, Previous and Next draw their arrows alone, keeping their names. In a right-to-left surface the row runs from the right, Previous at the right, and the arrows turn.
///
/// Every control is a stop in the tab order. Previous or Next turning unavailable under the keyboard, on the first or the last page, hands it to the page shown, or to the other arrow where no numbers are drawn. A reader hears a region of navigation called by `label` holding a list of the controls: Previous and Next called by `previous_label` and `next_label`, each page by its number ("Page 3"); the ellipsis is not heard.
pub struct Props {
    /// The page shown, counted from 1, a signal or a part of a value one holds ([`RwSignal::bind`](telar::RwSignal::bind)), which a press on a page, Previous or Next moves. `None` (the default) keeps its own, starting at the first page.
    #[props(some, into, default)]
    pub value: Option<Binding<usize>>,
    /// Runs with the page the person moved to, when it is not the one shown already.
    #[props(some, default)]
    pub on_change: Option<Handler<fn(usize)>>,
    /// How many pages there are. `None` (the default) is a total not known yet: no numbers are drawn, and Next goes on while `has_more` reads true.
    #[props(some, into, default)]
    pub pages: Option<Reactive<usize>>,
    /// Whether there is a page after the one shown, while the total is not known. Cannot be set with `pages`, which already says it.
    #[props(into, default, excludes(pages))]
    pub has_more: Reactive<bool>,
    /// How many pages are numbered each side of the page shown.
    #[props(default = 1)]
    pub around: usize,
    /// What is drawn: everything (`All`, the default), the numbers alone (`Numbers`), which needs `pages`, or Previous and Next alone (`Arrows`).
    #[props(default)]
    pub parts: PaginationParts,
    /// Where the link of each page goes, which makes every page, Previous and Next a link. `None` (the default) makes them buttons.
    #[props(some, default)]
    pub to: Option<PageTarget>,
    /// How large the controls are drawn: their height, padding, words and arrows, as [`ControlSize`] works them out.
    #[props(default)]
    pub size: ControlSize,
    /// What a reader calls the region of navigation. `None` (the default) uses the localized `telar_components.pagination` message.
    #[props(some, into, default)]
    pub label: Option<Reactive<String>>,
    /// What Previous is called, drawn as its words and heard by a reader. `None` (the default) draws the localized `telar_components.previous` message and names it by the longer localized `telar_components.go_to_previous_page` message.
    #[props(some, into, default)]
    pub previous_label: Option<Reactive<String>>,
    /// What Next is called, drawn as its words and heard by a reader. `None` (the default) draws the localized `telar_components.next` message and names it by the longer localized `telar_components.go_to_next_page` message.
    #[props(some, into, default)]
    pub next_label: Option<Reactive<String>>,
    /// Amends the paint of the row, its **principal surface**.
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
}

if props.pages.is_none() && props.parts == PaginationParts::Numbers {
    return Err(LayoutError::Engine(
        "a `pagination` that shows its numbers alone is told how many `pages` there are".into(),
    ));
}
let size = props.size;
let around = props.around;
let value = props.value.clone().unwrap_or_else(|| signal(1usize).into());
let total = props.pages.clone();
let has_more = props.has_more.clone();
let current = {
    let (value, total) = (value.clone(), total.clone());
    move || match &total {
        Some(pages) => value.get().min(pages.get()).max(1),
        None => value.get().max(1),
    }
};
let can_back = {
    let current = current.clone();
    move || current() > 1
};
let can_forward = {
    let (current, total) = (current.clone(), total.clone());
    move || match &total {
        Some(pages) => current() < pages.get(),
        None => has_more.get(),
    }
};
let slots = {
    let (current, total) = (current.clone(), total.clone());
    memo(move || {
        total.as_ref().map_or_else(Vec::new, |pages| {
            pages::slots(current(), pages.get(), around)
        })
    })
};
let go: Rc<dyn Fn(usize, Press)> = {
    let (value, on_change) = (value.clone(), props.on_change.clone());
    Rc::new(move |page: usize, press: Press| {
        if press.opens == Some(LinkOpening::Beside) || page == value.peek() {
            return;
        }
        value.set(page);
        if let Some(on_change) = &on_change {
            on_change.run(page);
        }
    })
};
let pressing = {
    let go = go.clone();
    move |page: usize| {
        let go = go.clone();
        Handler::from(move |press| go(page, press))
    }
};
let stepping = {
    let (go, current) = (go.clone(), current.clone());
    move |forward: bool| {
        let (go, current) = (go.clone(), current.clone());
        Handler::from(move |press| {
            let page = untrack(&current);
            let to = if forward {
                page + 1
            } else {
                page.saturating_sub(1).max(1)
            };
            go(to, press)
        })
    }
};
let to = props.to.clone();
let target = {
    let to = to.clone();
    move |page: usize| to.as_ref().map(|to| to(page))
};
let step_target = {
    let (current, can_back, can_forward) =
        (current.clone(), can_back.clone(), can_forward.clone());
    move |forward: bool| {
        to.clone().map(|to| {
            let (current, can_back, can_forward) =
                (current.clone(), can_back.clone(), can_forward.clone());
            LinkTarget::of(move || {
                let page = current();
                match forward {
                    true => can_forward().then(|| to(page + 1).read()).flatten(),
                    false => can_back().then(|| to(page - 1).read()).flatten(),
                }
            })
        })
    }
};
let page_name = |page: usize| strings::text_with(strings::PAGE, &[("page", &page.to_string())]);
let label = {
    let label = props.label.clone();
    move || {
        label
            .as_ref()
            .map_or_else(|| strings::text(strings::PAGINATION), Reactive::get)
    }
};
let previous_name = {
    let label = props.previous_label.clone();
    move || {
        label.as_ref().map_or_else(
            || strings::text(strings::GO_TO_PREVIOUS_PAGE),
            Reactive::get,
        )
    }
};
let previous_words = {
    let label = props.previous_label.clone();
    move || {
        label
            .as_ref()
            .map_or_else(|| strings::text(strings::PREVIOUS), Reactive::get)
    }
};
let next_name = {
    let label = props.next_label.clone();
    move || {
        label
            .as_ref()
            .map_or_else(|| strings::text(strings::GO_TO_NEXT_PAGE), Reactive::get)
    }
};
let next_words = {
    let label = props.next_label.clone();
    move || {
        label
            .as_ref()
            .map_or_else(|| strings::text(strings::NEXT), Reactive::get)
    }
};
let narrow = move || use_surface_width() < use_theme_tokens().breakpoint_narrow();
let arrows = props.parts != PaginationParts::Numbers;
let numbers = props.parts != PaginationParts::Arrows && total.is_some();
let previous_held: RwSignal<Option<FocusId>> = signal(None);
let next_held: RwSignal<Option<FocusId>> = signal(None);
// An arrow that turns unavailable under the keyboard, on reaching the first or the last page, would hold it where Tab cannot leave from, so the page shown takes it, or the other arrow where no numbers are drawn.
let stranded = {
    let (can_back, can_forward) = (can_back.clone(), can_forward.clone());
    memo(move || {
        let now = focus::current();
        now.is_some()
            && ((!can_back() && now == previous_held.get())
                || (!can_forward() && now == next_held.get()))
    })
};
if !numbers {
    effect(move || {
        if !stranded.get() {
            return;
        }
        untrack(|| {
            let other = match focus::current() == next_held.peek() {
                true => previous_held.peek(),
                false => next_held.peek(),
            };
            if let Some(other) = other.filter(|id| !focus::is_disabled(*id)) {
                hand_keyboard_to(other);
            }
        });
    });
}

[view]
row role:navigation a11y_label:(label()) align:center surface:props.style
    row role:list align:center gap:(shared::gap_xs(size))
        if arrows
            box role:listitem
                pagination_control name:(previous_name()) to:(step_target(false)) current:false
                        disabled:(!can_back()) on_press:(stepping(false)) held:previous_held words:(!narrow()) size:size
                    mark name:Mark::ChevronBack size:size
                    if !narrow()
                        text "{previous_words()}"
        if numbers
            for slot in $slots key *slot
                match slot.peek()
                    Slot::Page(page)
                        box role:listitem
                            pagination_control name:(page_name(page)) to:(target(page)) on_press:(pressing(page)) size:size
                                    current:(current() == page) disabled:false held:(signal(None)) stranded:stranded words:false
                                text "{page}"
                    _
                        row a11y:hidden align:center justify:center min_width:(shared::control_height(size)) min_height:(shared::control_height(size))
                                font_size:(size.text_scale())em color:(shared::muted())
                            text "…"
        if arrows
            box role:listitem
                pagination_control name:(next_name()) to:(step_target(true)) current:false
                        disabled:(!can_forward()) on_press:(stepping(true)) held:next_held words:(!narrow()) size:size
                    if !narrow()
                        text "{next_words()}"
                    mark name:Mark::ChevronForward size:size
