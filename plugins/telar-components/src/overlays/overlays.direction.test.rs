//! Every kind of overlay opened right to left sets its words from the right edge of the boxes they are laid out in, as the page under it does, whatever script they are written in. It reads the drawn pixels, so it runs where the headless rasterizer is linked.

#![cfg(not(target_arch = "wasm32"))]

use telar::focus::Role;
use telar::preview::{Play, by_role};
use telar::{Direction, Rect};

use crate::HoverTokens;

fn mounted(id: &str, direction: Direction) -> Play {
    telar::testing::install_test_face();
    let entry = crate::telar_all_previews()
        .into_iter()
        .find(|entry| entry.id == id)
        .unwrap_or_else(|| panic!("no preview `{id}`"))
        .locale(const { &telar::locale_tag!("en") })
        .dir(direction);
    Play::mount(&entry).unwrap_or_else(|error| panic!("`{id}` does not mount: {error}"))
}

/// The node of `role` named `name`, and how far from the left and the right edges of their box their ink stops.
fn margins(play: &Play, role: Role, name: &str) -> (f32, f32) {
    let node = play
        .snapshot()
        .into_iter()
        .find(|node| node.role == role && node.name == name)
        .unwrap_or_else(|| panic!("no words {name:?} in {:#?}", play.snapshot()));
    let (left, right) = inked(play, node.rect)
        .unwrap_or_else(|| panic!("{name:?} draws nothing in {:?}", node.rect));
    (left - node.rect.x, node.rect.x + node.rect.width - right)
}

/// The widest a gap between two letters or words of one line is, in pixels: ink further away, such as a scroll bar drawn over the box, is no part of the words.
const WORD_GAP: u32 = 8;

/// The leftmost and rightmost columns of the shortest line of words drawn in `rect`: of each run of rows inked in a color other than the one most of the box is, the longest stretch of inked columns whose gaps are no wider than a space.
fn inked(play: &Play, rect: Rect) -> Option<(f32, f32)> {
    let frame = play.frame();
    let (width, height) = (
        frame.size.width.round() as u32,
        frame.size.height.round() as u32,
    );
    let pixels = telar::rasterize(
        &frame.commands,
        width,
        height,
        1.0,
        Some(telar::Color::WHITE),
    )
    .expect("the frame draws");
    let at = |x: u32, y: u32| {
        let start = ((y * width + x) * 4) as usize;
        [
            pixels[start],
            pixels[start + 1],
            pixels[start + 2],
            pixels[start + 3],
        ]
    };
    let columns = rect.x.ceil() as u32..(rect.x + rect.width).floor().min(width as f32) as u32;
    let rows = rect.y.ceil() as u32..(rect.y + rect.height).floor().min(height as f32) as u32;
    let mut counts = std::collections::HashMap::new();
    for y in rows.clone() {
        for x in columns.clone() {
            *counts.entry(at(x, y)).or_insert(0usize) += 1;
        }
    }
    let ground = counts.into_iter().max_by_key(|&(_, count)| count)?.0;
    let inked_in = |rows: &[u32]| -> Option<(f32, f32)> {
        let mut words: Vec<(u32, u32, usize)> = Vec::new();
        for x in columns
            .clone()
            .filter(|&x| rows.iter().any(|&y| at(x, y) != ground))
        {
            match words.last_mut() {
                Some((_, end, count)) if x - *end <= WORD_GAP => {
                    *end = x + 1;
                    *count += 1;
                }
                _ => words.push((x, x + 1, 1)),
            }
        }
        let (left, right, _) = words.into_iter().max_by_key(|&(_, _, count)| count)?;
        Some((left as f32, right as f32))
    };
    let mut lines: Vec<Vec<u32>> = Vec::new();
    let mut blank_before = true;
    for y in rows {
        if columns.clone().all(|x| at(x, y) == ground) {
            blank_before = true;
            continue;
        }
        match (blank_before, lines.last_mut()) {
            (false, Some(line)) => line.push(y),
            _ => lines.push(vec![y]),
        }
        blank_before = false;
    }
    lines
        .iter()
        .filter_map(|line| inked_in(line))
        .min_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)))
}

