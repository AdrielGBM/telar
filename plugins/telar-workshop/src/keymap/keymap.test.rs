use telar::__markup::{MarkupCall, MarkupEach, markup};
use telar::backend::{AppRuntime, LocalApp};
use telar::preview::{Layout, PreviewContext};
use telar::testing::{Scoped, key_with, mount, press, release, route, texts};
use telar::{
    AccessNode, App, ColorScheme, CommandScope, CommandSet, ComponentList, ConsumedKeys, Container,
    DeclaredCommand, Event, Input, Key, KeyPress, KeyboardConvention, LayoutError, LayoutItem,
    LayoutStyle, Lines, ModifiersState, NamedKey, Role, SizeDimension, StyledContainer, Text,
    box_item, commands, focus, reset_layout_runtime,
};
use telar_components::{ReorderableProps, reorderable};

use super::*;
use crate::canvas_toolbar::locales;
use crate::settings::{CanvasSettings, ModeChoice};
use crate::test_support::{Shell, settle};

const WIDTH: u32 = 1400;
const HEIGHT: u32 = 900;

fn blank(_: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    Ok(box_item(Container::new(LayoutStyle::new(), Vec::new())?))
}

/// A field filling the canvas, for the keyboard to type into.
fn field(_: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let input = Input::declaring(
        signal(String::new()),
        Lines::One,
        LayoutStyle::new()
            .width(SizeDimension::Percent(1.0))
            .height(SizeDimension::Percent(1.0)),
        |text| text,
    )?;
    Ok(box_item(input))
}

fn entries() -> Vec<PreviewEntry> {
    vec![
        PreviewEntry::new("button--primary", "button", "Primary", blank).title("Inputs/Button"),
        PreviewEntry::new("button--secondary", "button", "Secondary", blank).title("Inputs/Button"),
        PreviewEntry::new("checkbox--checked", "checkbox", "Checked", blank)
            .title("Inputs/Checkbox")
            .locale(const { &telar::locale_tag!("ar") }),
    ]
}

struct Workshop {
    runtime: LocalApp<Shell>,
    tree: Scoped<ComponentList>,
}

impl Workshop {
    fn open(entries: Vec<PreviewEntry>) -> Self {
        reset_layout_runtime();
        focus::clear();
        telar::testing::install_test_face();
        telar::backend::set_surface_conventions(telar::SurfaceConventions {
            keyboard: KeyboardConvention::Pc,
            ..telar::SurfaceConventions::default()
        });
        let state = WorkshopState::new(entries.into(), &Default::default());
        let runtime = LocalApp(Shell { state });
        let tree = mount(|| runtime.0.root(), WIDTH, HEIGHT);
        let workshop = Self { runtime, tree };
        settle(&workshop.tree);
        workshop
    }

    fn state(&self) -> &WorkshopState {
        &self.runtime.0.state
    }

    fn settings(&self) -> CanvasSettings {
        self.state().canvas_settings().get()
    }

    fn send(&mut self, event: Event) {
        route(&mut self.tree, &event);
        settle(&self.tree);
    }

    fn press(&mut self, key: Key, modifiers: ModifiersState) {
        self.send(key_with(key, modifiers));
    }

    fn alt(&mut self, c: char) {
        self.press(Key::Char(c), alt(false));
    }

    fn alt_shift(&mut self, c: char) {
        self.press(Key::Char(c.to_ascii_uppercase()), alt(true));
    }

    fn alt_arrow(&mut self, arrow: NamedKey) {
        self.press(Key::Named(arrow), alt(false));
    }

    fn key(&mut self, key: NamedKey) {
        self.press(Key::Named(key), ModifiersState::default());
    }

    fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            self.press(Key::Char(c), ModifiersState::default());
        }
    }

    fn selected(&self) -> String {
        self.state()
            .selection()
            .get()
            .as_deref()
            .unwrap_or_default()
            .to_owned()
    }

    fn draws(&self, text: &str) -> bool {
        texts(&self.tree).iter().any(|drawn| drawn == text)
    }

    fn nodes(&self) -> Vec<AccessNode> {
        self.runtime.access_snapshot(&self.tree.commands())
    }

    /// The dialogs open, by the names they are announced under.
    fn dialogs(&self) -> Vec<String> {
        self.nodes()
            .into_iter()
            .filter(|node| node.role == Role::Dialog)
            .map(|node| node.name)
            .collect()
    }

    /// A point on the stage, under the canvas header: the middle of the area between the sidebar and the window's right edge, a third of the way down.
    fn below_header(&self) -> (f32, f32) {
        let splitter = self
            .nodes()
            .into_iter()
            .find(|node| node.role == Role::Splitter && node.name == "Resize the sidebar")
            .expect("the sidebar has a splitter")
            .rect;
        let left = splitter.x + splitter.width;
        (left + (WIDTH as f32 - left) / 2.0, HEIGHT as f32 / 3.0)
    }

    fn click_at(&mut self, x: f32, y: f32) {
        self.send(press(x, y));
        self.send(release(x, y));
    }

    fn click(&mut self, role: Role, name: &str) {
        let rect = self
            .nodes()
            .into_iter()
            .find(|node| node.role == role && node.name == name)
            .unwrap_or_else(|| panic!("no {role:?} named {name:?}"))
            .rect;
        self.click_at(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    }
}

fn alt(shift: bool) -> ModifiersState {
    ModifiersState {
        is_alt: true,
        is_shift: shift,
        ..ModifiersState::default()
    }
}

#[test]
fn alt_up_and_down_walk_the_previews_and_stop_at_either_end() {
    let mut workshop = Workshop::open(entries());
    assert_eq!(workshop.selected(), "button--primary");
    for expected in [
        "button--secondary",
        "checkbox--checked",
        "checkbox--checked",
    ] {
        workshop.alt_arrow(NamedKey::ArrowDown);
        assert_eq!(workshop.selected(), expected);
    }
    workshop.alt_arrow(NamedKey::ArrowUp);
    assert_eq!(workshop.selected(), "button--secondary");
}

#[test]
fn a_held_chord_goes_on_walking_and_zooming_and_toggles_once() {
    let mut workshop = Workshop::open(entries());
    let hold = |workshop: &mut Workshop, key: Key| {
        for is_repeat in [false, true, true] {
            let press = KeyPress::typed(key.clone()).with_modifiers(alt(false));
            workshop.send(Event::KeyPressed(match is_repeat {
                true => press.repeated(),
                false => press,
            }));
        }
    };
    hold(&mut workshop, Key::Named(NamedKey::ArrowDown));
    assert_eq!(workshop.selected(), "checkbox--checked");
    hold(&mut workshop, Key::Char('='));
    assert_eq!(workshop.settings().zoom, Zoom::Percent(200));
    hold(&mut workshop, Key::Char('g'));
    assert!(workshop.settings().grid, "shown once, not on and off again");
}

#[test]
fn alt_left_and_right_walk_the_components_to_their_first_preview() {
    let mut workshop = Workshop::open(entries());
    workshop.state().select("button--secondary");
    workshop.alt_arrow(NamedKey::ArrowRight);
    assert_eq!(workshop.selected(), "checkbox--checked");
    workshop.alt_arrow(NamedKey::ArrowRight);
    assert_eq!(workshop.selected(), "checkbox--checked");
    workshop.alt_arrow(NamedKey::ArrowLeft);
    assert_eq!(workshop.selected(), "button--primary");
}

#[test]
fn the_preview_walk_keeps_to_what_the_search_lists() {
    let mut workshop = Workshop::open(entries());
    workshop.state().search().set("check".into());
    settle(&workshop.tree);
    workshop.alt_arrow(NamedKey::ArrowDown);
    assert_eq!(
        workshop.selected(),
        "checkbox--checked",
        "from a preview the search hides, the first one it lists"
    );
    workshop.alt_arrow(NamedKey::ArrowUp);
    assert_eq!(workshop.selected(), "checkbox--checked");
}

