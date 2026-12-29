use std::cell::Cell;
use std::num::NonZeroU16;
use std::rc::Rc;

use telar::focus::Role;
use telar::testing::{center, moved, press, release, route};
use telar::{
    AccessNode, Children, Color, ComponentList, DrawCommand, Paint, Reactive, Tone,
    relayout_if_dirty, signal,
};

use crate::{ButtonProps, NoticeProps, button, notice};

struct Mounted {
    tree: telar::testing::Scoped<ComponentList>,
}

impl Mounted {
    fn new(build: impl FnOnce() -> NoticeProps) -> Self {
        crate::test_support::fresh_layout_runtime();
        telar::set_locale(telar::locale_tag!("en"));
        telar::focus::clear();
        let tree = telar::testing::scoped(|| {
            let item = notice(build()).unwrap();
            telar::testing::lay_out(item.layout_node(), 420.0, 200.0);
            ComponentList::new(item)
        });
        let mut mounted = Self { tree };
        mounted.settle();
        mounted
    }

    fn settle(&mut self) {
        relayout_if_dirty();
        let _ = self.tree.commands();
        relayout_if_dirty();
    }

    fn nodes(&self) -> Vec<AccessNode> {
        telar::inspect::snapshot(&self.tree.commands())
    }

    /// What a reader is told, in reading order: each node's role and name.
    fn read(&self) -> Vec<(Role, String)> {
        self.nodes()
            .into_iter()
            .map(|node| (node.role, node.name))
            .collect()
    }

    /// The role of the node a reader hears by `name`.
    fn heard_as(&self, name: &str) -> Option<Role> {
        self.nodes()
            .into_iter()
            .find(|node| node.name == name)
            .map(|node| node.role)
    }

    fn live_regions(&self) -> Vec<(Role, String)> {
        self.read()
            .into_iter()
            .filter(|(role, _)| role.live().is_some())
            .collect()
    }

    fn click(&mut self, name: &str) {
        let target = self
            .nodes()
            .into_iter()
            .find(|node| node.name == name)
            .unwrap_or_else(|| panic!("nothing named {name:?}"))
            .rect;
        let (x, y) = center(target);
        route(&mut self.tree, &press(x, y));
        route(&mut self.tree, &release(x, y));
        self.settle();
    }

    fn tab(&mut self) {
        telar::focus::focus_next();
        self.settle();
    }

    fn focused(&self) -> Option<String> {
        self.nodes()
            .into_iter()
            .find(|node| node.focused)
            .map(|node| node.name)
    }

