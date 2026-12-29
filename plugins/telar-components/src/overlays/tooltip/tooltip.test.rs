use crate::overlays::tooltip::tooltip::LEADING;
use crate::test_support::find_text;
use crate::{TooltipProps, TooltipTokens, tooltip};
use telar::testing::moved;
use telar::{
    AvailableSpace, Children, Color, ComponentList, Container, ControlSize, DrawCommand,
    LayoutItem, LayoutStyle, LineHeight, RectStyle, ShapeStyle, Side, box_item, compute_layout,
    keys, new_container, relayout_if_dirty,
};

fn open_delay() -> std::time::Duration {
    crate::HoverTokens::current().open_delay()
}

fn pass_on() -> std::time::Duration {
    crate::HoverTokens::current().pass_on()
}

fn close_delay() -> std::time::Duration {
    crate::HoverTokens::current().close_delay()
}

/// The pointer moved to `(x, y)` and resting there as long as a hint waits before it shows.
fn rest(tree: &mut ComponentList, x: f32, y: f32) {
    tree.on_event(&moved(x, y));
    telar::testing::advance_time(open_delay());
    relayout_if_dirty();
}

fn trigger() -> Children {
    Children::one(|| {
        let inner = Container::new(LayoutStyle::new().width(80.0).height(30.0), vec![])?;
        Ok(box_item(inner))
    })
}

/// A hint is sized from the text it is describing, not from the theme: a compact panel that says its region is 11px gets a bubble at that panel's scale, though the bubble is drawn apart from the panel, and the tooltip's own `size` scales from there.
#[test]
fn a_bubble_takes_the_size_the_region_around_it_declared() {
    crate::test_support::fresh_layout_runtime();
    let tooltip = tooltip(
        TooltipProps::props()
            .text("Move")
            .children(trigger())
            .build(),
    )
    .unwrap();
    let panel = new_container(LayoutStyle::new().flex_column(), &[tooltip.layout_node()]).unwrap();
    telar::declare(panel, telar::Declared::default().with_font_size(11.0));
    let root = new_container(
        LayoutStyle::new().flex_column().width(400.0).height(400.0),
        &[panel],
    )
    .unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();

    let mut tree = ComponentList::new(tooltip);
    let _ = tree.commands();
    rest(&mut tree, 40.0, 15.0);

    let size = tree
        .commands()
        .iter()
        .find_map(|c| match c {
            DrawCommand::Text { text, style, .. } if text.as_ref() == "Move" => {
                Some(style.font_size)
            }
            _ => None,
        })
        .expect("the bubble drew its name");
    assert_eq!(size, 11.0 * TooltipTokens::current().text_scale());
}

/// A pointer passing over a control on its way elsewhere raises no hint: one shows only once the pointer has rested on its trigger, and goes as the pointer leaves.
#[test]
fn a_hint_shows_once_the_pointer_rests_on_its_trigger_and_goes_as_it_leaves() {
    crate::test_support::fresh_layout_runtime();
    let tooltip = tooltip(
        TooltipProps::props()
            .text("Helpful hint")
            .children(trigger())
            .build(),
    )
    .unwrap();

    let root = new_container(
        LayoutStyle::new().flex_column().width(400.0).height(400.0),
        &[tooltip.layout_node()],
    )
    .unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();
    let mut tree = ComponentList::new(tooltip);
    let _ = tree.commands();

    tree.on_event(&moved(40.0, 15.0));
    assert!(!shows(&tree, "Helpful hint"), "the pointer only arrived");

    telar::testing::advance_time(open_delay());
    assert!(shows(&tree, "Helpful hint"), "the pointer rested on it");

    tree.on_event(&moved(9999.0, 9999.0));
    assert!(!shows(&tree, "Helpful hint"), "the pointer left");
}

/// Two hinted buttons side by side, "Move" and "Scale", on one surface.
fn two_hints() -> telar::testing::Scoped<ComponentList> {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let hinted = |label: &'static str, says: &'static str| {
        tooltip(
            TooltipProps::props()
                .description(says)
                .children(Children::one(move || {
                    crate::button(crate::ButtonProps::props().label(label).build())
                }))
                .build(),
        )
        .unwrap()
    };
    let tree = telar::testing::scoped(|| {
        let row = Container::new(
            LayoutStyle::row().gap(8.0),
            vec![
                hinted("Move", "Moves the layers"),
                hinted("Scale", "Scales the layers"),
            ],
        )
        .unwrap();
        let root = new_container(
            LayoutStyle::new().flex_column().width(400.0).height(400.0),
            &[row.layout_node()],
        )
        .unwrap();
        compute_layout(
            root,
            AvailableSpace::Definite(400.0),
            AvailableSpace::Definite(400.0),
        )
        .unwrap();
        ComponentList::new(box_item(row))
    });
    let _ = tree.commands();
    tree
}

/// Moving back along the row reads the hint left behind again: being put away for the next one does not keep it away once the pointer returns.
#[test]
fn a_hint_put_away_for_the_next_one_shows_again_when_the_pointer_comes_back() {
    let mut tree = two_hints();
    pointed_at(&mut tree, "Moves the layers");
    telar::testing::advance_time(open_delay());
    pointed_at(&mut tree, "Scales the layers");
    assert!(shows(&tree, "Scales the layers"));

    pointed_at(&mut tree, "Moves the layers");
    assert!(shows(&tree, "Moves the layers"), "it comes back at once");
    assert!(!shows(&tree, "Scales the layers"));

    telar::testing::route(&mut tree, &moved(9999.0, 9999.0));
    telar::testing::advance_time(pass_on() * 2);
    pointed_at(&mut tree, "Scales the layers");
    telar::testing::advance_time(open_delay());
    assert!(shows(&tree, "Scales the layers"), "and later after a rest");
}

