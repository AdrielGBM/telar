[logic]
use std::cell::{Cell, RefCell};
use std::time::Duration;

use telar::backend::{
    PanelAnswer, PanelAsk, PanelBlock, PanelCell, PanelControl, PanelCourse, PanelData,
    PanelDetail, PanelEntry, PanelFact, PanelHistory, PanelInfo, PanelKey, PanelNode,
    PanelReport, PanelRow, PanelTable, PanelTone,
};
use telar::preview::{by_role, by_text};
use telar::{Role, on_cleanup, use_locale};

use crate::{PanelSource, Panels, strings};

const SEND: u32 = 0;
const OFFLINE: u32 = 1;
const SEND_AGAIN: u32 = 2;

/// Panels as an application would register them, with a connection whose buttons do what they say.
struct Sample {
    panels: Vec<PanelInfo>,
    say: fn(&Connection) -> Vec<PanelBlock>,
    connection: RefCell<Connection>,
}

#[derive(Default)]
struct Connection {
    is_offline: bool,
    sent: u32,
}

impl PanelSource for Sample {
    fn read(&self, ask: &PanelAsk) -> Option<PanelAnswer> {
        let connection = self.connection.borrow();
        let shown = ask
            .shown
            .filter(|key| self.panels.iter().any(|panel| panel.key == *key));
        let detail = ask.open_row.clone().map(|row| PanelDetail {
            blocks: vec![body(&row)],
            row,
        });
        Some(PanelAnswer {
            panels: self.panels.clone(),
            shown: shown.map(|key| PanelReport {
                key,
                blocks: (self.say)(&connection),
                detail,
                history: happened(connection.sent),
            }),
            elapsed: seconds(65.0),
        })
    }

    fn press(&self, action: u32) {
        let mut connection = self.connection.borrow_mut();
        match action {
            OFFLINE => connection.is_offline = !connection.is_offline,
            _ => connection.sent += 1,
        }
    }
}

/// One that says panels cannot be read where it is.
struct Unread;

impl PanelSource for Unread {
    fn read(&self, _ask: &PanelAsk) -> Option<PanelAnswer> {
        None
    }

    fn press(&self, _action: u32) {}
}

fn following(source: impl PanelSource + 'static) -> Panels {
    let panels = Panels::new();
    let following = panels.follow(source);
    on_cleanup(move || drop(following));
    panels
}

fn info(nth: u32, title: &str) -> PanelInfo {
    PanelInfo {
        key: PanelKey { kind: 1, nth },
        title: title.into(),
    }
}

fn sample(title: &str, say: fn(&Connection) -> Vec<PanelBlock>) -> Panels {
    following(Sample {
        panels: vec![info(0, title), info(1, "Drafts"), info(2, "Router")],
        say,
        connection: RefCell::default(),
    })
}

/// Panels of which the first goes once it has been listed, as with the page that registered it.
#[derive(Default)]
struct Leaving {
    is_gone: Cell<bool>,
}

impl PanelSource for Leaving {
    fn read(&self, _ask: &PanelAsk) -> Option<PanelAnswer> {
        let mut panels = vec![info(1, "Drafts"), info(2, "Router")];
        if !self.is_gone.replace(true) {
            panels.insert(0, info(0, "Sync"));
        }
        Some(PanelAnswer {
            panels,
            ..PanelAnswer::default()
        })
    }

    fn press(&self, _action: u32) {}
}

fn none() -> Panels {
    following(Sample {
        panels: Vec::new(),
        say: connection,
        connection: RefCell::default(),
    })
}

fn seconds(seconds: f64) -> Duration {
    Duration::from_secs_f64(seconds)
}

/// The text of the language in force.
fn spoken(arabic: &str, english: &str, spanish: &str) -> String {
    let locale = use_locale().map(|locale| locale.to_string());
    match locale.as_deref() {
        Some("ar") => arabic,
        Some("es") => spanish,
        _ => english,
    }
    .into()
}