/// Asserts the words of the node of `role` named `name` sit nearer the right edge of its box than the left right to left, and the other way round left to right, once `open` has opened what holds them.
fn assert_set_from_the_start(id: &str, role: Role, name: &str, open: impl Fn(&mut Play)) {
    for direction in [Direction::Rtl, Direction::Ltr] {
        let mut play = mounted(id, direction);
        open(&mut play);
        let (left, right) = margins(&play, role.clone(), name);
        let (start, end) = match direction {
            Direction::Ltr => (left, right),
            Direction::Rtl => (right, left),
        };
        assert!(
            end > start + 8.0,
            "{direction:?}: {name:?} in `{id}` stops {left} from the left of its box and {right} from the right"
        );
    }
}

fn already_open(_: &mut Play) {}

#[test]
fn a_drawer_sets_its_body_from_the_start() {
    assert_set_from_the_start(
        "telar_components--drawer--long-body",
        Role::Label,
        "Image 0.png",
        already_open,
    );
}

#[test]
fn a_dialog_sets_its_body_from_the_start() {
    assert_set_from_the_start(
        "telar_components--dialog--narrow-window",
        Role::Label,
        "This dialog stays inside the canvas.",
        already_open,
    );
}

#[test]
fn a_drawer_on_a_narrow_window_sets_its_body_from_the_start() {
    assert_set_from_the_start(
        "telar_components--drawer--narrow-window",
        Role::Label,
        "Frame 1",
        already_open,
    );
}

#[test]
fn a_popover_sets_its_rows_from_the_start() {
    assert_set_from_the_start(
        "telar_components--popover--described-lined-up-with-its-end",
        Role::Switch,
        "Include hidden layers",
        already_open,
    );
}

#[test]
fn a_menu_sets_its_rows_from_the_start() {
    assert_set_from_the_start(
        "telar_components--menu--default",
        Role::MenuItem,
        "Close",
        |play| {
            play.click(by_role(Role::Button).named("Menu"))
                .expect("the menu opens");
        },
    );
}

#[test]
fn a_command_menu_sets_its_rows_from_the_start() {
    assert_set_from_the_start(
        "telar_components--command_menu--open",
        Role::MenuItemCheckBox,
        "Show grid",
        already_open,
    );
}

#[test]
fn a_tooltip_sets_its_sentence_from_the_start() {
    assert_set_from_the_start(
        "telar_components--tooltip--beside-from-its-start",
        Role::Label,
        "How much of what lies under the layer shows through it.",
        |play| {
            play.hover(by_role(Role::Button).named("Opacity"))
                .expect("the pointer rests on the button");
            let open_delay = play
                .canvas()
                .with_entered(HoverTokens::current)
                .open_delay();
            play.advance(open_delay).expect("the tooltip opens");
        },
    );
}

#[test]
fn a_toast_sets_its_words_from_the_start() {
    assert_set_from_the_start(
        "telar_components--toaster--tones",
        Role::Label,
        "Success: File saved. Every change to “Poster” is in the cloud.",
        already_open,
    );
}

/// As the workshop's direction setting flips a preview already open: the drawer's words move to the right of their boxes with it.
#[test]
fn a_drawer_open_while_the_surface_flips_to_right_to_left_sets_its_body_from_the_right() {
    let mut play = mounted("telar_components--drawer--long-body", Direction::Ltr);
    play.ctx().globals().direction().set(Some(Direction::Rtl));
    play.settle().expect("the canvas settles");
    let (left, right) = margins(&play, Role::Label, "Image 0.png");
    assert!(
        right + 8.0 < left,
        "{left} from the left, {right} from the right"
    );
}
