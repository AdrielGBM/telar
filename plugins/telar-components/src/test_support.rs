//! Setup every catalog test starts from.

/// The surface every catalog test starts on, the size the catalogue's previews are drawn at: wide, so a popover opens beside its trigger until a test narrows it.
pub(crate) const SURFACE: telar::Size = telar::Size::new(800.0, 600.0);

/// A layout runtime with nothing in it, on a [`SURFACE`]-sized surface the system keeps none of, a measurer for the text these widgets contain set in the test face alone, and shortcuts shown as a PC shows them.
///
/// The measurer is the half that is easy to forget: laying a control out asks how wide its label is, and outside a runner nobody has installed anything to answer. The face, the surface, its safe area and the keyboard are pinned so a label wraps, a popover opens and a shortcut reads the same whichever machine runs the tests and whatever test ran before on its thread.
pub(crate) fn fresh_layout_runtime() {
    telar::testing::install_test_face();
    // Sized before the runtime is replaced, so whatever a test left following the surface answers the resize against the tree it was built on.
    telar::backend::set_surface_size(SURFACE);
    telar::backend::set_safe_area_insets(telar::Insets::default());
    telar::reset_layout_runtime();
    telar::backend::set_surface_conventions(telar::SurfaceConventions {
        keyboard: telar::KeyboardConvention::Pc,
        ..telar::surface_conventions()
    });
}

/// What a phone keeps of its window on its own edges, the status bar, a notch at the side and the home indicator: something on every edge, the left and the right unlike, so a start and an end read the wrong way round show.
pub(crate) const KEPT: telar::Insets = telar::Insets::new(40.0, 24.0, 34.0, 16.0);

/// What of a `width`×`height` window the system leaves the app while it keeps `kept`.
pub(crate) fn safe_area(width: f32, height: f32, kept: telar::Insets) -> telar::Rect {
    telar::Rect::new(
        kept.left,
        kept.top,
        width - kept.left - kept.right,
        height - kept.top - kept.bottom,
    )
}

/// Whether `drawn` lies wholly inside `area`, give or take the rounding of layout.
pub(crate) fn inside(drawn: telar::Rect, area: telar::Rect) -> bool {
    const ROUNDING: f32 = 0.5;
    drawn.x >= area.x - ROUNDING
        && drawn.y >= area.y - ROUNDING
        && drawn.x + drawn.width <= area.x + area.width + ROUNDING
        && drawn.y + drawn.height <= area.y + area.height + ROUNDING
}

/// Where each control in `role` is drawn now, in the order a reader meets them: after every transform and scroll between it and the surface.
pub(crate) fn drawn(role: telar::focus::Role) -> Vec<telar::Rect> {
    telar::focus::exposed()
        .into_iter()
        .filter(|exposed| exposed.role == role)
        .filter_map(|exposed| telar::visible_rect(exposed.node))
        .collect()
}

/// A tree a test built, held as it was built: bare, or [scoped](telar::testing::scoped) so dropping it stops what its build started.
pub(crate) trait Mounted {
    fn tree(&self) -> &telar::ComponentList;
}

impl Mounted for telar::ComponentList {
    fn tree(&self) -> &telar::ComponentList {
        self
    }
}

impl Mounted for telar::testing::Scoped<telar::ComponentList> {
    fn tree(&self) -> &telar::ComponentList {
        self
    }
}

/// The keys each element of `role` declares it keeps, in the order it is drawn; `build` makes the tree with element capture already on.
pub(crate) fn declared_keys<Tree: Mounted>(
    role: telar::focus::Role,
    build: impl FnOnce() -> Tree,
) -> Vec<telar::ConsumedKeys> {
    let document = telar::testing::on_a_document();
    let tree = build();
    let keys = tree
        .tree()
        .commands()
        .iter()
        .filter_map(|command| match command {
            telar::DrawCommand::PushElement { element } if element.semantics.role == role => {
                element
                    .semantics
                    .focusable
                    .as_ref()
                    .map(|focusable| focusable.consumes)
            }
            _ => None,
        })
        .collect();
    drop(document);
    keys
}

