[logic]
use std::convert::Infallible;

use telar::remote::{
    Activity, Changed, Connection, Lane, RunId, peek_connection, set_connection,
};

use crate::features::remote_data::server::ANSWERS_AFTER;

#[derive(Clone, PartialEq)]
struct SaveNote {
    text: &'static str,
}

impl Mutate for SaveNote {
    type Output = ();
    type Error = Infallible;

    async fn send(self, _run: RunId) -> Result<(), Infallible> {
        wait(ANSWERS_AFTER).await;
        Ok(())
    }

    fn changes(&self, _: Result<&(), &Infallible>, _: &mut Changed) {}

    // One after another, so the last one written is the one the server is left with.
    fn lane(&self) -> Option<Lane> {
        Some(Lane::of("note"))
    }
}

let save = mutation::<SaveNote>();
let is_offline = signal(false);
let reported = peek_connection();
effect(move || {
    set_connection(match is_offline.get() {
        true => Connection::Offline,
        false => reported,
    });
});
on_cleanup(move || set_connection(reported));
let doing = move || match save.activity() {
    Activity::Idle => "Everything is saved",
    Activity::Waiting => "It will be saved once there is a network",
    Activity::Fetching | Activity::Retrying { .. } => "Saving",
};

[view]
col gap:12
    row gap:10
        button label:"Write a line" on_press:(move |_| save.run(SaveNote { text: "A line" }))
        button label:"Write another" on_press:(move |_| save.run(SaveNote { text: "Another" }))
    for (at, note) in save.pending().into_iter().enumerate() key *at
        text "{$note.text}" font_size:14 color:$theme.ink
    text "{doing()}" font_size:13 color:$theme.muted
    switch label:"No network" selected:is_offline
