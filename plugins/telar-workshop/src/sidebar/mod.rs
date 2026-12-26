//! The sidebar: a search field over the previews, grouped by their title path, with a context menu on a secondary press or a long press.

mod context;
mod listing;
mod model;

telar::rsx_modules!();

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use telar::focus::{self, Role};
use telar::preview::PreviewEntry;
use telar::{
    Accessible, AlignItems, BorderRadius, Children, Container, Key, LayoutError, LayoutItem,
    LayoutStyle, Memo, NamedKey, NodeId, Reactive, RectStyle, Region, RwSignal, StyledContainer,
    Text, box_item, children, effect, memo, signal, use_theme_tokens,
};
use telar_components::{
    ContextMenuProps, Mark, MarkProps, TextInputProps, TreeNode, context_menu, mark, text_input,
};
use telar_devtools::{WORKBENCH_GRID, WORKBENCH_RADIUS, workbench_muted};

use crate::snapshot::SnapshotReview;
use crate::state::WorkshopState;
use crate::strings::{self, CLEAR_SEARCH, NO_MATCHES, NO_PREVIEWS, SEARCH, SNAPSHOT_DRIFT};
use listing::Listing;
use preview_rows::{PreviewRowsProps, preview_rows};

pub(crate) use model::{group_ids, groups_holding, listed};

/// What the sidebar holds: the search field, which stays put, and the previews it narrows.
pub(crate) struct Contents {
    pub(crate) search: Children,
    pub(crate) previews: Children,
}

pub(crate) fn contents(state: &WorkshopState) -> Contents {
    let panel = Rc::new(Panel::new(state));
    panel.reveal_matches();
    let searched = panel.clone();
    Contents {
        search: Children::one(move || search_field(&searched)),
        previews: Children::one(move || previews(&panel)),
    }
}

fn previews(panel: &Rc<Panel>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let (items, asked) = (panel.items, panel.asked);
    let listed = panel.clone();
    let body = context_menu(
        ContextMenuProps::props()
            .on_close(move || asked.set(None))
            .target(Children::one(move || {
                listed.listing.answers_keyboard();
                let listed = listed.clone();
                let body = Region::new(
                    LayoutStyle::column().grow(1.0),
                    move || items.with(Vec::is_empty),
                    move |is_empty| match is_empty {
                        true => empty(&listed),
                        false => rows(&listed),
                    },
                )?;
                Ok(box_item(body))
            }))
            .children(context::rows(&panel.state, asked))
            .build(),
    )?;
    telar::place_item(body.layout_node(), |style| style.grow(1.0))?;
    Ok(body)
}

/// The detail a preview's row carries: "Drifted" while the last test run failed one of its snapshots, which a reader hears as the row's description, and nothing otherwise.
fn drift(review: &SnapshotReview, entry: &PreviewEntry) -> Option<String> {
    (review.drifted(entry.id) > 0).then(|| strings::text(SNAPSHOT_DRIFT))
}

struct Panel {
    state: WorkshopState,
    items: Memo<Vec<TreeNode<Arc<str>>>>,
    listing: Listing,
    rows: Cell<Option<NodeId>>,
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
        let asked = signal(None);
        Self {
            state: state.clone(),
            items,
            listing: Listing::new(state, asked),
            rows: Cell::new(None),
            asked,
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

    fn focus_rows(&self) {
        if let Some(rows) = self.rows.get() {
            focus::focus_first_in(rows);
        }
    }

    /// Selects the first preview the search finds and takes the keyboard to its row; from the drawer, it shuts the drawer instead, so the canvas showing it is in view.
    fn pick_first_match(&self) {
        let first = self
            .items
            .with(|items| first_leaf(items).map(|leaf| leaf.id.clone()));
        if let Some(id) = first {
            let in_drawer = self.state.sidebar().in_drawer();
            self.state.pick(&id);
            if !in_drawer {
                self.listing.focus(&id);
            }
        }
    }
}

fn first_leaf(nodes: &[TreeNode<Arc<str>>]) -> Option<&TreeNode<Arc<str>>> {
    nodes.iter().find_map(|node| match node.is_branch() {
        true => first_leaf(node.child_nodes()),
        false => Some(node),
    })
}

fn search_field(panel: &Rc<Panel>) -> Result<Box<dyn LayoutItem>, LayoutError> {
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
                mark(MarkProps::props().name(Mark::Search).build())
            }))
            .on_clear(|| {})
            .track_focus_id(focus)
            .on_submit(move || submit.pick_first_match())
            .on_key(
                move |key: Key, modifiers: telar::ModifiersState| match key {
                    Key::Named(NamedKey::ArrowDown) if modifiers.is_plain() => {
                        keys.focus_rows();
                        true
                    }
                    Key::Named(NamedKey::Escape) if search.with(String::is_empty) => {
                        keys.focus_rows();
                        true
                    }
                    _ => false,
                },
            )
            .build(),
    )?;
    telar::place_item(field.layout_node(), |style| {
        style.width(telar::SizeDimension::Percent(1.0))
    })?;
    if let Some(id) = focus.peek() {
        panel.state.set_search_field(id);
    }
    Ok(field)
}

fn empty(panel: &Rc<Panel>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    panel.rows.set(None);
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
                .pad_x(WORKBENCH_GRID)
                .pad_y(WORKBENCH_GRID / 2.0),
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
            .align(AlignItems::START)
            .pad_x(WORKBENCH_GRID * 2.0)
            .gap(WORKBENCH_GRID),
        children,
    )?;
    Ok(box_item(column))
}

fn rows(panel: &Rc<Panel>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let items = panel.items;
    let rows = preview_rows(
        PreviewRowsProps::props()
            .listing(panel.listing.clone())
            .nodes(Reactive::of(move || items.get()))
            .build(),
    )?;
    panel.rows.set(Some(rows.layout_node()));
    Ok(rows)
}

#[cfg(test)]
#[path = "sidebar.test.rs"]
mod tests;