/// A theme whose control and item corners are `role`, supplying `tokens` as a component's own when there are any: what every `XTokens` test is written against.
#[derive(Clone)]
pub(crate) struct TokensTheme<K> {
    pub(crate) role: f32,
    pub(crate) tokens: Option<K>,
}

impl<K: Clone + Default + 'static> telar::ThemeTokens for TokensTheme<K> {
    fn radius_control(&self) -> f32 {
        self.role
    }
    fn radius_item(&self) -> f32 {
        self.role
    }
    fn register_extensions(&self, extensions: &mut telar::ThemeExtensions) {
        if let Some(tokens) = &self.tokens {
            extensions.insert(tokens.clone());
        }
    }
}

/// Holds a component's `XTokens::radius` to the rule every token follows: left `None` it is the corner `role_corner` works out from the theme's role, read when the component paints, and a radius the theme names wins until the theme stops naming it.
pub(crate) fn assert_corner_follows_the_role_until_the_tokens_name_one<
    K: Clone + Default + 'static,
    Tree: Mounted,
>(
    mount: impl FnOnce() -> Tree,
    corner: impl Fn(&telar::ComponentList) -> telar::BorderRadius,
    role_corner: impl Fn(&telar::ComponentList, f32) -> telar::BorderRadius,
    with_radius: impl Fn(f32) -> K,
) {
    telar::set_theme(TokensTheme::<K> {
        role: 7.0,
        tokens: None,
    });
    let mounted = mount();
    let tree = mounted.tree();
    assert_eq!(
        corner(tree),
        role_corner(tree, 7.0),
        "an unset radius follows the role"
    );

    telar::set_theme(TokensTheme {
        role: 7.0,
        tokens: Some(with_radius(2.0)),
    });
    assert_eq!(
        corner(tree),
        telar::BorderRadius::all(2.0),
        "the theme's own radius wins, and the paint follows the switch"
    );

    telar::set_theme(TokensTheme {
        role: 12.0,
        tokens: Some(K::default()),
    });
    assert_eq!(
        corner(tree),
        role_corner(tree, 12.0),
        "tokens left unset keep following the role"
    );
}

/// How opaque the theme's scrim is drawn, through every layer around it: 0 where `tree` draws none.
pub(crate) fn scrim_opacity(tree: &telar::ComponentList) -> f32 {
    telar::relayout_if_dirty();
    let scrim = Some(crate::shared::overlay().into());
    let mut layers: Vec<f32> = Vec::new();
    for command in tree.commands().iter() {
        match command {
            telar::DrawCommand::PushLayer { opacity, .. } => layers.push(*opacity),
            telar::DrawCommand::PopLayer => {
                layers.pop();
            }
            telar::DrawCommand::Rect { style, .. } if style.fill == scrim => {
                return layers.iter().product();
            }
            _ => {}
        }
    }
    0.0
}

/// The paint of the first box `tree` draws: the principal surface of a component whose own box is it.
pub(crate) fn first_painted(tree: &telar::ComponentList) -> telar::RectStyle {
    tree.commands()
        .iter()
        .find_map(|command| match command {
            telar::DrawCommand::Rect { style, .. } => Some(**style),
            _ => None,
        })
        .expect("the component paints a box")
}

/// The paint of the last box `tree` draws exactly at `at`: a principal surface found where it is laid out, such as a control's own [`drawn`] rect.
pub(crate) fn painted_at(tree: &telar::ComponentList, at: telar::Rect) -> telar::RectStyle {
    drawn_at(tree, at).expect("a box is drawn there")
}

/// [`painted_at`], or `None` where no box is drawn at `at`, as none is for a surface that paints nothing.
pub(crate) fn drawn_at(tree: &telar::ComponentList, at: telar::Rect) -> Option<telar::RectStyle> {
    let same = |rect: telar::Rect| {
        [
            rect.x - at.x,
            rect.y - at.y,
            rect.width - at.width,
            rect.height - at.height,
        ]
        .iter()
        .all(|d| d.abs() < 0.5)
    };
    let mut painted = None;
    telar::backend::for_each_with_matrix(&tree.commands(), |command, matrix| {
        if let telar::DrawCommand::Rect { rect, style, .. } = command
            && same(telar::backend::transform_clip_rect(matrix, *rect))
        {
            painted = Some(**style);
        }
    });
    painted
}

