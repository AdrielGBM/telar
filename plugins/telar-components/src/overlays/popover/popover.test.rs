use telar::{
    AvailableSpace, ComponentList, LayoutStyle, RwSignal, compute_layout, new_container,
    relayout_if_dirty, signal,
};

use crate::test_support::text_body;
use crate::{PopoverProps, popover};

fn mounted(open: RwSignal<bool>) -> ComponentList {
    crate::test_support::fresh_layout_runtime();
    let item = popover(
        PopoverProps::props()
            .control(open)
            .label("Filters")
            .trigger(text_body("Filters"))
            .children(text_body("Body"))
            .build(),
    )
    .unwrap();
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
}

#[test]
fn an_open_popover_is_what_escape_closes() {
    let open = signal(false);
    let _tree = mounted(open);
    let before = telar::dismiss_depth();
    open.set(true);
    relayout_if_dirty();
    assert_eq!(telar::dismiss_depth(), before + 1);
    assert!(telar::dismiss_top());
    relayout_if_dirty();
    assert!(!open.get());
}
