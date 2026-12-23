//! Which pages a [`pagination`](crate::pagination) shows a number for, worked out once for every caller.

/// One place in a pagination's row of numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Slot {
    /// A page's number, counted from 1.
    Page(usize),
    /// The pages left out between the first page and the ones around the current page.
    GapBefore,
    /// The pages left out between the ones around the current page and the last page.
    GapAfter,
}

/// The numbers shown for `pages` pages while `current` is shown, with `around` pages each side of it: the first and the last always, a gap where pages are left out, and every page where they all fit.
///
/// The row holds as many places wherever the current page is, so it barely moves as the page changes, and a gap never stands for a single page, which is shown in its place.
pub(crate) fn slots(current: usize, pages: usize, around: usize) -> Vec<Slot> {
    let shown = 2 * around + 5;
    if pages <= shown {
        return (1..=pages).map(Slot::Page).collect();
    }
    let current = current.clamp(1, pages);
    let first = current
        .saturating_sub(around)
        .clamp(3, pages - 2 - 2 * around);
    let last = first + 2 * around;
    let mut slots = Vec::with_capacity(shown);
    slots.push(Slot::Page(1));
    slots.push(match first {
        3 => Slot::Page(2),
        _ => Slot::GapBefore,
    });
    slots.extend((first..=last).map(Slot::Page));
    slots.push(match last == pages - 2 {
        true => Slot::Page(pages - 1),
        false => Slot::GapAfter,
    });
    slots.push(Slot::Page(pages));
    slots
}