/// Whether the keyboard's ring is drawn round `at`, where a node a reader is told of stands: a box enclosing it whose edge is the ring's band.
pub(crate) fn ringed_around(tree: &telar::ComponentList, at: telar::Rect) -> bool {
    let band = crate::shared::focus_ring().band;
    let encloses = |rect: telar::Rect| {
        rect.x <= at.x + 0.5
            && rect.y <= at.y + 0.5
            && rect.x + rect.width >= at.x + at.width - 0.5
            && rect.y + rect.height >= at.y + at.height - 0.5
    };
    let mut ringed = false;
    telar::backend::for_each_with_matrix(&tree.commands(), |command, matrix| {
        if let telar::DrawCommand::Rect { rect, style, .. } = command
            && style
                .border
                .is_some_and(|border| border.paint.solid_color() == band)
            && encloses(telar::backend::transform_clip_rect(matrix, *rect))
        {
            ringed = true;
        }
    });
    ringed
}

/// The names of the rows in `role` the keyboard's ring is drawn round, in the order a reader meets them.
pub(crate) fn ringed_rows(tree: &telar::ComponentList, role: telar::focus::Role) -> Vec<String> {
    telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .filter(|node| node.role == role && ringed_around(tree, node.rect))
        .map(|node| node.name)
        .collect()
}

/// Asserts what a list walked from a control beside it shows and says while its cursor rests on the row in `row_role` called `active`: the control, in `role`, keeps the keyboard and its ring and tells a reader that row is its active one, and the row wears the cursor's highlight and no ring.
pub(crate) fn assert_walked_from_beside(
    tree: &telar::ComponentList,
    role: telar::focus::Role,
    row_role: telar::focus::Role,
    active: &str,
) {
    let nodes = telar::inspect::snapshot(&tree.commands());
    let control = nodes
        .iter()
        .find(|node| node.focused)
        .expect("a control holds the keyboard");
    assert_eq!(control.role, role, "the keyboard stays beside the rows");
    let row = nodes
        .iter()
        .find(|node| node.role == row_role && node.name == active)
        .unwrap_or_else(|| panic!("the row {active} is shown"));
    assert_eq!(
        control.active_descendant, row.id,
        "a reader is told {active} is the active one"
    );
    assert!(
        ringed_around(tree, control.rect),
        "the control holding the keyboard wears the ring"
    );
    assert_eq!(
        ringed_rows(tree, row_role),
        Vec::<String>::new(),
        "no row wears the ring"
    );
    assert_eq!(
        drawn_at(tree, row.rect).and_then(|style| style.fill),
        Some(telar::Paint::Solid(crate::shared::hover_wash())),
        "{active} wears the cursor's highlight"
    );
}

/// The corner role a floating panel is rounded by.
#[derive(Clone, Copy, Debug)]
pub(crate) enum PanelRole {
    Surface,
    Dialog,
}

/// A theme that rounds `role` by `radius` and the other panel role by a value nothing should land on, supplying `tokens` as a component's own when there are any.
#[derive(Clone)]
pub(crate) struct PanelTheme<K> {
    pub(crate) role: PanelRole,
    pub(crate) radius: f32,
    pub(crate) tokens: Option<K>,
}

impl<K> PanelTheme<K> {
    const ELSEWHERE: f32 = 31.0;

    fn corner(&self, role: PanelRole) -> f32 {
        match (self.role, role) {
            (PanelRole::Surface, PanelRole::Surface) | (PanelRole::Dialog, PanelRole::Dialog) => {
                self.radius
            }
            _ => Self::ELSEWHERE,
        }
    }
}

