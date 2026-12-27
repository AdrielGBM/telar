[logic]
use super::samples::SOURCES;

pub struct Props {}

let open = signal(false);

[view]
collapsible open:open
    activity_item slot:"trigger" label:t!("sources.used", count = SOURCES.len())
        icon slot:"leading" name:"lucide:globe" icon_size:14
    activity
        for source in SOURCES.iter() key source.address
            activity_item label:(source.peek().title) detail:(source.peek().site) to:(external(source.peek().address))
