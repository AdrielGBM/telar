//! The sidebar: a search field over the previews, grouped by their title path in a tree, with a context menu on a secondary press or a long press.

mod context;
mod model;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use telar::focus::{self, Role};
use telar::preview::PreviewEntry;
use telar::{
    Accessible, AlignItems, BorderRadius, Children, Clip, ClippedItem, Container, Key, LayoutError,
    LayoutItem, LayoutStyle, Memo, NamedKey, NodeId, Reactive, ReactiveList, RectStyle, RwSignal,
    StyledContainer, Template, Text, TextWrap, Tone, box_item, children, effect, memo, signal,
    use_theme_tokens,
};
use telar_components::{
    ContextMenuProps, GlyphProps, Mark, TagProps, TextInputProps, TreeNode, TreeViewProps,
    context_menu, glyph, tag, text_input, tree_view,
};
use telar_devtools::{WORKBENCH_GRID, WORKBENCH_RADIUS, workbench_muted};

use crate::snapshot::SnapshotReview;
use crate::state::WorkshopState;
use crate::strings::{
    self, CLEAR_SEARCH, NO_MATCHES, NO_PREVIEWS, PREVIEWS, SEARCH, SNAPSHOT_DRIFT,
};

pub(crate) use model::{group_ids, groups_holding, listed};

/// What fills the sidebar pane the shell sizes.
pub(crate) fn sidebar(state: &WorkshopState) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let panel = Rc::new(Panel::new(state));
    panel.reveal_matches();
    panel.close_drawer_on_pick();
    let items = panel.items;
    let body_panel = panel.clone();
    let asked = panel.asked;
    let body = context_menu(
        ContextMenuProps::props()
            .on_close(move || asked.set(None))
            .target(Children::one(move || {
                let body_panel = body_panel.clone();
                let body = ReactiveList::with_style(
                    LayoutStyle::column().flex_grow(1.0).min_height(0.0),
                    move || vec![items.with(Vec::is_empty)],
                    |is_empty: &bool| *is_empty,
                    move |is_empty| match is_empty {
                        true => empty(&body_panel),
                        false => tree(&body_panel),
                    },
                )?;
                Ok(box_item(body))
            }))
            .children(context::rows(state, asked))
            .build(),
    )?;
    telar::place_item(body.layout_node(), |style| {
        style.flex_grow(1.0).min_height(0.0)
    })?;
    let sidebar = Container::new(
        LayoutStyle::column().flex_grow(1.0).min_height(0.0),
        vec![search_field_item(&panel)?, body],
    )?;
    Ok(box_item(sidebar))
}

/// The detail a preview's row carries: "Drifted" while the last test run failed one of its snapshots, which a reader hears as the row's description, and nothing otherwise.
fn drift(review: &SnapshotReview, entry: &PreviewEntry) -> Option<String> {
    (review.drifted(entry.id) > 0).then(|| strings::text(SNAPSHOT_DRIFT))
}

struct Panel {
    state: WorkshopState,
    items: Memo<Vec<TreeNode<Arc<str>>>>,
    tree: Cell<Option<NodeId>>,
    /// The row a context menu was asked about, `None` for the space under the rows.
    asked: RwSignal<Option<TreeNode<Arc<str>>>>,
}

impl Panel {
    fn new(state: &WorkshopState) -> Self {
        let search = state.search();
        let source = state.clone();
        let review = state.snapshots().clone();
        let items = memo(move || {
            search.with(|query| model::tree(source.entries(), query, |entry| drift(&review, entry)))
        });
        Self {
            state: state.clone(),
            items,
            tree: Cell::new(None),
            asked: signal(None),
        }
    }

    /// Opens every group holding a match of the search, so what the search found is on screen.
    fn reveal_matches(&self) {
        let (search, expanded, items) = (self.state.search(), self.state.expanded(), self.items);
        effect(move || {
            if search.with(|query| query.trim().is_empty()) {
                return;
            }
            let groups = items.with(|items| TreeNode::branch_ids(items));
            if !expanded.peek_with(|open| groups.iter().all(|id| open.contains(id))) {
                expanded.update(|open| open.extend(groups));
            }
        });
    }

    fn focus_tree(&self) {
        if let Some(tree) = self.tree.get() {
            focus::focus_first_in(tree);
        }
    }

    /// Selects the first preview the search finds and takes the keyboard to it in the tree; from the drawer, it shuts the drawer instead, so the canvas showing it is in view.
    fn select_first_match(&self) {
        let first = self
            .items
            .with(|items| first_leaf(items).map(|leaf| leaf.id.clone()));
        if let Some(id) = first {
            let drawer = self.state.sidebar_drawer();
            let in_drawer = drawer.peek();
            self.state.select(&id);
            if in_drawer {
                drawer.set_if_changed(false);
            } else {
                self.focus_tree();
            }
        }
    }

    /// Shuts the sidebar's drawer each time another preview is selected, so the canvas showing it is in view.
    fn close_drawer_on_pick(&self) {
        let (selection, drawer) = (self.state.selection(), self.state.sidebar_drawer());
        let shown = Cell::new(selection.peek());
        effect(move || {
            let now = selection.get();
            if shown.replace(now.clone()) != now {
                drawer.set_if_changed(false);
            }
        });
    }
}