/// A hint inside another stands under the pointer with it, and the two may not take turns putting each other away: one shows, and it stays.
#[test]
fn of_two_hints_under_the_pointer_at_once_one_shows_and_stays() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let mut tree = telar::testing::scoped(|| {
        let outer = tooltip(
            TooltipProps::props()
                .description("Tools for the selected layers")
                .children(Children::one(|| {
                    tooltip(
                        TooltipProps::props()
                            .description("Moves the layers")
                            .children(save_button())
                            .build(),
                    )
                }))
                .build(),
        )
        .unwrap();
        let root = new_container(
            LayoutStyle::new().flex_column().width(400.0).height(400.0),
            &[outer.layout_node()],
        )
        .unwrap();
        compute_layout(
            root,
            AvailableSpace::Definite(400.0),
            AvailableSpace::Definite(400.0),
        )
        .unwrap();
        ComponentList::new(outer)
    });
    let _ = tree.commands();
    let button = telar::visible_rect(the_save_button().node).expect("the button is laid out");
    telar::testing::route(
        &mut tree,
        &moved(
            button.x + button.width / 2.0,
            button.y + button.height / 2.0,
        ),
    );
    telar::testing::advance_time(open_delay());
    let showing = |tree: &ComponentList| {
        ["Tools for the selected layers", "Moves the layers"]
            .into_iter()
            .filter(|says| shows(tree, says))
            .count()
    };
    assert_eq!(showing(&tree), 1);
    telar::testing::advance_time(open_delay());
    assert_eq!(showing(&tree), 1, "and it stays");
}

/// The pointer on the button its hint describes as `says`, at its middle.
fn pointed_at(tree: &mut ComponentList, says: &str) {
    let button = telar::focus::exposed()
        .into_iter()
        .find(|exposed| exposed.description.as_deref() == Some(says))
        .unwrap_or_else(|| panic!("a button described as {says:?} is exposed"));
    let rect = telar::visible_rect(button.node).expect("the button is laid out");
    telar::testing::route(
        tree,
        &moved(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0),
    );
}

/// Moving along a row of controls reads each hint in turn without waiting at each; once the hints have been put away for a while, the next one waits again.
#[test]
fn the_next_hint_along_shows_at_once_until_the_hints_have_been_away_a_while() {
    let mut tree = two_hints();
    pointed_at(&mut tree, "Moves the layers");
    telar::testing::advance_time(open_delay());
    assert!(shows(&tree, "Moves the layers"));

    pointed_at(&mut tree, "Scales the layers");
    assert!(shows(&tree, "Scales the layers"), "it follows at once");
    assert!(
        !shows(&tree, "Moves the layers"),
        "the one left behind goes"
    );

    telar::testing::route(&mut tree, &moved(9999.0, 9999.0));
    telar::testing::advance_time(pass_on());
    pointed_at(&mut tree, "Moves the layers");
    assert!(!shows(&tree, "Moves the layers"), "it waits again");
    telar::testing::advance_time(open_delay());
    assert!(shows(&tree, "Moves the layers"));
}

fn save_button() -> Children {
    Children::one(|| crate::button(crate::ButtonProps::props().label("Save").build()))
}

fn mounted_with(props: TooltipProps) -> telar::testing::Scoped<ComponentList> {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let tree = telar::testing::scoped(|| {
        let tooltip = tooltip(props).unwrap();
        let root = new_container(
            LayoutStyle::new().flex_column().width(400.0).height(400.0),
            &[tooltip.layout_node()],
        )
        .unwrap();
        compute_layout(
            root,
            AvailableSpace::Definite(400.0),
            AvailableSpace::Definite(400.0),
        )
        .unwrap();
        ComponentList::new(tooltip)
    });
    let _ = tree.commands();
    tree
}

fn the_save_button() -> telar::focus::Exposed {
    telar::focus::exposed()
        .into_iter()
        .find(|exposed| exposed.role == telar::Role::Button)
        .expect("the trigger's button is exposed")
}

fn escape() -> telar::Event {
    telar::testing::key_with(
        telar::Key::Named(telar::NamedKey::Escape),
        telar::ModifiersState::default(),
    )
}

fn shows(tree: &ComponentList, text: &str) -> bool {
    relayout_if_dirty();
    find_text(&tree.commands(), text)
}

/// A hint the pointer alone can raise leaves out everyone on a keyboard: reaching the trigger with Tab shows it, and Escape puts it away while the keyboard stays where it was.
#[test]
fn the_keyboard_on_the_trigger_shows_the_hint_and_escape_hides_it_in_place() {
    let mut tree = mounted_with(
        TooltipProps::props()
            .text("Writes the file")
            .children(save_button())
            .build(),
    );
    assert!(!shows(&tree, "Writes the file"));

    let save = the_save_button().id;
    telar::focus::request(save);
    assert!(shows(&tree, "Writes the file"), "focus shows it");

    telar::testing::route(&mut tree, &escape());
    assert!(!shows(&tree, "Writes the file"), "Escape hides it");
    assert_eq!(telar::focus::current(), Some(save), "focus did not move");

    telar::focus::release(save);
    telar::focus::request(save);
    assert!(
        shows(&tree, "Writes the file"),
        "coming back to the trigger shows it again"
    );
    telar::focus::release(save);
    assert!(!shows(&tree, "Writes the file"), "leaving it hides it");
}

