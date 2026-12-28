//! The workshop's keyboard: the shortcuts it answers anywhere, the command menu that finds every preview and runs every command, and the `?` overlay listing the shortcuts.
//!
//! Its chords hold Alt, so they never meet the devtools' Ctrl+Shift ones. A key reaches the focused control first, in the canvas or in the chrome around it, and a shortcut runs only on a key that control does not keep, so a control that takes an Alt chord keeps it: Alt+← steps a focused slider in a side panel rather than going to the previous preview. None fires while a text entry has the caret, in the chrome or inside a canvas: the keys are the field's. What it answers is declared on the shell's shortcut table, so a host that shares the keyboard, a browser drawing the workshop as a page, keeps those chords from its own commands.

telar::rsx_modules!();

mod commands;

use std::cell::Cell;
use std::rc::Rc;

use telar::preview::PreviewEntry;
use telar::{
    Chord, CommandSet, Commands, ConsumedKeys, DeclaredCommand, Direction, LayoutError, LayoutItem,
    RwSignal, focus, signal,
};

use self::help::{HelpProps, help};
use crate::canvas_toolbar::locales;
use crate::settings::{Zoom, mode_choices};
use crate::sidebar::listed;
use crate::state::{PanelPosition, ViewMode, WorkshopState};
use crate::strings::{
    self, CYCLE_DIRECTION, CYCLE_LOCALE, CYCLE_MODE, FIND, FULLSCREEN, GROUP_CANVAS,
    GROUP_NAVIGATE, GROUP_VIEW, KEYBOARD_SHORTCUTS, MOVE_PANELS, NEXT_COMPONENT, NEXT_PREVIEW,
    PREVIOUS_COMPONENT, PREVIOUS_PREVIEW, REMOUNT, SEARCH, SHOW_CANVAS, SHOW_DOCS, SHOW_MATRIX,
    TOGGLE_GRID, TOGGLE_MEASURE, TOGGLE_OUTLINE, TOGGLE_PANELS, TOGGLE_RULERS, TOGGLE_SIDEBAR,
    ZOOM_IN, ZOOM_OUT, ZOOM_RESET,
};

