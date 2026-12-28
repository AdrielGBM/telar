use telar::{DragSession, Memo};
use telar_components::ReorderGroup;

pub type SectionId = u32;
pub type SegmentId = u32;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Line {
    Heading(SectionId),
    Sentence(SegmentId),
}

#[derive(Clone, PartialEq)]
pub enum Carried {
    Segment(SegmentId),
}

pub fn long_text(session: &DragSession<Carried>, lines: Memo<Vec<Line>>) -> ReorderGroup<Carried> {
    ReorderGroup::new(session, move |slot| {
        match lines.with(|lines| lines.get(slot.index).copied()) {
            Some(Line::Sentence(id)) => Some(Carried::Segment(id)),
            _ => None,
        }
    })
}
