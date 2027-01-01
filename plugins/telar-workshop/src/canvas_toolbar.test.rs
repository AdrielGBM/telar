use telar::backend::{
    AppRuntime, LocalApp, for_each_with_matrix, set_system_preferences, transform_clip_rect,
};
use telar::preview::{Layout, PreviewContext, PreviewEntry};
use telar::testing::{Scoped, center, mount, named as named_key, press, release, route, texts};
use telar::{
    AccessNode, App, Color, ColorScheme, ComponentList, Container, Delivery, DrawCommand, Event,
    LayoutError, LayoutItem, LayoutStyle, NamedKey, Rect, Role, ShapeStyle, SystemPreferences,
    Text, TextStyle, box_item, effect, peek_high_contrast_override, peek_reduced_motion_override,
    set_high_contrast_override, set_reduced_motion_override, use_direction, use_high_contrast,
    use_locale, use_safe_area_insets,
};

use crate::WorkshopApp;
use crate::test_support::{control_matching, drawn, keep_layout, settle};

const WIDTH: u32 = 1600;
const HEIGHT: u32 = 1000;
const PROJECT: &str = "Studio";
const NIGHT: Color = Color::rgb(0.05, 0.1, 0.3);

#[derive(Clone)]
struct Night;

impl telar::ThemeTokens for Night {
    fn surface(&self) -> Color {
        NIGHT
    }
}

fn line(text: impl Fn() -> String + 'static) -> Result<Box<dyn LayoutItem>, LayoutError> {
    Ok(box_item(Text::new(text, LayoutStyle::new(), || {
        TextStyle::new(13.0, Color::BLACK)
    })?))
}

/// What the canvas reads, in a row that starts at whichever edge its direction starts rows at.
fn environment(_: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let read = line(|| {
        format!(
            "env {:?} {}",
            use_direction(),
            use_locale().map_or_else(|| "none".to_string(), |locale| locale.to_string())
        )
    })?;
    let row = Container::new(
        LayoutStyle::new().flex_row().gap(8.0),
        vec![read, line(|| "tail".into())?],
    )?;
    Ok(box_item(row))
}

/// The color a box paints that nothing else in the workshop does.
const PAINTED: Color = Color::rgb(1.0, 0.0, 1.0);

fn painted(_: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let painted = telar::StyledContainer::new(
        LayoutStyle::new().width(120.0).height(120.0),
        |_r| telar::RectStyle::default().with_fill(PAINTED),
        vec![],
    )?;
    Ok(box_item(Container::new(
        LayoutStyle::new().flex_column(),
        vec![line(|| "env painted".into())?, box_item(painted)],
    )?))
}

fn safe_area(_: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    line(|| {
        let insets = use_safe_area_insets();
        format!(
            "safe {} {} {} {}",
            insets.top, insets.right, insets.bottom, insets.left
        )
    })
}

/// The safe area as the build finds it, read once and never again.
fn safe_area_at_build(_: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let insets = use_safe_area_insets();
    line(move || {
        format!(
            "built in {} {} {} {}",
            insets.top, insets.right, insets.bottom, insets.left
        )
    })
}

fn contrast(_: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    line(|| format!("contrast {:?}", use_high_contrast()))
}