impl<K: Clone + Default + 'static> telar::ThemeTokens for PanelTheme<K> {
    fn radius_surface(&self) -> f32 {
        self.corner(PanelRole::Surface)
    }
    fn radius_dialog(&self) -> f32 {
        self.corner(PanelRole::Dialog)
    }
    fn register_extensions(&self, extensions: &mut telar::ThemeExtensions) {
        if let Some(tokens) = &self.tokens {
            extensions.insert(tokens.clone());
        }
    }
}

/// [`assert_corner_follows_the_role_until_the_tokens_name_one`] for a panel rounded by `role`: left `None` the radius is the role's, read when the panel paints, a radius the theme names wins, and `shape` says which corners a radius reaches.
pub(crate) fn assert_panel_corner_follows_its_role<K: Clone + Default + 'static>(
    role: PanelRole,
    mount: impl FnOnce() -> telar::testing::Scoped<telar::ComponentList>,
    corner: impl Fn(&telar::ComponentList) -> telar::BorderRadius,
    shape: impl Fn(f32) -> telar::BorderRadius,
    with_radius: impl Fn(f32) -> K,
) {
    telar::set_theme(PanelTheme::<K> {
        role,
        radius: 7.0,
        tokens: None,
    });
    let tree = mount();
    assert_eq!(
        corner(&tree),
        shape(7.0),
        "an unset radius follows the {role:?} role"
    );

    telar::set_theme(PanelTheme {
        role,
        radius: 7.0,
        tokens: Some(with_radius(2.0)),
    });
    assert_eq!(
        corner(&tree),
        shape(2.0),
        "the theme's own radius wins, and the paint follows the switch"
    );

    telar::set_theme(PanelTheme {
        role,
        radius: 12.0,
        tokens: Some(K::default()),
    });
    assert_eq!(
        corner(&tree),
        shape(12.0),
        "tokens left unset keep following the role"
    );
}

/// How far the run of `label` the tree draws stands from either edge of `control`: measured to the glyphs' advance, not to the box the run is set in, which is where a box wider than its text shows.
pub(crate) fn run_insets(
    tree: &telar::ComponentList,
    label: &str,
    control: telar::Rect,
) -> (f32, f32) {
    let mut run = None;
    telar::backend::for_each_with_matrix(&tree.commands(), |command, matrix| {
        if let telar::DrawCommand::Text {
            text, rect, style, ..
        } = command
            && text.as_ref() == label
            && run.is_none()
        {
            let (width, _) = telar::measure_text(text, None, rect.width, style);
            run = Some((matrix.e + rect.x, width));
        }
    });
    let (x, width) = run.expect("the label is drawn");
    (x - control.x, control.x + control.width - (x + width))
}

/// A body of one 20 px line reading `label`: what an accordion, a dialog or a drawer is opened on when only its own box is under test.
pub(crate) fn text_body(label: &'static str) -> telar::Children {
    telar::Children::one(move || {
        let body = telar::Text::declaring(
            move || label.to_string(),
            telar::LayoutStyle::new().height(20.0),
            |t| t,
        )?;
        Ok(telar::box_item(body))
    })
}

/// What an overlay told its caller, in order: `open` and `close` from its callbacks, and `body` each time what it holds was built.
#[derive(Clone, Default)]
pub(crate) struct Told(std::rc::Rc<std::cell::RefCell<Vec<&'static str>>>);

impl Told {
    pub(crate) fn on_open(&self) -> impl Fn() + 'static {
        self.noting("open")
    }

    pub(crate) fn on_close(&self) -> impl Fn() + 'static {
        self.noting("close")
    }

    fn noting(&self, what: &'static str) -> impl Fn() + 'static {
        let told = self.clone();
        move || told.0.borrow_mut().push(what)
    }

    /// A body of one 20 px line that notes it was built.
    pub(crate) fn body(&self) -> telar::Children {
        let told = self.clone();
        telar::Children::one(move || {
            told.0.borrow_mut().push("body");
            let body = telar::Text::declaring(
                || "Body".to_string(),
                telar::LayoutStyle::new().height(20.0),
                |t| t,
            )?;
            Ok(telar::box_item(body))
        })
    }

    pub(crate) fn so_far(&self) -> Vec<&'static str> {
        self.0.borrow().clone()
    }
}

