[logic]
use std::collections::BTreeSet;

use crate::previews::sample::expect_names;
use telar::preview::{Play, PlayError, PlayResult, Query, by_role, by_text};
use telar::{
    AreaLayout, Axis, DragSession, DropArea, DropPlace, HeadingLevel, Key, LayoutError,
    LayoutItem, LayoutStyle, Link, Memo, NamedKey, Props, Reactive, RectStyle, Role, RwSignal,
    StyledContainer, Text, VirtualRows, box_item, effect, layout_signal, page_anchor, signal,
};

/// Drags what `from` finds to the point `down` of the way down what `to` finds, as a hand carries a row onto another.
fn drag_onto(canvas: &mut Play, from: Query, to: Query, down: f32) -> PlayResult {
    let start = canvas.find(&from)?.rect;
    let end = canvas.find(&to)?.rect;
    let dx = end.x + end.width / 2.0 - (start.x + start.width / 2.0);
    let dy = end.y + end.height * down - (start.y + start.height / 2.0);
    canvas.drag(from, dx, dy)
}

/// An entry of the folder preview: a folder with how many files it holds, or a file.
#[derive(Clone, PartialEq)]
enum Entry {
    Folder(&'static str, usize),
    File(&'static str),
}

impl Entry {
    fn key(&self) -> &'static str {
        match self {
            Entry::Folder(name, _) | Entry::File(name) => name,
        }
    }

    fn name(&self) -> String {
        match self {
            Entry::Folder(name, held) => format!("{name} ({held})"),
            Entry::File(name) => name.to_string(),
        }
    }
}

/// The name of the entry keyed `key` as `entries` hold it now: a folder's count changes while its item is kept.
fn name_of(entries: RwSignal<Vec<Entry>>, key: &'static str) -> String {
    entries.with(|entries| {
        entries
            .iter()
            .find(|entry| entry.key() == key)
            .map(Entry::name)
            .unwrap_or_default()
    })
}

/// Files dropped between entries move there, and a file dropped onto a folder goes into it.
fn folders(entries: RwSignal<Vec<Entry>>) -> ReorderGroup<ZonePlace> {
    let is_folder = move |slot: ZonePlace| {
        entries.with(|entries| matches!(entries.get(slot.index), Some(Entry::Folder(..))))
    };
    ReorderGroup::new(&DragSession::new(), Some)
        .accepts(move |from, place| match place {
            DropPlace::Between(_) => true,
            DropPlace::Inside(into) => is_folder(into) && !is_folder(*from),
        })
        .label(move |slot| entries.with(|entries| entries[slot.index].name()))
        .on_drop(move |from, place| {
            entries.update(|entries| match place {
                DropPlace::Between(to) => {
                    telar::apply_move(entries, from.index, to.index);
                }
                DropPlace::Inside(into) => {
                    if let Entry::Folder(_, held) = &mut entries[into.index] {
                        *held += 1;
                    }
                    entries.remove(from.index);
                }
            });
        })
}

/// A box of another widget's making that takes a tag dropped onto it out of `tags`, counting it in `binned`.
#[derive(Props)]
struct BinProps {
    session: DragSession<usize>,
    tags: RwSignal<Vec<&'static str>>,
    binned: RwSignal<usize>,
}

fn bin(props: BinProps) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let BinProps {
        session,
        tags,
        binned,
    } = props;
    let count = Text::declaring(
        move || format!("Binned: {}", binned.get()),
        LayoutStyle::new(),
        |text| text,
    )?;
    let bin = StyledContainer::new(
        LayoutStyle::new().pad(16.0),
        |_| RectStyle::default(),
        vec![box_item(count)],
    )?;
    let node = bin.layout_node();
    let rect = layout_signal(node)
        .ok_or_else(|| LayoutError::Engine("the bin is not in the live tree".into()))?;
    session.area(
        DropArea::new(
            node,
            Axis::Vertical,
            |_, place| place == DropPlace::Inside(0),
            move |index: usize, _| {
                tags.update(|tags| {
                    tags.remove(index);
                });
                binned.update(|binned| *binned += 1);
            },
        )
        .layout(move || {
            let at = rect.peek();
            AreaLayout {
                bounds: at,
                items: vec![at],
            }
        }),
    );
    Ok(box_item(bin))
}

