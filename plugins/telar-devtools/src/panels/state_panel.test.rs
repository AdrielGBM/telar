use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use telar::backend::{
    PanelAnswer, PanelAsk, PanelBlock, PanelHistory, PanelInfo, PanelKey, PanelReport, PanelRow,
    PanelTable,
};
use telar::testing::{PlayResult, Visitor, by_role};
use telar::{Key, NamedKey, NestedCanvas, Role, Size, box_item};

use super::state_panel::{StatePanelProps, state_panel};
use crate::state::{PanelSource, Panels};
use crate::workbench::workbench_scope;

const KEY: PanelKey = PanelKey { kind: 1, nth: 0 };

const SIZE: Size = Size {
    width: 420.0,
    height: 700.0,
};

/// A panel of a table of so many rows, of which `changed` says how often the first has changed.
#[derive(Default)]
struct Given {
    rows: Cell<u32>,
    changed: Cell<u32>,
}

impl PanelSource for Rc<Given> {
    fn read(&self, _ask: &PanelAsk) -> Option<PanelAnswer> {
        let row = |nth: u32| PanelRow {
            key: nth.to_string(),
            cells: vec![
                format!("row {nth}").into(),
                if nth == 0 { self.changed.get() } else { nth }.into(),
            ],
            controls: Vec::new(),
            opens: false,
        };
        Some(PanelAnswer {
            panels: vec![PanelInfo {
                key: KEY,
                title: "Queue".into(),
            }],
            shown: Some(PanelReport {
                key: KEY,
                blocks: vec![PanelBlock::Table(PanelTable {
                    headers: vec!["Name".into(), "Count".into()],
                    rows: (0..self.rows.get()).map(row).collect(),
                    omitted: 0,
                })],
                detail: None,
                history: PanelHistory::default(),
            }),
            elapsed: Duration::ZERO,
        })
    }

    fn press(&self, _action: u32) {}
}

fn shown(source: &Rc<Given>) -> (Panels, Visitor) {
    telar::testing::install_test_face();
    let mut made = None;
    let canvas = NestedCanvas::new(SIZE, || {
        let panels = Panels::new();
        made = Some(panels);
        Ok(box_item(workbench_scope(move || {
            state_panel(StatePanelProps::props().panels(panels).build())
        })?))
    })
    .expect("the panel");
    canvas.resize(SIZE);
    let panels = made.expect("the canvas runs its build");
    canvas.with_entered(|| panels.refresh(source));
    (panels, Visitor::over(Rc::new(canvas)))
}

#[test]
fn a_new_report_keeps_the_row_walked_to_and_the_scroll() -> PlayResult {
    let source = Rc::new(Given::default());
    source.rows.set(500);
    let (panels, mut visitor) = shown(&source);
    let row = |nth: u32| by_role(Role::RowHeader).named(format!("row {nth}"));
    visitor.click(row(2))?;
    for _ in 0..30 {
        visitor.press(Key::Named(NamedKey::ArrowDown))?;
    }
    let stood = visitor.find(&row(32))?.rect;

    source.changed.set(7);
    source.rows.set(501);
    visitor.within(|| panels.refresh(&source));
    visitor.settle()?;
    assert_eq!(visitor.find(&row(32))?.rect, stood, "nothing moved");
    visitor.press(Key::Named(NamedKey::ArrowDown))?;
    visitor.press(Key::Named(NamedKey::Enter))?;
    assert_eq!(
        panels.opened.peek(),
        Some(crate::state::Opened::Row("33".into())),
        "the keyboard goes on from where it was"
    );
    Ok(())
}

#[test]
fn opening_a_row_leaves_the_keyboard_on_it() -> PlayResult {
    let source = Rc::new(Given::default());
    source.rows.set(5);
    let (_, mut visitor) = shown(&source);
    visitor.click(by_role(Role::RowHeader).named("row 2"))?;
    visitor.expect_focused(by_role(Role::Grid).named("Queue"))
}

/// Dragged narrower than its columns read at, the table scrolls sideways instead of sharing the width out.
#[test]
fn narrowing_the_panel_leaves_the_keyboard_on_the_row_it_was_on() -> PlayResult {
    let source = Rc::new(Given::default());
    source.rows.set(5);
    let (panels, mut visitor) = shown(&source);
    visitor.click(by_role(Role::RowHeader).named("row 2"))?;
    visitor.resize(150.0, SIZE.height)?;
    visitor.expect_focused(by_role(Role::Grid).named("Queue"))?;
    visitor.press(Key::Named(NamedKey::ArrowDown))?;
    visitor.press(Key::Named(NamedKey::Enter))?;
    assert_eq!(
        panels.opened.peek(),
        Some(crate::state::Opened::Row("3".into()))
    );
    Ok(())
}

#[test]
fn only_the_rows_on_screen_are_built() {
    let source = Rc::new(Given::default());
    source.rows.set(2_000);
    let (_, visitor) = shown(&source);
    let built = visitor.find_all(&by_role(Role::RowHeader).containing("row"));
    assert!(!built.is_empty());
    assert!(built.len() < 40, "{} rows are built", built.len());
}
