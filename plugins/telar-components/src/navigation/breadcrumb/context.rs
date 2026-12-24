//! What a [`breadcrumb`](crate::breadcrumb) shares with its crumbs ([`BreadcrumbContext`]), and which of them it leaves out when they do not all fit ([`left_out`]).

use std::ops::Range;
use std::rc::Rc;

use telar::{
    Children, ControlSize, Handler, LinkOpening, LinkTarget, MemberId, Members, Membership, Memo,
    NodeId, Press, Reactive, Rect, RwSignal, measure_text, memo, signal, untrack,
    use_inherited_text_style,
};

use crate::shared;

/// How much wider than the room they are given words or a row of crumbs may be measured and still be taken to fit: what rounding both edges of a box to the pixel grid can take off it.
pub(crate) const FIT_SLACK: f32 = 1.0;

/// Wide enough that no label wraps, and finite, since a measurer turns the width into whole pixels or cells.
const UNWRAPPED: f32 = 1.0e6;

/// How wide `words` stand on one line, uncut, as a crumb of `size` built at `at` draws them, in the theme's strong weight where `strong`.
pub(crate) fn words_width(words: &str, at: NodeId, size: ControlSize, strong: bool) -> f32 {
    let mut style = use_inherited_text_style(at);
    style.font_size *= size.text_scale();
    if strong {
        style.font_weight = shared::strong_weight();
    }
    measure_text(words, None, UNWRAPPED, &style).0
}

/// One crumb as its breadcrumb reads it back.
#[derive(Clone)]
pub(crate) struct Crumb {
    /// What it says, which the menu of the crumbs left out lists it by.
    pub(crate) label: Reactive<String>,
    /// Where it goes, followed as it is chosen from that menu.
    pub(crate) to: Option<LinkTarget>,
    /// What it runs as it is pressed, or chosen from that menu.
    pub(crate) on_press: Option<Handler<fn(Press)>>,
    /// How wide it stands whole, its separator left out, as it was last drawn with its words uncut: `None` until it has been.
    pub(crate) width: RwSignal<Option<f32>>,
}

impl Crumb {
    /// Whether choosing it does anything.
    pub(crate) fn acts(&self) -> bool {
        self.to.is_some() || self.on_press.is_some()
    }

    /// What pressing it does where it is not drawn: runs its press, then follows its link in place.
    fn choose(&self) {
        let destination = self.to.as_ref().and_then(LinkTarget::read);
        if let Some(on_press) = &self.on_press {
            on_press.run(Press {
                opens: destination.is_some().then_some(LinkOpening::InPlace),
                count: None,
            });
        }
        if let Some(destination) = destination {
            telar::follow_link(&destination);
        }
    }
}

/// Where a crumb stands in its breadcrumb now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Standing {
    /// A level above the page shown, drawn with the separator after it.
    Level,
    /// The last one, the page shown: drawn with nothing after it, heard as current.
    Current,
    /// The first of the crumbs left out, drawn as the button that opens the menu of them all, with the separator after it.
    Gap,
    /// Left out, and drawn nowhere.
    LeftOut,
}

/// What a breadcrumb keeps of its crumbs.
pub(crate) struct Trail {
    crumbs: Members<Crumb>,
    size: ControlSize,
    separator: Children,
    gap_width: RwSignal<Option<f32>>,
    separator_width: RwSignal<Option<f32>>,
    left_out: Memo<Option<Range<usize>>>,
    whole: Memo<Option<f32>>,
}

/// The membership a [`breadcrumb`](crate::breadcrumb) builds its crumbs with: their order, how wide each stands, and which of them are left out.
#[derive(Clone, Membership)]
pub(crate) struct BreadcrumbContext(Rc<Trail>);

impl BreadcrumbContext {
    /// The trail of a breadcrumb of `size` whose list is the box `list` reads and which is laid out at `laid`, drawing `separator` between its crumbs (the chevron while it is not handed) and at most `max_items` of them.
    pub(crate) fn new(
        list: RwSignal<Option<NodeId>>,
        laid: RwSignal<Rect>,
        max_items: Option<usize>,
        size: ControlSize,
        separator: Children,
    ) -> Self {
        let crumbs: Members<Crumb> = Members::new(move || list.get());
        let gap_width: RwSignal<Option<f32>> = signal(None);
        let separator_width: RwSignal<Option<f32>> = signal(None);
        let widths = {
            let crumbs = crumbs.clone();
            memo(move || {
                let drawn = crumbs.drawn();
                let last = drawn.len().saturating_sub(1);
                drawn
                    .into_iter()
                    .enumerate()
                    .map(|(at, crumb)| {
                        let width = crumbs.get(crumb)?.width.get()?;
                        match at == last {
                            true => Some(width),
                            false => Some(width + separator_width.get()?),
                        }
                    })
                    .collect::<Option<Vec<f32>>>()
            })
        };
        // Until it has been drawn once, the button standing for the crumbs left out is taken to be as wide as itself and a separator.
        let gap = move || {
            gap_width
                .get()
                .unwrap_or_else(|| 2.0 * shared::control_height(size))
        };
        let left_out = memo(move || {
            widths
                .get()
                .and_then(|widths| left_out(&widths, gap(), laid.get().width, max_items))
        });
        let whole = memo(move || {
            widths
                .get()
                .map(|widths| widest(&widths, gap(), max_items).ceil())
        });
        Self(Rc::new(Trail {
            crumbs,
            size,
            separator,
            gap_width,
            separator_width,
            left_out,
            whole,
        }))
    }

