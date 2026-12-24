[logic]
use std::time::Duration;

use telar::preview::{by_role, by_text};
use telar::{Color, ControlSize, Handler, Role, Template, Tone, Variant};

use crate::shared::Intent;
use crate::{ButtonProps, button, strings};

/// The purple a team's comments are marked in, a color no tone names.
const COMMENTS: Color = Color::rgb(0.49, 0.23, 0.93);

/// A queue with `toasts` already posted, the newest last.
fn posted<const N: usize>(toasts: [Toast; N]) -> Toasts {
    let queue = Toasts::new();
    for toast in toasts {
        queue.push(toast);
    }
    queue
}

fn saved() -> Toast {
    Toast::new("Every change to “Poster” is in the cloud.")
        .titled("File saved")
        .tone(Tone::Success)
}

fn update_available() -> Toast {
    Toast::new("A new version is available.").tone(Tone::Info)
}

fn export_failed() -> Toast {
    Toast::new("The PNG could not be written to “Exports”.")
        .titled("Export failed")
        .tone(Tone::Danger)
}

/// The "Retry" button a failed export offers, which runs `again` and puts the notice away.
fn retry(again: impl Fn() + Clone + 'static) -> Template<Handler> {
    Template::one(move |dismiss: Handler| {
        let again = again.clone();
        button(
            ButtonProps::props()
                .label("Retry")
                .size(ControlSize::Small)
                .variant(Variant::Soft)
                .tone(Tone::Ink)
                .on_press(move |_| {
                    again();
                    dismiss.run();
                })
                .build(),
        )
    })
}

/// Finishes the oldest of the `pending` uploads still posted, which says so in place of its loading notice; one dismissed meanwhile is passed over.
fn finish_oldest(queue: Toasts, pending: RwSignal<Vec<ToastId>>) {
    while let Some(id) = pending.with(|pending| pending.first().copied()) {
        pending.update(|pending| {
            pending.remove(0);
        });
        if queue.update(id, Toast::new("3 images uploaded").tone(Tone::Success)) {
            return;
        }
    }
}

[previews "Overlays/Toast" layout:centered]
Short notices posted to a queue with `show_toast` or `Toasts::push`, shown in a stack against one edge of the surface. Each one draws an icon in its tone's color where its tone has one, info, success, warning or danger, a stripe along its start edge in the accent or a color of the caller's, nothing more for a neutral one, the default, or a spinner in the ink of its text while it is loading, then what it says, the control its action builds, and a dismiss button that shows while the pointer or the keyboard is on it. A notice on a clock puts itself away when its time is up, held while the pointer rests on the stack, the keyboard is on one of its buttons or a modal layer is up; one with an action waits for it, and one that is loading waits for `Toasts::update`. The newest notice always shows at once, the oldest stepping out of view until there is room again. A reader hears warnings and dangers at once, as alerts, and the others when next quiet; a notice with no status, as a loading one, with no tone's word.

[preview "Default" values(size:ControlSize::Regular, queue:posted([saved()])) tags:[stateful] matrix:[(mode size) (mode (dir locale):[(ltr en) (rtl ar)])]]
col gap:12 align:center
    button label:"Save" size:size on_press:(move |_| { queue.push(saved()); })
    toaster toasts:queue size:size

[play]
let notice = by_text(canvas.within(|| {
    Intent::of(Tone::Success).spoken(
        Some("File saved"),
        "Every change to “Poster” is in the cloud.",
    )
}));
let [notifications, dismiss] =
    [strings::NOTIFICATIONS, strings::DISMISS].map(|key| canvas.within(|| strings::text(key)));
canvas.expect(by_role(Role::Status).named(notifications))?;
canvas.expect(notice.clone())?;
canvas.expect_absent(by_role(Role::Alert))?;
canvas.expect(by_role(Role::Button).named(dismiss))?;
canvas.expect_accessible()?;
canvas.advance(Duration::from_secs(4))?;
canvas.expect(notice.clone())?;
canvas.advance(Duration::from_secs(1))?;
canvas.expect_absent(notice.clone())?;
canvas.click(by_role(Role::Button).named("Save"))?;
canvas.expect(notice)?;

[preview "Tones" values(queue:posted([Toast::new("“Poster” moved to Archive.").until_dismissed(), Toast::new("Ada joined “Poster”.").tone(Tone::Accent).until_dismissed(), Toast::new("3 new comments on “Logo”.").tone(COMMENTS).until_dismissed(), update_available().until_dismissed(), saved().until_dismissed(), Toast::new("“Poster” uses 2 fonts that are not installed.").titled("Missing fonts").tone(Tone::Warning).until_dismissed(), export_failed().until_dismissed()])) matrix:themes]
toaster toasts:queue max_visible:7