/// A hint is never what Enter is about: the keyboard on a control in a dialog raises the control's hint over the dialog, and Enter still confirms the dialog.
#[test]
fn enter_confirms_the_dialog_under_a_hint_the_keyboard_raised() {
    let tree = mounted_with(
        TooltipProps::props()
            .text("Writes the file")
            .children(save_button())
            .build(),
    );
    let confirmed = std::rc::Rc::new(std::cell::Cell::new(false));
    let _dialog = {
        let confirmed = confirmed.clone();
        telar::DismissRegistration::confirmable(
            |_: telar::CloseRequest| {},
            move || confirmed.set(true),
        )
    };
    telar::focus::request(the_save_button().id);
    assert!(shows(&tree, "Writes the file"), "focus raised the hint");

    assert!(telar::confirm_top(), "Enter reaches the dialog");
    assert!(confirmed.get());
}

/// A press focuses the button without a ring, and the hint follows the ring rather than focus, so a clicked button does not keep its hint after the pointer has gone.
#[test]
fn a_press_that_focuses_the_trigger_does_not_hold_the_hint_open() {
    let tree = mounted_with(
        TooltipProps::props()
            .text("Writes the file")
            .children(save_button())
            .build(),
    );
    telar::focus::request_from_pointer(the_save_button().id);
    assert!(!shows(&tree, "Writes the file"));
}

/// What the hint says is what a reader hears after the control's name, so the words a sighted user gets by hovering reach someone who cannot.
#[test]
fn the_trigger_is_described_by_what_the_hint_says() {
    let _tree = mounted_with(
        TooltipProps::props()
            .text("Writes the file")
            .description("Saves to the folder it came from")
            .children(save_button())
            .build(),
    );
    assert_eq!(
        the_save_button().description.as_deref(),
        Some("Writes the file\nSaves to the folder it came from")
    );
}

/// A control that is only a picture is already called by its hint's words, and hearing them twice tells a reader nothing; only a sentence beyond them is its description.
#[test]
fn a_hint_that_names_its_trigger_describes_it_only_with_its_sentence() {
    let tree = mounted_with(
        TooltipProps::props()
            .text("Save")
            .names_trigger(true)
            .children(save_button())
            .build(),
    );
    assert_eq!(the_save_button().description, None);
    drop(tree);

    let _tree = mounted_with(
        TooltipProps::props()
            .text("Save")
            .names_trigger(true)
            .description("Saves to the folder it came from")
            .children(save_button())
            .build(),
    );
    assert_eq!(
        the_save_button().description.as_deref(),
        Some("Saves to the folder it came from")
    );
}

/// What a reader is told about the tree, and every text it draws, once the pointer rests on the trigger and the keyboard is on it.
fn heard_and_drawn_over_the_trigger(props: TooltipProps) -> (Vec<telar::AccessNode>, Vec<String>) {
    let mut tree = mounted_with(props);
    tree.on_event(&moved(20.0, 10.0));
    telar::focus::request(the_save_button().id);
    relayout_if_dirty();
    let commands = tree.commands();
    let drawn = commands
        .iter()
        .filter_map(|c| match c {
            DrawCommand::Text { text, .. } => Some(text.to_string()),
            _ => None,
        })
        .collect();
    (telar::inspect::snapshot(&commands), drawn)
}

/// A hint with nothing to say is its trigger alone: hovered or focused it raises no bubble, and the control is heard by its own name with nothing said after it.
#[test]
fn a_hint_with_nothing_to_say_is_its_trigger_alone() {
    let (heard, drawn) =
        heard_and_drawn_over_the_trigger(TooltipProps::props().children(save_button()).build());
    assert_eq!(drawn, ["Save"], "no bubble is drawn");
    let save = heard
        .iter()
        .find(|node| node.role == telar::Role::Button)
        .expect("the trigger is still a button");
    assert_eq!(save.name, "Save");
    assert_eq!(save.description, None);
}

/// A hint whose only words are a sentence read from state raises no bubble and describes nothing while it reads `None`, and shows and describes its trigger once it says something.
#[test]
fn a_hint_follows_a_sentence_read_from_state() {
    let sentence = telar::signal(None::<String>);
    let mut tree = mounted_with(
        TooltipProps::props()
            .description(sentence)
            .children(save_button())
            .build(),
    );
    tree.on_event(&moved(20.0, 10.0));
    telar::focus::request(the_save_button().id);
    relayout_if_dirty();
    let painted = |tree: &ComponentList| {
        relayout_if_dirty();
        tree.commands()
            .iter()
            .filter(|c| matches!(c, DrawCommand::Rect { style, .. } if style.fill.is_some()))
            .count()
    };
    let trigger_alone = painted(&tree);
    assert_eq!(the_save_button().description, None);

    sentence.set(Some("Saves to the folder it came from".to_string()));
    assert!(shows(&tree, "Saves to the folder it came from"));
    assert!(painted(&tree) > trigger_alone, "the bubble is painted");
    assert_eq!(
        the_save_button().description.as_deref(),
        Some("Saves to the folder it came from")
    );

    sentence.set(None);
    assert_eq!(painted(&tree), trigger_alone, "no empty bubble is left");
    assert_eq!(the_save_button().description, None);
}

/// A hint that is only a shortcut shows the shortcut and describes the control with nothing, since the keys are announced by the control itself.
#[test]
fn a_hint_with_only_a_shortcut_shows_the_shortcut_alone() {
    let props = TooltipProps::props()
        .shortcut(Some(keys!("Ctrl+S")))
        .children(save_button())
        .build();
    let (heard, drawn) = heard_and_drawn_over_the_trigger(props);
    assert_eq!(drawn, ["Save", "Ctrl", "S"]);
    let save = heard
        .iter()
        .find(|node| node.role == telar::Role::Button)
        .expect("the trigger is still a button");
    assert_eq!(save.description, None);
}

