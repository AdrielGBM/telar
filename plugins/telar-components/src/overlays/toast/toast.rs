//! The notices an application posts with [`show_toast`] or [`Toasts::push`], and the queue a [`toaster`](crate::toaster) shows them from.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use telar::focus::{self, Role};
use telar::{
    Handler, Memo, RwSignal, Template, Timer, Tone, detached, effect, on_cleanup, run_after,
    signal, spawn_task,
};

use crate::shared::Intent;
use crate::strings;

/// What puts a notice away, besides its dismiss button.
#[derive(Clone)]
pub enum ToastEnd {
    /// Its time being up: it shows this long, not counting the time the pointer rests on the stack, the keyboard spends on its buttons or a modal layer is up.
    After(Duration),
    /// Nothing: it stays until it is dismissed, for one that asks something of the reader.
    Dismissed,
    /// Its action: a control of the caller's that acts on the notice, "Undo" or "Retry", set after what it says. It is built with the handler that puts the notice away, which the control runs once it has acted; the notice gives it its place and its own Tab stop, and the control brings its own name, size and behavior. Never its time being up, since reaching the control can take a reader longer than any notice lasts.
    Action(Template<Handler>),
    /// Nothing, while the work it tells of is under way: it turns a spinner in the ink of the text in place of its tone's icon, is heard with no tone's word in the stack's status whatever its tone, and stays until [`Toasts::update`] says what came of the work, or it is dismissed.
    Loading,
}

/// One notice: what it says, what it is about and what puts it away.
#[derive(Clone)]
pub struct Toast {
    /// What it says, under its title when it has one.
    pub message: Arc<str>,
    /// A few words standing out above the message. `None` draws the message alone.
    pub title: Option<Arc<str>>,
    /// What it is about: [`Tone::Info`], [`Tone::Success`], [`Tone::Warning`] or [`Tone::Danger`] draw their icon in their color before what it says and are heard by their word, a warning and a danger as alerts that interrupt a reader; any other tone draws no icon and is heard with no tone's word, when the reader is next quiet, [`Tone::Accent`] and a color of the caller's drawing a stripe in their color along the notice's start edge instead. A new notice is [`Tone::Neutral`], a plain notification with no intent of its own.
    pub tone: Tone,
    /// A new notice puts itself away after [`DEFAULT_DURATION`](Self::DEFAULT_DURATION).
    pub end: ToastEnd,
}

impl Toast {
    /// How long a notice shows unless it says otherwise.
    pub const DEFAULT_DURATION: Duration = Duration::from_secs(5);

    /// A notice saying `message`, of the [`Neutral`](Tone::Neutral) tone, that puts itself away after [`DEFAULT_DURATION`](Self::DEFAULT_DURATION).
    pub fn new(message: impl Into<Arc<str>>) -> Self {
        Self {
            message: message.into(),
            title: None,
            tone: Tone::Neutral,
            end: ToastEnd::After(Self::DEFAULT_DURATION),
        }
    }

    /// Puts `title` above the message, in the theme's strong weight.
    pub fn titled(mut self, title: impl Into<Arc<str>>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Says what the notice is about, a named tone or a color of the caller's, drawn and heard as its `tone` field says.
    pub fn tone(mut self, tone: impl Into<Tone>) -> Self {
        self.tone = tone.into();
        self
    }

    /// Puts the notice away after `duration`, in place of whatever put it away before, an action included.
    pub fn lasting(mut self, duration: Duration) -> Self {
        self.end = ToastEnd::After(duration);
        self
    }

    /// Keeps the notice until it is dismissed, for one that asks something of the reader.
    pub fn until_dismissed(mut self) -> Self {
        self.end = ToastEnd::Dismissed;
        self
    }

    /// Gives the notice the control `action` builds, with the handler that puts the notice away, as [`ToastEnd::Action`] says, and keeps the notice until that runs or it is dismissed.
    ///
    /// ```ignore
    /// show_toast(Toast::new("Layer deleted").with_action(Template::one(move |dismiss: Handler| {
    ///     button(ButtonProps::props().label("Undo").size(ControlSize::Small).on_press(move || {
    ///         restore();
    ///         dismiss.run();
    ///     }).build())
    /// })));
    /// ```
    pub fn with_action(mut self, action: Template<Handler>) -> Self {
        self.end = ToastEnd::Action(action);
        self
    }

    /// Makes the notice a neutral one for work under way, as [`ToastEnd::Loading`] says: a spinner in place of the tone's icon, no tone's word and no clock, kept until [`Toasts::update`] says what came of the work, or it is dismissed.
    pub fn loading(mut self) -> Self {
        self.end = ToastEnd::Loading;
        self
    }

    /// What its tone says beyond its color, or no intent at all while it is loading.
    pub(crate) fn intent(&self) -> Intent {
        match self.is_loading() {
            true => Intent::of(Tone::Neutral),
            false => Intent::of(self.tone),
        }
    }

    /// What a reader hears for the notice: its tone's word, then its title and its message. A loading notice, and one whose tone names no intent, say no tone.
    pub(crate) fn spoken(&self) -> String {
        let Some(tone) = self.intent().word() else {
            return match &self.title {
                Some(title) => strings::text_with(
                    strings::TITLED_MESSAGE,
                    &[("title", title), ("message", &self.message)],
                ),
                None => self.message.to_string(),
            };
        };
        match &self.title {
            Some(title) => strings::text_with(
                strings::TITLED_NOTICE,
                &[
                    ("tone", &tone),
                    ("title", title),
                    ("message", &self.message),
                ],
            ),
            None => strings::text_with(
                strings::NOTICE,
                &[("tone", &tone), ("message", &self.message)],
            ),
        }
    }

    /// The role the notice takes: its tone's, or none for a loading one, which is heard in the stack's status.
    pub(crate) fn role(&self) -> Option<Role> {
        self.intent().role
    }

    /// Whether it tells of work still under way.
    pub(crate) fn is_loading(&self) -> bool {
        matches!(self.end, ToastEnd::Loading)
    }

    /// How long it shows before it puts itself away, `None` for one on no clock.
    fn lasts(&self) -> Option<Duration> {
        match self.end {
            ToastEnd::After(duration) => Some(duration),
            ToastEnd::Dismissed | ToastEnd::Action(_) | ToastEnd::Loading => None,
        }
    }
}

impl From<&str> for Toast {
    fn from(message: &str) -> Self {
        Self::new(message)
    }
}

impl From<String> for Toast {
    fn from(message: String) -> Self {
        Self::new(message)
    }
}

/// Names one posted notice, to change it with [`Toasts::update`] or take it down early with [`Toasts::dismiss`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ToastId(u64);

/// What a posted notice says now. Each post and each update is a new revision, so two are the same only when nothing was posted over the first.
#[derive(Clone)]
pub(crate) struct Notice {
    revision: u64,
    pub(crate) toast: Rc<Toast>,
}

impl Notice {
    fn new(toast: Toast) -> Self {
        Self {
            revision: fresh(),
            toast: Rc::new(toast),
        }
    }