/// Something the workshop does on a shortcut, from the command menu or both, listed there and in the shortcuts overlay in this order.
///
/// `ZoomIn` also answers `+`, which a layout that needs Shift for it reports as itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Commands)]
#[commands(name = "workshop")]
pub(crate) enum Action {
    #[command(
        label = strings::text(FIND),
        group = strings::text(GROUP_NAVIGATE),
        keys("/", "Mod+K")
    )]
    Find,
    #[command(
        label = strings::text(KEYBOARD_SHORTCUTS),
        group = strings::text(GROUP_NAVIGATE),
        keys("?")
    )]
    Shortcuts,
    #[command(
        label = strings::text(PREVIOUS_PREVIEW),
        group = strings::text(GROUP_NAVIGATE),
        keys("Alt+↑")
    )]
    PreviousPreview,
    #[command(
        label = strings::text(NEXT_PREVIEW),
        group = strings::text(GROUP_NAVIGATE),
        keys("Alt+↓")
    )]
    NextPreview,
    #[command(
        label = strings::text(PREVIOUS_COMPONENT),
        group = strings::text(GROUP_NAVIGATE),
        keys("Alt+←")
    )]
    PreviousComponent,
    #[command(
        label = strings::text(NEXT_COMPONENT),
        group = strings::text(GROUP_NAVIGATE),
        keys("Alt+→")
    )]
    NextComponent,
    #[command(label = strings::text(SEARCH), group = strings::text(GROUP_NAVIGATE))]
    Search,
    #[command(label = strings::text(SHOW_CANVAS), group = strings::text(GROUP_VIEW), keys("Alt+1"))]
    ShowCanvas,
    #[command(label = strings::text(SHOW_MATRIX), group = strings::text(GROUP_VIEW), keys("Alt+2"))]
    ShowMatrix,
    #[command(label = strings::text(SHOW_DOCS), group = strings::text(GROUP_VIEW), keys("Alt+3"))]
    ShowDocs,
    #[command(
        label = strings::text(TOGGLE_SIDEBAR),
        group = strings::text(GROUP_VIEW),
        keys("Alt+S")
    )]
    ToggleSidebar,
    #[command(
        label = strings::text(TOGGLE_PANELS),
        group = strings::text(GROUP_VIEW),
        keys("Alt+A")
    )]
    TogglePanels,
    #[command(label = strings::text(MOVE_PANELS), group = strings::text(GROUP_VIEW), keys("Alt+D"))]
    MovePanels,
    #[command(label = strings::text(FULLSCREEN), group = strings::text(GROUP_VIEW), keys("Alt+F"))]
    Fullscreen,
    #[command(
        label = strings::text(CYCLE_MODE),
        group = strings::text(GROUP_CANVAS),
        keys("Alt+T")
    )]
    CycleMode,
    #[command(
        label = strings::text(CYCLE_LOCALE),
        group = strings::text(GROUP_CANVAS),
        keys("Alt+L")
    )]
    CycleLocale,
    #[command(
        label = strings::text(CYCLE_DIRECTION),
        group = strings::text(GROUP_CANVAS),
        keys("Alt+R")
    )]
    CycleDirection,
    #[command(
        label = strings::text(ZOOM_IN),
        group = strings::text(GROUP_CANVAS),
        keys("Alt+="),
        unlisted("Alt++", "Alt+NumAdd")
    )]
    ZoomIn,
    #[command(
        label = strings::text(ZOOM_OUT),
        group = strings::text(GROUP_CANVAS),
        keys("Alt+-"),
        unlisted("Alt+NumSubtract")
    )]
    ZoomOut,
    #[command(
        label = strings::text(ZOOM_RESET),
        group = strings::text(GROUP_CANVAS),
        keys("Alt+0")
    )]
    ZoomReset,
    #[command(
        label = strings::text(TOGGLE_GRID),
        group = strings::text(GROUP_CANVAS),
        keys("Alt+G")
    )]
    ToggleGrid,
    #[command(
        label = strings::text(TOGGLE_RULERS),
        group = strings::text(GROUP_CANVAS),
        keys("Alt+Shift+G")
    )]
    ToggleRulers,
    #[command(
        label = strings::text(TOGGLE_MEASURE),
        group = strings::text(GROUP_CANVAS),
        keys("Alt+M")
    )]
    ToggleMeasure,
    #[command(
        label = strings::text(TOGGLE_OUTLINE),
        group = strings::text(GROUP_CANVAS),
        keys("Alt+O")
    )]
    ToggleOutline,
    #[command(
        label = strings::text(REMOUNT),
        group = strings::text(GROUP_CANVAS),
        keys("Alt+Shift+R")
    )]
    Remount,
}

impl Action {
    fn bindings(self) -> impl Iterator<Item = Chord> {
        let keys = self.keys().into_iter().chain(self.unlisted_keys());
        keys.filter_map(|keys| keys.chord().cloned())
    }
}

/// The actions under the heading each is listed under, both in order.
fn grouped() -> Vec<(String, Vec<Action>)> {
    let mut groups: Vec<(String, Vec<Action>)> = Vec::new();
    for action in Action::all() {
        let heading = action.group().unwrap_or_default();
        match groups.iter_mut().find(|(listed, _)| *listed == heading) {
            Some((_, actions)) => actions.push(action),
            None => groups.push((heading, vec![action])),
        }
    }
    groups
}

/// The action the key being pressed runs.
fn pressed_action() -> Option<Action> {
    let bindings = Action::all()
        .into_iter()
        .flat_map(|action| action.bindings().map(move |chord| (chord, action)));
    telar::peek_key_press()?.first_match(bindings, telar::keyboard_convention())
}

/// What a row of the command menu runs, which the menu tells its `on_activate`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Command {
    /// Selects the preview of this id.
    Preview(&'static str),
    Run(Action),
}