/// The previews the toolbar is tried on. The second only lists its locale, which the toolbar then offers.
fn entries(
    build: fn(&PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError>,
) -> Vec<PreviewEntry> {
    vec![
        PreviewEntry::new("fake--probe--env", "probe", "Env", build),
        PreviewEntry::new("fake--probe--arabic", "probe", "Arabic", build)
            .locale(const { &telar::locale_tag!("ar") }),
    ]
}

struct Workshop {
    runtime: LocalApp<WorkshopApp>,
    tree: Scoped<ComponentList>,
}

impl Workshop {
    fn open(entries: Vec<PreviewEntry>) -> Self {
        Self::open_at(entries, WIDTH)
    }

    fn open_at(entries: Vec<PreviewEntry>, width: u32) -> Self {
        telar::testing::install_test_face();
        let runtime = LocalApp(WorkshopApp::new(entries).project_name(PROJECT));
        let tree = mount(|| runtime.0.root(), width, HEIGHT);
        let workshop = Self { runtime, tree };
        settle(&workshop.tree);
        workshop
    }

    fn draws(&self, text: &str) -> bool {
        texts(&self.tree).iter().any(|drawn| drawn == text)
    }

    /// Whether the size label reads `size`, whatever zoom it shows after it.
    fn shows_size(&self, size: &str) -> bool {
        texts(&self.tree)
            .iter()
            .any(|drawn| drawn == size || drawn.starts_with(&format!("{size} · ")))
    }

    fn control(&self, role: Role, name: &str) -> AccessNode {
        let nodes = self.runtime.access_snapshot(&self.tree.commands());
        control_matching(&nodes, role, name, |node| named(node, name))
    }

    fn click(&mut self, role: Role, name: &str) {
        let rect = self.control(role, name).rect;
        let (x, y) = center(rect);
        for event in [press(x, y), release(x, y)] {
            route(&mut self.tree, &event);
            settle(&self.tree);
        }
    }

    fn find(&self, role: Role, name: &str) -> Option<AccessNode> {
        self.runtime
            .access_snapshot(&self.tree.commands())
            .into_iter()
            .find(|node| node.role == role && node.name == name)
    }

    fn key(&mut self, key: NamedKey) {
        route(&mut self.tree, &named_key(key));
        settle(&self.tree);
    }

    /// Picks `row` from the submenu of the canvas setting `setting`, in the canvas header's menu of tools.
    fn choose(&mut self, setting: &str, row: &str) {
        self.pick_from("More canvas tools", setting, row);
    }

    /// Picks `row` from the submenu of the preview setting `setting`, in the top bar's settings menu.
    fn pick(&mut self, setting: &str, row: &str) {
        self.pick_from("Settings", setting, row);
    }

    fn pick_from(&mut self, menu: &str, setting: &str, row: &str) {
        self.click(Role::Button, menu);
        let nodes = self.runtime.access_snapshot(&self.tree.commands());
        let (x, y) = center(crate::test_support::setting_row(&nodes, setting).rect);
        for event in [press(x, y), release(x, y)] {
            route(&mut self.tree, &event);
            settle(&self.tree);
        }
        self.click(Role::MenuItemRadio, row);
    }

    /// Turns the preview setting `row` on or off from the top bar's settings menu, which stays open for it, and shuts the menu after.
    fn switch(&mut self, row: &str) {
        self.click(Role::Button, "Settings");
        self.click(Role::MenuItemCheckBox, row);
        assert!(
            self.find(Role::MenuItemCheckBox, row).is_some(),
            "a switch leaves the menu open"
        );
        self.key(NamedKey::Escape);
    }

    fn rect_of(&self, needle: &str) -> Rect {
        drawn(&self.tree)
            .into_iter()
            .find(|drawn| drawn.text == needle)
            .map(|drawn| drawn.rect)
            .unwrap_or_else(|| panic!("{needle} is not drawn"))
    }

    /// The canvas's rect: the clip `needle`, drawn inside it, is drawn under.
    fn canvas_rect(&self, needle: &str) -> Rect {
        drawn(&self.tree)
            .into_iter()
            .find(|drawn| drawn.text.starts_with(needle))
            .and_then(|drawn| drawn.clip)
            .unwrap_or_else(|| panic!("{needle} is not drawn inside a canvas"))
    }

    /// Each rect filled, with its color, and whether it lies inside `canvas`.
    fn fills(&self, canvas: Rect) -> Vec<(Rect, Color, bool)> {
        let mut found = Vec::new();
        for_each_with_matrix(&self.tree.commands(), |command, matrix| {
            if let DrawCommand::Rect { rect, style } = command
                && let Some(telar::Paint::Solid(fill)) = &style.fill
            {
                let rect = transform_clip_rect(matrix, *rect);
                found.push((rect, *fill, inside(rect, canvas)));
            }
        });
        found
    }
}

/// Whether `node` is called `name`: a select is announced by its name and then what it shows.
fn named(node: &AccessNode, name: &str) -> bool {
    node.name == name || node.name.starts_with(&format!("{name} "))
}

fn inside(inner: Rect, outer: Rect) -> bool {
    const SLACK: f32 = 0.5;
    inner.x >= outer.x - SLACK
        && inner.y >= outer.y - SLACK
        && inner.x + inner.width <= outer.x + outer.width + SLACK
        && inner.y + inner.height <= outer.y + outer.height + SLACK
}

#[test]
fn mode_locale_and_direction_restyle_the_canvas_and_never_the_chrome() {
    telar::register_mode_theme("night", Night);
    let mut workshop = Workshop::open(entries(environment));
    assert!(workshop.draws("env Ltr none"));
    let canvas = workshop.canvas_rect("env");
    let chrome_texts = [PROJECT, "Env", "Arabic", "Controls"];
    let texts_before: Vec<Rect> = chrome_texts
        .iter()
        .map(|text| workshop.rect_of(text))
        .collect();
    let chrome_fills = |workshop: &Workshop| -> Vec<(Rect, Color)> {
        workshop
            .fills(canvas)
            .into_iter()
            .filter(|(.., in_canvas)| !in_canvas)
            .map(|(rect, color, _)| (rect, color))
            .collect()
    };
    let fills_before = chrome_fills(&workshop);
    assert!(
        !workshop
            .fills(canvas)
            .iter()
            .any(|(_, color, _)| *color == NIGHT),
        "the canvas starts in the application's theme"
    );

    workshop.pick("Mode", "night");
    workshop.pick("Locale", "ar");

    assert!(
        workshop.draws("env Rtl ar"),
        "the canvas reads in Arabic, right to left: {:?}",
        texts(&workshop.tree)
    );
    let night: Vec<_> = workshop
        .fills(canvas)
        .into_iter()
        .filter(|(_, color, _)| *color == NIGHT)
        .collect();
    assert!(!night.is_empty(), "the canvas takes the night theme");
    assert!(
        night.iter().all(|(.., in_canvas)| *in_canvas),
        "only inside the canvas: {night:?}"
    );
    let (probe, tail) = (workshop.rect_of("env Rtl ar"), workshop.rect_of("tail"));
    assert!(
        tail.x < probe.x,
        "the row inside the canvas starts at its right edge: {tail:?} before {probe:?}"
    );

    let texts_after: Vec<Rect> = chrome_texts
        .iter()
        .map(|text| workshop.rect_of(text))
        .collect();
    assert_eq!(
        texts_after, texts_before,
        "the chrome reads left to right where it did"
    );
    assert_eq!(
        chrome_fills(&workshop),
        fills_before,
        "the chrome keeps its colors and its layout"
    );
}

#[test]
fn the_canvas_follows_the_system_scheme_as_it_changes_until_a_scheme_is_picked() {
    let day = telar::register_mode("day", || {});
    telar::set_mode_scheme(&day, ColorScheme::Light);
    let night = telar::register_mode_theme("night", Night);
    telar::set_mode_scheme(&night, ColorScheme::Dark);
    telar::register_mode("dusk", || {});
    let mut workshop = Workshop::open(entries(environment));
    let canvas = workshop.canvas_rect("env");
    let night = |workshop: &Workshop| {
        workshop
            .fills(canvas)
            .iter()
            .any(|(_, color, in_canvas)| *color == NIGHT && *in_canvas)
    };
    assert!(!night(&workshop), "a light system shows the light mode");

    set_system_preferences(SystemPreferences {
        color_scheme: Some(ColorScheme::Dark),
        ..SystemPreferences::default()
    });
    settle(&workshop.tree);
    assert!(night(&workshop), "the system turning dark turns the canvas");

    workshop.pick("Mode", "Light");
    assert!(
        !night(&workshop),
        "a picked scheme holds whatever the system's"
    );

    workshop.pick("Mode", "System");
    assert!(night(&workshop), "following the system again");
    set_system_preferences(SystemPreferences {
        color_scheme: Some(ColorScheme::Light),
        ..SystemPreferences::default()
    });
    settle(&workshop.tree);
    assert!(!night(&workshop));

    workshop.pick("Mode", "Dark");
    assert!(
        night(&workshop),
        "a picked dark scheme holds on a light system"
    );
    workshop.pick("Mode", "dusk");
    assert!(!night(&workshop), "a named mode holds too");
    set_system_preferences(SystemPreferences {
        color_scheme: Some(ColorScheme::Dark),
        ..SystemPreferences::default()
    });
    settle(&workshop.tree);
    assert!(!night(&workshop));
}

#[test]
fn the_preview_locale_is_the_default_and_a_chosen_direction_wins_over_the_locale() {
    let mut workshop = Workshop::open(vec![
        PreviewEntry::new("fake--probe--arabic", "probe", "Arabic", environment)
            .locale(const { &telar::locale_tag!("ar") }),
        PreviewEntry::new("fake--probe--english", "probe", "English", environment)
            .locale(const { &telar::locale_tag!("en") }),
    ]);
    assert!(workshop.draws("env Rtl ar"), "the preview's own locale");
    workshop.pick("Locale", "en");
    assert!(workshop.draws("env Ltr en"), "the toolbar's, over it");
    workshop.pick("Direction", "Right to left");
    assert!(workshop.draws("env Rtl en"), "a chosen direction wins");
    workshop.pick("Direction", "Auto direction");
    workshop.pick("Locale", "Default locale");
    assert!(workshop.draws("env Rtl ar"), "and back to the preview's");
}

#[test]
fn a_device_frame_sets_the_safe_area_and_rotating_turns_it() {
    let mut workshop = Workshop::open(entries(safe_area));
    assert!(workshop.draws("safe 0 0 0 0"));
    workshop.choose("Viewport", "Phone");
    assert!(workshop.draws("safe 47 0 34 0"));
    assert!(
        workshop.shows_size("390 × 844"),
        "{:?}",
        texts(&workshop.tree)
    );

    workshop.click(Role::Button, "Rotate");
    assert!(workshop.draws("safe 0 34 0 47"));
    assert!(workshop.shows_size("844 × 390"));

    workshop.choose("Viewport", "Fill");
    assert!(
        workshop.draws("safe 0 0 0 0"),
        "only a device keeps a safe area"
    );
}

#[test]
fn a_preview_mounted_in_a_device_frame_is_built_in_its_safe_area() {
    let mut workshop = Workshop::open(entries(safe_area_at_build));
    assert!(workshop.draws("built in 0 0 0 0"));
    workshop.choose("Viewport", "Phone");
    workshop.click(Role::Button, "Remount");
    assert!(
        workshop.draws("built in 47 0 34 0"),
        "{:?}",
        texts(&workshop.tree)
    );
}

#[test]
fn a_viewport_larger_than_the_stage_is_zoomed_to_fit_until_a_zoom_is_chosen() {
    let mut workshop = Workshop::open(vec![
        PreviewEntry::new("fake--probe--wide", "probe", "Wide", environment)
            .viewport(4000.0, 3000.0),
    ]);
    let fitted = workshop.canvas_rect("env");
    assert!(
        fitted.width < WIDTH as f32 && fitted.height < HEIGHT as f32,
        "the whole canvas shows: {fitted:?}"
    );
    assert!((fitted.width / fitted.height - 4.0 / 3.0).abs() < 0.01);
    assert!(
        workshop.shows_size("4000 × 3000"),
        "at the size it asked for"
    );

    workshop.choose("Zoom", "50%");
    let halved = workshop.canvas_rect("env");
    assert_eq!((halved.width, halved.height), (2000.0, 1500.0));
    assert!(
        workshop.draws("4000 × 3000 · 50%"),
        "the size, and the zoom it is shown at"
    );
}

#[test]
fn reduced_motion_is_switched_for_the_whole_application() {
    set_reduced_motion_override(None);
    let mut workshop = Workshop::open(entries(environment));
    assert_eq!(peek_reduced_motion_override(), None);
    workshop.switch("Reduce motion");
    assert_eq!(peek_reduced_motion_override(), Some(true));
    workshop.click(Role::Button, "Settings");
    assert_eq!(
        workshop
            .control(Role::MenuItemCheckBox, "Reduce motion")
            .toggled,
        Some(telar::Toggled::On),
        "the row is announced as on, under the name it had while off"
    );
    workshop.key(NamedKey::Escape);
    workshop.switch("Reduce motion");
    assert_eq!(peek_reduced_motion_override(), None);
}

#[test]
fn high_contrast_is_switched_for_the_canvas_and_never_the_chrome() {
    set_high_contrast_override(None);
    let chrome = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    {
        let chrome = chrome.clone();
        effect(move || chrome.borrow_mut().push(use_high_contrast()));
    }
    let mut workshop = Workshop::open(entries(contrast));
    assert!(workshop.draws("contrast None"));

    workshop.switch("High contrast");
    assert!(
        workshop.draws("contrast Some(true)"),
        "the canvas is shown in high contrast: {:?}",
        texts(&workshop.tree)
    );
    assert_eq!(
        peek_high_contrast_override(),
        None,
        "the application keeps its own"
    );
    assert_eq!(*chrome.borrow(), vec![None], "the chrome never hears of it");

    workshop.switch("High contrast");
    assert!(
        workshop.draws("contrast None"),
        "released, the canvas follows the application again"
    );
    assert_eq!(*chrome.borrow(), vec![None]);
}

#[test]
fn a_fullscreen_preview_offers_no_size_zoom_or_rotation() {
    let workshop = Workshop::open(vec![
        PreviewEntry::new("fake--probe--full", "probe", "Full", environment)
            .layout(Layout::Fullscreen),
    ]);
    let nodes = workshop.runtime.access_snapshot(&workshop.tree.commands());
    for name in ["Viewport", "Zoom", "Rotate"] {
        assert!(
            !nodes.iter().any(|node| named(node, name)),
            "{name} is offered"
        );
    }
    assert!(nodes.iter().any(|node| named(node, "Settings")));
}

#[test]
fn reduced_motion_is_followed_while_the_workshop_shows_docs() {
    set_reduced_motion_override(None);
    keep_layout(&[("workshop.view", "\"Docs\"")]);
    let mut workshop = Workshop::open(entries(environment));
    workshop.switch("Reduce motion");
    assert_eq!(
        peek_reduced_motion_override(),
        Some(true),
        "no canvas is mounted, and motion is still switched"
    );
    workshop.switch("Reduce motion");
    assert_eq!(peek_reduced_motion_override(), None);
}

/// The rects at most a hairline thick drawn inside `canvas`: the grid's lines.
fn hairlines(workshop: &Workshop, canvas: Rect) -> usize {
    workshop
        .fills(canvas)
        .into_iter()
        .filter(|(rect, _, inside)| *inside && (rect.width <= 1.0 || rect.height <= 1.0))
        .count()
}

#[test]
fn the_grid_lines_the_canvas_every_eight_of_its_px() {
    let mut workshop = Workshop::open(vec![
        PreviewEntry::new("fake--probe--sized", "probe", "Sized", environment)
            .viewport(400.0, 300.0),
    ]);
    let canvas = workshop.canvas_rect("env");
    let before = hairlines(&workshop, canvas);
    workshop.click(Role::Button, "Grid");
    assert_eq!(
        workshop.control(Role::Button, "Grid").toggled,
        Some(telar::Toggled::On)
    );
    assert_eq!(
        hairlines(&workshop, canvas) - before,
        49 + 37,
        "a line every 8 px across 400 and down 300, the edges left to the frame"
    );
    workshop.click(Role::Button, "Grid");
    assert_eq!(hairlines(&workshop, canvas), before);
}

/// The grid lies on the page and under the preview, so whatever the preview paints, a panel it opens included, covers it.
#[test]
fn the_grid_lies_under_what_the_preview_paints() {
    let mut workshop = Workshop::open(vec![
        PreviewEntry::new("fake--probe--painted", "probe", "Painted", painted)
            .viewport(400.0, 300.0),
    ]);
    workshop.click(Role::Button, "Grid");
    let canvas = workshop.canvas_rect("env");
    let fills = workshop.fills(canvas);
    let first_line = fills
        .iter()
        .position(|(rect, _, inside)| *inside && (rect.width <= 1.0 || rect.height <= 1.0))
        .expect("the grid draws its lines");
    let box_drawn = fills
        .iter()
        .position(|(_, fill, _)| *fill == PAINTED)
        .expect("the preview paints its box");
    assert!(
        first_line < box_drawn,
        "the grid is drawn before the preview, so the preview covers it"
    );
}

#[test]
fn the_rulers_measure_the_canvas_from_its_origin() {
    let mut workshop = Workshop::open(vec![
        PreviewEntry::new("fake--probe--sized", "probe", "Sized", environment)
            .viewport(400.0, 300.0),
    ]);
    assert!(!workshop.draws("128"));
    workshop.click(Role::Button, "Rulers");
    for label in ["0", "64", "128", "192", "256"] {
        assert!(
            workshop.draws(label),
            "{label}: {:?}",
            texts(&workshop.tree)
        );
    }
    let canvas = workshop.canvas_rect("env");
    let zero = drawn(&workshop.tree)
        .into_iter()
        .filter(|drawn| drawn.text == "128")
        .map(|drawn| drawn.rect)
        .find(|rect| rect.y < canvas.y)
        .expect("the top ruler labels 128");
    assert!(
        (zero.x - (canvas.x + 128.0)).abs() <= 3.0,
        "128 is labeled 128 px into the canvas: {zero:?} against {canvas:?}"
    );
}

#[test]
fn a_fullscreen_preview_offers_the_grid_but_no_rulers() {
    let workshop = Workshop::open(vec![
        PreviewEntry::new("fake--probe--full", "probe", "Full", environment)
            .layout(Layout::Fullscreen),
    ]);
    let nodes = workshop.runtime.access_snapshot(&workshop.tree.commands());
    assert!(nodes.iter().any(|node| named(node, "Grid")));
    assert!(!nodes.iter().any(|node| named(node, "Rulers")));
}

/// The settings menu is short: a row per setting that takes one of several values, naming the one it holds and opening a submenu of the rest, then the switches, each ticked while on.
#[test]
fn the_settings_menu_holds_a_submenu_per_choice_and_the_switches() {
    let mut workshop = Workshop::open(entries(environment));
    workshop.click(Role::Button, "Settings");
    let nodes = workshop.runtime.access_snapshot(&workshop.tree.commands());
    let rows: Vec<(Role, String)> = nodes
        .iter()
        .filter(|node| {
            matches!(
                node.role,
                Role::MenuItem | Role::MenuItemCheckBox | Role::MenuItemRadio
            )
        })
        .map(|node| (node.role.clone(), node.name.clone()))
        .collect();
    let expected = [
        (Role::MenuItem, "Mode System"),
        (Role::MenuItem, "Locale Default locale"),
        (Role::MenuItem, "Direction Auto direction"),
        (Role::MenuItem, "Background Preview background"),
        (Role::MenuItemCheckBox, "Reduce motion"),
        (Role::MenuItemCheckBox, "High contrast"),
    ];
    assert_eq!(
        rows,
        expected
            .iter()
            .map(|(role, name)| (role.clone(), name.to_string()))
            .collect::<Vec<_>>()
    );
    for (role, name) in &expected[..4] {
        let row = workshop.control(role.clone(), name);
        assert_eq!(row.has_popup, Some(telar::HasPopup::Menu), "{name}");
        assert_eq!(row.expanded, Some(false), "{name}");
    }
    workshop.click(Role::Button, "Settings");

    workshop.pick("Direction", "Right to left");
    workshop.click(Role::Button, "Settings");
    workshop.control(Role::MenuItem, "Direction Right to left");
}

/// A header with room for the toolbar shows it in place, and keeps only the size, the zoom and the theme mode behind its menu.
#[test]
fn a_wide_header_keeps_only_the_size_zoom_and_mode_behind_its_menu() {
    let mut wide = Workshop::open(sized_probe());
    assert!(wide.find(Role::Button, "Grid").is_some());
    assert!(
        wide.find(Role::ComboBox, "Viewport").is_none(),
        "no select in the header"
    );
    wide.click(Role::Button, "More canvas tools");
    let rows = menu_rows(&wide);
    assert_eq!(rows.len(), 3, "{rows:?}");
    for (row, name) in rows.iter().zip(["Viewport", "Zoom", "Mode"]) {
        assert!(row.starts_with(name), "{rows:?}");
    }
}

/// The ⋯ menu opened with a press, and its submenu opened under the resting pointer, take the keyboard without showing a ring: a ring says where the keyboard is to someone using it.
#[test]
fn the_tools_menu_opened_with_the_pointer_shows_no_ring() {
    let mut wide = Workshop::open(sized_probe());
    wide.click(Role::Button, "More canvas tools");
    let opened = telar::focus::current().expect("the open menu holds the keyboard");
    assert!(!telar::focus::is_focus_visible(opened), "opened by a press");
    let nodes = wide.runtime.access_snapshot(&wide.tree.commands());
    let (x, y) = center(crate::test_support::setting_row(&nodes, "Viewport").rect);
    route(&mut wide.tree, &telar::testing::moved(x, y));
    telar::testing::advance_time(telar_components::HoverTokens::current().submenu_delay());
    settle(&wide.tree);
    let walked = telar::focus::current().expect("the submenu holds the keyboard");
    assert_ne!(walked, opened, "the pointer opened the submenu");
    assert!(
        !telar::focus::is_focus_visible(walked),
        "opened by the pointer"
    );
}

fn menu_rows(workshop: &Workshop) -> Vec<String> {
    workshop
        .runtime
        .access_snapshot(&workshop.tree.commands())
        .into_iter()
        .filter(|node| {
            matches!(
                node.role,
                Role::MenuItem | Role::MenuItemCheckBox | Role::MenuItemRadio
            )
        })
        .map(|node| node.name)
        .collect()
}

fn sized_probe() -> Vec<PreviewEntry> {
    vec![
        PreviewEntry::new("fake--probe--sized", "probe", "Sized", environment)
            .viewport(400.0, 300.0),
    ]
}

/// A header too narrow for every tool keeps the preview's name and its size, and folds the rest into one menu offering each as a row: the size and zoom as submenus, the marks as switches and the actions as they are.
#[test]
fn a_narrow_header_folds_its_tools_into_one_menu() {
    let mut narrow = Workshop::open_at(sized_probe(), 320);
    assert!(narrow.find(Role::Button, "Grid").is_none());
    assert!(narrow.shows_size("400 × 300"), "the size stays");
    narrow.click(Role::Button, "More canvas tools");
    let rows = menu_rows(&narrow);
    for name in [
        "Viewport",
        "Zoom",
        "Rotate",
        "Grid",
        "Rulers",
        "Remount",
        "Copy link",
    ] {
        assert!(
            rows.iter().any(|row| row.starts_with(name)),
            "{name} in {rows:?}"
        );
    }
}

fn wheel(workshop: &mut Workshop, at: (f64, f64), dy: f32) {
    route(
        &mut workshop.tree,
        &Event::Scrolled {
            delta: telar::ScrollDelta::Pixels { x: 0.0, y: dy },
            x: at.0,
            y: at.1,
            delivery: Delivery::Direct,
        },
    );
    settle(&workshop.tree);
}

fn hold_ctrl(workshop: &mut Workshop, held: bool) {
    route(
        &mut workshop.tree,
        &Event::ModifiersChanged {
            modifiers: telar::ModifiersState {
                is_ctrl: held,
                ..Default::default()
            },
        },
    );
}

/// The wheel zooms the canvas only while Ctrl is held: a notch at a time, up to zoom in.
#[test]
fn the_wheel_with_ctrl_held_over_the_canvas_zooms_it() {
    let mut workshop = Workshop::open(sized_probe());
    let canvas = workshop.canvas_rect("env");
    assert_eq!(canvas.width, 400.0);
    let at = center(canvas);

    let notch = telar::ScrollDelta::NOTCH_PIXELS;
    wheel(&mut workshop, at, notch);
    assert_eq!(
        workshop.canvas_rect("env").width,
        400.0,
        "a plain wheel leaves it"
    );

    hold_ctrl(&mut workshop, true);
    wheel(&mut workshop, at, notch / 2.0);
    assert_eq!(
        workshop.canvas_rect("env").width,
        400.0,
        "half a notch is not a step"
    );
    wheel(&mut workshop, at, notch / 2.0);
    assert_eq!(workshop.canvas_rect("env").width, 600.0);
    assert!(workshop.draws("400 × 300 · 150%"));
    hold_ctrl(&mut workshop, false);
}

/// A secondary press on the stage offers every tool of the header at the pointer, so none needs the header's menu.
#[test]
fn a_secondary_press_on_the_stage_offers_every_tool() {
    let mut workshop = Workshop::open(sized_probe());
    let canvas = workshop.canvas_rect("env");
    let (x, y) = ((canvas.x - 8.0) as f64, (canvas.y + 8.0) as f64);
    for event in [
        Event::PointerPressed {
            x,
            y,
            button: telar::PointerButton::Secondary,
            source: telar::PointerSource::Mouse,
            count: None,
        },
        Event::PointerReleased {
            x,
            y,
            button: telar::PointerButton::Secondary,
            source: telar::PointerSource::Mouse,
            delivery: Delivery::Direct,
        },
    ] {
        route(&mut workshop.tree, &event);
        settle(&workshop.tree);
    }
    let rows = menu_rows(&workshop);
    for name in [
        "Viewport",
        "Zoom",
        "Rotate",
        "Grid",
        "Rulers",
        "Remount",
        "Copy link",
    ] {
        assert!(
            rows.iter().any(|row| row.starts_with(name)),
            "{name} in {rows:?}"
        );
    }
}

/// The theme mode is in the canvas's own menu too, so changing it does not mean going to the top bar.
#[test]
fn the_canvas_menu_switches_the_theme_mode() {
    let night = telar::register_mode_theme("night", Night);
    telar::set_mode_scheme(&night, ColorScheme::Dark);
    let mut workshop = Workshop::open(entries(environment));
    let canvas = workshop.canvas_rect("env");
    let night = |workshop: &Workshop| {
        workshop
            .fills(canvas)
            .iter()
            .any(|(_, color, in_canvas)| *color == NIGHT && *in_canvas)
    };
    assert!(!night(&workshop));
    workshop.choose("Mode", "Dark");
    assert!(night(&workshop), "picked from the canvas's menu");
}

/// The locale setting offers the locales the device prefers beside those the catalog and the previews name, and any other typed as a language tag, which it then lists as the one in use.
#[test]
fn a_canvas_is_shown_in_a_locale_the_device_prefers_or_one_typed() {
    telar::backend::set_system_preferences(telar::SystemPreferences {
        locales: vec![telar::locale_tag!("de")],
        ..telar::SystemPreferences::headless()
    });
    let mut workshop = Workshop::open(entries(environment));
    workshop.pick("Locale", "de");
    assert!(workshop.draws("env Ltr de"), "{:?}", texts(&workshop.tree));

    workshop.click(Role::Button, "Settings");
    let nodes = workshop.runtime.access_snapshot(&workshop.tree.commands());
    let (x, y) = center(crate::test_support::setting_row(&nodes, "Locale").rect);
    for event in [press(x, y), release(x, y)] {
        route(&mut workshop.tree, &event);
        settle(&workshop.tree);
    }
    workshop.click(Role::MenuItem, "Other locale…");
    workshop.click(Role::TextInput, "Locale tag");
    for c in "fa-IR".chars() {
        route(
            &mut workshop.tree,
            &telar::testing::key_with(telar::Key::Char(c), Default::default()),
        );
        settle(&workshop.tree);
    }
    workshop.click(Role::Button, "Show");
    assert!(
        workshop.draws("env Rtl fa-IR"),
        "{:?}",
        texts(&workshop.tree)
    );
    workshop.pick("Locale", "fa-IR");
    assert!(workshop.draws("env Rtl fa-IR"));
}