fn fact(label: impl Into<String>, value: impl Into<PanelCell>) -> PanelFact {
    PanelFact {
        label: label.into(),
        value: value.into(),
    }
}

fn button(action: u32, label: &str, tone: PanelTone) -> PanelControl {
    PanelControl::Button {
        action,
        label: label.into(),
        tone,
        disabled: false,
    }
}

fn part(depth: usize, name: &str, value: &str) -> PanelNode {
    PanelNode {
        depth,
        name: name.into(),
        value: value.into(),
    }
}

fn body(row: &str) -> PanelBlock {
    PanelBlock::Data(PanelData {
        label: "Body".into(),
        nodes: vec![
            part(0, "", "Message"),
            part(1, "id", row),
            part(1, "to", "[2]"),
            part(2, "0", "\"ada\""),
            part(2, "1", "\"grace\""),
            part(1, "retries", "0"),
        ],
        omitted: 0,
    })
}

fn message(id: u32, name: &str, state: PanelCell, bytes: u32) -> PanelRow {
    PanelRow {
        key: id.to_string(),
        cells: vec![name.into(), state, bytes.into()],
        controls: vec![button(SEND_AGAIN, "Send again", PanelTone::Neutral)],
        opens: true,
    }
}

fn messages(sent: u32) -> PanelTable {
    let delivered = || PanelCell::state("delivered", PanelTone::Success);
    let mut rows = vec![
        message(7, "cursor.moved", delivered(), 48),
        message(
            8,
            "layer.renamed",
            PanelCell::state("refused", PanelTone::Danger),
            1_204,
        ),
        message(
            9,
            "comment.added",
            PanelCell::state("waiting", PanelTone::Warning),
            310,
        ),
    ];
    rows.extend((0..sent).map(|nth| message(20 + nth, "ping", delivered(), 4)));
    PanelTable {
        headers: ["Message", "State", "Bytes"].map(Into::into).into(),
        rows,
        omitted: 0,
    }
}

fn entry(what: &str, with: Option<&str>, at: f64, course: PanelCourse) -> PanelEntry {
    PanelEntry {
        what: what.into(),
        with: with.map(Into::into),
        about: with.map(|_| "8".into()),
        at: seconds(at),
        course,
    }
}

fn ended(lasted: f64, tone: PanelTone) -> PanelCourse {
    PanelCourse::Ended {
        lasted: seconds(lasted),
        tone,
    }
}

fn happened(sent: u32) -> PanelHistory {
    let mut entries = vec![
        entry("Connected", None, 0.2, ended(0.184, PanelTone::Success)),
        entry("Received", Some("cursor.moved"), 4.1, PanelCourse::Moment),
        entry(
            "Send",
            Some("layer.renamed"),
            31.8,
            ended(1.6, PanelTone::Danger),
        ),
        entry("Reconnect", None, 52.7, PanelCourse::Running),
    ];
    entries.extend((0..sent).map(|_| entry("Send", None, 65.0, PanelCourse::Moment)));
    PanelHistory {
        entries,
        dropped: 0,
    }
}

fn state(connection: &Connection) -> PanelCell {
    match connection.is_offline {
        true => PanelCell::state("offline", PanelTone::Warning),
        false => PanelCell::state("open", PanelTone::Success),
    }
}

fn connection(connection: &Connection) -> Vec<PanelBlock> {
    vec![
        PanelBlock::Facts(vec![
            fact("State", state(connection)),
            fact("Sent", connection.sent),
        ]),
        PanelBlock::Controls(vec![
            button(SEND, "Send a ping", PanelTone::Neutral),
            PanelControl::Switch {
                action: OFFLINE,
                label: "Offline".into(),
                on: connection.is_offline,
            },
        ]),
        PanelBlock::Heading("Messages".into()),
        PanelBlock::Table(messages(connection.sent)),
    ]
}

