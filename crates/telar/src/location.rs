//! The app's address, from the application's side.

use reactive_core::RwSignal;

reactive_core::dropless_thread_local! {
    /// Changes with the app's history and with who follows it, which are kept where no signal reaches.
    static HISTORY_CHANGES: RwSignal<u64> = {
        let changes = reactive_core::detached(|| reactive_core::signal(0));
        platform_core::set_history_listener(move || changes.update(|count| *count += 1));
        changes
    };
}

/// One back as the user means it: asks the frontmost dialog or drawer to close if one is open, and otherwise steps the app's history back. `false` when there was nothing to go back from; a dialog that stays open or a page that [asks about unsaved work](crate::hold_leave) has answered the press, so that is `true`.
///
/// What Android's back button, a mouse's back button and a desktop `BrowserBack` key do, and what an app's own back affordance should do too, so every way of saying back agrees.
pub fn navigate_back() -> bool {
    ui_core::dismiss::dismiss_top(ui_core::CloseCause::Back) || platform_core::history_back()
}

/// Whether [`navigate_back`] has anything to go back from: a dialog or drawer open, or an entry beneath the one shown. Subscribes the caller, so an app's own back button shows or is disabled by it.
pub fn can_navigate_back() -> bool {
    HISTORY_CHANGES.with(|changes| changes.get());
    let has_entry = platform_core::history_can_back();
    ui_core::dismiss::use_dismiss_depth() > 0 || has_entry
}

#[cfg(test)]
#[path = "location.test.rs"]
mod tests;