const SECTIONS: usize = 100;
const SENTENCES: usize = 30;

/// One line of the long text: a section's heading, or a sentence by its id.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Line {
    Heading(usize),
    Sentence(usize),
}

/// Every section's sentences, by their ids, in order.
fn sections() -> Vec<Vec<usize>> {
    (0..SECTIONS)
        .map(|section| (section * SENTENCES..(section + 1) * SENTENCES).collect())
        .collect()
}

/// The text as one list: each section's heading, then its sentences unless it is folded.
fn lines_of(sections: &[Vec<usize>], folded: &BTreeSet<usize>) -> Vec<Line> {
    sections
        .iter()
        .enumerate()
        .flat_map(|(section, sentences)| {
            let shown = match folded.contains(&section) {
                true => &[][..],
                false => sentences.as_slice(),
            };
            std::iter::once(Line::Heading(section))
                .chain(shown.iter().map(|id| Line::Sentence(*id)))
        })
        .collect()
}

/// Sentences move between and into sections, a heading staying where it is: a sentence lands in any gap but the one before the first heading, or onto a heading, at the end of its section.
fn long_text(
    sections: RwSignal<Vec<Vec<usize>>>,
    lines: Memo<Vec<Line>>,
) -> ReorderGroup<usize> {
    let line_at = move |slot: ZonePlace| lines.with(|lines| lines.get(slot.index).copied());
    ReorderGroup::new(&DragSession::new(), move |slot: ZonePlace| {
        match line_at(slot) {
            Some(Line::Sentence(id)) => Some(id),
            _ => None,
        }
    })
    .accepts(move |_, place| match place {
        DropPlace::Between(to) => to.index > 0,
        DropPlace::Inside(onto) => matches!(line_at(onto), Some(Line::Heading(_))),
    })
    .label(move |slot| match line_at(slot) {
        Some(Line::Sentence(id)) => format!("Sentence {id}"),
        _ => String::new(),
    })
    .on_drop(move |id, place| {
        let lines = lines.get();
        sections.update(|sections| move_sentence(sections, &lines, id, place));
    })
}

/// A handle for the rows of the text, which the list fills once it makes them, and which then names each heading as an anchor a link can go to, built or not.
fn anchored_rows(lines: Memo<Vec<Line>>) -> RwSignal<Option<VirtualRows<Line>>> {
    let rows = signal(None::<VirtualRows<Line>>);
    effect(move || {
        if let Some(rows) = rows.get() {
            rows.page_anchors(move || {
                lines.with(|lines| {
                    lines
                        .iter()
                        .filter_map(|line| match line {
                            Line::Heading(section) => Some((*line, section_anchor(*section))),
                            Line::Sentence(_) => None,
                        })
                        .collect()
                })
            });
        }
    });
    rows
}

/// The anchor a link to section `section` names.
fn section_anchor(section: usize) -> String {
    format!("section-{section}")
}

/// Moves sentence `id` to `place` among `lines`, the text as it was shown when it was let go: after the line before a gap, or at the end of a section dropped onto its heading.
fn move_sentence(
    sections: &mut [Vec<usize>],
    lines: &[Line],
    id: usize,
    place: DropPlace<ZonePlace>,
) {
    let target = match place {
        DropPlace::Inside(onto) => match lines.get(onto.index) {
            Some(Line::Heading(section)) => Target::End(*section),
            _ => return,
        },
        DropPlace::Between(to) => match to.index.checked_sub(1).and_then(|at| lines.get(at)) {
            Some(Line::Heading(section)) => Target::Start(*section),
            Some(Line::Sentence(after)) if *after != id => Target::After(*after),
            _ => return,
        },
    };
    for sentences in sections.iter_mut() {
        sentences.retain(|at| *at != id);
    }
    match target {
        Target::Start(section) => sections[section].insert(0, id),
        Target::End(section) => sections[section].push(id),
        Target::After(after) => {
            for sentences in sections.iter_mut() {
                if let Some(at) = sentences.iter().position(|at| *at == after) {
                    sentences.insert(at + 1, id);
                    return;
                }
            }
        }
    }
}