/// A body of `lines` 20 px lines, `Line 0` onwards: enough of them to be taller than the window a dialog or a drawer is opened in.
pub(crate) fn tall_body(lines: usize) -> telar::Children {
    telar::Children::new(move || {
        (0..lines)
            .map(|line| {
                let text = telar::Text::declaring(
                    move || format!("Line {line}"),
                    telar::LayoutStyle::new().height(20.0),
                    |t| t,
                )?;
                Ok(telar::box_item(text) as Box<dyn telar::LayoutItem>)
            })
            .collect()
    })
}

/// Checks that the scroll holding a [`tall_body`] is wider than its lines by the bar's width at least, so the bar stands beside them.
pub(crate) fn assert_the_bar_stands_beside_the_lines(tree: &telar::ComponentList) {
    telar::relayout_if_dirty();
    let nodes = telar::inspect::snapshot(&tree.commands());
    let end = |found: Option<&telar::AccessNode>| {
        let rect = found.expect("a tall body in a scroll is drawn").rect;
        rect.x + rect.width
    };
    let scroll = end(nodes
        .iter()
        .find(|node| node.role == telar::Role::ScrollArea));
    let line = end(nodes.iter().find(|node| node.name == "Line 0"));
    let bar = telar::use_theme_tokens().scrollbar_width();
    assert!(scroll - line >= bar, "{scroll} past {line}, a bar of {bar}");
}

/// One [`option`](crate::option) per choice, standing for its value and called by its label: the choices of a select.
pub(crate) fn options<T: crate::RowKey, L: Into<String>>(
    choices: impl IntoIterator<Item = (T, L)>,
) -> crate::Rows<T> {
    let choices: Vec<(T, String)> = choices
        .into_iter()
        .map(|(value, label)| (value, label.into()))
        .collect();
    telar::__markup::markup(move |rows| {
        for (value, label) in &choices {
            let choice = crate::OptionProps::props()
                .value(value.clone())
                .label(label.clone())
                .build();
            telar::__markup::MarkupCall::call(rows, choice, crate::option)?;
        }
        Ok(())
    })
}

/// One [`item`](crate::item) per label, given no key, as the rows of a menu are written.
pub(crate) fn menu_items(labels: &'static [&'static str]) -> crate::Rows<crate::NoKey> {
    telar::__markup::markup(move |rows| {
        for label in labels {
            let row = crate::ItemProps::props().label(*label).build();
            telar::__markup::MarkupCall::call(rows, row, crate::item)?;
        }
        Ok(())
    })
}

/// Whether any text `cmds` draw reads exactly `needle`.
pub(crate) fn find_text(cmds: &[telar::DrawCommand], needle: &str) -> bool {
    cmds.iter()
        .any(|c| matches!(c, telar::DrawCommand::Text { text, .. } if text.as_ref() == needle))
}

/// The paint each icon `cmds` draw is inked in: its artwork's fills and strokes.
pub(crate) fn icon_inks(cmds: &[telar::DrawCommand]) -> Vec<telar::Paint> {
    cmds.iter()
        .flat_map(|c| match c {
            telar::DrawCommand::Path { style, .. } => {
                [style.fill, style.stroke.as_ref().map(|stroke| stroke.paint)]
            }
            _ => [None, None],
        })
        .flatten()
        .collect()
}

/// Puts the active surface on a platform with `convention`'s keyboard, as a runner does for its window.
pub(crate) fn keyboard(convention: telar::KeyboardConvention) {
    telar::backend::set_surface_conventions(telar::SurfaceConventions {
        keyboard: convention,
        ..telar::surface_conventions()
    });
}

/// A button in the look a toolbar's and a tag's action's are written in, ghost in the ink around it, waiting for the rest of its props.
pub(crate) fn ghost_ink_button() -> crate::controls::button::button::ButtonPropsStart {
    crate::ButtonProps::props()
        .variant(telar::Variant::Ghost)
        .tone(telar::Tone::Ink)
}