#[test]
fn alt_digits_switch_the_view() {
    let mut workshop = Workshop::open(entries());
    workshop.alt('3');
    assert_eq!(workshop.state().view().get(), ViewMode::Docs);
    workshop.alt('2');
    assert_eq!(workshop.state().view().get(), ViewMode::Matrix);
    workshop.alt('1');
    assert_eq!(workshop.state().view().get(), ViewMode::Canvas);
}

#[test]
fn alt_s_a_and_d_fold_and_move_the_panes() {
    let mut workshop = Workshop::open(entries());
    let state = workshop.state().clone();
    workshop.alt('s');
    assert!(!state.sidebar_open().get());
    workshop.alt('s');
    assert!(state.sidebar_open().get());
    workshop.alt('a');
    assert!(state.panel_collapsed().get());
    workshop.alt('a');
    assert!(!state.panel_collapsed().get());
    workshop.alt('d');
    assert_eq!(state.panel_position().get(), PanelPosition::Right);
    workshop.alt('d');
    assert_eq!(state.panel_position().get(), PanelPosition::Bottom);
}

#[test]
fn alt_f_takes_the_canvas_fullscreen_and_puts_the_panes_back_as_they_were() {
    let mut workshop = Workshop::open(entries());
    let state = workshop.state().clone();
    workshop.alt('a');
    workshop.alt('f');
    assert!(!state.sidebar_open().get() && state.panel_collapsed().get());
    workshop.alt('f');
    assert!(state.sidebar_open().get());
    assert!(
        state.panel_collapsed().get(),
        "the panels were folded before"
    );
}

#[test]
fn alt_t_l_and_r_cycle_the_mode_locale_and_direction_back_to_the_previews_own() {
    let mut workshop = Workshop::open(entries());
    let locales = locales(workshop.state());
    assert!(locales.contains(&telar::locale_tag!("ar")));
    for locale in &locales {
        workshop.alt('l');
        assert_eq!(workshop.settings().locale.as_ref(), Some(locale));
    }
    workshop.alt('l');
    assert_eq!(workshop.settings().locale, None);

    for direction in [Some(Direction::Ltr), Some(Direction::Rtl), None] {
        workshop.alt('r');
        assert_eq!(workshop.settings().direction, direction);
    }

    for (id, scheme) in [
        ("paper", Some(ColorScheme::Light)),
        ("ink", Some(ColorScheme::Dark)),
        ("sepia", None),
    ] {
        let mode = telar::register_mode(id, || {});
        if let Some(scheme) = scheme {
            telar::set_mode_scheme(&mode, scheme);
        }
    }
    for mode in [
        ModeChoice::Light,
        ModeChoice::Dark,
        ModeChoice::Named("sepia".into()),
        ModeChoice::System,
    ] {
        workshop.alt('t');
        assert_eq!(workshop.settings().mode, mode);
    }
}

#[test]
fn alt_zoom_keys_step_the_zoom_and_alt_0_fits_it_again() {
    let mut workshop = Workshop::open(entries());
    workshop.alt('=');
    assert_eq!(workshop.settings().zoom, Zoom::Percent(150));
    workshop.alt_shift('+');
    assert_eq!(workshop.settings().zoom, Zoom::Percent(200));
    workshop.alt('-');
    workshop.alt('-');
    assert_eq!(workshop.settings().zoom, Zoom::Percent(100));
    workshop.alt('0');
    assert_eq!(workshop.settings().zoom, Zoom::Fit);
}

#[test]
fn alt_g_shows_the_grid_and_alt_shift_g_the_rulers() {
    let mut workshop = Workshop::open(entries());
    workshop.alt('g');
    assert!(workshop.settings().grid && !workshop.settings().rulers);
    workshop.alt_shift('g');
    assert!(workshop.settings().rulers);
    workshop.alt('g');
    assert!(!workshop.settings().grid && workshop.settings().rulers);
}

