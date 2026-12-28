//! The app's address, from the application's side.

/// One back as the user means it: asks the frontmost dialog or drawer to close if one is open, and otherwise steps the app's history back. `false` when there was nothing to go back from; a dialog that stays open or a page that [asks about unsaved work](crate::hold_leave) has answered the press, so that is `true`.
///
/// What Android's back button, a mouse's back button and a desktop `BrowserBack` key do, and what an app's own back affordance should do too, so every way of saying back agrees.
pub fn navigate_back() -> bool {
    ui_core::dismiss::dismiss_top(ui_core::CloseCause::Back) || platform_core::history_back()
}