    /// How large the crumbs are drawn.
    pub(crate) fn size(&self) -> ControlSize {
        self.0.size
    }

    /// What stands between two crumbs, built in each: the caller's, or `None` for the chevron.
    pub(crate) fn separator(&self) -> Option<Children> {
        self.0
            .separator
            .is_handed()
            .then(|| self.0.separator.clone())
    }

    /// How wide the breadcrumb would stand with every crumb it draws when nothing presses on it, `None` until each has been drawn: the width it asks for, so it is given more room again as room comes back.
    pub(crate) fn whole(&self) -> Option<f32> {
        self.0.whole.get()
    }

    /// Makes the crumb whose outermost box is written into `node` one of the trail's, holding `crumb`.
    pub(crate) fn join(&self, node: RwSignal<Option<NodeId>>, crumb: Crumb) -> MemberId {
        self.0.crumbs.claim_box(node, crumb)
    }

    /// Where the crumb `me` stands now, read reactively; one not drawn yet stands as a level, so it is drawn and measured.
    pub(crate) fn standing(&self, me: MemberId) -> Standing {
        let drawn = self.0.crumbs.drawn();
        let Some(at) = drawn.iter().position(|crumb| *crumb == me) else {
            return Standing::Level;
        };
        if at + 1 == drawn.len() {
            return Standing::Current;
        }
        match self.0.left_out.get() {
            Some(range) if range.start == at => Standing::Gap,
            Some(range) if range.contains(&at) => Standing::LeftOut,
            _ => Standing::Level,
        }
    }

    /// Records how wide the button standing for the crumbs left out is drawn, with its separator.
    pub(crate) fn gap_drawn(&self, width: f32) {
        if self
            .0
            .gap_width
            .peek()
            .is_none_or(|was| (was - width).abs() > FIT_SLACK)
        {
            self.0.gap_width.set(Some(width));
        }
    }

    /// Records how wide the separator after a crumb is drawn, with the space before it.
    pub(crate) fn separator_drawn(&self, width: f32) {
        if self
            .0
            .separator_width
            .peek()
            .is_none_or(|was| (was - width).abs() > FIT_SLACK)
        {
            self.0.separator_width.set(Some(width));
        }
    }

    /// The crumbs left out now, in order, each with its place among them all.
    pub(crate) fn left_out(&self) -> Vec<(usize, Crumb)> {
        let Some(range) = self.0.left_out.get() else {
            return Vec::new();
        };
        let drawn = self.0.crumbs.drawn();
        range
            .filter_map(|at| Some((at, self.0.crumbs.get(*drawn.get(at)?)?)))
            .collect()
    }

    /// Does what pressing the crumb at `at` does, chosen from the menu of those left out.
    pub(crate) fn choose(&self, at: usize) {
        let drawn = untrack(|| self.0.crumbs.drawn());
        if let Some(crumb) = drawn.get(at).and_then(|crumb| self.0.crumbs.get(*crumb)) {
            crumb.choose();
        }
    }
}

/// The crumbs of `widths` left out of a row `available` wide, as a range of their places, when they do not all fit or there are more than `max_items`: the first and as many of the last as fit beside the button standing for the rest, `gap` wide, and the last alone where no more do, which is then cut short. `None` while they all fit and there are no more than `max_items`.
pub(crate) fn left_out(
    widths: &[f32],
    gap: f32,
    available: f32,
    max_items: Option<usize>,
) -> Option<Range<usize>> {
    let count = widths.len();
    if count < 3 {
        return None;
    }
    let most = max_items.map_or(count, |most| most.clamp(2, count));
    let fits = |stood: f32| stood <= available + FIT_SLACK;
    if most == count && fits(widths.iter().sum()) {
        return None;
    }
    let after = (1..=(most - 1).min(count - 2))
        .rev()
        .find(|&after| fits(gapped(widths, gap, after)))
        .unwrap_or(1);
    Some(1..count - after)
}

/// How wide crumbs `widths` stand with no more than `max_items` of them drawn and nothing pressing on them.
fn widest(widths: &[f32], gap: f32, max_items: Option<usize>) -> f32 {
    match max_items.map(|most| most.max(2)) {
        Some(most) if most < widths.len() => gapped(widths, gap, most - 1),
        _ => widths.iter().sum(),
    }
}

/// How wide the first of `widths`, the button `gap` wide and the last `after` of them stand in a row.
fn gapped(widths: &[f32], gap: f32, after: usize) -> f32 {
    widths[0] + gap + widths[widths.len() - after..].iter().sum::<f32>()
}
