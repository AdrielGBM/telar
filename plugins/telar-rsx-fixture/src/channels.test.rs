use telar::testing::{Scoped, reset_runtime, scoped, texts};
use telar::{ComponentList, reset_layout_runtime, signal};

use super::{ChannelsProps, channels};

fn mounted(props: ChannelsProps) -> Scoped<ComponentList> {
    reset_layout_runtime();
    scoped(|| ComponentList::new(channels(props).expect("the component builds")))
}

/// Each placement of a view is handed values of its own, and a block among a call's children goes to the slot its elements name.
#[test]
fn a_view_draws_what_each_placement_hands_it_and_a_block_goes_to_its_slot() {
    reset_runtime();
    let (hue, level, detailed) = (signal(0.25), signal(0.75), signal(false));
    let tree = mounted(
        ChannelsProps::props()
            .hue(hue)
            .level(level)
            .detailed(detailed)
            .build(),
    );
    let channels = ["Channels", "Hue", "0.25", "Level", "0.75", "Loud", "Loud!"];
    assert_eq!(texts(&tree), channels);

    detailed.set(true);
    hue.set(0.5);
    level.set(0.1);
    assert_eq!(
        texts(&tree),
        [
            "Every channel",
            "Hue",
            "0.5",
            "Level",
            "0.1",
            "Quiet",
            "Quiet!",
            "of 7"
        ]
    );
}
