use telar::relayout_if_dirty;
use telar::testing::Scoped;
use telar::{
    AvailableSpace, ComponentList, DrawCommand, LayoutItem, LayoutStyle, compute_layout,
    new_container, signal,
};
use telar_components::{DialogProps, dialog};
use telar_components::{SelectProps, select};

fn reset() {
    telar::testing::install_test_face();
    telar::reset_layout_runtime();
}

fn drawn_text(tree: &ComponentList) -> Vec<String> {
    tree.commands()
        .iter()
        .filter_map(|c| match c {
            DrawCommand::Text { text, .. } => Some(text.to_string()),
            _ => None,
        })
        .collect()
}

fn lay_out(build: impl FnOnce() -> Box<dyn LayoutItem>) -> Scoped<ComponentList> {
    telar::testing::scoped(|| {
        let item = build();
        let root = new_container(
            LayoutStyle::new().flex_column().width(400.0).height(400.0),
            &[item.layout_node()],
        )
        .unwrap();
        compute_layout(
            root,
            AvailableSpace::Definite(400.0),
            AvailableSpace::Definite(400.0),
        )
        .unwrap();
        ComponentList::new(item)
    })
}

pub fn select_placeholder() -> Vec<String> {
    reset();
    drawn_text(&lay_out(|| {
        select(
            SelectProps::props()
                .label("Size")
                .label_hidden(true)
                .value(signal(None::<u8>))
                .build(),
        )
        .unwrap()
    }))
}

/// What an open dialog says: the text it draws and the names a reader is told, which is where its Close, drawn as a mark, says its label.
pub fn open_dialog(props: DialogProps) -> Vec<String> {
    reset();
    let tree = lay_out(|| dialog(props).unwrap());
    relayout_if_dirty();
    let named = telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .map(|node| node.name);
    drawn_text(&tree).into_iter().chain(named).collect()
}
