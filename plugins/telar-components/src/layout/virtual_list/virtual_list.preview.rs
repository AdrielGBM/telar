use std::collections::HashSet;

use telar::preview::{Layout, Matrix, PreviewEntry, by_role, preview};
use telar::{Container, Key, LayoutError, LayoutStyle, NamedKey, Role, signal};

use crate::layout::virtual_list::virtual_list::{ListRow, VirtualListProps, virtual_list};
use crate::shared::selection::Selection;
use telar::ControlSize;

fn contacts() -> Vec<ListRow<String>> {
    const FIRST: [&str; 8] = [
        "Ada", "Alan", "Grace", "Edsger", "Barbara", "Donald", "Frances", "Ken",
    ];
    const LAST: [&str; 6] = [
        "Lovelace", "Turing", "Hopper", "Dijkstra", "Liskov", "Knuth",
    ];
    (0..2_000)
        .map(|i| {
            let name = format!(
                "{} {}",
                FIRST[i % FIRST.len()],
                LAST[(i / FIRST.len()) % LAST.len()]
            );
            ListRow::new(format!("contact-{i}"), name)
                .with_detail(format!("#{i}"))
                .disabled(i % 13 == 5)
        })
        .collect()
}

fn messages() -> Vec<ListRow<String>> {
    const SAID: [&str; 5] = [
        "Lunch?",
        "The build is green again: the flaky test was waiting on a clock it never started",
        "Can you look at the table before Friday?",
        "Notes from the review: rows of different heights page by what the view shows whole, and the cursor's row is always brought in whole",
        "Thanks!",
    ];
    const FROM: [&str; 4] = ["Ada", "Grace", "Alan", "Ken"];
    (0..500)
        .map(|i| {
            let said = SAID[i % SAID.len()];
            ListRow::new(
                format!("message-{i}"),
                format!("{}: {said}", FROM[i % FROM.len()]),
            )
            .with_detail(format!("{}:{:02}", 9 + i / 60 % 9, i % 60))
        })
        .collect()
}

fn framed(list: Box<dyn telar::LayoutItem>) -> Result<Container, LayoutError> {
    Container::new(LayoutStyle::column().width(280.0).height(320.0), vec![list])
}

pub(crate) fn previews() -> Vec<PreviewEntry> {
    vec![
        preview!(virtual_list: VirtualListProps<String>, "Two thousand rows", |p| {
            let list = virtual_list(
                VirtualListProps::props()
                    .on_activate(|_| {})
                    .items(contacts())
                    .selection(Selection::One(signal(Some("contact-2".to_string()))))
                    .label(p.arg("label", "Contacts"))
                    .size(p.arg("size", ControlSize::Regular))
                    .build(),
            )?;
            Ok::<_, LayoutError>(framed(list)?)
        })
        .title("Layout/Virtual list")
        .layout(Layout::Centered)
        .matrix(Matrix::Named("themes"))
        .tags(&["stateful"])
        .play(|canvas| {
            canvas.expect_toggled(by_role(Role::Option).named("Grace Lovelace"), true)?;
            canvas.expect_described(by_role(Role::Option).named("Grace Lovelace"), "#2")?;
            canvas.click(by_role(Role::Option).named("Edsger Lovelace"))?;
            canvas.expect_toggled(by_role(Role::Option).named("Edsger Lovelace"), true)?;
            canvas.expect_action("on_activate", 0)?;
            canvas.double_click(by_role(Role::Option).named("Edsger Lovelace"))?;
            canvas.expect_action("on_activate", 1)?;
            canvas.press(Key::Named(NamedKey::End))?;
            canvas.press(Key::Named(NamedKey::Enter))?;
            canvas.expect_action("on_activate", 2)?;
            canvas.expect_toggled(by_role(Role::Option).named("Ken Dijkstra"), true)
        }),
        preview!(virtual_list: VirtualListProps<String>, "Several at once", |p| {
            let chosen = HashSet::from(["contact-2".to_string(), "contact-6".to_string()]);
            let list = virtual_list(
                VirtualListProps::props()
                    .items(contacts())
                    .selection(Selection::Many {
                        rows: signal(chosen),
                        active: None,
                    })
                    .label(p.arg("label", "Recipients"))
                    .build(),
            )?;
            Ok::<_, LayoutError>(framed(list)?)
        })
        .title("Layout/Virtual list")
        .layout(Layout::Centered)
        .matrix(Matrix::Named("themes"))
        .tags(&["stateful"])
        .play(|canvas| {
            canvas.expect_toggled(by_role(Role::Option).named("Grace Lovelace"), true)?;
            canvas.expect_toggled(by_role(Role::Option).named("Frances Lovelace"), true)?;
            canvas.click(by_role(Role::Option).named("Edsger Lovelace"))?;
            canvas.expect_toggled(by_role(Role::Option).named("Edsger Lovelace"), true)?;
            canvas.expect_toggled(by_role(Role::Option).named("Grace Lovelace"), false)?;
            canvas.press(Key::Named(NamedKey::ArrowDown))?;
            canvas.press(Key::Named(NamedKey::Space))?;
            canvas.expect_toggled(by_role(Role::Option).named("Barbara Lovelace"), true)?;
            canvas.expect_toggled(by_role(Role::Option).named("Edsger Lovelace"), true)
        }),
        preview!(virtual_list: VirtualListProps<String>, "Wrapped rows", |p| {
            let list = virtual_list(
                VirtualListProps::props()
                    .on_activate(|_| {})
                    .items(messages())
                    .wrap(p.arg("wrap", true))
                    .selection(Selection::One(signal(Some("message-1".to_string()))))
                    .label(p.arg("label", "Messages"))
                    .build(),
            )?;
            Ok::<_, LayoutError>(framed(list)?)
        })
        .title("Layout/Virtual list")
        .layout(Layout::Centered)
        .matrix(Matrix::Named("themes"))
        .tags(&["stateful"])
        .play(|canvas| {
            canvas.click(by_role(Role::Option).named("Ada: Lunch?"))?;
            canvas.expect_toggled(by_role(Role::Option).named("Ada: Lunch?"), true)?;
            canvas.expect_described(by_role(Role::Option).named("Ada: Lunch?"), "9:00")?;
            canvas.press(Key::Named(NamedKey::ArrowDown))?;
            canvas.press(Key::Named(NamedKey::ArrowDown))?;
            canvas.press(Key::Named(NamedKey::ArrowDown))?;
            canvas.press(Key::Named(NamedKey::Enter))?;
            canvas.expect_action("on_activate", 1)
        }),
        preview!(virtual_list: VirtualListProps<String>, "Empty", |p| {
            let list = virtual_list(
                VirtualListProps::props()
                    .label(p.arg("label", "Contacts"))
                    .empty_label(p.arg("empty_label", "No contacts yet"))
                    .build(),
            )?;
            Ok::<_, LayoutError>(framed(list)?)
        })
        .title("Layout/Virtual list")
        .layout(Layout::Centered)
        .matrix(Matrix::Named("themes"))
        .play(|canvas| {
            canvas.expect(by_role(Role::ListBox).named("Contacts"))?;
            canvas.expect_text("No contacts yet")?;
            canvas.expect_absent(by_role(Role::Option))
        }),
    ]
}
