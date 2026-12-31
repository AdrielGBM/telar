use std::time::Duration;

use lifecycle_core::{Connection, set_connection};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use super::*;
use crate::cache::{end_shared, forget_left};
use crate::test_server::{
    ApiError, FRESH, Rows as Reply, Running, ask, asked, mount, pass, reply, run, turn,
};
use crate::{
    Activity, Changed, Drafts, Mutate, Policy, Remote, RunId, mutation, remote, remote_cache,
};

#[cfg(target_arch = "wasm32")]
wasm_bindgen_test::wasm_bindgen_test_configure!(run_in_browser);

const LONGEST: Duration = Duration::from_secs(60 * 60);

macro_rules! kept {
    ($name:ident, $keep:expr) => {
        #[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        struct $name(u32);

        impl Fetch for $name {
            type Data = Vec<String>;
            type Error = ApiError;

            async fn fetch(self) -> Result<Vec<String>, ApiError> {
                let rows = ask(format!("rooms/{}", self.0)).await?;
                Ok(rows.into_iter().map(str::to_owned).collect())
            }

            fn policy() -> Policy<Self> {
                Policy::new().fresh_for(FRESH).keep($keep)
            }
        }
    };
}

kept!(Rooms, Keep::named("rooms", 1).across_runs(LONGEST));
kept!(LaterRooms, Keep::named("rooms", 2).across_runs(LONGEST));
kept!(Halls, Keep::named("halls", 1));

/// The first run of an application on the thread, which in a browser every test shares.
fn first_run() -> Running {
    end_shared();
    forget_left();
    run()
}

/// Ends the application, and starts it again once `time` has passed.
fn start_again_after(time: Duration) {
    turn();
    end_shared();
    set_connection(Connection::Unknown);
    pass(time);
    asked();
}

fn kitchen() -> Vec<String> {
    vec!["Kitchen".to_owned()]
}

fn with_the_kitchen_read() {
    remote_cache().prefetch(Rooms(1));
    turn();
    turn();
    reply("rooms/1", Ok(vec!["Kitchen"]));
    turn();
}

fn rows<K: Fetch<Data = Vec<String>>>(of: Remote<K>) -> Option<Vec<String>> {
    of.data().map(|rows| rows.to_vec())
}

#[test]
fn what_the_last_run_left_is_shown_before_anybody_is_asked_and_asked_for_once_it_is_old() {
    let _run = first_run();
    with_the_kitchen_read();
    start_again_after(FRESH / 2);
    let rooms = mount(|| remote(|| Rooms(1)));
    assert!(rooms.0.get().is_loading());
    turn();
    assert_eq!(rows(rooms.0), Some(kitchen()));
    turn();
    assert_eq!(asked(), [""; 0], "it is fresh");
    rooms.unmount();

    start_again_after(FRESH / 2);
    let rooms = remote(|| Rooms(1));
    turn();
    assert_eq!(
        rows(rooms),
        Some(kitchen()),
        "it is shown while it is asked for"
    );
    turn();
    assert_eq!(asked(), ["rooms/1"], "it aged from when it arrived");
    reply("rooms/1", Ok(vec!["Hall"]));
    assert_eq!(rows(rooms), Some(vec!["Hall".to_owned()]));
}

#[test]
fn with_no_network_what_was_left_is_there_to_show() {
    let _run = first_run();
    with_the_kitchen_read();
    start_again_after(FRESH * 2);
    set_connection(Connection::Offline);
    let rooms = remote(|| Rooms(1));
    turn();
    assert_eq!(rows(rooms), Some(kitchen()));
    assert_eq!(rooms.activity(), Activity::Waiting);
    set_connection(Connection::Online);
    turn();
    assert_eq!(asked(), ["rooms/1"]);
}

#[test]
fn what_is_too_old_or_of_another_version_is_asked_for_as_if_it_were_not_there() {
    let _run = first_run();
    with_the_kitchen_read();
    start_again_after(LONGEST + FRESH);
    let rooms = remote(|| Rooms(1));
    turn();
    assert!(rooms.get().is_loading());
    turn();
    assert_eq!(asked(), ["rooms/1"]);
    reply("rooms/1", Ok(vec!["Kitchen"]));

    start_again_after(Duration::ZERO);
    let rooms = remote(|| LaterRooms(1));
    turn();
    assert!(rooms.get().is_loading());
    start_again_after(Duration::ZERO);
    let rooms = remote(|| Rooms(1));
    turn();
    assert!(rooms.get().is_loading(), "what no version reads is removed");
}

