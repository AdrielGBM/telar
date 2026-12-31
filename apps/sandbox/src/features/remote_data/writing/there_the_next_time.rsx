[logic]
use std::time::Duration;

use serde::{Deserialize, Serialize};
use telar::remote::{
    Changed, Connection, Drafts, Keep, MutationPolicy, Outbox, Policy, RunId, peek_connection,
    set_connection,
};

use crate::features::remote_data::server::{self, ServerError};

const A_DAY: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
struct Pantry;

impl Fetch for Pantry {
    type Data = Vec<String>;
    type Error = ServerError;

    async fn fetch(self) -> Result<Vec<String>, ServerError> {
        server::items().await
    }

    fn policy() -> Policy<Self> {
        Policy::new().keep(Keep::named("pantry", 1).across_runs(A_DAY))
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Stock {
    name: String,
}

impl Mutate for Stock {
    type Output = ();
    type Error = ServerError;

    async fn send(self, _run: RunId) -> Result<(), ServerError> {
        server::add_item(self.name).await
    }

    fn changes(&self, _: Result<&(), &ServerError>, changed: &mut Changed) {
        changed.all::<Pantry>();
    }

    fn draft(&self, drafts: &mut Drafts) {
        let shown = format!("{}, on its way", self.name);
        drafts.edit(Pantry, move |items| items.push(shown.clone()));
    }

    fn policy() -> MutationPolicy<Self> {
        MutationPolicy::new().outbox(Outbox::named("stock", 1))
    }
}

remote_cache().resume::<Stock>();
let pantry = remote(|| Pantry);
let stock = mutation::<Stock>();
let is_offline = signal(false);
let reported = peek_connection();
effect(move || {
    set_connection(match is_offline.get() {
        true => Connection::Offline,
        false => reported,
    });
});
on_cleanup(move || set_connection(reported));

[view]
col gap:12
    if let RemoteState::Ready(items) = $pantry
        for item in $items key item.clone()
            text "{$item}" font_size:14 color:$theme.ink
    else
        spinner label:"Loading"
    button label:"Add flour" on_press:(move |_| stock.run(Stock { name: "Flour".to_owned() }))
    switch label:"No network" selected:is_offline
