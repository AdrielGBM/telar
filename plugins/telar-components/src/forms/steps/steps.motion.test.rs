use std::time::Duration;

use telar::focus::Role;
use telar::testing::{Drawn, drawn_text, play_motion, settle_motion};
use telar::{
    Children, ComponentList, Direction, Rect, RwSignal, relayout_if_dirty, signal, use_theme_tokens,
};

use crate::{ButtonProps, StepProps, StepsProps, button, step, steps};

/// Three steps, "One" to "Three", each holding a button "Act on" its title, in view at `at`, read in `direction`.
fn mounted(direction: Direction, at: RwSignal<usize>) -> ComponentList {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    telar::set_direction(direction);
    let item = steps(
        StepsProps::props()
            .label("Sign up")
            .value(at)
            .children(Children::new(|| {
                ["One", "Two", "Three"]
                    .into_iter()
                    .map(|title| {
                        step(
                            StepProps::props()
                                .title(title)
                                .children(Children::one(move || {
                                    button(
                                        ButtonProps::props()
                                            .label(format!("Act on {title}"))
                                            .build(),
                                    )
                                }))
                                .build(),
                        )
                    })
                    .collect()
            }))
            .build(),
    )
    .unwrap();
    telar::testing::lay_out(telar::LayoutItem::layout_node(&item), 400.0, 400.0);
    relayout_if_dirty();
    ComponentList::new(item)
}

fn content(tree: &ComponentList, title: &str) -> Drawn {
    relayout_if_dirty();
    drawn_text(tree, &format!("Act on {title}")).expect("the step in view is drawn")
}

fn action(tree: &ComponentList, label: &str) -> Rect {
    relayout_if_dirty();
    telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.role == Role::Button && node.name == label)
        .unwrap_or_else(|| panic!("an action {label}"))
        .rect
}

fn halfway() -> Duration {
    use_theme_tokens().motion_medium() / 2
}

/// Halfway through a move forward the new step is drawn partly faded and further toward the end of the line than at rest, the actions where they were; going back it comes from the start of the line.
#[test]
fn the_step_in_view_comes_in_from_the_way_the_person_heads() {
    let at = signal(0usize);
    let tree = mounted(Direction::Ltr, at);
    settle_motion();
    let previous_at = action(&tree, "Next");

    at.set(1);
    relayout_if_dirty();
    play_motion(halfway());
    let arriving = content(&tree, "Two");
    let next_meanwhile = action(&tree, "Next");
    settle_motion();
    let rest = content(&tree, "Two");
    assert!(
        arriving.opacity > 0.0 && arriving.opacity < 1.0,
        "{arriving:?}"
    );
    assert!(
        arriving.rect.x > rest.rect.x,
        "from the end: {arriving:?} against {rest:?}"
    );
    assert_eq!(rest.opacity, 1.0);
    assert_eq!(
        next_meanwhile, previous_at,
        "the actions stay where they are"
    );

    at.set(0);
    relayout_if_dirty();
    play_motion(halfway());
    let returning = content(&tree, "One");
    settle_motion();
    let rest = content(&tree, "One");
    assert!(
        returning.rect.x < rest.rect.x,
        "from the start: {returning:?} against {rest:?}"
    );
}

/// Read right to left, a step brought in going forward comes from the left, where the line ends, and Previous stands on the right with Next on the left.
#[test]
fn right_to_left_the_steps_go_the_way_the_line_reads() {
    let at = signal(0usize);
    let tree = mounted(Direction::Rtl, at);
    at.set(1);
    relayout_if_dirty();
    play_motion(halfway());
    let arriving = content(&tree, "Two");
    settle_motion();
    let rest = content(&tree, "Two");
    let (previous, next) = (action(&tree, "Previous"), action(&tree, "Next"));
    telar::set_direction(Direction::Ltr);

    assert!(
        arriving.rect.x < rest.rect.x,
        "from the end: {arriving:?} against {rest:?}"
    );
    assert!(
        previous.x > next.x,
        "Previous at the start of the line: {previous:?}, {next:?}"
    );
}

/// Under reduced motion the new step is drawn whole and in place the moment it is in view.
#[test]
fn with_reduced_motion_a_step_is_in_place_at_once() {
    telar::set_reduced_motion_override(Some(true));
    let at = signal(0usize);
    let tree = mounted(Direction::Ltr, at);
    at.set(1);
    let arrived = content(&tree, "Two");
    settle_motion();
    let rest = content(&tree, "Two");
    telar::set_reduced_motion_override(None);

    assert_eq!(arrived, rest);
}