#[test]
fn alt_m_and_alt_o_show_the_measure_and_the_outline_over_what_is_inspected() {
    let mut workshop = Workshop::open(entries());
    let inspection = workshop.state().inspection();
    workshop.alt('m');
    assert!(inspection.measure().get() && !inspection.outline().get());
    workshop.alt('o');
    assert!(inspection.outline().get());
    workshop.alt('m');
    assert!(!inspection.measure().get() && inspection.outline().get());
}

#[test]
fn alt_shift_r_remounts_and_alt_r_alone_does_not() {
    let mut workshop = Workshop::open(entries());
    workshop.alt('r');
    assert_eq!(workshop.state().remounts(), 0);
    workshop.alt_shift('r');
    assert_eq!(workshop.state().remounts(), 1);
}

#[test]
fn slash_and_mod_k_open_the_command_menu_without_typing_into_it() {
    let mut workshop = Workshop::open(entries());
    workshop.type_text("/");
    assert_eq!(workshop.dialogs(), ["Command menu"]);
    assert!(
        workshop.draws("Inputs/Checkbox / Checked") && !workshop.draws("No results"),
        "the command menu opens on the whole list: {:?}",
        texts(&workshop.tree)
    );
    workshop.key(NamedKey::Escape);
    assert!(workshop.dialogs().is_empty());

    let ctrl = ModifiersState {
        is_ctrl: true,
        ..ModifiersState::default()
    };
    let command = ModifiersState {
        is_meta: true,
        ..ModifiersState::default()
    };
    for (convention, primary, other) in [
        (KeyboardConvention::Pc, ctrl, command),
        (KeyboardConvention::Mac, command, ctrl),
    ] {
        telar::backend::set_surface_conventions(telar::SurfaceConventions {
            keyboard: convention,
            ..telar::SurfaceConventions::default()
        });
        workshop.press(Key::Char('k'), other);
        assert!(
            workshop.dialogs().is_empty(),
            "{convention:?}: Mod is not {other:?}"
        );
        workshop.press(Key::Char('k'), primary);
        assert_eq!(workshop.dialogs(), ["Command menu"], "{convention:?}");
        workshop.key(NamedKey::Escape);
    }
}

#[test]
fn the_find_trigger_opens_the_command_menu() {
    let mut workshop = Workshop::open(entries());
    workshop.click(Role::Button, "Find a preview or command in Workshop");
    assert_eq!(workshop.dialogs(), ["Command menu"]);
}

#[test]
fn the_command_menu_lists_every_preview_then_every_command_with_its_keys() {
    let mut workshop = Workshop::open(entries());
    workshop.type_text("/");
    for shown in [
        "Previews",
        "Inputs/Button / Primary",
        "Inputs/Button / Secondary",
        "Navigate",
        "Next preview",
        "Alt+↓",
    ] {
        assert!(
            workshop.draws(shown),
            "{shown}: {:?}",
            texts(&workshop.tree)
        );
    }
    workshop.type_text("find a preview");
    assert!(
        workshop.draws("No results"),
        "the menu does not list the command that opens it"
    );
}

#[test]
fn the_arrows_walk_the_command_menu_and_enter_runs_what_the_cursor_is_on() {
    let mut workshop = Workshop::open(entries());
    workshop.type_text("/");
    workshop.key(NamedKey::ArrowDown);
    workshop.key(NamedKey::ArrowDown);
    workshop.key(NamedKey::ArrowUp);
    workshop.key(NamedKey::Enter);
    assert_eq!(workshop.selected(), "button--secondary");
    assert!(workshop.dialogs().is_empty(), "running a command closes it");
}

#[test]
fn typing_in_the_command_menu_finds_a_preview_or_a_command() {
    let mut workshop = Workshop::open(entries());
    workshop.type_text("/");
    workshop.type_text("checked");
    workshop.key(NamedKey::Enter);
    assert_eq!(workshop.selected(), "checkbox--checked");

    workshop.type_text("/");
    workshop.type_text("hide the grid");
    workshop.key(NamedKey::Enter);
    assert!(workshop.settings().grid);
}

