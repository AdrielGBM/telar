[logic]
use telar::remote::{Activity, Feed, LocalFuture};

use crate::features::remote_data::server::{self, Entry, ServerError};

#[derive(Clone, PartialEq, Eq, Hash)]
struct Arrivals;

impl Fetch for Arrivals {
    type Data = Vec<Entry>;
    type Error = ServerError;

    async fn fetch(self) -> Result<Vec<Entry>, ServerError> {
        server::arrivals().await
    }

    fn follow(self, feed: Feed<Self>) -> Option<LocalFuture<Result<(), ServerError>>> {
        Some(Box::pin(async move {
            loop {
                let arrived = server::next_arrival().await?;
                feed.edit(move |arrivals| {
                    if arrivals.iter().all(|known| known.id != arrived.id) {
                        arrivals.push(arrived.clone());
                    }
                });
            }
        }))
    }
}

let arrivals = remote(|| Arrivals);
let is_down = signal(false);
effect(move || server::set_down(is_down.get()));
let doing = move || match arrivals.activity() {
    Activity::Idle if arrivals.refresh_error().is_some() => "Out of touch",
    Activity::Idle => "Listening",
    Activity::Fetching => "Asking for the whole list",
    Activity::Retrying { .. } => "Trying again",
    Activity::Waiting => "Waiting for a network",
};

[view]
col gap:12
    if let RemoteState::Ready(arrivals) = $arrivals
        for arrival in $arrivals key arrival.id
            text "{$arrival.title}" font_size:14 color:$theme.ink
    else
        spinner label:"Loading"
    text "{doing()}" font_size:13 color:$theme.muted
    switch label:"The server is down" selected:is_down
