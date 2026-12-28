//! Window-management actions UI code enqueues and the runner applies.

/// A window-management action requested by UI code (a custom title bar's buttons) and applied by the runner to the OS window after event dispatch. Enqueued via [`push_window_command`] and drained via [`take_window_commands`]; kept as data (rather than direct `Window` calls) because widget closures run deep in the tree walk with no access to the platform window.
#[derive(Debug, Clone, PartialEq)]
pub enum WindowCommand {
    /// Begin an OS-driven interactive move (drag the window by its title bar). Must originate from a pointer-press handler so the platform can latch onto the in-progress drag.
    Drag,
    /// Begin an OS-driven interactive resize pulling the given edge, for a window drawn without decorations. Like [`Drag`](Self::Drag), it must originate from a pointer-press handler.
    DragResize(crate::WindowEdge),
    /// Show or hide the title bar and borders the window system draws, for an app that draws its own while it does.
    SetDecorations(bool),
    /// Minimize the window to the taskbar/dock.
    Minimize,
    /// Toggle between maximized and restored.
    ToggleMaximize,
    /// Explicitly set the maximized state.
    SetMaximized(bool),
    /// Close the window (and, for a single-window app, exit the app), asking nobody: what asks first is whoever pushes it.
    Close,
    /// Whether the app has [unsaved work](crate::Window::hold_unload), for a platform that ends it without asking it.
    HoldUnload(bool),
    /// Whether the app has [something to go back from](crate::Window::set_back_handled): an overlay to close, or an entry beneath the one shown.
    SetBackHandled(bool),
    /// Update the OS window title.
    SetTitle(String),
    /// Bring the window to the front and give it input focus. Honored where the window manager allows programmatic activation (some Wayland compositors ignore it).
    Focus,
    /// Set the pointer shape. Pushed from a hover handler, which is why it is a command rather than a property: the widget under the pointer decides, and it changes many times per second.
    SetCursor(crate::Cursor),
    /// Move the platform's history: the step the app took, and where it now stands. Queued by [`report_location_history`](crate::report_location_history) and carried out by the surface's [`LocationSource`](crate::LocationSource), which is why it travels with the other window commands: the app moves inside a widget closure, and only the runner holds the source.
    Navigate(crate::HistoryUpdate),
    /// Start an OS drag from the pointer stroke under way. Answered by [`Event::DragEnded`](crate::Event::DragEnded) on this surface, `NotStarted` included.
    StartDrag(crate::OutgoingDrag),
    /// Take a drop at the point the [`Event::DragOver`](crate::Event::DragOver) being handled names.
    AcceptDrop(crate::DropAnswer),
    /// Show or hide the picture following this process's drag, for a target that draws its own preview.
    ShowDragIcon(bool),
}

impl WindowCommand {
    /// Whether it starts or answers a drag, or shows the picture following one: the window's wherever in it the drag began or hovers, so whoever draws a surface inside another's window hands these on while it dispatches the event that asked.
    pub fn is_about_drags(&self) -> bool {
        match self {
            Self::StartDrag(_) | Self::AcceptDrop(_) | Self::ShowDragIcon(_) => true,
            Self::Drag
            | Self::DragResize(_)
            | Self::SetDecorations(_)
            | Self::Minimize
            | Self::ToggleMaximize
            | Self::SetMaximized(_)
            | Self::Close
            | Self::HoldUnload(_)
            | Self::SetBackHandled(_)
            | Self::SetTitle(_)
            | Self::Focus
            | Self::SetCursor(_)
            | Self::Navigate(_) => false,
        }
    }
}

reactive_local::surface_local! {
    /// A per-surface window-command queue. The runner enters each surface's context around its event dispatch so a title-bar action targets that surface's window; leaving it restores the previous one.
    slot WINDOW_COMMANDS: Vec<WindowCommand> = Vec::new();
    access with_commands, with_commands_ref;
    context WindowCommandContext;
}

/// Enqueue a window-management command from UI code (e.g. a title-bar button's `on_press`). The runner drains the queue after event dispatch and applies each command to the OS window. Lives in a thread-local so it works from any widget closure without threading a window handle through the tree; each surface owns its own queue (activated via [`WindowCommandContext`]), so commands never cross windows.
pub fn push_window_command(command: WindowCommand) {
    with_commands(|q| q.push(command));
}

/// Drain every queued window command. Called by the runner once per event-dispatch cycle.
pub fn take_window_commands() -> Vec<WindowCommand> {
    with_commands(std::mem::take)
}

#[cfg(test)]
#[path = "window_command.test.rs"]
mod tests;