#[test]
fn what_was_left_replaces_nothing_newer() {
    let _run = first_run();
    with_the_kitchen_read();
    start_again_after(Duration::ZERO);
    let rooms = remote(|| Rooms(1));
    let attic = vec!["Attic".to_owned()];
    remote_cache().set(Rooms(1), attic.clone());
    turn();
    turn();
    assert_eq!(rows(rooms), Some(attic.clone()));

    start_again_after(Duration::ZERO);
    let rooms = remote(|| Rooms(1));
    turn();
    assert_eq!(
        rows(rooms),
        Some(attic),
        "the newer one was left in its place"
    );
}

#[test]
fn a_refresh_asks_though_what_was_left_is_fresh() {
    let _run = first_run();
    with_the_kitchen_read();
    start_again_after(Duration::ZERO);
    let rooms = remote(|| Rooms(1));
    rooms.refresh();
    turn();
    assert_eq!(rows(rooms), Some(kitchen()));
    turn();
    assert_eq!(asked(), ["rooms/1"]);
}

#[test]
fn what_was_said_to_be_out_of_date_is_so_for_the_next_run_whoever_held_it() {
    let _run = first_run();
    with_the_kitchen_read();
    remote_cache().invalidate(&Rooms(1));
    turn();
    start_again_after(Duration::ZERO);
    let rooms = mount(|| remote(|| Rooms(1)));
    turn();
    assert_eq!(rows(rooms.0), Some(kitchen()));
    turn();
    assert_eq!(asked(), ["rooms/1"]);
    reply("rooms/1", Ok(vec!["Kitchen"]));
    rooms.unmount();

    start_again_after(Duration::ZERO);
    remote_cache().invalidate_where(|rooms: &Rooms| rooms.0 == 1);
    turn();
    start_again_after(Duration::ZERO);
    let _rooms = remote(|| Rooms(1));
    turn();
    turn();
    assert_eq!(
        asked(),
        ["rooms/1"],
        "a run that read nothing of it said so"
    );
}

#[test]
fn an_answer_that_came_after_is_not_out_of_date_for_the_next_run() {
    let _run = first_run();
    with_the_kitchen_read();
    let rooms = mount(|| remote(|| Rooms(1)));
    remote_cache().invalidate(&Rooms(1));
    turn();
    reply("rooms/1", Ok(vec!["Hall"]));
    pass(Duration::from_secs(1));
    rooms.unmount();
    start_again_after(Duration::ZERO);
    let _rooms = remote(|| Rooms(1));
    turn();
    turn();
    assert_eq!(asked(), [""; 0]);
}

#[test]
fn signing_out_leaves_nothing_for_whoever_signs_in_next() {
    let _run = first_run();
    with_the_kitchen_read();
    start_again_after(Duration::ZERO);
    remote_cache().clear();
    turn();
    start_again_after(Duration::ZERO);
    let rooms = remote(|| Rooms(1));
    turn();
    assert!(
        rooms.get().is_loading(),
        "a run that never read it let go of it"
    );
}

#[test]
fn what_is_not_kept_across_runs_is_not_left() {
    let _run = first_run();
    remote_cache().set(Halls(1), kitchen());
    start_again_after(Duration::ZERO);
    let halls = remote(|| Halls(1));
    turn();
    assert!(halls.get().is_loading());
}

/// Puts a room first in every list.
#[derive(Clone)]
struct Build(&'static str);

impl Mutate for Build {
    type Output = Reply;
    type Error = ApiError;

    async fn send(self, _: RunId) -> Result<Reply, ApiError> {
        ask(format!("build/{}", self.0)).await
    }

    fn changes(&self, _: Result<&Reply, &ApiError>, changed: &mut Changed) {
        changed.all::<Rooms>();
    }

    fn draft(&self, drafts: &mut Drafts) {
        let name = self.0.to_owned();
        drafts.edit_where(|_: &Rooms| true, move |rooms| rooms.insert(0, name.clone()));
    }
}

#[test]
fn a_write_under_way_shows_on_what_was_left_as_on_what_was_held() {
    let _run = first_run();
    with_the_kitchen_read();
    start_again_after(Duration::ZERO);
    set_connection(Connection::Offline);
    let build = mutation::<Build>();
    build.run(Build("Attic"));
    let rooms = remote(|| Rooms(1));
    turn();
    assert_eq!(
        rows(rooms),
        Some(vec!["Attic".to_owned(), "Kitchen".to_owned()])
    );

    set_connection(Connection::Online);
    turn();
    reply("build/Attic", Ok(Vec::new()));
    turn();
    assert_eq!(asked(), ["build/Attic", "rooms/1"]);
    reply("rooms/1", Ok(vec!["Attic", "Kitchen"]));
    assert_eq!(
        rows(rooms),
        Some(vec!["Attic".to_owned(), "Kitchen".to_owned()])
    );
}