    /// Which post or update this is.
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }
}

impl PartialEq for Notice {
    fn eq(&self, other: &Self) -> bool {
        self.revision == other.revision
    }
}

#[derive(Clone)]
struct Posted {
    id: ToastId,
    notice: Notice,
}

/// A queue of notices and the handle to post into it: copy it anywhere, and whatever [`toaster`](crate::toaster) shows it puts each notice up.
///
/// [`toasts`] is the one every toaster shows unless told otherwise, so most code never makes one: it calls [`show_toast`].
#[derive(Clone, Copy)]
pub struct Toasts {
    posted: RwSignal<Vec<Posted>>,
}

telar::dropless_thread_local! {
    static NEXT_ID: Cell<u64> = const { Cell::new(0) };
    static SHARED: Cell<Option<Toasts>> = const { Cell::new(None) };
}

/// A number no post or update has taken before.
fn fresh() -> u64 {
    NEXT_ID.with(|next| next.replace(next.get() + 1))
}

impl Toasts {
    /// An empty queue of its own, for a toaster kept apart from the shared one.
    pub fn new() -> Self {
        Self {
            posted: detached(|| signal(Vec::new())),
        }
    }

    /// Posts `toast` and hands back the id that changes it or takes it down early.
    pub fn push(self, toast: impl Into<Toast>) -> ToastId {
        let id = ToastId(fresh());
        let notice = Notice::new(toast.into());
        self.posted
            .update(|posted| posted.push(Posted { id, notice }));
        id
    }

    /// Says `toast` in place of what the notice `id` says, where it stands in the stack, and starts its clock afresh by the new [`ToastEnd`]. A reader hears it as a notice just posted. Answers whether the notice was still posted to take it: one already gone is left gone.
    pub fn update(self, id: ToastId, toast: impl Into<Toast>) -> bool {
        if !self.holds(id) {
            return false;
        }
        let notice = Notice::new(toast.into());
        self.posted.update(|posted| {
            if let Some(entry) = posted.iter_mut().find(|entry| entry.id == id) {
                entry.notice = notice;
            }
        });
        true
    }

    /// Posts `loading` as a [loading](Toast::loading) notice, runs `work` on a background thread, and once it returns updates that notice where it stands: to what `done` makes of its value, in the [`Success`](Tone::Success) tone, or to what `failed` makes of its error, in the [`Danger`](Tone::Danger) tone. Both run on this thread. The id takes the notice down early, and dismissing it before the work is done leaves the work to finish unseen.
    ///
    /// ```ignore
    /// toasts().push_task(
    ///     "Uploading 3 images…",
    ///     move || upload(images),
    ///     |count| format!("{count} images uploaded"),
    ///     |error: UploadError| Toast::new(error.to_string()).titled("Upload failed"),
    /// );
    /// ```
    pub fn push_task<T, E, Done, Failed>(
        self,
        loading: impl Into<Toast>,
        work: impl FnOnce() -> Result<T, E> + Send + 'static,
        done: impl FnOnce(T) -> Done + 'static,
        failed: impl FnOnce(E) -> Failed + 'static,
    ) -> ToastId
    where
        T: Send + 'static,
        E: Send + 'static,
        Done: Into<Toast>,
        Failed: Into<Toast>,
    {
        let id = self.push(loading.into().loading());
        spawn_task(work, move |outcome| {
            let said = match outcome {
                Ok(value) => done(value).into().tone(Tone::Success),
                Err(error) => failed(error).into().tone(Tone::Danger),
            };
            self.update(id, said);
        });
        id
    }