[play]
canvas.expect(by_text("“Poster” moved to Archive."))?;
canvas.expect_absent(by_role(Role::Alert).containing("Archive"))?;
canvas.expect(by_text("Ada joined “Poster”."))?;
canvas.expect(by_text("3 new comments on “Logo”."))?;
canvas.expect_absent(by_role(Role::Alert).containing("“Poster”."))?;
canvas.expect_absent(by_role(Role::Alert).containing("comments"))?;
canvas.expect(by_text("Information: A new version is available."))?;
canvas.expect(by_text(
    "Success: File saved. Every change to “Poster” is in the cloud.",
))?;
canvas.expect(
    by_role(Role::Alert)
        .named("Warning: Missing fonts. “Poster” uses 2 fonts that are not installed."),
)?;
canvas.expect(
    by_role(Role::Alert)
        .named("Error: Export failed. The PNG could not be written to “Exports”."),
)?;
canvas.expect_absent(by_role(Role::Alert).containing("A new version is available."))?;
canvas.expect_absent(by_role(Role::Alert).containing("File saved"))?;
canvas.expect_accessible()?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Dismiss").nth(0))?;
canvas.hover(by_role(Role::Alert).containing("Export failed"))?;

[preview "With an action" values(queue:Toasts::new()) matrix:themes]
col gap:12 align:center
    button label:"Export" on_press:(move |_| { queue.push(export_failed().with_action(retry(move || actions.log("retry", Vec::new())))); })
    toaster toasts:queue

[play]
let export = by_role(Role::Button).named("Export");
let failed = by_role(Role::Alert)
    .named("Error: Export failed. The PNG could not be written to “Exports”.");
let retry = by_role(Role::Button).named("Retry");
canvas.click(export.clone())?;
canvas.expect(failed.clone())?;
canvas.advance(Duration::from_secs(60))?;
canvas.expect(retry.clone())?;
canvas.expect_accessible()?;
canvas.click(retry)?;
canvas.expect_action("retry", 1)?;
canvas.expect_absent(failed.clone())?;
canvas.click(export)?;
canvas.expect(failed)?;

[preview "Loading, then done" values(queue:Toasts::new(), pending:signal(Vec::<ToastId>::new())) matrix:themes]
col gap:12 align:center
    row gap:8
        button label:"Upload 3 images" on_press:(move |_| { let id = queue.push(Toast::new("Uploading 3 images…").loading()); pending.update(|pending| pending.push(id)); })
        button label:"Finish the oldest upload" variant:outline on_press:(move |_| finish_oldest(queue, pending))
    toaster toasts:queue

[play]
let upload = by_role(Role::Button).named("Upload 3 images");
let uploading = by_text("Uploading 3 images…");
let uploaded = by_text("Success: 3 images uploaded");
canvas.click(upload.clone())?;
canvas.expect(uploading.clone())?;
canvas.expect_absent(by_role(Role::Alert))?;
canvas.click(upload)?;
canvas.expect(uploading.clone().nth(1))?;
canvas.advance(Duration::from_secs(60))?;
canvas.expect(uploading.clone().nth(1))?;
canvas.click(by_role(Role::Button).named("Finish the oldest upload"))?;
canvas.expect(uploaded)?;
canvas.expect(uploading.clone())?;
canvas.expect_absent(uploading.nth(1))?;
canvas.expect_absent(by_role(Role::Alert))?;
canvas.expect_accessible()?;

[preview "Stack" values(queue:posted([saved().until_dismissed()]), size:ControlSize::Regular) tags:[stateful] matrix:themes]
col gap:12 align:center
    row gap:8
        button label:"Check for updates" on_press:(move |_| { queue.push(update_available()); })
        button label:"Export" variant:outline on_press:(move |_| { queue.push(export_failed().with_action(retry(|| {}))); })
    toaster toasts:queue max_visible:3 size:size

[play]
let check = by_role(Role::Button).named("Check for updates");
let export = by_role(Role::Button).named("Export");
let failed = by_role(Role::Alert).containing("Export failed");
canvas.click(check.clone())?;
canvas.expect_text("A new version is available.")?;
canvas.advance(Duration::from_secs(4))?;
canvas.expect_text("A new version is available.")?;
canvas.advance(Duration::from_secs(1))?;
canvas.expect_no_text("A new version is available.")?;
canvas.expect_text("File saved")?;
canvas.click(by_role(Role::Button).named("Dismiss"))?;
canvas.expect_no_text("File saved")?;
canvas.click(export.clone())?;
canvas.click(export.clone())?;
canvas.click(export)?;
canvas.expect(failed.clone().nth(2))?;
canvas.click(check)?;
canvas.expect_text("A new version is available.")?;
canvas.expect(failed.clone().nth(1))?;
canvas.expect_absent(failed.clone().nth(2))?;
canvas.click(by_role(Role::Button).named("Retry").nth(0))?;
canvas.expect(failed.nth(1))?;
canvas.expect_text("A new version is available.")?;
canvas.expect_accessible()?;

[preview "Clear of the system's bars" values(queue:posted([update_available().until_dismissed(), saved().until_dismissed()])) viewport:360x640 safe_area:40,0,34,0]
toaster toasts:queue placement:ToastPlacement::BottomCenter

[play]
canvas.expect(by_role(Role::Status).named("Notifications"))?;
canvas.expect(by_text("Information: A new version is available."))?;
canvas.expect_accessible()?;

[preview "Placements" values(queue:posted([update_available().until_dismissed(), saved().until_dismissed()])) matrix:(placement)]
toaster toasts:queue placement:ToastPlacement::BottomEnd

[play]
canvas.expect(by_role(Role::Status).named("Notifications"))?;
canvas.expect(by_text("Information: A new version is available."))?;
canvas.expect(by_text(
    "Success: File saved. Every change to “Poster” is in the cloud.",
))?;
canvas.expect_accessible()?;