fn every_block(sample: &Connection) -> Vec<PanelBlock> {
    let mut blocks = connection(sample);
    blocks.extend([
        PanelBlock::Heading("Settings".into()),
        PanelBlock::Facts(vec![
            fact("Address", "wss://sync.example.com/v2/rooms/harbor"),
            fact("Round trip", seconds(0.043)),
            fact("Compressed", true),
        ]),
        PanelBlock::Data(PanelData {
            label: "Settings".into(),
            nodes: vec![
                part(0, "", "Settings"),
                part(1, "heartbeat", "30"),
                part(1, "token", "None"),
                part(1, "rooms", "[2]"),
                part(2, "0", "\"harbor\""),
                part(2, "1", "\"quarry\""),
            ],
            omitted: 0,
        }),
        PanelBlock::Heading("Last error".into()),
        PanelBlock::Text("ConnectionReset {\n    after: 1.6s,\n    sent: 1204,\n}".into()),
        PanelBlock::Controls(vec![
            button(SEND, "Forget the session", PanelTone::Danger),
            PanelControl::Button {
                action: SEND,
                label: "Join a room".into(),
                tone: PanelTone::Neutral,
                disabled: true,
            },
        ]),
    ]);
    blocks
}

fn cut_short(sample: &Connection) -> Vec<PanelBlock> {
    let mut table = messages(sample.sent);
    table.omitted = 1_840;
    vec![
        PanelBlock::Heading("Messages".into()),
        PanelBlock::Table(table),
        PanelBlock::Heading("Document".into()),
        PanelBlock::Data(PanelData {
            label: "Document".into(),
            nodes: vec![
                part(0, "", "[5210]"),
                part(1, "0", "Layer"),
                part(1, "1", "Layer"),
            ],
            omitted: 3_208,
        }),
        PanelBlock::Text(telar::backend::PanelText {
            shown: "a trace that goes on".into(),
            omitted: 70_412,
        }),
    ]
}

fn long_words(_sample: &Connection) -> Vec<PanelBlock> {
    let row = |key: &str, cells: [PanelCell; 3]| PanelRow {
        key: key.into(),
        cells: cells.into(),
        controls: Vec::new(),
        opens: true,
    };
    let refused = || {
        PanelCell::state(
            spoken("مرفوض لانتهاء الصلاحية", "unauthenticated", "no autenticada"),
            PanelTone::Danger,
        )
    };
    vec![
        PanelBlock::Facts(vec![
            fact(
                spoken(
                    "إعدادات المزامنة المشتركة",
                    "Internationalization",
                    "Internacionalización",
                ),
                spoken(
                    "المستخدمون المتصلون بالمستند الآن",
                    "Straightforwardly misconfigured",
                    "Desafortunadamente desconfigurada",
                ),
            ),
            fact(
                spoken("الاستيثاق", "Authentication", "Autenticación"),
                refused(),
            ),
        ]),
        PanelBlock::Controls(vec![
            button(
                SEND,
                &spoken(
                    "إعادة المزامنة بالكامل",
                    "Resynchronize everything",
                    "Volver a sincronizarlo todo",
                ),
                PanelTone::Neutral,
            ),
            PanelControl::Switch {
                action: OFFLINE,
                label: spoken(
                    "العمل دون اتصال",
                    "Work without a connection",
                    "Trabajar sin conexión",
                ),
                on: false,
            },
        ]),
        PanelBlock::Table(PanelTable {
            headers: vec![
                spoken("المستند", "Document", "Documento"),
                spoken("الحالة", "Synchronization", "Sincronización"),
                spoken("المدة", "Duration", "Duración"),
            ],
            rows: vec![
                row(
                    "a",
                    [
                        spoken(
                            "المواصفات التقنية",
                            "Counterrevolutionaries.md",
                            "Electroencefalografista.md",
                        )
                        .into(),
                        refused(),
                        seconds(4_210.0).into(),
                    ],
                ),
                row("b", ["b.md".into(), true.into(), seconds(0.007).into()]),
            ],
            omitted: 0,
        }),
    ]
}