/// The size a button is drawn at, laid out alone in `parent` and placed there by `place`, under a hint when `hinted`.
fn placed_button(
    hinted: bool,
    parent: LayoutStyle,
    place: fn(LayoutStyle) -> LayoutStyle,
) -> (f32, f32) {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let tree = telar::testing::scoped(|| {
        let item = match hinted {
            true => tooltip(
                TooltipProps::props()
                    .text("Writes the file")
                    .children(save_button())
                    .build(),
            ),
            false => crate::button(crate::ButtonProps::props().label("Save").build()),
        }
        .unwrap();
        telar::place_item(item.layout_node(), place).unwrap();
        let root = new_container(parent.width(300.0).height(100.0), &[item.layout_node()]).unwrap();
        compute_layout(
            root,
            AvailableSpace::Definite(300.0),
            AvailableSpace::Definite(100.0),
        )
        .unwrap();
        ComponentList::new(item)
    });
    let _ = tree.commands();
    relayout_if_dirty();
    let _ = tree.commands();
    let drawn = crate::test_support::drawn(telar::Role::Button);
    let [button] = drawn.as_slice() else {
        panic!("one button is drawn, got {drawn:?}");
    };
    (button.width, button.height)
}

/// Where a call places a control is where the control is laid out, under a hint or not: stretched, grown or sized, a hinted button takes the box an unhinted one does.
#[test]
fn a_hinted_trigger_is_placed_as_it_would_be_without_the_hint() {
    let start = || LayoutStyle::column().align(telar::AlignItems::START);
    let placements: [(LayoutStyle, fn(LayoutStyle) -> LayoutStyle); 3] = [
        (start(), |style| {
            style.align_self(telar::AlignItems::STRETCH)
        }),
        (LayoutStyle::row(), |style| style.grow(1.0)),
        (start(), |style| style.width(200.0).height(60.0)),
    ];
    for (parent, place) in placements {
        let bare = placed_button(false, parent.clone(), place);
        let hinted = placed_button(true, parent.clone(), place);
        let natural = placed_button(false, parent, |style| style);
        assert_ne!(bare, natural, "the placement sizes the button");
        assert_eq!(hinted, bare);
    }
}

/// Where the bubble draws `text`, on the surface.
fn drawn_at(tree: &ComponentList, text: &str) -> telar::Rect {
    let mut shifts = vec![(0.0f32, 0.0f32)];
    for command in tree.commands().iter() {
        match command {
            DrawCommand::PushMatrix { transform } => {
                let (x, y) = shifts.last().copied().unwrap_or_default();
                shifts.push((x + transform.e, y + transform.f));
            }
            DrawCommand::PopMatrix => {
                shifts.pop();
            }
            DrawCommand::Text {
                text: drawn, rect, ..
            } if drawn.as_ref() == text => {
                let (x, y) = shifts.last().copied().unwrap_or_default();
                return telar::Rect::new(rect.x + x, rect.y + y, rect.width, rect.height);
            }
            _ => {}
        }
    }
    panic!("`{text}` is drawn")
}

/// Someone who needs the hint magnified or read more slowly moves the pointer onto it, and it has to stay while they do; it goes once the pointer has left both it and the trigger.
#[test]
fn the_hint_stays_while_the_pointer_is_over_it() {
    let mut tree = mounted_with(
        TooltipProps::props()
            .text("Writes the file")
            .children(save_button())
            .build(),
    );
    let button = telar::visible_rect(the_save_button().node).expect("the button is laid out");
    telar::testing::route(
        &mut tree,
        &moved(
            button.x + button.width / 2.0,
            button.y + button.height / 2.0,
        ),
    );
    telar::testing::advance_time(open_delay());
    assert!(shows(&tree, "Writes the file"));

    let words = drawn_at(&tree, "Writes the file");
    telar::testing::route(
        &mut tree,
        &moved(words.x + words.width / 2.0, words.y + words.height / 2.0),
    );
    telar::testing::advance_time(close_delay() * 2);
    assert!(
        shows(&tree, "Writes the file"),
        "the pointer is on the hint"
    );

    telar::testing::route(&mut tree, &moved(9999.0, 9999.0));
    assert!(!shows(&tree, "Writes the file"), "the pointer left both");
}

/// Between the trigger and the bubble lies a gap the pointer crosses on its way to the hint, and the hint may not close under it there; a pointer that stops in the gap lets it go shortly after.
#[test]
fn the_hint_waits_for_a_pointer_crossing_to_it() {
    let mut tree = mounted_with(
        TooltipProps::props()
            .text("Writes the file")
            .children(save_button())
            .build(),
    );
    let button = telar::visible_rect(the_save_button().node).expect("the button is laid out");
    let middle = button.x + button.width / 2.0;
    telar::testing::route(&mut tree, &moved(middle, button.y + button.height / 2.0));
    telar::testing::advance_time(open_delay());
    assert!(shows(&tree, "Writes the file"));

    telar::testing::route(&mut tree, &moved(middle, button.y + button.height + 1.0));
    assert!(shows(&tree, "Writes the file"), "on its way to the hint");

    telar::testing::advance_time(close_delay());
    assert!(
        !shows(&tree, "Writes the file"),
        "it stopped short of the hint"
    );
}

/// The pointer leaving the surface from the trigger takes the hint with it at once.
#[test]
fn the_pointer_leaving_the_surface_takes_the_hint_with_it() {
    let mut tree = mounted_with(
        TooltipProps::props()
            .text("Writes the file")
            .children(save_button())
            .build(),
    );
    let button = telar::visible_rect(the_save_button().node).expect("the button is laid out");
    telar::testing::route(
        &mut tree,
        &moved(
            button.x + button.width / 2.0,
            button.y + button.height - 1.0,
        ),
    );
    telar::testing::advance_time(open_delay());
    assert!(shows(&tree, "Writes the file"));

    telar::testing::route(&mut tree, &telar::Event::CursorLeft);
    assert!(!shows(&tree, "Writes the file"));
}

