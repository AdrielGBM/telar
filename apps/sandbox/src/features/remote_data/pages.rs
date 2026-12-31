//! The pages of the Remote data area.

use crate::core::contents::{Page, concepts};

pub const READING: Page = Page {
    intro: "A type says what it asks a server for and for how long to believe the answer. Whatever reads equal keys shares one request and one copy of what it brings, and gives up on it once nothing reads it. The server here is kept in memory and answers after a while.",
    concepts: concepts![
        remote_data/reading/refreshed(RefreshedProps) "Read, and refreshed" =>
            "remote reads what a type that implements Fetch asks for: Loading, then Ready, and it stays Ready while refresh asks again. activity says what is being done about it, a retry or the wait for a network, and refresh_error why the last refresh failed.";
        remote_data/reading/depends_on_another(DependsOnAnotherProps) "Once another has answered" =>
            "remote_when asks for nothing while its key is None, and reads Idle: the holidays wait for the country, which comes from the first answer. What has arrived is shown again without asking.";
        remote_data/reading/page_by_page(PageByPageProps) "A page at a time" =>
            "The page is part of the key, so each is held apart and turning back to one shows it at once. remote_cache().prefetch asks for the next one before anybody turns to it, and keep_previous shows the page before while one that is not there yet loads.";
        remote_data/reading/endless_list(EndlessListProps) "A list that goes on" =>
            "A type that implements FetchPages answers a page and what the next one is asked for with. remote_pages reads every row that arrived as one list, and load_next is called whenever the end comes near: a page already asked for is not asked for twice.";
        remote_data/reading/heard_as_it_happens(HeardAsItHappensProps) "Heard as it happens" =>
            "follow keeps a connection open while the page is shown, and feed.edit makes to the data what comes through it. A connection that drops is made again, and the whole asked for, for what was missed.";
    ],
};

pub const WRITING: Page = Page {
    intro: "A write is a type too: how it is sent, what it leaves out of date and what to show meanwhile. It belongs to the application and not to its page, so leaving the page does not lose it.",
    concepts: concepts![
        remote_data/writing/seen_at_once(SeenAtOnceProps) "Seen before it lands" =>
            "draft edits what is held as mutation::run is called. The edits of every write under way are made again over what the server last said, so one that is refused takes away its own and leaves the others.";
        remote_data/writing/waits_for_a_network(WaitsForANetworkProps) "Held back until there is a network" =>
            "With no network a write waits, and goes as it returns. Those with an equal Lane go one at a time and in order, and pending lists the ones that have yet to end.";
        remote_data/writing/there_the_next_time(ThereTheNextTimeProps) "There the next time" =>
            "Keep::across_runs leaves what was read for the next run of the application, which shows it before anybody is asked. With an Outbox a write is written down before it is sent: turn the network off, add flour and close the application, and it is sent as this page is opened again.";
    ],
};
