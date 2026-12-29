[logic]
use telar::remote::Page;

use crate::features::remote_data::server::{self, Entry, ServerError};

/// How far below the view the rows end, in px, as the next page is called for.
const NEAR_THE_END: f32 = 120.0;

#[derive(Clone, PartialEq, Eq, Hash)]
struct Journal;

impl FetchPages for Journal {
    type Item = Entry;
    type Cursor = u32;
    type Error = ServerError;

    async fn fetch_page(self, at: Option<u32>) -> Result<Page<Entry, u32>, ServerError> {
        server::journal(at.unwrap_or(1)).await
    }
}

let journal = remote_pages(|| Journal);
let view = signal(None::<ScrollViewport>);
effect(move || {
    let left = view.get().and_then(|view| {
        let end = view.max_offset_y()?;
        Some(end - view.offset().1.get())
    });
    if left.is_some_and(|left| left < NEAR_THE_END) {
        journal.load_next();
    }
});
let is_down = signal(false);
effect(move || server::set_down(is_down.get()));
let held = move || journal.data().map_or(0, |entries| entries.len());

[view]
col gap:12 width:100%
    scroll height:220 width:100% a11y_label:"Journal" track_viewport:view
        col width:100%
            if let RemoteState::Ready(entries) = $journal
                for entry in $entries key entry.id virtual row_height:32
                    row height:32 align:center pad_x:12
                        text "{$entry.title}" font_size:14 color:$theme.ink
            if !journal.data().is_some() || journal.is_loading_next()
                row height:40 pad_x:12 align:center
                    spinner label:"Loading"
    text "{held()} rows held" font_size:13 color:$theme.muted
    if journal.refresh_error().is_some()
        row gap:10 align:center
            text "The next page did not arrive" font_size:13 color:$theme.ink
            button label:"Try again" on_press:(move |_| journal.load_next())
    switch label:"The server is down" selected:is_down