/// The pointer resting on one control while the keyboard reaches another would leave two hints drawn over each other; the one the keyboard just reached is the one that shows.
#[test]
fn the_keyboard_reaching_another_control_puts_away_the_hint_the_pointer_raised() {
    let mut tree = mounted_with(
        TooltipProps::props()
            .text("Writes the file")
            .children(save_button())
            .build(),
    );
    let button = telar::visible_rect(the_save_button().node).expect("the button is laid out");
    telar::testing::route(
        &mut tree,
        &moved(
            button.x + button.width / 2.0,
            button.y + button.height / 2.0,
        ),
    );
    telar::testing::advance_time(open_delay());
    assert!(shows(&tree, "Writes the file"));

    let elsewhere = telar::focus::next_id();
    telar::focus::register_as(elsewhere, telar::focus::FocusKind::Widget);
    telar::focus::request(elsewhere);
    assert!(!shows(&tree, "Writes the file"));
    telar::focus::unregister(elsewhere);
}

/// Escape puts away a hint the pointer raised as well, and it stays away while the pointer rests where it was.
#[test]
fn escape_hides_a_hint_the_pointer_raised() {
    let mut tree = mounted_with(
        TooltipProps::props()
            .text("Writes the file")
            .children(save_button())
            .build(),
    );
    let button = telar::visible_rect(the_save_button().node).expect("the button is laid out");
    let (x, y) = (
        button.x + button.width / 2.0,
        button.y + button.height / 2.0,
    );
    telar::testing::route(&mut tree, &moved(x, y));
    telar::testing::advance_time(open_delay());
    assert!(shows(&tree, "Writes the file"));

    telar::testing::route(&mut tree, &escape());
    telar::testing::route(&mut tree, &moved(x + 1.0, y));
    assert!(!shows(&tree, "Writes the file"));
}

#[test]
fn a_press_on_the_trigger_hides_its_hint_until_the_pointer_has_left() {
    for shown_first in [true, false] {
        let mut tree = mounted_with(
            TooltipProps::props()
                .text("Writes the file")
                .children(save_button())
                .build(),
        );
        let button = telar::visible_rect(the_save_button().node).expect("the button is laid out");
        let (x, y) = (
            button.x + button.width / 2.0,
            button.y + button.height / 2.0,
        );
        let rest_on_it = |tree: &mut ComponentList| {
            telar::testing::route(tree, &moved(x, y));
            telar::testing::advance_time(open_delay());
            shows(tree, "Writes the file")
        };
        match shown_first {
            true => assert!(rest_on_it(&mut tree)),
            false => telar::testing::route(&mut tree, &moved(x, y)),
        }

        telar::testing::route(&mut tree, &telar::testing::press(x, y));
        assert!(!shows(&tree, "Writes the file"), "shown {shown_first}");
        telar::testing::route(&mut tree, &telar::testing::release(x, y));
        assert!(!rest_on_it(&mut tree), "still over it, shown {shown_first}");

        telar::testing::route(&mut tree, &moved(395.0, 395.0));
        assert!(rest_on_it(&mut tree), "back on it, shown {shown_first}");
    }
}

/// The shape every hint in an application takes: the name, its binding pushed to the far edge, and a sentence under both. All three have to reach the bubble, because the reason the shortcut is a prop of its own is that folding it into the name loses exactly this arrangement.
#[test]
fn a_hint_shows_its_name_its_shortcut_and_its_description() {
    crate::test_support::fresh_layout_runtime();
    let tooltip = tooltip(
        TooltipProps::props()
            .text("Move")
            .shortcut(Some(keys!("G")))
            .description("Drag the selection along the ground")
            .children(trigger())
            .build(),
    )
    .unwrap();
    let root = new_container(
        LayoutStyle::new().flex_column().width(400.0).height(400.0),
        &[tooltip.layout_node()],
    )
    .unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();
    let mut tree = ComponentList::new(tooltip);
    rest(&mut tree, 40.0, 15.0);

    let cmds = tree.commands();
    assert!(find_text(&cmds, "Move"), "the name");
    assert!(find_text(&cmds, "G"), "its binding");
    assert!(
        find_text(&cmds, "Drag the selection along the ground"),
        "and what it does"
    );
}

