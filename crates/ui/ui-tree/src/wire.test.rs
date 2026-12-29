use std::borrow::Cow;
use std::time::Duration;

use geometry_core::{Insets, Rect, Size};
use wire_core::{decode, encode};

use super::*;

#[test]
fn a_walked_tree_round_trips_and_owns_its_names() {
    let nodes = vec![
        SegmentNodeInfo {
            id: 0,
            name: Cow::Borrowed("Root"),
            depth: 0,
            rect: Rect::new(0.0, 0.0, 800.0, 600.0),
            padding: Insets::new(1.0, 2.0, 3.0, 4.0),
            margin: Insets::default(),
            border: Insets::new(1.0, 1.0, 1.0, 1.0),
            gap: Size::new(8.0, 4.0),
        },
        SegmentNodeInfo {
            id: 1,
            name: Cow::Owned("Fila".to_owned()),
            depth: 1,
            rect: Rect::new(10.0, 10.0, 100.0, 20.0),
            padding: Insets::default(),
            margin: Insets::new(0.0, 0.0, 4.0, 0.0),
            border: Insets::default(),
            gap: Size::ZERO,
        },
    ];
    let read = decode::<Vec<SegmentNodeInfo>>(&encode(&nodes)).unwrap();
    assert_eq!(format!("{read:?}"), format!("{nodes:?}"));
    assert!(read.iter().all(|node| matches!(node.name, Cow::Owned(_))));
}

#[test]
fn the_bytes_of_a_walked_tree_are_pinned_to_the_wire_version() {
    let nodes = vec![
        SegmentNodeInfo {
            id: 0,
            name: Cow::Borrowed("Root"),
            depth: 0,
            rect: Rect::new(0.0, 0.0, 800.0, 600.0),
            padding: Insets::new(1.0, 2.0, 3.0, 4.0),
            margin: Insets::default(),
            border: Insets::new(1.0, 1.0, 1.0, 1.0),
            gap: Size::new(8.0, 4.0),
        },
        SegmentNodeInfo {
            id: 1,
            name: Cow::Owned("Fila".to_owned()),
            depth: 1,
            rect: Rect::new(10.0, 10.0, 100.0, 20.0),
            padding: Insets::default(),
            margin: Insets::new(0.0, 0.0, 4.0, 0.0),
            border: Insets::default(),
            gap: Size::ZERO,
        },
    ];
    wire_core::assert_golden!("src/wire_golden/segment.hex", &encode(&nodes));
}

/// An answer with every kind of block, cell, control and entry in it.
fn every_block() -> PanelAnswer {
    let key = PanelKey {
        kind: 0x5eed_0000_cafe,
        nth: 1,
    };
    let button = PanelControl::Button {
        action: 1,
        label: "Send again".into(),
        tone: PanelTone::Danger,
        disabled: true,
    };
    let switch = PanelControl::Switch {
        action: 0,
        label: "Offline".into(),
        on: true,
    };
    let fact = |label: &str, value| PanelFact {
        label: label.into(),
        value,
    };
    let entry = |what: &str, course| PanelEntry {
        what: what.into(),
        with: Some("Settings".into()),
        about: None,
        at: Duration::from_millis(1_500),
        course,
    };
    PanelAnswer {
        panels: vec![PanelInfo {
            key,
            title: "Connection".into(),
        }],
        shown: Some(PanelReport {
            key,
            blocks: vec![
                PanelBlock::Heading("Socket".into()),
                PanelBlock::Facts(vec![
                    fact("Address", "wss://localhost".into()),
                    fact("Attempts", 3.into()),
                    fact("Open for", Duration::from_secs(90).into()),
                    fact("Encrypted", false.into()),
                    fact("State", PanelCell::state("open", PanelTone::Success)),
                ]),
                PanelBlock::Text(PanelText {
                    shown: "the peer went away".into(),
                    omitted: 412,
                }),
                PanelBlock::Controls(vec![switch, button.clone()]),
                PanelBlock::Table(PanelTable {
                    headers: vec!["Message".into(), "Size".into()],
                    rows: vec![PanelRow {
                        key: "7".into(),
                        cells: vec!["hello".into(), 128.into()],
                        controls: vec![button],
                        opens: true,
                    }],
                    omitted: 3,
                }),
            ],
            detail: Some(PanelDetail {
                row: "7".into(),
                blocks: vec![PanelBlock::Data(PanelData {
                    label: "Body".into(),
                    nodes: vec![
                        PanelNode {
                            depth: 0,
                            name: String::new(),
                            value: "Message".into(),
                        },
                        PanelNode {
                            depth: 1,
                            name: "words".into(),
                            value: "[2]".into(),
                        },
                    ],
                    omitted: 2,
                })],
            }),
            history: PanelHistory {
                entries: vec![
                    entry("Opened", PanelCourse::Moment),
                    entry("Load", PanelCourse::Running),
                    PanelEntry {
                        about: Some("7".into()),
                        with: None,
                        ..entry(
                            "Send",
                            PanelCourse::Ended {
                                lasted: Duration::from_millis(20),
                                tone: PanelTone::Warning,
                            },
                        )
                    },
                ],
                dropped: 9,
            },
        }),
        elapsed: Duration::from_secs(4),
    }
}

#[test]
fn a_panel_with_every_block_reads_back_as_it_was() {
    let answer = every_block();
    assert_eq!(decode::<PanelAnswer>(&encode(&answer)).unwrap(), answer);
    let ask = PanelAsk {
        shown: Some(answer.panels[0].key),
        open_row: Some("7".into()),
    };
    assert_eq!(decode::<PanelAsk>(&encode(&ask)).unwrap(), ask);
}

#[test]
fn the_bytes_of_a_panel_are_pinned_to_the_wire_version() {
    wire_core::assert_golden!("src/wire_golden/panel.hex", &encode(&every_block()));
}
