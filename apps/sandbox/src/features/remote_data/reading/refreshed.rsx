[logic]
use std::time::Duration;

use telar::remote::{Activity, Policy};

use crate::features::remote_data::server::{self, ServerError};

#[derive(Clone, PartialEq, Eq, Hash)]
struct Visits;

impl Fetch for Visits {
    type Data = u32;
    type Error = ServerError;

    async fn fetch(self) -> Result<u32, ServerError> {
        server::visits().await
    }

    fn policy() -> Policy<Self> {
        Policy::new().fresh_for(Duration::from_secs(60)).retries(1)
    }
}

let visits = remote(|| Visits);
let is_down = signal(false);
effect(move || server::set_down(is_down.get()));
let doing = move || match visits.activity() {
    Activity::Idle if visits.refresh_error().is_some() => "It could not be refreshed",
    Activity::Idle => "Up to date",
    Activity::Fetching => "Asking",
    Activity::Retrying { .. } => "Trying again",
    Activity::Waiting => "Waiting for a network",
};

[view]
col gap:12
    match $visits
        RemoteState::Idle | RemoteState::Loading
            spinner label:"Loading"
        RemoteState::Failed(_)
            text "The server does not answer" font_size:16 color:$theme.ink
        RemoteState::Ready(count)
            text "The server was asked {$count} times" font_size:16 color:$theme.ink
    text "{doing()}" font_size:13 color:$theme.muted
    row gap:16 align:center
        button label:"Refresh" on_press:(move |_| visits.refresh())
        switch label:"The server is down" selected:is_down
