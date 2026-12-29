[logic]
use crate::features::remote_data::server::{self, ServerError};

#[derive(Clone, PartialEq, Eq, Hash)]
struct CountryOf {
    person: &'static str,
}

impl Fetch for CountryOf {
    type Data = &'static str;
    type Error = ServerError;

    async fn fetch(self) -> Result<&'static str, ServerError> {
        server::country_of(self.person).await
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Holidays {
    country: &'static str,
}

impl Fetch for Holidays {
    type Data = Vec<&'static str>;
    type Error = ServerError;

    async fn fetch(self) -> Result<Vec<&'static str>, ServerError> {
        server::holidays(self.country).await
    }
}

let person = signal("Ana");
let country = remote(move || CountryOf {
    person: person.get(),
});
// Nothing is asked for until the first has answered, nor again while it answers the same.
let holidays =
    remote_when(move || country.data().map(|country| Holidays { country: *country }));

[view]
col gap:12
    row gap:10
        button label:"Ana" on_press:(move |_| person.set("Ana"))
        button label:"Bruno" on_press:(move |_| person.set("Bruno"))
    match $holidays
        RemoteState::Idle
            text "Finding out where {$person} lives" font_size:14 color:$theme.muted
        RemoteState::Loading
            text "Asking for the holidays there" font_size:14 color:$theme.muted
        RemoteState::Failed(_)
            text "The server does not answer" font_size:14 color:$theme.ink
        RemoteState::Ready(days)
            for day in $days key *day
                text "{$day}" font_size:14 color:$theme.ink