    /// Takes the notice down, shown or still waiting its turn. Nothing happens when it is already gone.
    pub fn dismiss(self, id: ToastId) {
        if self.holds(id) {
            self.posted
                .update(|posted| posted.retain(|entry| entry.id != id));
        }
    }

    /// Takes every notice down, shown or waiting.
    pub fn clear(self) {
        self.posted.set(Vec::new());
    }

    /// How many notices are posted and not yet taken down, shown or waiting. Reactive.
    pub fn len(self) -> usize {
        self.posted.with(Vec::len)
    }

    /// Whether no notice is posted. Reactive.
    pub fn is_empty(self) -> bool {
        self.len() == 0
    }

    /// Every notice posted, the newest last, or first with `newest_first`. Reactive.
    pub(crate) fn ids(self, newest_first: bool) -> Vec<ToastId> {
        let mut ids: Vec<ToastId> = self
            .posted
            .with(|posted| posted.iter().map(|entry| entry.id).collect());
        if newest_first {
            ids.reverse();
        }
        ids
    }

    /// Whether the notice `id` is among the `max_visible` newest, which a toaster shows while the older ones step out of view. Reactive.
    pub(crate) fn in_view(self, id: ToastId, max_visible: usize) -> bool {
        self.posted.with(|posted| {
            posted
                .iter()
                .rev()
                .take(max_visible)
                .any(|entry| entry.id == id)
        })
    }

    /// What the notice `id` says now, `None` once it is gone. Reactive.
    pub(crate) fn notice(self, id: ToastId) -> Option<Notice> {
        self.posted.with(|posted| {
            posted
                .iter()
                .find(|entry| entry.id == id)
                .map(|entry| entry.notice.clone())
        })
    }

    fn holds(self, id: ToastId) -> bool {
        self.posted
            .peek_with(|posted| posted.iter().any(|entry| entry.id == id))
    }

    fn is_alive(self) -> bool {
        self.posted.is_alive()
    }
}

impl Default for Toasts {
    fn default() -> Self {
        Self::new()
    }
}

/// The queue every [`toaster`](crate::toaster) shows unless it is handed one of its own, minted on first use.
pub fn toasts() -> Toasts {
    SHARED.with(|shared| match shared.get() {
        Some(toasts) if toasts.is_alive() => toasts,
        _ => {
            let toasts = Toasts::new();
            shared.set(Some(toasts));
            toasts
        }
    })
}

/// Posts `toast` to the shared queue: `show_toast("Saved")`, or a [`Toast`] built up with a title, a tone and an action.
pub fn show_toast(toast: impl Into<Toast>) -> ToastId {
    toasts().push(toast)
}

/// What holds the clock of every notice a toaster shows, so the one being read or acted on never closes under it: someone at the stack, by the pointer resting on it, a finger pressed in it or the keyboard on one of its buttons, or a modal layer up that keeps the keyboard and a reader from reaching it.
#[derive(Clone, Copy)]
pub(crate) struct Hold {
    engaged: RwSignal<bool>,
}

impl Hold {
    pub(crate) fn new() -> Self {
        Self {
            engaged: signal(false),
        }
    }

    /// The signal the stack writes whether someone is at it into, with `engaged:`.
    pub(crate) fn engaged(self) -> RwSignal<bool> {
        self.engaged
    }

    /// Whether anything holds the clocks now. Reactive.
    pub(crate) fn is_held(self) -> bool {
        self.engaged.get() || focus::modal_layer_up()
    }
}

/// Runs the clock of the notice `notice` reads, which `dismiss` puts away when it runs out: started as the notice is posted and afresh each time it is updated, stopped while `held` reads true, and dropped as the notice goes.
pub(crate) fn keep_time(
    notice: Memo<Option<Notice>>,
    held: impl Fn() -> bool + 'static,
    dismiss: impl Fn() + Clone + 'static,
) {
    let clock: Rc<RefCell<Option<Timer>>> = Rc::default();
    let holding = Rc::new(Cell::new(false));
    effect({
        let (clock, holding) = (clock.clone(), holding.clone());
        move || {
            let lasts =
                notice.with(|notice| notice.as_ref().and_then(|notice| notice.toast.lasts()));
            let started = lasts.map(|lasts| {
                let started = run_after(lasts, dismiss.clone());
                if holding.get() {
                    started.pause();
                }
                started
            });
            clock.replace(started);
        }
    });
    effect({
        let clock = clock.clone();
        move || {
            let now = held();
            holding.set(now);
            if let Some(clock) = clock.borrow().as_ref() {
                match now {
                    true => clock.pause(),
                    false => clock.resume(),
                }
            }
        }
    });
    on_cleanup(move || drop(clock.take()));
}