enum Target {
    Start(usize),
    End(usize),
    After(usize),
}

/// What the button folding section `section` says it does.
fn fold_label(folded: RwSignal<BTreeSet<usize>>, section: usize) -> Reactive<String> {
    Reactive::of(
        move || match folded.with(|folded| folded.contains(&section)) {
            true => format!("Unfold section {section}"),
            false => format!("Fold section {section}"),
        },
    )
}

/// Folds section `section` away, or back.
fn fold(folded: RwSignal<BTreeSet<usize>>, section: usize) {
    folded.update(|folded| {
        if !folded.remove(&section) {
            folded.insert(section);
        }
    });
}

/// That the item `query` matches says it stands at `place` among all the items, counted from one.
fn expect_place(canvas: &mut Play, query: &Query, place: u32) -> PlayResult {
    let found = canvas.find(query)?.position.map(|at| at.position.get());
    match found == Some(place) {
        true => Ok(()),
        false => Err(PlayError::new(format!(
            "expected {query} at {place}, but it is at {found:?}"
        ))),
    }
}

[previews "Collections/Reorder zones" layout:centered tags:[stateful] props:(ReorderZoneProps<ZonePlace, &'static str>)]
Containers of one `ReorderGroup` whose items are dragged within and between them, dropped between two items or onto one the group accepts, and to and from the other areas of the same `DragSession`. Each `reorder_zone` names its group and writes its items as the rows of a `for … key` loop, each kept under its key while it moves; around a `virtual` loop inside a `scroll`, it builds only the items the scroll shows. The group writes nothing itself: `on_drop` is told what landed where. From the keyboard, Alt with an arrow along a container moves the focused item one gap earlier or later, across the containers in their order, and Alt+Home and Alt+End to its container's first or last gap; `on_activate` takes a click or Enter on an item.

[preview "Default" args(zones:signal(vec![vec!["Design", "Review"], vec!["Build", "Test", "Ship"]]), group:ReorderGroup::new(&DragSession::new(), Some).drop_preview(DropPreview::Line).on_drop(move |from, place| { if let DropPlace::Between(to) = place { zones.update(|zones| { apply_zone_move(zones, from, to); }); } })) matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
row gap:24
    reorder_zone group:(group.clone()) zone:0 gap:8 min_extent:24
        for name in zones.get()[0].clone() key *name
            text "{$name}"
    reorder_zone group:(group.clone()) zone:1 gap:8 min_extent:24
        for name in zones.get()[1].clone() key *name
            text "{$name}"

[play]
let item = |name| by_role(Role::ListItem).named(name);
drag_onto(canvas, item("Design"), item("Test"), 0.25)?;
expect_names(
    canvas,
    &by_role(Role::ListItem),
    &["Review", "Build", "Design", "Test", "Ship"],
)?;

[preview "Into folders" args(entries:signal(vec![Entry::Folder("Drafts", 0), Entry::Folder("Inbox", 0), Entry::File("notes.txt"), Entry::File("todo.txt")]), group:folders(entries))]
reorder_zone group:(group.clone()) gap:8
    for entry in entries.get() key entry.key()
        text "{name_of(entries, $entry.key())}"

[play]
let item = |name| by_role(Role::ListItem).named(name);
drag_onto(canvas, item("todo.txt"), item("Drafts (0)"), 0.5)?;
expect_names(
    canvas,
    &by_role(Role::ListItem),
    &["Drafts (1)", "Inbox (0)", "notes.txt"],
)?;

[preview "Onto another widget" args(tags:signal(vec!["Draft", "Review", "Ship"]), binned:signal(0usize), session:DragSession::new(), group:ReorderGroup::new(&session, |slot: ZonePlace| Some(slot.index)).on_drop(move |from, place| { if let DropPlace::Between(to) = place { tags.update(|tags| { telar::apply_move(tags, from, to.index); }); } }))]
col gap:24
    reorder_zone group:(group.clone()) orientation:horizontal gap:8
        for tag in tags.get() key *tag
            text "{$tag}"
    bin session:(session.clone()) tags:tags binned:binned

[play]
drag_onto(
    canvas,
    by_role(Role::ListItem).named("Review"),
    by_text("Binned: 0"),
    0.5,
)?;
expect_names(canvas, &by_role(Role::ListItem), &["Draft", "Ship"])?;
canvas.expect_text("Binned: 1")?;

[preview "Opened on a click" args(pages:signal(vec!["Cover", "Contents", "Chapter one"]), opened:signal(None::<&'static str>), group:ReorderGroup::new(&DragSession::new(), Some).on_drop(move |from, place| { if let DropPlace::Between(to) = place { pages.update(|pages| { telar::apply_move(pages, from.index, to.index); }); } }).on_activate(move |slot| opened.set(pages.with(|pages| pages.get(slot.index).copied()))))]
col gap:24
    reorder_zone group:(group.clone()) gap:8
        for page in pages.get() key *page
            text "{$page}"
    text "Opened: {opened.get().unwrap_or(\"none\")}"

[play]
let page = |name| by_role(Role::ListItem).named(name);
drag_onto(canvas, page("Cover"), page("Chapter one"), 0.75)?;
canvas.expect_text("Opened: none")?;
canvas.click(page("Contents"))?;
canvas.expect_text("Opened: Contents")?;
canvas.tab()?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_text("Opened: Chapter one")?;
expect_names(
    canvas,
    &by_role(Role::ListItem),
    &["Contents", "Chapter one", "Cover"],
)?;

[preview "Sections of a long text" args(sections:signal(sections()), folded:signal(BTreeSet::<usize>::new()), lines:telar::memo(move || sections.with(|sections| folded.with(|folded| lines_of(sections, folded)))), group:long_text(sections, lines), rows:anchored_rows(lines)) layout:fullscreen props:(ReorderZoneProps<usize, Line>)]
col grow:1 min_height:0
    scroll grow:1 min_height:0 a11y_label:"A long text"
        col gap:12 pad:16
            text "100 sections of 30 sentences: only what the scroll shows is built"
            link label:"Go to section 80" to:(page_anchor(&section_anchor(80)))
            reorder_zone group:(group.clone())
                for line in lines.get() key *line virtual estimated_height:44 overscan:200 rows:rows
                    match line.peek()
                        Line::Heading(section)
                            row align:center gap:12 pad_top:12 pad_bottom:4
                                col role:(Role::Heading(HeadingLevel::Two))
                                    text "Section {section}"
                                button label:(fold_label(folded, section)) on_press:(move |_| fold(folded, section))
                        Line::Sentence(id)
                            text "Sentence {id}"

[play]
let sentence = |id: usize| by_role(Role::ListItem).named(format!("Sentence {id}"));
drag_onto(canvas, sentence(0), sentence(2), 0.75)?;
expect_place(canvas, &sentence(0), 4)?;
canvas.click(by_role(Role::Button).named("Fold section 0"))?;
canvas.expect_absent(sentence(1))?;
expect_place(canvas, &by_role(Role::ListItem).named("Section 1"), 2)?;
canvas.expect(by_role(Role::Heading(HeadingLevel::Two)).named("Section 1"))?;
canvas.expect_absent(by_role(Role::Heading(HeadingLevel::Two)).named("Section 80"))?;
canvas.click(by_role(Role::Link(Link::default())).named("Go to section 80"))?;
canvas.expect(by_role(Role::Heading(HeadingLevel::Two)).named("Section 80"))?;
