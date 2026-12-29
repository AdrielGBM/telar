[logic]
use crate::features::remote_data::server::{self, CityPage, ServerError};

#[derive(Clone, PartialEq, Eq, Hash)]
struct Cities {
    page: usize,
}

impl Fetch for Cities {
    type Data = CityPage;
    type Error = ServerError;

    async fn fetch(self) -> Result<CityPage, ServerError> {
        server::cities(self.page).await
    }
}

let page = signal(1);
let cities = remote(move || Cities { page: page.get() }).keep_previous();
let is_turning = move || cities.is_previous();
let is_last = move || cities.data().is_none_or(|cities| cities.is_last);
// Asked for as the page before it is shown, so it is there when it is turned to.
effect(move || {
    if !is_turning() && !is_last() {
        remote_cache().prefetch(Cities {
            page: page.get() + 1,
        });
    }
});

[view]
col gap:12
    match $cities
        RemoteState::Idle | RemoteState::Loading
            spinner label:"Loading"
        RemoteState::Failed(_)
            text "The server does not answer" font_size:14 color:$theme.ink
        RemoteState::Ready(cities)
            for city in $cities.names.clone() key *city
                text "{$city}" font_size:14 color:(if is_turning() { $theme.muted } else { $theme.ink })
    row gap:10 align:center
        button label:"Previous" disabled:($page == 1) on_press:(move |_| page.update(|page| *page -= 1))
        text "Page {$page}" font_size:13 color:$theme.muted
        button label:"Next" disabled:(is_turning() || is_last()) on_press:(move |_| page.update(|page| *page += 1))