fn first_leaf(nodes: &[TreeNode<Arc<str>>]) -> Option<&TreeNode<Arc<str>>> {
    nodes.iter().find_map(|node| match node.is_branch() {
        true => first_leaf(node.child_nodes()),
        false => Some(node),
    })
}

fn search_field_item(panel: &Rc<Panel>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let keys = panel.clone();
    let submit = panel.clone();
    let search = panel.state.search();
    let focus = signal(None);
    let field = text_input(
        TextInputProps::props()
            .value(search)
            .label(Reactive::of(|| strings::text(SEARCH)))
            .label_hidden(true)
            .placeholder(Reactive::of(|| strings::text(SEARCH)))
            .leading(Children::one(|| {
                glyph(GlyphProps::props().shape(Mark::Search).build())
            }))
            .on_clear(|| {})
            .track_focus_id(focus)
            .on_submit(move || submit.select_first_match())
            .on_key(Rc::new(
                move |key: &Key, modifiers: telar::ModifiersState| match key {
                    Key::Named(NamedKey::ArrowDown) if modifiers.is_plain() => {
                        keys.focus_tree();
                        true
                    }
                    Key::Named(NamedKey::Escape) if search.with(String::is_empty) => {
                        keys.focus_tree();
                        true
                    }
                    _ => false,
                },
            ))
            .build(),
    )?;
    telar::place_item(field.layout_node(), |style| {
        style.width(telar::SizeDimension::Percent(1.0))
    })?;
    if let Some(id) = focus.peek() {
        panel.state.set_search_field(id);
    }
    let margin = Container::new(
        LayoutStyle::column()
            .flex_shrink(0.0)
            .padding_all(WORKBENCH_GRID),
        children![field],
    )?;
    Ok(box_item(margin))
}

fn empty(panel: &Rc<Panel>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    panel.tree.set(None);
    let message_key = if panel.state.entries().is_empty() {
        NO_PREVIEWS
    } else {
        NO_MATCHES
    };
    let message = Text::declaring(
        move || strings::text(message_key),
        LayoutStyle::new(),
        workbench_muted,
    )?;
    let mut children = children![message];
    if !panel.state.entries().is_empty() {
        let search = panel.state.search();
        let label = Text::declaring(
            || strings::text(CLEAR_SEARCH),
            LayoutStyle::new(),
            |text| text.with_color(use_theme_tokens().primary()),
        )?;
        let clear = StyledContainer::new(
            LayoutStyle::row()
                .padding_horizontal(WORKBENCH_GRID)
                .padding_vertical(WORKBENCH_GRID / 2.0),
            |_| RectStyle::default().with_radius(BorderRadius::all(WORKBENCH_RADIUS)),
            children![label],
        )?
        .stop(Role::Button)
        .a11y_label(|| strings::text(CLEAR_SEARCH))
        .on_press(move |_| search.set(String::new()));
        children.push(box_item(clear));
    }
    let column = Container::new(
        LayoutStyle::column()
            .align_items(AlignItems::START)
            .padding_horizontal(WORKBENCH_GRID * 2.0)
            .gap(WORKBENCH_GRID),
        children,
    )?;
    Ok(box_item(column))
}

/// A row of the tree: its label, then a group's count of previews, quiet, or a drifted preview's detail as a tag in the danger tone.
fn row(node: TreeNode<Arc<str>>) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> {
    let label = node.label.clone();
    let text = Text::declaring(
        move || label.to_string(),
        LayoutStyle::new()
            .flex_grow(1.0)
            .flex_shrink(1.0)
            .min_width(0.0),
        |text| text.with_text_wrap(TextWrap::NoWrap),
    )?;
    let mut drawn = vec![box_item(ClippedItem::new(box_item(text), Clip::both()))];
    match (node.is_branch(), node.detail) {
        (true, Some(count)) => drawn.push(box_item(Text::declaring(
            move || count.to_string(),
            LayoutStyle::new().flex_shrink(0.0),
            workbench_muted,
        )?)),
        (false, Some(drifted)) => drawn.push(tag(TagProps::props()
            .label(drifted.to_string())
            .tone(Tone::Danger)
            .build())?),
        (_, None) => {}
    }
    Ok(drawn)
}

fn tree(panel: &Rc<Panel>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let state = &panel.state;
    let asked = panel.asked;
    let drawer = state.sidebar_drawer();
    let tree = tree_view(
        TreeViewProps::props()
            .items(panel.items)
            .selection(state.selection())
            .expanded(state.expanded())
            .on_activate(move |_| {
                drawer.set_if_changed(false);
            })
            .on_context(move |node| asked.set(Some(node)))
            .select_branches(false)
            .row(Template::new(row))
            .label(Reactive::of(|| strings::text(PREVIEWS)))
            .build(),
    )?;
    panel.tree.set(Some(tree.layout_node()));
    Ok(tree)
}

#[cfg(test)]
#[path = "sidebar.test.rs"]
mod tests;