[previews "Devtools/State panel" layout:fullscreen]
What a plugin or the application holds that is on no screen, as the panels registered with `telar::panels` say it: one chosen by name, its values, its tables and its buttons, over what happened in it, a row or an event shown whole once it is opened.

[preview "Default" args(panels:sample("State panel", connection)) viewport:420x760 tags:[stateful] matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
state_panel panels:panels

[play]
let close = canvas.within(|| strings::text(strings::CLOSE));
let row = |name: &str| by_role(Role::RowHeader).named(name);
canvas.click(by_role(Role::Button).named("Send a ping"))?;
canvas.expect(row("ping"))?;
let offline = by_role(Role::Switch).named("Offline");
canvas.click(offline.clone())?;
canvas.expect_toggled(offline.clone(), true)?;
canvas.expect(by_text("offline"))?;
canvas.click(offline)?;

canvas.click(row("layer.renamed"))?;
canvas.expect(by_text("id: 8"))?;
canvas.click(by_role(Role::Button).named("Send again"))?;
canvas.expect(row("ping").nth(1))?;
canvas.expect(by_text("id: 8"))?;
canvas.click(by_role(Role::Button).named(close))?;
canvas.expect_absent(by_text("id: 8"))?;
canvas.expect_absent(by_role(Role::Button).named("Send again"))?;

canvas.expect_accessible()?;

[preview "Narrowed by a search" args(panels:sample("Sync", connection)) viewport:420x420 tags:[stateful]]
state_panel panels:panels

[play]
let (search, history) = canvas.within(|| {
    (
        strings::text(strings::SEARCH),
        strings::text(strings::HISTORY),
    )
});
let row = |name: &str| by_role(Role::RowHeader).named(name);
canvas.type_text(by_role(Role::TextInput).named(search), "RENAMED")?;
canvas.expect(row("layer.renamed"))?;
canvas.expect_absent(row("cursor.moved"))?;
canvas.expect(row("Send · layer.renamed"))?;
canvas.expect_absent(row("Connected"))?;
canvas.expect(by_role(Role::Grid).named(history))?;
canvas.expect_accessible()?;

[preview "Every part" args(panels:sample("Sync", every_block)) viewport:420x900 tags:[stateful] matrix:themes]
state_panel panels:panels

[preview "Wide, with a row open" args(panels:sample("Sync", every_block)) viewport:1000x560 tags:[stateful] matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
state_panel panels:panels

[play]
canvas.click(by_role(Role::RowHeader).named("layer.renamed"))?;
canvas.expect(by_text("id: 8"))?;

[preview "Something that happened, open" args(panels:sample("Sync", connection)) viewport:320x700 tags:[stateful]]
state_panel panels:panels

[play]
canvas.click(by_role(Role::RowHeader).named("Send · layer.renamed"))?;
canvas.expect(by_text("1.6 s · failed"))?;
canvas.click(by_role(Role::Button).named("Show its row"))?;
canvas.expect(by_text("id: 8"))?;

[preview "Narrow, with long words" args(panels:sample("Sync", long_words)) viewport:300x900 tags:[stateful] matrix:((dir locale):[(ltr en) (rtl ar) (ltr es)])]
state_panel panels:panels

[play]
canvas.click(by_role(Role::RowHeader).named("b.md"))?;
canvas.expect_accessible()?;

[preview "Cut short" args(panels:sample("Sync", cut_short)) viewport:420x900 tags:[stateful]]
state_panel panels:panels

[preview "Nothing registered" args(panels:none()) viewport:320x420 tags:[stateful] matrix:((dir locale):[(ltr en) (rtl ar) (ltr es)])]
state_panel panels:panels

[preview "Not running now" args(panels:following(Leaving::default())) viewport:320x420 tags:[stateful] matrix:((dir locale):[(ltr en) (rtl ar) (ltr es)])]
state_panel panels:panels

[preview "Where they cannot be read" args(panels:following(Unread)) viewport:320x420 tags:[stateful] matrix:((dir locale):[(ltr en) (rtl ar) (ltr es)])]
state_panel panels:panels