#[test]
fn question_mark_lists_every_shortcut_on_its_caps() {
    let mut workshop = Workshop::open(entries());
    workshop.type_text("?");
    assert_eq!(workshop.dialogs(), ["Keyboard shortcuts"]);
    for shown in [
        "Navigate",
        "View",
        "Canvas",
        "Next preview",
        "Fullscreen canvas",
        "Remount",
        "Alt",
        "Shift",
        "↓",
        "/",
        "?",
    ] {
        assert!(
            workshop.draws(shown),
            "{shown}: {:?}",
            texts(&workshop.tree)
        );
    }
    workshop.key(NamedKey::Escape);
    assert!(workshop.dialogs().is_empty());
}

#[test]
fn shortcuts_wait_while_the_shortcuts_overlay_is_open() {
    let mut workshop = Workshop::open(entries());
    workshop.type_text("?");
    workshop.alt_arrow(NamedKey::ArrowDown);
    assert_eq!(workshop.selected(), "button--primary");
}

/// What a key types is the field's, and any other shortcut runs with the caret in one.
#[test]
fn a_shortcut_nothing_types_runs_while_a_field_in_the_chrome_has_the_caret() {
    let mut workshop = Workshop::open(entries());
    workshop.state().focus_search();
    settle(&workshop.tree);
    assert!(focus::text_entry_focused());
    workshop.type_text("/?");
    assert!(workshop.dialogs().is_empty());
    assert!(
        workshop.state().search().get().contains("/?"),
        "the field takes what it is typed"
    );
    workshop.state().search().set(String::new());
    workshop.alt_arrow(NamedKey::ArrowDown);
    assert_eq!(workshop.selected(), "button--secondary");
    workshop.press(
        Key::Char('k'),
        ModifiersState {
            is_ctrl: true,
            ..ModifiersState::default()
        },
    );
    assert_eq!(workshop.dialogs(), ["Command menu"]);
}

#[test]
fn a_field_inside_the_canvas_keeps_what_it_types() {
    let mut workshop = Workshop::open(vec![
        PreviewEntry::new("form--field", "form", "Field", field).layout(Layout::Fullscreen),
        PreviewEntry::new("form--other", "form", "Other", blank),
    ]);
    let stage = workshop.below_header();
    workshop.click_at(stage.0, stage.1);
    assert!(
        focus::text_entry_focused(),
        "the field inside the canvas has the caret"
    );
    workshop.type_text("?/");
    assert!(workshop.dialogs().is_empty());
    assert!(workshop.draws("?/"), "{:?}", texts(&workshop.tree));
    workshop.alt('g');
    assert!(!workshop.settings().grid, "a character with Alt is typed");
    workshop.alt_arrow(NamedKey::ArrowDown);
    assert_eq!(workshop.selected(), "form--other");
}

/// Three folders in a column, each stepped with Alt and the vertical arrows.
fn folders(_: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let folders = signal(vec!["Inbox", "Drafts", "Sent"]);
    let items = markup(move |list| {
        MarkupEach::each(
            list,
            move || folders.get(),
            |folder: &&'static str| *folder,
            |row, folder| {
                MarkupCall::call(row, folder.peek(), |folder| {
                    let name = Text::declaring(
                        move || folder.to_string(),
                        LayoutStyle::new(),
                        |text| text,
                    )?;
                    Ok(box_item(name))
                })
            },
            0.0,
        )
    });
    reorderable(
        ReorderableProps::props()
            .label("Folders")
            .children(items)
            .on_move(move |from, to| {
                folders.update(|folders| {
                    telar::apply_move(folders, from, to);
                });
            })
            .build(),
    )
}

fn folder_entries() -> Vec<PreviewEntry> {
    vec![
        PreviewEntry::new("list--folders", "list", "Folders", folders).title("Collections/List"),
        PreviewEntry::new("list--empty", "list", "Empty", blank).title("Collections/List"),
        PreviewEntry::new("tile--plain", "tile", "Plain", blank).title("Layout/Tile"),
    ]
}