/// What runs the workshop's actions, and the command menu and shortcuts overlay it opens. A cheap handle: clones share one.
#[derive(Clone)]
pub(crate) struct Keymap {
    state: WorkshopState,
    commands: RwSignal<bool>,
    shortcuts: RwSignal<bool>,
    /// Whether the sidebar was open and the panels folded before the canvas went fullscreen, to put them back as they were.
    before_fullscreen: Rc<Cell<Option<(bool, bool)>>>,
}

impl Keymap {
    pub(crate) fn new(state: &WorkshopState) -> Self {
        Self {
            state: state.clone(),
            commands: signal(false),
            shortcuts: signal(false),
            before_fullscreen: Rc::default(),
        }
    }

    /// The command menu and the shortcuts overlay, each drawn over the workshop while open, for the shell to place.
    pub(crate) fn overlays(&self) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> {
        let shortcuts = help(HelpProps::props().open(self.shortcuts).build())?;
        Ok(vec![commands::menu(self)?, shortcuts])
    }

    /// Runs the action the key being pressed names, and answers whether there was one. Nothing runs while a text entry has the caret, nor while the command menu is open; while the shortcuts overlay is, only `?` does, closing it.
    pub(crate) fn on_key(&self) -> bool {
        if focus::text_entry_focused() || self.commands.peek() {
            return false;
        }
        let Some(action) = pressed_action() else {
            return false;
        };
        if self.shortcuts.peek() && action != Action::Shortcuts {
            return false;
        }
        self.run(action);
        true
    }

    /// The keys and chords [`on_key`](Self::on_key) answers now, which a host sharing the keyboard keeps from its own commands (Alt with an arrow going through its history, Alt with a digit switching its tabs): none while a text entry has the caret or the command menu is open, and only `?` while the shortcuts overlay is.
    pub(crate) fn shortcut_keys(&self) -> ConsumedKeys {
        if focus::text_entry_focused() || self.commands.peek() {
            return ConsumedKeys::EMPTY;
        }
        let convention = telar::keyboard_convention();
        Action::all()
            .into_iter()
            .filter(|action| !self.shortcuts.peek() || *action == Action::Shortcuts)
            .flat_map(Action::bindings)
            .fold(ConsumedKeys::EMPTY, |keys, chord| {
                keys | chord.consumed_keys(convention)
            })
    }

    pub(crate) fn run(&self, action: Action) {
        let state = &self.state;
        let settings = state.canvas_settings();
        match action {
            Action::Find => self.commands.set(true),
            Action::Shortcuts => self.shortcuts.update(|open| *open = !*open),
            Action::PreviousPreview => self.step_preview(-1),
            Action::NextPreview => self.step_preview(1),
            Action::PreviousComponent => self.step_component(-1),
            Action::NextComponent => self.step_component(1),
            Action::Search => state.focus_search(),
            Action::ShowCanvas => state.view().set(ViewMode::Canvas),
            Action::ShowMatrix => state.view().set(ViewMode::Matrix),
            Action::ShowDocs => state.view().set(ViewMode::Docs),
            Action::ToggleSidebar => state.sidebar().toggle(),
            Action::TogglePanels => state.panel_collapsed().update(|folded| *folded = !*folded),
            Action::MovePanels => state.panel_position().update(|position| {
                *position = match position {
                    PanelPosition::Bottom => PanelPosition::Right,
                    PanelPosition::Right => PanelPosition::Bottom,
                }
            }),
            Action::Fullscreen => self.toggle_fullscreen(),
            Action::CycleMode => {
                let choices = mode_choices();
                settings.update(|settings| {
                    settings.mode =
                        cycle(&choices, &Some(settings.mode.clone())).unwrap_or_default();
                });
            }
            Action::CycleLocale => {
                let locales = locales(state);
                settings.update(|settings| settings.locale = cycle(&locales, &settings.locale));
            }
            Action::CycleDirection => settings.update(|settings| {
                settings.direction = cycle(&[Direction::Ltr, Direction::Rtl], &settings.direction)
            }),
            Action::ZoomIn => settings.update(|settings| settings.zoom = settings.zoom.zoomed_in()),
            Action::ZoomOut => {
                settings.update(|settings| settings.zoom = settings.zoom.zoomed_out())
            }
            Action::ZoomReset => settings.update(|settings| settings.zoom = Zoom::Fit),
            Action::ToggleGrid => settings.update(|settings| settings.grid = !settings.grid),
            Action::ToggleRulers => settings.update(|settings| settings.rulers = !settings.rulers),
            Action::ToggleMeasure => state.inspection().measure().update(|on| *on = !*on),
            Action::ToggleOutline => state.inspection().outline().update(|on| *on = !*on),
            Action::Remount => state.remount(),
        }
    }