pub(crate) fn docs() -> telar::Location {
    telar::Location::root().segment("docs")
}

/// How many views a press has pushed onto the history since the one it started on.
pub(crate) fn followed() -> usize {
    telar::location_history().len() - 1
}

/// The button a menu drops from, for a test that opens one: a ghost button called `label`.
pub(crate) fn menu_trigger(label: &'static str) -> telar::Children {
    telar::Children::one(move || {
        crate::button(
            crate::ButtonProps::props()
                .label(label)
                .variant(telar::Variant::Ghost)
                .build(),
        )
    })
}

/// A context menu's target for a test that opens the menu as it is built, as a secondary press or the context-menu key on the target asks for it with `place`.
pub(crate) fn asked(place: crate::MenuPlace) -> telar::Children {
    telar::Children::one(move || {
        telar::use_membership::<crate::ContextMenuContext>()
            .expect("a context menu's target")
            .ask(place);
        Ok(telar::box_item(telar::Container::column(Vec::new())?))
    })
}

/// One [`tab`](crate::tab) per name, standing for that name and called by it, with no panel: the children of a [`tabs`](crate::tabs) whose value is a `&'static str`.
pub(crate) fn tabs_named(names: &'static [&'static str]) -> telar::Children {
    telar::Children::new(move || {
        names
            .iter()
            .map(|name| crate::tab(crate::TabProps::props().value(*name).label(*name).build()))
            .collect()
    })
}

/// How wide and tall the swatch a reorderable item holds in [`swatch`] is drawn.
pub(crate) const SWATCH: (f32, f32) = (60.0, 20.0);

/// The color only the swatch of the item named `name` is drawn in.
fn shade(name: char) -> telar::Color {
    telar::Color::from_rgb_u8(u8::try_from(name).unwrap_or(0), 0x5a, 0x17)
}

/// What a reorderable item named `name` holds: a [`SWATCH`]-sized box in a color of its own, so a frame can be read for where each item is drawn and how often.
pub(crate) fn swatch(name: char) -> Result<Box<dyn telar::LayoutItem>, telar::LayoutError> {
    Ok(telar::box_item(telar::StyledContainer::new(
        telar::LayoutStyle::new().width(SWATCH.0).height(SWATCH.1),
        move |_| telar::RectStyle::filled(shade(name), 0.0),
        vec![],
    )?))
}

/// The box a reorderable item holding a [`swatch`] stands in, and where the swatch is drawn inside it.
pub(crate) fn swatch_slot() -> (telar::Size, (f32, f32)) {
    let tokens = crate::ListTokens::current();
    let pad = tokens.pad_x(telar::ControlSize::Regular);
    let height = tokens.row_height(telar::ControlSize::Regular).max(SWATCH.1);
    (
        telar::Size::new(SWATCH.0 + 2.0 * pad, height),
        (pad, (height - SWATCH.1) / 2.0),
    )
}

/// The box slot `index` of a reorderable container laid out in `rect` stands in, its items running along `axis` `gap` apart, `per_line` to a line when they wrap, from the right end in a row read in `direction` right to left.
pub(crate) fn slot_rect(
    rect: telar::Rect,
    index: usize,
    axis: telar::Axis,
    per_line: Option<usize>,
    gap: f32,
    direction: telar::Direction,
) -> telar::Rect {
    let (slot, _) = swatch_slot();
    let (column, line) =
        per_line.map_or((index, 0), |per_line| (index % per_line, index / per_line));
    let size = (slot.width, slot.height);
    let along = column as f32 * (axis.of(size) + gap);
    let across = line as f32 * (axis.across().of(size) + gap);
    match axis {
        telar::Axis::Horizontal => {
            let x = match direction {
                telar::Direction::Rtl => rect.x + rect.width - along - slot.width,
                telar::Direction::Ltr => rect.x + along,
            };
            telar::Rect::new(x, rect.y + across, slot.width, slot.height)
        }
        telar::Axis::Vertical => {
            telar::Rect::new(rect.x + across, rect.y + along, rect.width, slot.height)
        }
    }
}