impl Workshop {
    /// The folders' names in the order a reader meets them, in the list called "Folders".
    fn folders(&self) -> Vec<String> {
        let nodes = self.nodes();
        let list = nodes
            .iter()
            .position(|node| node.role == Role::List && node.name == "Folders")
            .expect("the list of folders");
        nodes
            .iter()
            .filter(|node| node.role == Role::ListItem && node.parent == Some(list))
            .map(|node| node.name.clone())
            .collect()
    }
}

#[test]
fn alt_arrows_step_a_reorderable_in_the_canvas_and_walk_the_previews_with_what_it_leaves() {
    let mut workshop = Workshop::open(folder_entries());
    workshop.click(Role::ListItem, "Inbox");
    workshop.alt_arrow(NamedKey::ArrowDown);
    assert_eq!(workshop.folders(), ["Drafts", "Inbox", "Sent"]);
    assert_eq!(
        workshop.selected(),
        "list--folders",
        "the list in the canvas took the key"
    );
    workshop.alt_arrow(NamedKey::ArrowUp);
    assert_eq!(workshop.folders(), ["Inbox", "Drafts", "Sent"]);
    assert_eq!(workshop.selected(), "list--folders");

    workshop.alt_arrow(NamedKey::ArrowRight);
    assert_eq!(
        workshop.selected(),
        "tile--plain",
        "a column leaves the horizontal arrows to the workshop"
    );
}

#[test]
fn alt_arrows_walk_the_previews_once_the_keyboard_leaves_the_canvas() {
    let mut workshop = Workshop::open(folder_entries());
    workshop.click(Role::ListItem, "Inbox");
    workshop.press(
        Key::Named(NamedKey::Tab),
        ModifiersState {
            is_shift: true,
            ..ModifiersState::default()
        },
    );
    assert!(!focus::text_entry_focused());
    workshop.alt_arrow(NamedKey::ArrowDown);
    assert_eq!(workshop.selected(), "list--empty");
}

#[test]
fn a_chord_names_one_action_whatever_the_case_of_its_letter() {
    assert_eq!(
        action_for(Key::Char('S'), alt(false)),
        Some(Action::ToggleSidebar)
    );
    assert_eq!(action_for(Key::Char('R'), alt(true)), Some(Action::Remount));
    assert_eq!(action_for(Key::Char('s'), ModifiersState::default()), None);
    assert_eq!(
        action_for(
            Key::Char('s'),
            ModifiersState {
                is_alt: true,
                is_ctrl: true,
                ..ModifiersState::default()
            }
        ),
        None,
        "Ctrl or the command key with Alt is not a workshop chord"
    );
}

#[test]
fn every_action_has_a_chord_that_runs_it() {
    telar::backend::set_surface_conventions(telar::SurfaceConventions {
        keyboard: KeyboardConvention::Pc,
        ..telar::SurfaceConventions::default()
    });
    for action in Action::all() {
        for chord in chords_of(action) {
            assert_eq!(
                action_for(chord.key().clone(), chord.modifiers(KeyboardConvention::Pc)),
                Some(action),
                "{chord:?} runs {action:?}"
            );
        }
    }
}

/// The action a press of `key` with `modifiers` held runs, as the keyboard reports it with no unmodified key.
fn action_for(key: Key, modifiers: ModifiersState) -> Option<Action> {
    action_on(KeyPress::typed(key).with_modifiers(modifiers))
}

fn chord_action(key: char, unmodified: Option<char>, modifiers: ModifiersState) -> Option<Action> {
    action_on(
        KeyPress::typed(Key::Char(key))
            .with_modifiers(modifiers)
            .with_unmodified(unmodified.map(Key::Char)),
    )
}

