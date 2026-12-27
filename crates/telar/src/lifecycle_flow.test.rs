//! What the system says of the application reaching it through the real runner: who is looking at it, whether it has a network, and that it leaves.

#[path = "test_common.rs"]
mod common;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use common::FillApp;
use platform_headless::{HeadlessPlatform, HeadlessSeat, PointerStep};
use telar::backend::{SurfaceId, run_multi_with_platform, run_with_platform};
use telar::remote::{Connection, use_connection};
use telar::{
    App, AppAttention, AppConfig, AppId, AppIdentity, AtDisposal, Color, LayoutItem, NoPaths, Pace,
    PointerButton, WindowConfig, effect, on_cleanup, on_leaving, use_app_attention,
};

type Log<T> = Rc<RefCell<Vec<T>>>;

fn identity() -> AppIdentity {
    AppIdentity::new(
        "telar-lifecycle-test",
        AppId::for_package("telar-lifecycle-test"),
    )
}

/// An app that does `on_build` as its tree is built.
struct Watching<F>(F);

impl<F: Fn() + 'static> App for Watching<F> {
    fn root(&self) -> Box<dyn LayoutItem> {
        (self.0)();
        FillApp {
            color: Color::from_rgb_u8(1, 2, 3),
        }
        .root()
    }
}

fn run(platform: HeadlessPlatform, on_build: impl Fn() + 'static) {
    run_with_platform::<_, _, ()>(
        platform,
        AppConfig::default(),
        Arc::new(NoPaths),
        Watching(on_build),
        identity(),
    )
    .expect("headless run failed");
}

/// Follows who looks at the app and how many times they came back since it was built.
fn follow_attention(seen: &Log<(AppAttention, u64)>) -> impl Fn() + 'static + use<> {
    let seen = Rc::clone(seen);
    move || {
        let before = lifecycle_core::peek_app_returns();
        let seen = Rc::clone(&seen);
        effect(move || {
            let returned = lifecycle_core::use_app_returns() - before;
            seen.borrow_mut().push((use_app_attention(), returned));
        });
    }
}

#[test]
fn the_tree_is_built_knowing_who_looks_and_what_of_the_network_and_follows_both() {
    let seen = Log::default();
    let sink = Rc::clone(&seen);
    run(
        HeadlessPlatform::new(8, 8)
            .with_attention(AppAttention::Visible)
            .with_connection(Connection::Offline)
            .with_connection_changes([Connection::Online]),
        move || {
            let sink = Rc::clone(&sink);
            effect(move || {
                sink.borrow_mut()
                    .push((use_app_attention(), use_connection()));
            });
        },
    );
    assert_eq!(
        *seen.borrow(),
        [
            (AppAttention::Visible, Connection::Offline),
            (AppAttention::Visible, Connection::Online)
        ]
    );
}

#[test]
fn a_page_hidden_and_shown_within_one_turn_was_come_back_to_once() {
    let seen = Log::default();
    run(
        HeadlessPlatform::new(8, 8)
            .with_attention_changes([vec![AppAttention::Hidden, AppAttention::Focused]]),
        follow_attention(&seen),
    );
    assert_eq!(
        *seen.borrow(),
        [(AppAttention::Focused, 0), (AppAttention::Focused, 1)]
    );
}

#[test]
fn two_windows_that_trade_the_pointer_and_the_keyboard_are_no_return() {
    let seen = Log::default();
    let press = |surface| PointerStep::Press {
        surface,
        x: 4.0,
        y: 4.0,
        button: PointerButton::Primary,
        count: None,
    };
    let (first, second) = (SurfaceId(1), SurfaceId(2));
    let seat = HeadlessSeat::new();
    seat.script([
        press(first),
        PointerStep::Release,
        press(second),
        PointerStep::Release,
        press(first),
        PointerStep::Release,
    ]);
    let window = |id| {
        (
            id,
            AppConfig::from(WindowConfig {
                width: 8,
                height: 8,
                ..WindowConfig::default()
            }),
        )
    };
    let watching = Rc::clone(&seen);
    run_multi_with_platform(
        HeadlessPlatform::new(8, 8).with_seat(seat),
        vec![window(first), window(second)],
        |_| Arc::new(NoPaths) as Arc<dyn telar::AppPathsProvider>,
        move |_| Watching(follow_attention(&watching)),
        identity(),
    )
    .expect("headless run failed");
    assert_eq!(*seen.borrow(), [(AppAttention::Focused, 0); 2]);
}

#[test]
fn an_app_that_leaves_writes_what_was_waiting_before_its_components_go() {
    let said = Log::default();
    let sink = Rc::clone(&said);
    run(HeadlessPlatform::new(8, 8), move || {
        let say = |word: &'static str| {
            let sink = Rc::clone(&sink);
            move || sink.borrow_mut().push(word)
        };
        let write = say("draft written");
        Pace::debounce(Duration::from_secs(60))
            .run(AtDisposal::Run, move |()| write())
            .call(());
        on_leaving(say("told it leaves"));
        on_cleanup(say("component gone"));
    });
    assert_eq!(
        *said.borrow(),
        ["draft written", "told it leaves", "component gone"]
    );
}