/// Reorderable containers as a frame shows them: what stands in each of their slots, and what is drawn off them.
#[derive(Debug, PartialEq)]
pub(crate) struct Shown {
    /// Each container's slots, line by line with `/` between lines: the name of the item drawn in a slot, or `_` where a slot is empty.
    pub(crate) slots: Vec<String>,
    /// The items drawn in no slot, as the one the pointer carries is, each with where the box it stands in is drawn.
    pub(crate) off: Vec<(char, (f32, f32))>,
    /// The items drawn more than once.
    pub(crate) repeated: Vec<char>,
}

impl Shown {
    /// The slots once `name` is put in the first empty one: what the containers hold after a drop into the room they show.
    pub(crate) fn put_down(&self, name: char) -> Vec<String> {
        let mut put = false;
        self.slots
            .iter()
            .map(|slots| {
                slots
                    .chars()
                    .map(|at| match at == '_' && !put {
                        true => {
                            put = true;
                            name
                        }
                        false => at,
                    })
                    .collect()
            })
            .collect()
    }
}

/// How `tree`'s frame shows the [`swatch`]es of the items of reorderable containers laid out in `containers`, whose items run along `axis`, [`swatch_slot`] apart by `gap`, on as many lines as each container is deep when they `wrap`, slot after slot in the order a row read in `direction` is read.
pub(crate) fn shown(
    tree: &telar::ComponentList,
    containers: &[telar::Rect],
    axis: telar::Axis,
    wrap: bool,
    gap: f32,
    direction: telar::Direction,
) -> Shown {
    let (slot, inset) = swatch_slot();
    let reversed = axis == telar::Axis::Horizontal && direction == telar::Direction::Rtl;
    let pitch = (slot.width + gap, slot.height + gap);
    let along = |at: (f32, f32)| axis.of(at);
    let across = |at: (f32, f32)| axis.across().of(at);
    let count = |extent: f32, pitch: f32| ((extent + gap) / pitch).round().max(0.0) as usize;
    let mut grids: Vec<(usize, Vec<char>)> = containers
        .iter()
        .map(|rect| {
            let size = (rect.width, rect.height);
            let per_line = count(along(size), along(pitch));
            let lines = match wrap {
                true => count(across(size), across(pitch)),
                false => 1,
            };
            (per_line, vec!['_'; per_line * lines])
        })
        .collect();
    let mut drawn: Vec<(char, (f32, f32))> = Vec::new();
    telar::backend::for_each_with_matrix(&tree.commands(), |command, matrix| {
        if let telar::DrawCommand::Rect { rect, style, .. } = command
            && let Some(fill) = &style.fill
            && let Some(name) = ('a'..='z').find(|name| *fill == telar::Paint::from(shade(*name)))
        {
            let rect = telar::backend::transform_clip_rect(matrix, *rect);
            drawn.push((name, (rect.x - inset.0, rect.y - inset.1)));
        }
    });
    let mut off = Vec::new();
    let mut repeated = Vec::new();
    for (index, (name, at)) in drawn.iter().enumerate() {
        if drawn[..index].iter().any(|(seen, _)| seen == name) {
            repeated.push(*name);
            continue;
        }
        let placed =
            containers
                .iter()
                .zip(grids.iter_mut())
                .find_map(|(rect, (per_line, grid))| {
                    let from = match reversed {
                        true => (rect.x + rect.width - at.0 - slot.width, at.1 - rect.y),
                        false => (at.0 - rect.x, at.1 - rect.y),
                    };
                    let column = (along(from) / along(pitch)).round();
                    let line = match wrap {
                        true => (across(from) / across(pitch)).round(),
                        false => 0.0,
                    };
                    let on_slot = (along(from) - column * along(pitch)).abs() < 0.5
                        && (across(from) - line * across(pitch)).abs() < 0.5
                        && column >= 0.0
                        && line >= 0.0
                        && (column as usize) < *per_line;
                    let index = line as usize * *per_line + column as usize;
                    (on_slot && grid.get(index) == Some(&'_')).then(|| grid[index] = *name)
                });
        if placed.is_none() {
            off.push((*name, *at));
        }
    }
    let slots = grids
        .into_iter()
        .map(|(per_line, grid)| {
            grid.chunks(per_line.max(1))
                .map(|line| line.iter().collect::<String>())
                .collect::<Vec<_>>()
                .join("/")
        })
        .collect();
    Shown {
        slots,
        off,
        repeated,
    }
}