/// The action `press` runs in a window every action is bound on, on a PC.
fn action_on(press: KeyPress) -> Option<Action> {
    reset_layout_runtime();
    focus::clear();
    telar::backend::set_surface_conventions(telar::SurfaceConventions {
        keyboard: KeyboardConvention::Pc,
        ..telar::SurfaceConventions::default()
    });
    let ran = Rc::new(Cell::new(None));
    let sink = Rc::clone(&ran);
    let mut tree = mount(
        || {
            let window = StyledContainer::new(
                LayoutStyle::new(),
                |_| telar::RectStyle::default(),
                Vec::new(),
            )
            .expect("a box");
            box_item(
                window.commands(commands(CommandScope::Surface, move |action| {
                    sink.set(Some(action))
                })),
            )
        },
        10,
        10,
    );
    route(&mut tree, &Event::KeyPressed(press));
    ran.get()
}

/// The shortcuts of `action`, those shown nowhere among them.
fn chords_of(action: Action) -> Vec<telar::Chord> {
    let keys = action.keys().into_iter().chain(action.unlisted_keys());
    keys.filter_map(|keys| keys.chord().cloned()).collect()
}

/// Option+T types `†` on macOS, so the chord has to be matched on the key the press makes with no modifier.
#[test]
fn an_option_chord_composed_into_another_character_still_runs() {
    assert_eq!(
        chord_action('†', Some('t'), alt(false)),
        Some(Action::CycleMode),
        "Alt+T on a keyboard that composes it"
    );
    assert_eq!(
        chord_action('œ', Some('q'), alt(false)),
        None,
        "a composed key whose plain key is no chord is none"
    );
    assert_eq!(
        chord_action('t', None, alt(false)),
        Some(Action::CycleMode),
        "a backend with no unmodified key falls back to the key itself"
    );
}

#[test]
fn a_symbol_shift_types_is_not_the_one_under_it() {
    let shift = ModifiersState {
        is_shift: true,
        ..ModifiersState::default()
    };
    assert_eq!(chord_action('?', Some('/'), shift), Some(Action::Shortcuts));
    assert_eq!(
        chord_action('/', Some('/'), ModifiersState::default()),
        Some(Action::Find)
    );
}

#[test]
fn a_shortcut_that_changes_the_preview_announces_it_through_the_canvas_title() {
    let mut workshop = Workshop::open(entries());
    let announced = |workshop: &Workshop| {
        workshop
            .nodes()
            .into_iter()
            .filter(|node| node.role == Role::Status)
            .map(|node| node.name)
            .collect::<Vec<_>>()
    };
    assert!(announced(&workshop).contains(&"Inputs/Button / Primary".to_string()));
    workshop.alt_arrow(NamedKey::ArrowDown);
    assert!(announced(&workshop).contains(&"Inputs/Button / Secondary".to_string()));
}

#[test]
fn every_chord_the_keymap_answers_is_kept_from_the_host() {
    let workshop = Workshop::open(entries());
    let kept = workshop.runtime.consumed_keys().commands;
    let convention = telar::keyboard_convention();
    for action in Action::all() {
        for chord in chords_of(action) {
            assert!(
                kept.contains(chord.consumed_keys(convention)),
                "{action:?} on {}",
                chord.text(convention)
            );
        }
    }
    let alt = telar::ChordModifiers::ALT;
    assert!(
        kept.contains(ConsumedKeys::ARROW_LEFT.chord(alt)),
        "Alt+← goes back no more"
    );
    assert!(
        kept.contains(ConsumedKeys::character('1').chord(alt)),
        "nor does Alt+1 switch tabs"
    );
    assert!(
        !kept
            .intersects(ConsumedKeys::PAGE_UP.chord(alt) | ConsumedKeys::character('q').chord(alt)),
        "a chord no action names stays the host's"
    );
}