    /// Every solid color a box of the notice is filled with.
    fn fills(&self) -> Vec<Color> {
        self.tree
            .commands()
            .iter()
            .filter_map(|command| match command {
                DrawCommand::Rect { style, .. } => match style.fill {
                    Some(Paint::Solid(color)) => Some(color),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }
}

fn retry() -> Children {
    Children::one(|| button(ButtonProps::props().label("Retry").build()))
}

#[test]
fn a_notice_in_the_page_is_a_note_read_in_its_place_with_its_tone_s_word_first() {
    for (tone, heard) in [
        (
            Tone::Info,
            "Information: Export failed. The PNG could not be written.",
        ),
        (
            Tone::Success,
            "Success: Export failed. The PNG could not be written.",
        ),
        (
            Tone::Warning,
            "Warning: Export failed. The PNG could not be written.",
        ),
        (
            Tone::Danger,
            "Error: Export failed. The PNG could not be written.",
        ),
    ] {
        let mounted = Mounted::new(|| {
            NoticeProps::props()
                .message("The PNG could not be written.")
                .title(Some("Export failed".to_string()))
                .tone(tone)
                .build()
        });
        assert_eq!(
            mounted.read(),
            vec![(Role::Label, heard.to_string())],
            "{tone:?}: one run of words, and nothing that interrupts a reader"
        );
        assert!(mounted.live_regions().is_empty(), "{tone:?}");
    }
}

#[test]
fn a_tone_that_names_no_intent_says_no_word() {
    for tone in [
        Tone::Neutral,
        Tone::Accent,
        Tone::from(Color::rgb(0.49, 0.23, 0.93)),
    ] {
        let mounted = Mounted::new(|| {
            NoticeProps::props()
                .message("Comments are on for this file.")
                .tone(tone)
                .build()
        });
        assert_eq!(
            mounted.read(),
            vec![(Role::Label, "Comments are on for this file.".to_string())],
            "{tone:?}"
        );
    }
}

#[test]
fn a_new_notice_is_neutral() {
    let mounted = Mounted::new(|| NoticeProps::props().message("Moved to Archive").build());
    assert_eq!(
        mounted.read(),
        vec![(Role::Label, "Moved to Archive".to_string())]
    );
}

#[test]
fn an_announced_notice_is_a_status_and_a_warning_or_a_danger_an_alert() {
    for (tone, role, heard) in [
        (Tone::Neutral, Role::Status, "Saved."),
        (Tone::Accent, Role::Status, "Saved."),
        (Tone::Info, Role::Status, "Information: Saved."),
        (Tone::Success, Role::Status, "Success: Saved."),
        (Tone::Warning, Role::Alert, "Warning: Saved."),
        (Tone::Danger, Role::Alert, "Error: Saved."),
    ] {
        let mounted = Mounted::new(|| {
            NoticeProps::props()
                .message("Saved.")
                .tone(tone)
                .announced(true)
                .build()
        });
        assert_eq!(
            mounted.live_regions(),
            vec![(role, heard.to_string())],
            "{tone:?}"
        );
    }
}

#[test]
fn an_announced_notice_turned_to_a_danger_interrupts_a_reader() {
    let tone = signal(Tone::Info);
    let mut mounted = Mounted::new(|| {
        NoticeProps::props()
            .message("Uploading “Poster”.")
            .tone(Reactive::of(move || tone.get()))
            .announced(true)
            .build()
    });
    assert_eq!(
        mounted.heard_as("Information: Uploading “Poster”."),
        Some(Role::Status)
    );

    tone.set(Tone::Danger);
    mounted.settle();
    assert_eq!(
        mounted.live_regions(),
        vec![(Role::Alert, "Error: Uploading “Poster”.".to_string())],
        "one region, now an alert"
    );
}

#[test]
fn what_an_announced_notice_says_next_is_said_by_the_same_region() {
    let message = signal("Uploading 1 of 3 files.".to_string());
    let mut mounted = Mounted::new(|| {
        NoticeProps::props()
            .message(Reactive::of(move || message.get()))
            .announced(true)
            .build()
    });
    message.set("Uploading 2 of 3 files.".to_string());
    mounted.settle();
    assert_eq!(
        mounted.live_regions(),
        vec![(Role::Status, "Uploading 2 of 3 files.".to_string())]
    );
}

#[test]
fn the_icon_is_not_heard() {
    let mounted = Mounted::new(|| {
        NoticeProps::props()
            .message("3 new comments.")
            .icon("lucide:star")
            .tone(Tone::Info)
            .build()
    });
    assert_eq!(
        mounted.read(),
        vec![(Role::Label, "Information: 3 new comments.".to_string())]
    );
}

#[test]
fn the_action_is_a_control_of_its_own_after_the_words() {
    let mut mounted = Mounted::new(|| {
        NoticeProps::props()
            .message("The PNG could not be written.")
            .tone(Tone::Danger)
            .announced(true)
            .action(retry())
            .build()
    });
    assert_eq!(
        mounted.read(),
        vec![
            (
                Role::Alert,
                "Error: The PNG could not be written.".to_string()
            ),
            (Role::Button, "Retry".to_string()),
        ],
        "the alert says the words alone, and the action is not read inside it"
    );
    mounted.tab();
    assert_eq!(mounted.focused().as_deref(), Some("Retry"));
}

#[test]
fn a_closable_notice_has_a_named_close_after_its_action_that_hides_it_and_runs_on_close() {
    let closed = Rc::new(Cell::new(0));
    let mut mounted = Mounted::new(|| {
        let closed = closed.clone();
        NoticeProps::props()
            .message("Press ? to see every shortcut.")
            .action(retry())
            .on_close(move || closed.set(closed.get() + 1))
            .build()
    });
    assert_eq!(
        mounted.read(),
        vec![
            (Role::Label, "Press ? to see every shortcut.".to_string()),
            (Role::Button, "Retry".to_string()),
            (Role::Button, "Close".to_string()),
        ]
    );
    mounted.click("Close");
    assert_eq!(closed.get(), 1);
    mounted.settle();
    assert!(
        mounted.read().is_empty(),
        "its Close hides it: {:?}",
        mounted.read()
    );
}

#[test]
fn a_bound_notice_is_shown_while_open_and_hidden_by_its_close() {
    let open = signal(true);
    let mut mounted = Mounted::new(|| {
        NoticeProps::props()
            .message("Press ? to see every shortcut.")
            .open(open)
            .build()
    });
    assert_eq!(mounted.heard_as("Close"), Some(Role::Button));
    mounted.click("Close");
    assert!(!open.get());
    mounted.settle();
    assert!(mounted.read().is_empty(), "{:?}", mounted.read());
    open.set(true);
    mounted.settle();
    assert_eq!(
        mounted.heard_as("Press ? to see every shortcut."),
        Some(Role::Label)
    );
}

#[test]
fn a_notice_with_neither_open_nor_on_close_has_no_close() {
    let mounted = Mounted::new(|| NoticeProps::props().message("Saved.").build());
    assert_eq!(mounted.heard_as("Close"), None);
}

/// Every solid color a notice in `tone` is filled with.
fn fills_in(tone: Tone) -> Vec<Color> {
    Mounted::new(|| {
        NoticeProps::props()
            .message("Shared with the team")
            .tone(tone)
            .build()
    })
    .fills()
}

#[test]
fn a_notice_in_the_accent_or_a_color_of_its_own_is_marked_by_a_stripe_of_it() {
    let brand = Color::rgba(0.5, 0.2, 0.8, 1.0);
    assert!(
        !fills_in(Tone::Neutral).contains(&crate::shared::accent()),
        "a neutral notice draws nothing in the accent"
    );
    assert!(
        fills_in(Tone::from(brand)).contains(&brand),
        "the caller's color"
    );
    assert!(
        fills_in(Tone::Accent).contains(&crate::shared::accent()),
        "the accent"
    );
}

#[test]
fn right_to_left_a_titled_notice_is_read_from_its_words_to_its_action_and_its_close() {
    telar::set_direction(telar::Direction::Rtl);
    let mounted = Mounted::new(|| {
        NoticeProps::props()
            .title(Some("Update".to_string()))
            .message("A new version is ready.")
            .action(retry())
            .on_close(|| {})
            .build()
    });
    let read = mounted.read();
    telar::set_direction(telar::Direction::Ltr);
    assert_eq!(
        read,
        vec![
            (Role::Label, "Update. A new version is ready.".to_string()),
            (Role::Button, "Retry".to_string()),
            (Role::Button, "Close".to_string()),
        ]
    );
}

/// A notice whose title and message each run on for several lines at the width it is laid out in.
fn long(title_max_lines: Option<u16>, message_max_lines: Option<u16>) -> Mounted {
    Mounted::new(|| {
        let notice = NoticeProps::props()
            .title(Some("Poster ".repeat(20)))
            .message("Saved to the team folder. ".repeat(20));
        NoticeProps {
            title_max_lines: title_max_lines.and_then(NonZeroU16::new),
            message_max_lines: message_max_lines.and_then(NonZeroU16::new),
            ..notice.build()
        }
    })
}

fn height_of(mounted: &Mounted, words: &str) -> f32 {
    let text = telar::testing::drawn_text(&mounted.tree, words).expect("drawn");
    text.rect.height
}

#[test]
fn a_notice_cuts_its_title_and_its_message_to_the_lines_each_is_given() {
    let whole = long(None, None);
    let (title, message) = (height_of(&whole, "Poster"), height_of(&whole, "Saved to"));
    drop(whole);
    let one = long(Some(1), Some(1));
    let line = height_of(&one, "Saved to");
    assert!((height_of(&one, "Poster") - line).abs() <= 1.0);
    drop(one);
    assert!(
        title > line * 1.5 && message > line * 3.5,
        "{title}, {message}, {line}"
    );
    let cut = long(Some(1), Some(3));
    assert!((height_of(&cut, "Poster") - line).abs() <= 1.0);
    let message = height_of(&cut, "Saved to");
    assert!((message - line * 3.0).abs() <= 1.0, "{message} of {line}");
}

#[test]
fn a_reader_hears_the_whole_of_a_notice_cut_to_a_line() {
    let said = "Saved to the team folder. ".repeat(20);
    let mounted = Mounted::new(|| {
        NoticeProps::props()
            .message(said.clone())
            .message_max_lines(NonZeroU16::MIN)
            .build()
    });
    assert_eq!(mounted.read(), vec![(Role::Label, said)]);
}

/// A notice pressed as a whole, saved with an "Undo" of its own, and how often each was pressed.
fn pressable(announced: bool) -> (Mounted, Rc<Cell<usize>>, Rc<Cell<usize>>) {
    let (opened, undone) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let (open, undo) = (Rc::clone(&opened), Rc::clone(&undone));
    let mounted = Mounted::new(|| {
        NoticeProps::props()
            .message("“Poster” was saved.")
            .tone(Tone::Success)
            .announced(announced)
            .on_press(move |_| open.set(open.get() + 1))
            .action(Children::one(move || {
                let undo = Rc::clone(&undo);
                button(
                    ButtonProps::props()
                        .label("Undo")
                        .on_press(move |_| undo.set(undo.get() + 1))
                        .build(),
                )
            }))
            .build()
    });
    (mounted, opened, undone)
}

fn tap(mounted: &mut Mounted, (x, y): (f64, f64)) {
    route(&mut mounted.tree, &press(x, y));
    route(&mut mounted.tree, &release(x, y));
    mounted.settle();
}

#[test]
fn a_notice_with_a_press_is_one_button_named_by_what_it_says() {
    let (mounted, _, _) = pressable(false);
    assert_eq!(
        mounted.read(),
        vec![
            (Role::Button, "Success: “Poster” was saved.".to_string()),
            (Role::Button, "Undo".to_string()),
        ]
    );
}

#[test]
fn a_press_anywhere_on_a_notice_runs_it_and_one_on_its_action_only_that() {
    let (mut mounted, opened, undone) = pressable(false);
    tap(&mut mounted, (3.0, 3.0));
    assert_eq!((opened.get(), undone.get()), (1, 0));
    let undo = telar::testing::drawn_text(&mounted.tree, "Undo").expect("drawn");
    tap(&mut mounted, center(undo.rect));
    assert_eq!((opened.get(), undone.get()), (1, 1));
}

#[test]
fn the_pointer_washes_a_notice_that_is_pressed_and_leaves_one_that_is_not() {
    let fill = |mounted: &Mounted| {
        crate::test_support::first_painted(&mounted.tree)
            .fill
            .expect("filled")
            .solid_color()
    };
    let (mut pressed, _, _) = pressable(false);
    let rest = fill(&pressed);
    route(&mut pressed.tree, &moved(3.0, 3.0));
    pressed.settle();
    assert_ne!(fill(&pressed), rest);
    drop(pressed);
    let mut words = Mounted::new(|| NoticeProps::props().message("Moved to Archive").build());
    route(&mut words.tree, &moved(3.0, 3.0));
    words.settle();
    assert_eq!(fill(&words), rest);
}

#[test]
fn an_announced_notice_with_a_press_says_its_words_once_as_the_button_in_its_region() {
    let (mounted, _, _) = pressable(true);
    let said = mounted.read();
    let words = "Success: “Poster” was saved.";
    assert!(
        said.iter().any(|(role, _)| *role == Role::Status),
        "{said:?}"
    );
    assert_eq!(
        said.iter().filter(|(_, name)| name == words).count(),
        1,
        "{said:?}"
    );
}

fn shaped(tokens: crate::NoticeTokens, title: Option<&str>) -> Mounted {
    telar::set_theme(crate::test_support::TokensTheme {
        role: 0.0,
        tokens: Some(tokens),
    });
    Mounted::new(|| {
        NoticeProps::props()
            .message("The PNG could not be written.")
            .title(title.map(str::to_string))
            .tone(Tone::Danger)
            .action(retry())
            .build()
    })
}

fn rect_of(mounted: &Mounted, name: &str) -> telar::Rect {
    mounted
        .nodes()
        .into_iter()
        .find(|node| node.name.contains(name))
        .unwrap()
        .rect
}

#[test]
fn the_action_of_a_notice_stands_beside_its_words_or_under_them_as_the_theme_says() {
    for title in [None, Some("Export failed")] {
        for (placement, under) in [
            (None, false),
            (Some(crate::ActionPlacement::Beside), false),
            (Some(crate::ActionPlacement::Under), true),
        ] {
            let tokens = crate::NoticeTokens {
                action_placement: placement,
                ..crate::NoticeTokens::default()
            };
            let mounted = shaped(tokens, title);
            let (words, action) = (rect_of(&mounted, "Error:"), rect_of(&mounted, "Retry"));
            assert_eq!(
                action.y >= words.y + words.height,
                under,
                "{title:?} {placement:?}"
            );
            assert_eq!(action.x == words.x, under, "{title:?} {placement:?}");
        }
    }
}

#[test]
fn a_notice_draws_its_icon_with_no_tile_where_the_theme_leaves_it_out() {
    let fills = |tile_hidden| {
        let tokens = crate::NoticeTokens {
            tile_hidden,
            ..crate::NoticeTokens::default()
        };
        let mounted = shaped(tokens, None);
        assert!(
            !crate::test_support::icon_inks(&mounted.tree.commands()).is_empty(),
            "the icon is drawn either way"
        );
        mounted.fills().len()
    };
    assert_eq!(fills(Some(true)) + 1, fills(None));
}

#[test]
fn the_title_of_a_notice_is_as_large_as_the_theme_says() {
    let size_of = |title_scale| {
        let tokens = crate::NoticeTokens {
            title_scale,
            ..crate::NoticeTokens::default()
        };
        let mounted = shaped(tokens, Some("Export failed"));
        ["Export failed", "The PNG could not be written."].map(|words| {
            mounted
                .tree
                .commands()
                .iter()
                .find_map(|command| match command {
                    DrawCommand::Text { text, style, .. } if text.as_ref() == words => {
                        Some(style.font_size)
                    }
                    _ => None,
                })
                .unwrap()
        })
    };
    let [title, message] = size_of(None);
    assert_eq!(title, message);
    let [title, message] = size_of(Some(1.5));
    assert_eq!(title, message * 1.5);
}