    fn run_command(&self, command: Command) {
        match command {
            Command::Preview(id) => {
                self.state.select(id);
            }
            Command::Run(action) => self.run(action),
        }
    }

    /// The previews as the sidebar lists them now, narrowed by its search.
    fn listed(&self) -> Vec<PreviewEntry> {
        self.state
            .search()
            .peek_with(|query| listed(self.state.entries(), query))
    }

    /// Selects the preview `delta` rows from the selected one, staying at either end.
    fn step_preview(&self, delta: isize) {
        let listed = self.listed();
        let selected = self.state.selection().peek();
        let at = listed
            .iter()
            .position(|entry| selected.as_deref() == Some(entry.id));
        if let Some(entry) = stepped(&listed, at, delta) {
            self.state.select(entry.id);
        }
    }

    /// Selects the first preview of the component `delta` components from the selected one's, as the sidebar lists them.
    fn step_component(&self, delta: isize) {
        let mut firsts: Vec<PreviewEntry> = Vec::new();
        for entry in self.listed() {
            if !firsts.iter().any(|first| same_component(first, &entry)) {
                firsts.push(entry);
            }
        }
        let selection = self.state.selection().peek();
        let selected = self
            .state
            .entries()
            .iter()
            .find(|entry| selection.as_deref() == Some(entry.id))
            .copied();
        let at = firsts
            .iter()
            .position(|first| selected.is_some_and(|entry| same_component(first, &entry)));
        if let Some(entry) = stepped(&firsts, at, delta) {
            self.state.select(entry.id);
        }
    }

    /// Folds the sidebar and the panels away, or puts them back as they were.
    fn toggle_fullscreen(&self) {
        let (sidebar, panels) = (self.state.sidebar_open(), self.state.panel_collapsed());
        let (shown_sidebar, shown_panels) = if !sidebar.peek() && panels.peek() {
            self.before_fullscreen.take().unwrap_or((true, false))
        } else {
            self.before_fullscreen
                .set(Some((sidebar.peek(), panels.peek())));
            (false, true)
        };
        sidebar.set(shown_sidebar);
        panels.set(shown_panels);
    }
}

fn same_component(a: &PreviewEntry, b: &PreviewEntry) -> bool {
    a.package == b.package && a.title == b.title
}

/// The item `delta` places from `at` in `items`, staying at either end; from no item, the first going forwards and the last going back.
fn stepped<T>(items: &[T], at: Option<usize>, delta: isize) -> Option<&T> {
    let last = items.len().checked_sub(1)?;
    let to = match at {
        Some(at) => at.saturating_add_signed(delta).min(last),
        None if delta > 0 => 0,
        None => last,
    };
    items.get(to)
}

/// The option after `current` in `options`, or none after the last, so cycling comes back to leaving the setting to the preview. A value `options` does not hold moves to the first.
fn cycle<T: Clone + PartialEq>(options: &[T], current: &Option<T>) -> Option<T> {
    match current
        .as_ref()
        .and_then(|current| options.iter().position(|option| option == current))
    {
        Some(at) => options.get(at + 1).cloned(),
        None => options.first().cloned(),
    }
}

#[cfg(test)]
#[path = "keymap.test.rs"]
mod tests;
