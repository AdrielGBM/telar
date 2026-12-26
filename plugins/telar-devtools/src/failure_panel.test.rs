use telar::backend::{BuildError, BuildNote, NoteKind};
use telar::testing::{drawn_text, install_test_face, mount};
use telar::{Container, LayoutStyle, Rect, Role, relayout_if_dirty};

use crate::{FailurePanelProps, failure_panel};

fn note(line: usize) -> BuildNote {
    BuildNote {
        kind: NoteKind::Note,
        message: format!("line {line}"),
    }
}

#[test]
fn the_bar_of_a_long_failure_stands_beside_its_text_and_inside_its_panel() {
    install_test_face();
    let tree = mount(
        || {
            let panel = failure_panel(
                FailurePanelProps::props()
                    .title("Build failed")
                    .errors(vec![BuildError {
                        message: "mismatched types".into(),
                        at: None,
                        excerpt: None,
                        notes: (0..60).map(note).collect(),
                    }])
                    .build(),
            )
            .expect("the panel builds");
            Container::new(
                LayoutStyle::new().flex_column().width(600.0).height(200.0),
                vec![panel],
            )
            .expect("the window builds")
        },
        600,
        200,
    );
    relayout_if_dirty();
    let nodes = telar::inspect::snapshot(&tree.commands());
    let end = |rect: Rect| rect.x + rect.width;
    let end_of = |role: Role| {
        let node = nodes.iter().find(|node| node.role == role);
        end(node.expect("the panel is drawn").rect)
    };
    let scroll = end_of(Role::ScrollArea);
    let line = drawn_text(&tree, "line 0").expect("the first note is drawn");
    let line = end(line.rect);
    let bar = telar::use_theme_tokens().scrollbar_width();
    assert!(scroll - line >= bar, "{scroll} past {line}, a bar of {bar}");
    assert!(scroll <= end_of(Role::Dialog));
}