/// The name and the description are set with room to breathe, because both wrap at the bubble's maximum width.
///
/// At the default 1.2 the two lines of a long hint sit almost on top of each other, and it reads as the *text* being squashed rather than as the leading being short — which is why it only showed up on the hints long enough to need a second line, and looked like a placement bug rather than a type one.
#[test]
fn the_name_and_the_description_are_set_with_room_to_wrap_into() {
    crate::test_support::fresh_layout_runtime();
    let tooltip = tooltip(
        TooltipProps::props()
            .text("Setup")
            .description("Name regions and say what it is made of")
            .children(trigger())
            .build(),
    )
    .unwrap();
    let root = new_container(
        LayoutStyle::new().flex_column().width(400.0).height(400.0),
        &[tooltip.layout_node()],
    )
    .unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();
    let mut tree = ComponentList::new(tooltip);
    rest(&mut tree, 40.0, 15.0);

    // Asserted on the style, not the drawn height: whether this sentence needs a second line depends on the system font, so measuring it would test the CI runner's font.
    let leading_of = |needle: &str| {
        tree.commands()
            .iter()
            .find_map(|c| match c {
                DrawCommand::Text { text, style, .. } if text.starts_with(needle) => {
                    Some(style.line_height)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("`{needle}` is drawn"))
    };
    assert_eq!(leading_of("Name regions"), LineHeight::Times(LEADING));
    assert_eq!(leading_of("Setup"), LineHeight::Times(LEADING));
}

#[test]
fn a_long_name_wraps_at_the_bubble_s_maximum_width() {
    crate::test_support::fresh_layout_runtime();
    let name = "Every word of a page title too long for its crumb, said whole where it was cut";
    let tooltip = tooltip(TooltipProps::props().text(name).children(trigger()).build()).unwrap();
    let root = new_container(
        LayoutStyle::new().flex_column().width(800.0).height(400.0),
        &[tooltip.layout_node()],
    )
    .unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(800.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();
    let mut tree = ComponentList::new(tooltip);
    rest(&mut tree, 40.0, 15.0);

    let (rect, size) = tree
        .commands()
        .iter()
        .find_map(|c| match c {
            DrawCommand::Text {
                text, rect, style, ..
            } if &**text == name => Some((*rect, style.font_size)),
            _ => None,
        })
        .expect("the name is drawn");
    assert!(
        rect.width <= TooltipTokens::current().max_width(ControlSize::Regular),
        "the name stays inside the bubble's cap, got {}",
        rect.width
    );
    assert!(
        rect.height > size * LEADING * 1.5,
        "the name takes more than one line, got {} at {size}",
        rect.height
    );
}

/// A bubble is as wide as what it says, up to its cap. It was taking the cap whatever it had to say, because the layer its chip sits in was a `LayoutStyle::new()` — a CSS **block**, where a child fills its containing block and `align` means nothing. A two-word hint in a 240px box does not read as a hint, and nothing about it looks like a layout mode being wrong.
#[test]
fn a_bubble_is_as_wide_as_what_it_says() {
    crate::test_support::fresh_layout_runtime();
    let tooltip = tooltip(
        TooltipProps::props()
            .text("Object")
            .shortcut(Some(keys!("1")))
            .description("Pick whole bodies")
            .children(trigger())
            .build(),
    )
    .unwrap();
    let root = new_container(
        LayoutStyle::new().flex_column().width(400.0).height(400.0),
        &[tooltip.layout_node()],
    )
    .unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();
    let mut tree = ComponentList::new(tooltip);
    rest(&mut tree, 40.0, 15.0);

    let widest = tree
        .commands()
        .iter()
        .filter_map(|c| match c {
            DrawCommand::Text { rect, .. } => Some(rect.width),
            _ => None,
        })
        .fold(0.0f32, f32::max);
    assert!(
        widest > 0.0 && widest < TooltipTokens::current().max_width(ControlSize::Regular) * 0.75,
        "the bubble hugged its text instead of taking its cap, got {widest}"
    );
}

/// A hint with nothing but a name is the common case, and it must not pay for the parts it left out with a taller bubble than it has words for.
#[test]
fn an_absent_shortcut_and_description_take_no_room() {
    crate::test_support::fresh_layout_runtime();
    let height_of = |props: TooltipProps| {
        let mut tree = telar::testing::scoped(|| {
            let tooltip = tooltip(TooltipProps {
                children: trigger(),
                ..props
            })
            .unwrap();
            let root = new_container(
                LayoutStyle::new().flex_column().width(400.0).height(400.0),
                &[tooltip.layout_node()],
            )
            .unwrap();
            compute_layout(
                root,
                AvailableSpace::Definite(400.0),
                AvailableSpace::Definite(400.0),
            )
            .unwrap();
            ComponentList::new(tooltip)
        });
        rest(&mut tree, 40.0, 15.0);
        tree.commands()
            .iter()
            .filter_map(|c| match c {
                DrawCommand::Text { rect, .. } => Some(rect.height),
                _ => None,
            })
            .sum::<f32>()
    };
    let bare = height_of(TooltipProps::props().text("Move").build());
    crate::test_support::fresh_layout_runtime();
    let full = height_of(
        TooltipProps::props()
            .text("Move")
            .description("Drag the selection")
            .build(),
    );
    assert!(bare > 0.0, "the name is drawn either way");
    assert!(
        full > bare,
        "a described hint is taller than a bare one: {bare} vs {full}"
    );
}

/// Where the bubble's name is drawn, across the line, while a trigger spanning 160 to 240 of a 400-wide surface is hovered with the bubble asked for on `side` in a surface reading `direction`.
fn name_span_beside(side: Side, direction: telar::Direction) -> (f32, f32) {
    crate::test_support::fresh_layout_runtime();
    telar::set_direction(direction);
    let mut tree = telar::testing::scoped(|| {
        let tooltip = tooltip(
            TooltipProps::props()
                .text("Move")
                .side(side)
                .children(trigger())
                .build(),
        )
        .unwrap();
        let root = new_container(
            LayoutStyle::new()
                .flex_column()
                .width(400.0)
                .height(400.0)
                .pad_x(160.0)
                .pad_y(180.0),
            &[tooltip.layout_node()],
        )
        .unwrap();
        compute_layout(
            root,
            AvailableSpace::Definite(400.0),
            AvailableSpace::Definite(400.0),
        )
        .unwrap();
        ComponentList::new(tooltip)
    });
    let _ = tree.commands();
    rest(&mut tree, 200.0, 195.0);
    let mut shifts = vec![0.0f32];
    let mut span = None;
    for command in tree.commands().iter() {
        match command {
            DrawCommand::PushMatrix { transform } => {
                shifts.push(shifts.last().copied().unwrap_or(0.0) + transform.e);
            }
            DrawCommand::PopMatrix => {
                shifts.pop();
            }
            DrawCommand::Text { text, rect, .. } if text.as_ref() == "Move" => {
                let x = rect.x + shifts.last().copied().unwrap_or(0.0);
                span = Some((x, x + rect.width));
            }
            _ => {}
        }
    }
    telar::set_direction(telar::Direction::Ltr);
    span.expect("the bubble says its name")
}

#[test]
fn a_bubble_at_the_start_or_the_end_takes_the_side_the_surface_reads_it_on() {
    let (left, right) = (160.0, 240.0);
    let (_, end) = name_span_beside(Side::Start, telar::Direction::Ltr);
    assert!(end <= left, "before the trigger in a left-to-right surface");
    let (start, _) = name_span_beside(Side::Start, telar::Direction::Rtl);
    assert!(start >= right, "after it in a right-to-left one");
    let (start, _) = name_span_beside(Side::End, telar::Direction::Ltr);
    assert!(start >= right);
    let (_, end) = name_span_beside(Side::End, telar::Direction::Rtl);
    assert!(end <= left);
}

#[test]
fn builds_without_hover() {
    crate::test_support::fresh_layout_runtime();
    let tooltip = tooltip(TooltipProps::props().children(trigger()).build()).unwrap();
    let tree = ComponentList::new(tooltip);
    assert!(
        !find_text(&tree.commands(), "Helpful hint"),
        "a tooltip draws nothing until it is hovered"
    );
}

#[derive(Clone)]
struct Themed {
    tooltips: Option<TooltipTokens>,
}

impl telar::ThemeTokens for Themed {
    fn ink(&self) -> Color {
        Color::rgba(0.1, 0.12, 0.2, 1.0)
    }
    fn surface(&self) -> Color {
        Color::rgba(0.97, 0.96, 0.94, 1.0)
    }
    fn register_extensions(&self, extensions: &mut telar::ThemeExtensions) {
        if let Some(tooltips) = self.tooltips {
            extensions.insert(tooltips);
        }
    }
}

/// A hovered tooltip saying "Move", with `style` given.
fn hovered(
    style: Option<telar::Handler<fn(telar::RectStyle, telar::Rect) -> telar::RectStyle>>,
) -> telar::testing::Scoped<ComponentList> {
    crate::test_support::fresh_layout_runtime();
    let mut props = TooltipProps::props()
        .text("Move")
        .children(trigger())
        .build();
    props.style = style;
    let mut tree = telar::testing::scoped(|| {
        let tooltip = tooltip(props).unwrap();
        let root = new_container(
            LayoutStyle::new().flex_column().width(400.0).height(400.0),
            &[tooltip.layout_node()],
        )
        .unwrap();
        compute_layout(
            root,
            AvailableSpace::Definite(400.0),
            AvailableSpace::Definite(400.0),
        )
        .unwrap();
        ComponentList::new(tooltip)
    });
    let _ = tree.commands();
    rest(&mut tree, 40.0, 15.0);
    tree
}

fn bubble(tree: &ComponentList) -> (RectStyle, Color) {
    let commands = tree.commands();
    let chip = commands
        .iter()
        .find_map(|c| match c {
            DrawCommand::Rect { style, .. } if style.fill.is_some() => Some(**style),
            _ => None,
        })
        .expect("the bubble is painted");
    let ink = commands
        .iter()
        .find_map(|c| match c {
            DrawCommand::Text { text, style, .. } if text.as_ref() == "Move" => {
                Some(style.color.solid_color())
            }
            _ => None,
        })
        .expect("the bubble says its name");
    (chip, ink)
}

/// The bubble was a fixed near-black chip under a fixed near-white ink, in a light application and a dark one alike. It is the theme's inverse surface under its inverse ink now, rounded like every other floating surface.
#[test]
fn a_bubble_is_the_theme_s_inverse_surface_under_its_inverse_ink() {
    use telar::{BorderRadius, Paint, ThemeTokens};

    let theme = Themed { tooltips: None };
    telar::set_theme(theme.clone());
    let tree = hovered(None);
    let (chip, ink) = bubble(&tree);
    assert_eq!(chip.fill, Some(Paint::Solid(theme.inverse_surface())));
    assert_eq!(chip.radius, BorderRadius::all(theme.radius_surface()));
    assert_eq!(ink, theme.inverse_ink());
}

#[test]
fn the_bubble_s_corner_follows_the_tooltip_tokens_and_its_caller_s_amendment() {
    use telar::{BorderRadius, Paint};

    telar::set_theme(Themed {
        tooltips: Some(TooltipTokens {
            radius: Some(1.0),
            ..TooltipTokens::default()
        }),
    });
    let tree = hovered(None);
    assert_eq!(bubble(&tree).0.radius, BorderRadius::all(1.0));
    drop(tree);

    let green = Color::rgba(0.1, 0.6, 0.2, 1.0);
    let tree = hovered(Some(telar::Handler::from(
        move |style: RectStyle, _: telar::Rect| style.with_fill(green),
    )));
    assert_eq!(bubble(&tree).0.fill, Some(Paint::Solid(green)));
}

#[derive(Clone)]
struct Scheme {
    dark: bool,
}

impl telar::ThemeTokens for Scheme {
    fn ink(&self) -> Color {
        if self.dark {
            Color::rgba(0.93, 0.93, 0.95, 1.0)
        } else {
            Color::rgba(0.09, 0.1, 0.18, 1.0)
        }
    }
    fn surface(&self) -> Color {
        if self.dark {
            Color::rgba(0.16, 0.16, 0.19, 1.0)
        } else {
            Color::rgba(1.0, 1.0, 1.0, 1.0)
        }
    }
}

/// The shortcut and the sentence rank below the name by fading, and fading may not take them under 4.5:1 on the bubble: on a dark theme's light bubble a fixed strength did.
#[test]
fn every_line_of_a_bubble_reads_on_it_in_light_and_in_dark() {
    use telar::ThemeTokens;

    for dark in [false, true] {
        let theme = Scheme { dark };
        telar::set_theme(theme.clone());
        crate::test_support::fresh_layout_runtime();
        let mut tree = telar::testing::scoped(|| {
            let tooltip = tooltip(
                TooltipProps::props()
                    .text("Find")
                    .shortcut(Some(keys!("Ctrl+K")))
                    .description("Search every command")
                    .children(trigger())
                    .build(),
            )
            .unwrap();
            let root = new_container(
                LayoutStyle::new().flex_column().width(400.0).height(400.0),
                &[tooltip.layout_node()],
            )
            .unwrap();
            compute_layout(
                root,
                AvailableSpace::Definite(400.0),
                AvailableSpace::Definite(400.0),
            )
            .unwrap();
            ComponentList::new(tooltip)
        });
        let _ = tree.commands();
        rest(&mut tree, 40.0, 15.0);
        let fill = theme.inverse_surface();
        for line in ["Find", "Ctrl", "K", "Search every command"] {
            let ink = tree
                .commands()
                .iter()
                .find_map(|c| match c {
                    DrawCommand::Text { text, style, .. } if text.as_ref() == line => {
                        Some(style.color.solid_color())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{line:?} is drawn"));
            assert!(
                fill.contrast_ratio(ink) >= 4.5,
                "{line:?} on the {} bubble: {}",
                if dark {
                    "dark theme's"
                } else {
                    "light theme's"
                },
                fill.contrast_ratio(ink)
            );
        }
    }
}

/// The space before the bubble's name and the name's text follow the tooltip's size.
#[test]
fn the_size_pads_and_sizes_the_bubble() {
    let drawn = |size: ControlSize| {
        crate::test_support::fresh_layout_runtime();
        let mut tree = telar::testing::scoped(|| {
            let tooltip = tooltip(
                TooltipProps::props()
                    .text("Move")
                    .size(size)
                    .children(trigger())
                    .build(),
            )
            .unwrap();
            let root = new_container(
                LayoutStyle::new().flex_column().width(400.0).height(400.0),
                &[tooltip.layout_node()],
            )
            .unwrap();
            compute_layout(
                root,
                AvailableSpace::Definite(400.0),
                AvailableSpace::Definite(400.0),
            )
            .unwrap();
            ComponentList::new(tooltip)
        });
        let _ = tree.commands();
        rest(&mut tree, 40.0, 15.0);
        let (mut fills, mut name) = (Vec::new(), None);
        telar::backend::for_each_with_matrix(&tree.commands(), |command, matrix| match command {
            DrawCommand::Rect { rect, style } if style.fill.is_some() => {
                fills.push(telar::backend::transform_clip_rect(matrix, *rect));
            }
            DrawCommand::Text {
                text, rect, style, ..
            } if text.as_ref() == "Move" => {
                name = Some((
                    telar::backend::transform_clip_rect(matrix, *rect),
                    style.font_size,
                ));
            }
            _ => {}
        });
        let (text, font_size) = name.expect("the bubble says its name");
        let chip = fills
            .into_iter()
            .find(|chip| chip.x <= text.x && chip.x + chip.width >= text.x + text.width)
            .expect("the bubble is painted round its name");
        (text.x - chip.x, font_size)
    };
    let (_, regular_font) = drawn(ControlSize::Regular);
    for size in [ControlSize::Small, ControlSize::Regular, ControlSize::Large] {
        let (padding, font_size) = drawn(size);
        let pad = TooltipTokens::current().pad_x(size);
        assert!(
            (padding - pad).abs() <= 1.0,
            "{size:?}: {padding} for {pad}"
        );
        assert!(
            (font_size - regular_font * size.text_scale()).abs() < 0.01,
            "{size:?}: {font_size}"
        );
    }
}

/// How wide the bubble of a hint saying a long sentence is drawn under a trigger as wide as a surface `surface` wide, the room across it.
fn bubble_width_on(surface: f32) -> f32 {
    crate::test_support::fresh_layout_runtime();
    telar::backend::set_surface_size(telar::Size::new(surface, 400.0));
    let mut tree = telar::testing::scoped(|| {
        let tooltip = tooltip(
            TooltipProps::props()
                .text("Align")
                .description("Lines the selected layers up along the edge or the middle of the one picked first, leaving the picked one where it is")
                .children(trigger())
                .build(),
        )
        .unwrap();
        let root = new_container(
            LayoutStyle::new()
                .flex_column()
                .width(surface)
                .height(400.0),
            &[tooltip.layout_node()],
        )
        .unwrap();
        compute_layout(
            root,
            AvailableSpace::Definite(surface),
            AvailableSpace::Definite(400.0),
        )
        .unwrap();
        ComponentList::new(tooltip)
    });
    let _ = tree.commands();
    rest(&mut tree, 40.0, 15.0);
    let mut widest = 0.0f32;
    telar::backend::for_each_with_matrix(&tree.commands(), |command, matrix| {
        if let DrawCommand::Rect { rect, style } = command
            && style.fill.is_some()
        {
            widest = widest.max(telar::backend::transform_clip_rect(matrix, *rect).width);
        }
    });
    widest
}

/// A long hint wraps at the bubble's own cap where the surface leaves it more room, and within the surface where it leaves less: the smaller of the two wins.
#[test]
fn a_bubble_wraps_at_its_cap_or_the_room_it_has_whichever_is_smaller() {
    let cap = TooltipTokens::current().max_width(ControlSize::Regular);
    let roomy = bubble_width_on(1200.0);
    assert!(
        roomy > cap / 2.0 && roomy <= cap,
        "a bubble with room to spare is held to its cap of {cap}, got {roomy}"
    );
    let room = cap / 2.0;
    let cramped = bubble_width_on(room);
    assert!(
        cramped > 0.0 && cramped < room,
        "a bubble on a surface {room} wide is held inside it, got {cramped}"
    );
}
