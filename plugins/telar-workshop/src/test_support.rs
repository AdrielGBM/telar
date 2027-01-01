use telar::backend::{for_each_with_matrix, transform_clip_rect};
use telar::preview::{PreviewContext, PreviewEntry};
use telar::{
    AccessNode, App, ComponentList, DrawCommand, LayoutError, LayoutItem, Reactive, Rect, Role,
    relayout_if_dirty,
};
use telar_components::{ButtonProps, TagProps, button, tag};
use telar_devtools::workbench_scope;

use crate::shell::{ShellProps, shell};
use crate::state::WorkshopState;
use crate::top_bar::Frame;

const SETTLE_ROUNDS: usize = 4;

pub struct Shell {
    pub state: WorkshopState,
}

impl App for Shell {
    fn root(&self) -> Box<dyn LayoutItem> {
        chrome(&self.state)
    }
}

/// The workshop over `state`, in a window framed as an application's is here.
pub fn chrome(state: &WorkshopState) -> Box<dyn LayoutItem> {
    let props = ShellProps::props()
        .state(state.clone())
        .frame(Frame::CURRENT)
        .build();
    Box::new(workbench_scope(|| shell(props)).expect("the chrome builds"))
}

/// A string as the window shows it: where it lands, and the clip it is drawn under.
pub struct Drawn {
    pub text: String,
    pub rect: Rect,
    pub clip: Option<Rect>,
}

pub fn drawn(tree: &ComponentList) -> Vec<Drawn> {
    let mut clips = Vec::new();
    let mut found = Vec::new();
    for_each_with_matrix(&tree.commands(), |command, matrix| match command {
        DrawCommand::PushClip { rect, .. } => clips.push(transform_clip_rect(matrix, *rect)),
        DrawCommand::PopClip => {
            clips.pop();
        }
        DrawCommand::Text { text, rect, .. } => found.push(Drawn {
            text: text.to_string(),
            rect: transform_clip_rect(matrix, *rect),
            clip: clips.last().copied(),
        }),
        _ => {}
    });
    found
}

pub fn settle(tree: &ComponentList) {
    telar::testing::settle_motion();
    for _ in 0..SETTLE_ROUNDS {
        relayout_if_dirty();
        let _ = tree.commands();
    }
}

/// Has the workshop opened next on this thread find `layout` in its store, each key with its value as JSON.
pub fn keep_layout(layout: &[(&str, &str)]) {
    let store = telar::preference_store();
    for (key, json) in layout {
        store.set(key, Some(json));
    }
}

/// The control of `role` that `matches`, among the nodes that take part in the interaction.
pub fn control_matching(
    nodes: &[AccessNode],
    role: Role,
    label: &str,
    matches: impl Fn(&AccessNode) -> bool,
) -> AccessNode {
    nodes
        .iter()
        .find(|node| node.id.is_some() && node.role == role && matches(node))
        .cloned()
        .unwrap_or_else(|| {
            let controls: Vec<_> = nodes
                .iter()
                .filter(|node| node.id.is_some())
                .map(|node| (node.role.clone(), node.name.as_str()))
                .collect();
            panic!("no {role:?} named {label:?} among {controls:?}")
        })
}

pub fn control(nodes: &[AccessNode], role: Role, name: &str) -> AccessNode {
    control_matching(nodes, role, name, |node| node.name == name)
}

/// The row of the preview settings menu that opens the submenu of the setting `name`, announced by its name and then the value it holds.
pub fn setting_row(nodes: &[AccessNode], name: &str) -> AccessNode {
    control_matching(nodes, Role::MenuItem, name, |node| {
        node.name == name || node.name.starts_with(&format!("{name} "))
    })
}

fn sample_button(ctx: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let label = ctx.arg("label", "Save".to_string());
    button(
        ButtonProps::props()
            .label(Reactive::of(move || label.clone()))
            .build(),
    )
}

fn sample_badge(ctx: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let count = ctx.arg("count", 3_i64);
    tag(TagProps::props()
        .label(Reactive::of(move || count.to_string()))
        .build())
}

/// A small library of previews written as an application writes them, over two groups, for what has to hold whatever the previews are.
pub fn sample_previews() -> Vec<PreviewEntry> {
    vec![
        PreviewEntry::new(
            "sample--button--primary",
            "button",
            "Primary",
            sample_button,
        )
        .title("Inputs/Button"),
        PreviewEntry::new("sample--button--ghost", "button", "Ghost", sample_button)
            .title("Inputs/Button"),
        PreviewEntry::new("sample--badge--count", "badge", "Count", sample_badge)
            .title("Display/Badge"),
    ]
}

/// The gap the workbench theme leaves between the window's areas and around them: its small spacing step.
pub const AREA_GAP: f32 = telar_devtools::WORKBENCH_GRID / 2.0;
