//! The byte spelling of what crosses from a guest to a host's overlay: the component tree an inspector reads, and the panels of the application's own.

use wire_core::{wire_enum, wire_struct};

use crate::{
    PanelAnswer, PanelAsk, PanelBlock, PanelCell, PanelControl, PanelCourse, PanelData,
    PanelDetail, PanelEntry, PanelFact, PanelHistory, PanelInfo, PanelKey, PanelNode, PanelReport,
    PanelRow, PanelTable, PanelText, PanelTone, SegmentNodeInfo,
};

wire_struct!(SegmentNodeInfo {
    id,
    name,
    depth,
    rect,
    padding,
    margin,
    border,
    gap
});

wire_struct!(PanelKey { kind, nth });
wire_struct!(PanelAsk { shown, open_row });
wire_struct!(PanelAnswer {
    panels,
    shown,
    elapsed
});
wire_struct!(PanelInfo { key, title });
wire_struct!(PanelReport {
    key,
    blocks,
    detail,
    history
});
wire_struct!(PanelDetail { row, blocks });
wire_struct!(PanelFact { label, value });
wire_struct!(PanelText { shown, omitted });
wire_struct!(PanelData {
    label,
    nodes,
    omitted
});
wire_struct!(PanelNode { depth, name, value });
wire_struct!(PanelTable {
    headers,
    rows,
    omitted
});
wire_struct!(PanelRow {
    key,
    cells,
    controls,
    opens
});
wire_struct!(PanelHistory { entries, dropped });
wire_struct!(PanelEntry {
    what,
    with,
    about,
    at,
    course
});

wire_enum!(PanelBlock {
    Heading(text) = 0,
    Facts(facts) = 1,
    Text(text) = 2,
    Data(data) = 3,
    Table(table) = 4,
    Controls(controls) = 5,
});

wire_enum!(PanelCell {
    Text(text) = 0,
    Number(number) = 1,
    Lasted(time) = 2,
    Flag(flag) = 3,
    State(name, tone) = 4,
});

wire_enum!(PanelTone {
    Neutral = 0,
    Info = 1,
    Success = 2,
    Warning = 3,
    Danger = 4,
});

wire_enum!(PanelControl {
    Button {
        action,
        label,
        tone,
        disabled
    } = 0,
    Switch { action, label, on } = 1,
});

wire_enum!(PanelCourse {
    Moment = 0,
    Running = 1,
    Ended { lasted, tone } = 2,
});

#[cfg(test)]
#[path = "wire.test.rs"]
mod tests;