#[test]
fn the_host_keeps_no_chord_that_would_run_nothing() {
    let mut workshop = Workshop::open(entries());
    workshop.type_text("?");
    assert_eq!(
        workshop.runtime.consumed_keys().commands,
        ConsumedKeys::character('?'),
        "while the shortcuts overlay is open only `?` runs"
    );
    workshop.type_text("?");
    workshop.type_text("/");
    assert!(workshop.dialogs().len() == 1, "the command menu is open");
    assert_eq!(
        workshop.runtime.consumed_keys().commands,
        ConsumedKeys::EMPTY
    );
    workshop.key(NamedKey::Escape);
    assert!(!workshop.runtime.consumed_keys().commands.is_empty());
    workshop.state().focus_search();
    settle(&workshop.tree);
    let kept = workshop.runtime.consumed_keys().commands;

    assert!(
        kept.contains(ConsumedKeys::character('k').chord(telar::ChordModifiers::CTRL)),
        "a field in the chrome has the caret"
    );
    assert!(
        !kept.contains(ConsumedKeys::character('?')),
        "which types it"
    );
}

fn grouped_entries() -> Vec<PreviewEntry> {
    let names: [&'static str; 30] = std::array::from_fn(|at| -> &'static str {
        Box::leak(format!("Variant {at:02}").into_boxed_str())
    });
    let mut entries = entries();
    entries.extend(
        names.map(|name| PreviewEntry::new(name, "table", name, blank).title("Collections/Table")),
    );
    entries
        .push(PreviewEntry::new("dialog--open", "dialog", "Open", blank).title("Overlays/Dialog"));
    entries
}

impl Workshop {
    fn row(&self, name: &str) -> Option<AccessNode> {
        self.nodes()
            .into_iter()
            .find(|node| node.role == Role::Button && node.name == name)
    }

    fn is_open(&self, group: &str) -> bool {
        self.row(group)
            .unwrap_or_else(|| panic!("no group named {group:?}"))
            .expanded
            .expect("a group says whether it is open")
    }

    fn choose(&mut self, typed: &str) {
        self.type_text("/");
        self.type_text(typed);
        self.key(NamedKey::Enter);
        settle(&self.tree);
    }
}

/// A preview chosen anywhere but in the list shows in it: the groups it is in open and its row comes into view, while the other groups stay as they were left.
#[test]
fn a_preview_chosen_from_the_command_menu_or_a_chord_shows_in_the_list() {
    let mut workshop = Workshop::open(grouped_entries());
    workshop.state().select("button--primary");
    settle(&workshop.tree);
    assert!(workshop.is_open("Inputs") && !workshop.is_open("Collections"));
    assert!(!workshop.is_open("Overlays"));

    workshop.choose("Variant 29");
    assert_eq!(workshop.selected(), "Variant 29");
    let row = workshop.row("Variant 29").expect("its groups opened");
    assert!(
        row.rect.y >= 0.0 && row.rect.y + row.rect.height <= HEIGHT as f32,
        "its row is scrolled to: {:?}",
        row.rect
    );
    assert!(!workshop.is_open("Overlays"), "no other group opened");

    workshop.click(Role::Button, "Inputs");
    workshop.alt_arrow(NamedKey::ArrowDown);
    assert_eq!(workshop.selected(), "button--primary");
    assert!(workshop.row("Primary").is_some(), "a chord opens them too");
}

/// Shutting the groups over the preview shown is the person's: nothing but choosing a preview there opens them again.
#[test]
fn a_group_shut_over_the_preview_shown_stays_shut_until_one_in_it_is_chosen() {
    let mut workshop = Workshop::open(grouped_entries());
    workshop.state().select("button--primary");
    settle(&workshop.tree);
    workshop.click(Role::Button, "Inputs");
    workshop.choose("Dialog Open");
    assert_eq!(workshop.selected(), "dialog--open");
    assert!(!workshop.is_open("Inputs"));
    workshop.choose("Inputs Button Primary");
    assert!(workshop.row("Primary").is_some());
    workshop.click(Role::Button, "Inputs");
    workshop.choose("Inputs Button Primary");
    assert!(
        workshop.row("Primary").is_some(),
        "choosing the one shown already shows it too"
    );
}
