[logic]
use std::rc::Rc;

use telar::backend::{BuildOutcome, SegmentNodeInfo};
use telar::{AccessAudit, AccessRule, AccessViolation};

use super::place::Corner;
use super::{DrawerTab, LayersProps, Model, layers};
use crate::inspect::{InspectSource, WindowSource};
use crate::meter::Reading;
use crate::workbench::workbench_theme;

fn component(id: u64, name: &'static str, depth: usize, rect: Rect) -> SegmentNodeInfo {
    SegmentNodeInfo {
        id,
        name: name.into(),
        depth,
        rect,
        padding: Insets::new(8.0, 12.0, 8.0, 12.0),
        margin: Insets::default(),
        border: Insets::default(),
        gap: Size::new(8.0, 8.0),
    }
}

fn violation() -> AccessViolation {
    AccessViolation::new(
        AccessRule::Contrast,
        "\"Save\" is 2.10:1 against its background",
        Some(Rect::new(420.0, 90.0, 60.0, 24.0)),
    )
}

/// The overlay over an application of three components, drawn by the processor at sixty frames a second.
fn over_an_app() -> Model {
    let model = Model::new(signal(Corner::default()));
    model.reading.set(Reading {
        fps: 60,
        frame_millis: 16.7,
    });
    model.renderer.set(Some("CPU".into()));
    model.can_switch_renderer.set(true);
    let mut window = WindowSource::default();
    window.set_nodes(&[
        component(1, "app", 0, Rect::new(0.0, 0.0, 720.0, 600.0)),
        component(2, "toolbar", 1, Rect::new(360.0, 40.0, 320.0, 48.0)),
        component(3, "save_button", 2, Rect::new(420.0, 90.0, 60.0, 24.0)),
    ]);
    model.inspection.refresh(&window as &dyn InspectSource);
    model
}

fn inspecting(tab: DrawerTab) -> Model {
    let model = over_an_app();
    model.inspector_open.set(true);
    model.drawer_tab.set(tab);
    model.inspection.select(Some(2));
    model
}

fn audited() -> Model {
    let model = inspecting(DrawerTab::Accessibility);
    model.inspection.audit.set(Some(Rc::new(AccessAudit {
        violations: vec![violation()],
        ..AccessAudit::default()
    })));
    model
}

fn with_its_panel() -> Model {
    let model = over_an_app();
    model.panel_open.set(true);
    model
}

fn stopped() -> Model {
    let model = over_an_app();
    model
        .build
        .set(BuildOutcome::Refused("the contract changed".into()));
    model
}

[previews "Devtools/Overlay" layout:fullscreen]
What the devtools draw over a running application: the badge in its corner with the panel it opens, the inspector's drawer beside the application, and the panel of what failed. It reads the way its language does, but for the corner of the badge, which stays where a person chose it.

[preview "Default" args(model:with_its_panel()) viewport:520x420 tags:[stateful] matrix:((dir locale):[(ltr en) (rtl ar) (ltr es)])]
col theme:(workbench_theme()) width:100% height:100%
    layers model:model

[preview "Inspector" args(model:inspecting(DrawerTab::Components)) viewport:720x600 tags:[stateful] matrix:((dir locale):[(ltr en) (rtl ar) (ltr es)])]
col theme:(workbench_theme()) width:100% height:100%
    layers model:model

[preview "Accessibility" args(model:audited()) viewport:720x600 tags:[stateful] matrix:((dir locale):[(ltr en) (rtl ar) (ltr es)])]
col theme:(workbench_theme()) width:100% height:100%
    layers model:model

[preview "Narrow" args(model:audited()) viewport:360x640 tags:[stateful] matrix:((dir locale):[(ltr en) (rtl ar) (ltr es)])]
col theme:(workbench_theme()) width:100% height:100%
    layers model:model

[preview "Refused" args(model:stopped()) viewport:720x420 tags:[stateful] matrix:((dir locale):[(ltr en) (rtl ar) (ltr es)])]
col theme:(workbench_theme()) width:100% height:100%
    layers model:model
