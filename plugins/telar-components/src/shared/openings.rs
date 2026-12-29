//! [`Openings`]: what an overlay tells its caller as it opens and closes.

use std::cell::Cell;
use std::rc::Rc;

use telar::{CloseRequest, Handler, RwSignal, effect, untrack};

/// What an overlay tells its caller of each time it is open: `on_open` as an opening builds what it shows, and `on_close` once that opening ends, however it ends, so the two always come in pairs.
#[derive(Clone)]
pub(crate) struct Openings(Rc<Told>);

struct Told {
    open: Rc<dyn Fn() -> bool>,
    began: Cell<bool>,
    /// How many openings there have been.
    count: Cell<u64>,
    on_open: Option<Handler>,
    on_close: Option<Handler>,
}

impl Openings {
    /// Watches `open`, which reads whether the overlay is open, and [ends](Self::end) the opening as it turns false, for a close the overlay did not make itself: its trigger, or whoever holds its `open`.
    pub(crate) fn new(
        open: impl Fn() -> bool + 'static,
        on_open: Option<Handler>,
        on_close: Option<Handler>,
    ) -> Self {
        let open: Rc<dyn Fn() -> bool> = Rc::new(open);
        let openings = Self(Rc::new(Told {
            open: Rc::clone(&open),
            began: Cell::new(false),
            count: Cell::new(0),
            on_open,
            on_close,
        }));
        let watched = openings.clone();
        effect(move || {
            if !open() {
                watched.end();
            }
        });
        openings
    }

    /// What a person's way of closing the overlay runs: `on_closing` hears of it first and may [hold](CloseRequest::hold) it open, and otherwise `open` is written false and the opening [ends](Self::end). Nothing once the overlay is closed, and never run by a close whoever holds `open` writes.
    pub(crate) fn closer(
        &self,
        open: RwSignal<bool>,
        on_closing: Option<Handler<fn(CloseRequest)>>,
    ) -> Handler<fn(CloseRequest)> {
        let openings = self.clone();
        Handler::from(move |request: CloseRequest| {
            if !open.peek() {
                return;
            }
            if let Some(on_closing) = &on_closing {
                untrack(|| on_closing.run(request.clone()));
            }
            if !request.is_held() {
                open.set(false);
                openings.end();
            }
        })
    }

    /// Reads whether the overlay is open and [begins](Self::begin) the opening as it reads true: the condition an overlay builds what it shows under, so `on_open` runs before that is built.
    pub(crate) fn opened(&self) -> bool {
        let open = (self.0.open)();
        if open {
            self.begin();
        }
        open
    }

    /// Says the overlay is building what it shows, running `on_open` unless this opening ran it already.
    pub(crate) fn begin(&self) {
        if self.0.began.replace(true) {
            return;
        }
        self.0.count.set(self.0.count.get() + 1);
        if let Some(on_open) = &self.0.on_open {
            untrack(|| on_open.run());
        }
    }

    /// `run` at most once an opening, for what each form of an overlay runs as it arrives while the overlay may move between them.
    pub(crate) fn once(&self, run: Handler) -> Handler {
        let (openings, ran) = (self.clone(), Cell::new(0));
        Handler::from(move || {
            let opening = openings.0.count.get();
            if ran.replace(opening) != opening {
                run.run();
            }
        })
    }

    /// Says the opening is over, running `on_close` unless it ran already: called at once by the overlay as it closes itself, so `on_close` runs before whatever the close goes on to do.
    pub(crate) fn end(&self) {
        if self.0.began.replace(false)
            && let Some(on_close) = &self.0.on_close
        {
            untrack(|| on_close.run());
        }
    }
}
