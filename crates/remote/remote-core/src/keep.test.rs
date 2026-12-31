use std::time::Duration;

use super::*;
use crate::engine::take_up;
use crate::test_server::{ApiError, FRESH, Todos, ask, asked, mount, pass, reply, run, turn};
use crate::{Policy, remote, remote_cache};

macro_rules! kept {
    ($name:ident, $path:literal, $keep:expr) => {
        #[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        struct $name(u32);

        impl Fetch for $name {
            type Data = Vec<String>;
            type Error = ApiError;

            async fn fetch(self) -> Result<Vec<String>, ApiError> {
                let rows = ask(format!(concat!($path, "/{}"), self.0)).await?;
                Ok(rows.into_iter().map(str::to_owned).collect())
            }

            fn policy() -> Policy<Self> {
                Policy::new().fresh_for(FRESH).keep($keep)
            }
        }
    };
}

kept!(Rooms, "rooms", Keep::named("rooms", 1));
kept!(LaterRooms, "rooms", Keep::named("rooms", 2));

/// What `program` answers, run where nothing else was.
fn in_a_program<T: Send + 'static>(program: impl FnOnce() -> T + Send + 'static) -> T {
    let running = std::thread::spawn(|| {
        let _run = run();
        program()
    });
    running.join().expect("the program ends")
}

fn with_a_room_of_age(age: Duration) -> String {
    in_a_program(move || {
        remote_cache().prefetch(Rooms(1));
        remote_cache().prefetch(Todos(1));
        turn();
        reply("rooms/1", Ok(vec!["Kitchen"]));
        reply("todos/1", Ok(vec!["Milk"]));
        pass(age);
        write_down().expect("a room is kept")
    })
}

fn kitchen() -> Vec<String> {
    vec!["Kitchen".to_owned()]
}

#[test]
fn the_program_that_takes_over_shows_what_is_kept_as_old_as_it_was() {
    let written = with_a_room_of_age(FRESH / 2);
    in_a_program(move || {
        take_up(&written);
        let rooms = mount(|| remote(|| Rooms(1)));
        assert_eq!(rooms.0.data().as_deref(), Some(&kitchen()));
        turn();
        assert_eq!(asked(), [""; 0], "it is fresh");
        rooms.unmount();
        turn();

        pass(FRESH / 2);
        let rooms = mount(|| remote(|| Rooms(1)));
        assert_eq!(rooms.0.data().as_deref(), Some(&kitchen()));
        turn();
        assert_eq!(asked(), ["rooms/1"], "it aged from when it arrived");
    });
}

#[test]
fn what_was_taken_over_is_asked_for_by_whoever_reads_it_here() {
    let written = with_a_room_of_age(FRESH);
    in_a_program(move || {
        take_up(&written);
        let _rooms = remote(|| Rooms(1));
        let told = remote_cache().told().resources;
        assert_eq!(told[0].asked_at.file(), file!());
    });
}

#[test]
fn what_is_not_kept_is_asked_for_again() {
    let written = with_a_room_of_age(Duration::ZERO);
    in_a_program(move || {
        take_up(&written);
        let todos = remote(|| Todos(1));
        assert!(todos.get().is_loading());
    });
}

#[test]
fn what_was_out_of_date_is_shown_and_asked_for_again() {
    let written = in_a_program(|| {
        remote_cache().prefetch(Rooms(1));
        turn();
        reply("rooms/1", Ok(vec!["Kitchen"]));
        remote_cache().invalidate(&Rooms(1));
        write_down().expect("a room is kept")
    });
    in_a_program(move || {
        take_up(&written);
        let rooms = remote(|| Rooms(1));
        assert!(rooms.get().is_ready());
        turn();
        assert_eq!(asked(), ["rooms/1"]);
    });
}

#[test]
fn what_another_version_wrote_is_asked_for_again() {
    let written = with_a_room_of_age(Duration::ZERO);
    in_a_program(move || {
        take_up(&written);
        assert!(remote(|| LaterRooms(1)).get().is_loading());
    });
}

#[test]
fn a_program_that_asked_already_shows_what_was_kept_until_it_has_its_own() {
    let written = with_a_room_of_age(Duration::ZERO);
    in_a_program(move || {
        remote_cache().set(Rooms(1), vec!["Attic".to_owned()]);
        let hall = remote(|| Rooms(1));
        take_up(&written);
        assert_eq!(hall.data().as_deref(), Some(&vec!["Attic".to_owned()]));
    });
    let written = with_a_room_of_age(FRESH);
    in_a_program(move || {
        let rooms = remote(|| Rooms(1));
        turn();
        asked();
        take_up(&written);
        assert_eq!(rooms.data().as_deref(), Some(&kitchen()));
        turn();
        assert_eq!(asked(), ["rooms/1"]);
        reply("rooms/1", Ok(vec!["Hall"]));
        assert_eq!(rooms.data().as_deref(), Some(&vec!["Hall".to_owned()]));
    });
}

#[test]
fn what_nobody_used_yet_is_handed_on_to_the_next_program() {
    let written = with_a_room_of_age(Duration::ZERO);
    let handed_on = in_a_program(move || {
        take_up(&written);
        write_down().expect("the room is still kept")
    });
    in_a_program(move || {
        take_up(&handed_on);
        assert!(remote(|| Rooms(1)).get().is_ready());
    });
}

#[test]
fn what_nobody_used_yet_is_known_to_the_cache_and_goes_with_it() {
    let written = with_a_room_of_age(Duration::ZERO);
    let again = written.clone();
    in_a_program(move || {
        take_up(&written);
        remote_cache().invalidate(&Rooms(1));
        let rooms = remote(|| Rooms(1));
        assert_eq!(rooms.data().as_deref(), Some(&kitchen()));
        turn();
        assert_eq!(asked(), ["rooms/1"]);
    });
    in_a_program(move || {
        take_up(&again);
        remote_cache().clear();
        assert!(remote(|| Rooms(1)).get().is_loading());
    });
}

#[test]
#[should_panic(expected = "a resource is kept under a name of its own")]
fn two_resources_under_one_name_are_refused() {
    let _run = run();
    remote_cache().prefetch(Rooms(1));
    remote_cache().prefetch(LaterRooms(1));
}
