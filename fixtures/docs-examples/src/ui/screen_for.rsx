[logic]
use crate::{Screen, Tab};

pub struct Props {
    pub tab: Tab,
    pub page: Screen,
}
let reading = props.tab == Tab::Reading;
let inbox = props.page == Screen::Inbox;

[view]
text "{reading} {inbox}"