/// How many signals and how many handles' values are held after each of `N` `round`s that end showing what they began with: as many each time, unless something that went, or ran again, left one behind.
pub(crate) fn held_each_round<const N: usize>(round: impl Fn()) -> [(usize, usize); N] {
    std::array::from_fn(|_| {
        round();
        (
            telar::testing::live_signal_count(),
            telar::testing::live_cell_count(),
        )
    })
}

/// `key` struck on the keypad.
pub(crate) fn on_the_keypad(key: telar::Key) -> telar::Event {
    let position = telar::KeyPosition::of_keypad(&key).expect("a key of the keypad types it");
    telar::Event::KeyPressed(telar::KeyPress::typed(key).with_position(position))
}

/// What a window hears as a screen reader activates the control `node` stands for.
pub(crate) fn activated_by_a_reader(node: &telar::AccessNode) -> telar::Event {
    telar::Event::AccessAction {
        id: node.id.expect("the node can be acted on"),
        action: telar::focus::AccessAction::Activate,
    }
}

/// The command of a test: what it is called, and the keys that run it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Does(pub(crate) &'static str, pub(crate) &'static str);

impl telar::DeclaredCommand for Does {
    fn name(&self) -> std::borrow::Cow<'static, str> {
        self.0.into()
    }

    fn label(&self) -> String {
        self.0.to_string()
    }

    fn keys(&self) -> Vec<telar::KeySequence> {
        vec![telar::KeySequence::parse(self.1).expect("the keys of a test")]
    }
}

/// What the commands of a test did, in the order they did.
pub(crate) type Done = std::rc::Rc<std::cell::RefCell<Vec<String>>>;

/// `held` in a box called `place` that binds `commands` within it, each telling `done` where it ran and what it is.
pub(crate) fn doing(
    place: &'static str,
    commands: &'static [Does],
    done: &Done,
    held: Vec<Box<dyn telar::LayoutItem>>,
) -> Box<dyn telar::LayoutItem> {
    let done = std::rc::Rc::clone(done);
    let held = telar::StyledContainer::new(
        telar::LayoutStyle::new().flex_column(),
        |_| telar::RectStyle::default(),
        held,
    )
    .unwrap()
    .commands(telar::commands_from(
        telar::CommandScope::Within,
        move || commands.to_vec(),
        move |command: Does| done.borrow_mut().push(format!("{place}: {}", command.0)),
    ));
    telar::box_item(held)
}

thread_local! {
    static COPIED: std::cell::RefCell<Option<telar::ClipboardContent>> = const { std::cell::RefCell::new(None) };
}

/// A clipboard each test thread reads its own copy from, since tests share the process, and never the machine's.
struct ThreadClipboard;

impl telar::Clipboard for ThreadClipboard {
    fn text(&self) -> Option<String> {
        COPIED.with_borrow(|copied| Some(copied.as_ref()?.text.clone()))
    }

    fn reads_on_demand(&self) -> bool {
        true
    }

    fn put(&self, content: &telar::ClipboardContent) {
        COPIED.set(Some(content.clone()));
    }
}

/// Installs the clipboard [`take_copied`] reads, the one every test of this crate shares since the first installed wins.
pub(crate) fn install_thread_clipboard() {
    telar::set_clipboard(std::sync::Arc::new(ThreadClipboard));
}

/// What this thread's test last put on the clipboard, taken off it.
pub(crate) fn take_copied() -> Option<telar::ClipboardContent> {
    COPIED.take()
}
