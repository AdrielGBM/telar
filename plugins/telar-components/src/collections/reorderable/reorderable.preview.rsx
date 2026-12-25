[logic]
use crate::DropPreview;
use telar::preview::by_role;
use telar::{Key, NamedKey, Role, apply_move};

/// That the items are named `names`, in the order a reader meets them.
fn reads(canvas: &mut telar::preview::Play, names: &[&str]) -> telar::preview::PlayResult {
    let read: Vec<String> = canvas
        .find_all(&by_role(Role::ListItem))
        .into_iter()
        .map(|node| node.name)
        .collect();
    match read == names {
        true => Ok(()),
        false => Err(telar::preview::PlayError::new(format!(
            "expected the items to read {names:?}, but they read {read:?}"
        ))),
    }
}

/// That the status says `words` as a saying after `before`, which a reader is told though they may be the very words it said then.
fn says_anew(
    canvas: &mut telar::preview::Play,
    words: &str,
    before: Option<telar::Utterance>,
) -> telar::preview::PlayResult {
    let now = canvas.find(&by_role(Role::Status).named(words))?.utterance;
    match now.is_some() && now != before {
        true => Ok(()),
        false => Err(telar::preview::PlayError::new(format!(
            "expected the status to say {words:?} anew, but it is still at {now:?}"
        ))),
    }
}

[previews "Collections/Reorderable" layout:centered props:(ReorderableProps<&'static str>)]
A list whose items are dragged into a different order, along its axis and never past its ends, Escape putting a drag back. The items are the rows of a `for … key` loop, each kept under its key while it moves. From the keyboard, Alt with an arrow along the list moves the focused item one place earlier or later, and Alt+Home and Alt+End to the first or last place; a reader is told the place it lands in, and a step at an end of the list, with nowhere to go, says the place it still stands in again. The list writes nothing itself: `on_move` is told the two places, which `apply_move` reads.

[preview "Default" args(folders:signal(vec!["Inbox", "Drafts", "Sent", "Archive"])) tags:[stateful] matrix:[(mode size) (mode (dir locale):[(ltr en) (rtl ar)])]]
reorderable label:"Reorderable" orientation:horizontal gap:8 size:regular drop_preview:(DropPreview::Gap) on_move:(move |from, to| folders.update(|folders| { apply_move(folders, from, to); }))
    for folder in folders.get() key *folder
        text "{$folder}"

[play]
let item = |name: &str| by_role(Role::ListItem).named(name);
let rtl = canvas.direction().is_rtl();
let (along, before) = if rtl { (-1.0, 0.75) } else { (1.0, 0.25) };
canvas.expect(by_role(Role::List).named("Reorderable"))?;
canvas.drag(item("Inbox"), 90.0 * along, 0.0)?;
reads(canvas, &["Drafts", "Inbox", "Sent", "Archive"])?;
canvas.expect_action("on_move", 1)?;
let archive = canvas.find(&item("Archive"))?.rect;
let sent = canvas.find(&item("Sent"))?.rect;
let before_sent = sent.x + sent.width * before - (archive.x + archive.width / 2.0);
canvas.drag(item("Archive"), before_sent, 0.0)?;
reads(canvas, &["Drafts", "Inbox", "Archive", "Sent"])?;
canvas.expect_action("on_move", 2)?;
canvas.expect_accessible()?;

[preview "Wrapping" args(tags:signal(vec!["Design", "Review", "Build", "Test", "Ship", "Launch"])) tags:[stateful]]
reorderable label:"Tags" orientation:horizontal wrap_items:true gap:8 width:280 drop_preview:(DropPreview::Gap) on_move:(move |from, to| tags.update(|tags| { apply_move(tags, from, to); }))
    for tag in tags.get() key *tag
        text "{$tag}"

[play]
let item = |name: &str| by_role(Role::ListItem).named(name);
let design = canvas.find(&item("Design"))?.rect;
let ship = canvas.find(&item("Ship"))?.rect;
if (ship.y - design.y).abs() < design.height {
    return Err(telar::preview::PlayError::new(
        "expected Ship on a line below Design",
    ));
}
let before = if canvas.direction().is_rtl() {
    0.75
} else {
    0.25
};
let before_ship = (
    ship.x + ship.width * before - (design.x + design.width / 2.0),
    ship.y + ship.height / 2.0 - (design.y + design.height / 2.0),
);
canvas.drag(item("Design"), before_ship.0, before_ship.1)?;
reads(
    canvas,
    &["Review", "Build", "Test", "Design", "Ship", "Launch"],
)?;
canvas.expect_action("on_move", 1)?;
canvas.expect_accessible()?;

[preview "Stepped from the keyboard" args(folders:signal(vec!["Inbox", "Drafts", "Sent", "Archive"])) tags:[stateful] matrix:themes]
reorderable label:"Folders" gap:4 on_move:(move |from, to| folders.update(|folders| { apply_move(folders, from, to); }))
    for folder in folders.get() key *folder
        text "{$folder}"

[play]
let item = |name: &str| by_role(Role::ListItem).named(name);
canvas.click(item("Inbox"))?;
canvas.press_with(Key::Named(NamedKey::ArrowDown), "Alt")?;
reads(canvas, &["Drafts", "Inbox", "Sent", "Archive"])?;
canvas.expect_focused(item("Inbox"))?;
canvas.expect(by_role(Role::Status).named("Position 2 of 4"))?;
canvas.press_with(Key::Named(NamedKey::End), "Alt")?;
reads(canvas, &["Drafts", "Sent", "Archive", "Inbox"])?;
canvas.expect_focused(item("Inbox"))?;
canvas.expect(by_role(Role::Status).named("Position 4 of 4"))?;
let at_end = canvas.find(&by_role(Role::Status))?.utterance;
canvas.press_with(Key::Named(NamedKey::ArrowDown), "Alt")?;
reads(canvas, &["Drafts", "Sent", "Archive", "Inbox"])?;
says_anew(canvas, "Position 4 of 4", at_end)?;
let refused = canvas.find(&by_role(Role::Status))?.utterance;
canvas.press_with(Key::Named(NamedKey::End), "Alt")?;
reads(canvas, &["Drafts", "Sent", "Archive", "Inbox"])?;
says_anew(canvas, "Position 4 of 4", refused)?;
canvas.press_with(Key::Named(NamedKey::Home), "Alt")?;
reads(canvas, &["Inbox", "Drafts", "Sent", "Archive"])?;
canvas.expect(by_role(Role::Status).named("Position 1 of 4"))?;
let at_start = canvas.find(&by_role(Role::Status))?.utterance;
canvas.press_with(Key::Named(NamedKey::ArrowUp), "Alt")?;
reads(canvas, &["Inbox", "Drafts", "Sent", "Archive"])?;
says_anew(canvas, "Position 1 of 4", at_start)?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.press(Key::Named(NamedKey::Space))?;
reads(canvas, &["Inbox", "Drafts", "Sent", "Archive"])?;
canvas.expect_action("on_move", 3)?;
canvas.expect_accessible()?;
