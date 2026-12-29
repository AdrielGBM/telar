use telar::FileStore;

use super::*;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "telar-workshop-store-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn the_state_lives_under_the_workspace_s_telar_directory() {
    assert_eq!(
        state_file(Path::new("/ws")),
        PathBuf::from("/ws/.telar/workshop/state")
    );
}

#[test]
fn the_workshop_s_keys_and_what_the_framework_keeps_of_it_outlive_the_run_and_a_preview_s_do_not() {
    let file = state_file(&scratch("keys"));
    let store = WorkshopStore::keeping(FileStore::open(&file));
    let corner = format!("{}.corner", telar_devtools::PREFERENCE_NAMESPACE);
    store.set("workshop.sidebar.width", Some("300.0"));
    store.set(&corner, Some("top-left"));
    store.set(telar::user_preferences::BACKEND_KEY, Some("software"));
    store.set("telar.scheme", Some("dark"));
    store.set("reader.font", Some("serif"));
    store.set("workshopper.notes", Some("kept?"));
    assert_eq!(store.get("telar.scheme").as_deref(), Some("dark"));

    let next_run = WorkshopStore::keeping(FileStore::open(&file));
    assert_eq!(
        next_run.get("workshop.sidebar.width").as_deref(),
        Some("300.0")
    );
    assert_eq!(next_run.get(&corner).as_deref(), Some("top-left"));
    assert_eq!(
        next_run
            .get(telar::user_preferences::BACKEND_KEY)
            .as_deref(),
        Some("software")
    );
    for preview_s in ["telar.scheme", "reader.font", "workshopper.notes"] {
        assert_eq!(
            next_run.get(preview_s),
            None,
            "{preview_s} is a preview's, kept for the run"
        );
    }
}

mod across_runs {
    use std::collections::HashSet;
    use std::rc::Rc;

    use telar::preview::host::PreviewRequest;
    use telar::preview::{ArgValue, PreviewContext, PreviewEntry};
    use telar::{Color, LayoutError, LayoutItem, LayoutStyle, Text, TextStyle, box_item};

    use super::*;
    use crate::settings::{CanvasSettings, Zoom};
    use crate::state::{PanelPosition, WorkshopState};

    fn body(_: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
        Ok(box_item(Text::new(
            || "body".to_string(),
            LayoutStyle::new(),
            || TextStyle::new(13.0, Color::BLACK),
        )?))
    }

    fn entries() -> Rc<[PreviewEntry]> {
        Rc::from(vec![
            PreviewEntry::new("fake--button--primary", "button", "Primary", body)
                .title("Inputs/Button"),
            PreviewEntry::new("fake--field--empty", "field", "Empty", body).title("Inputs/Field"),
            PreviewEntry::new("fake--card--plain", "card", "Plain", body).title("Layout/Card"),
        ])
    }

    fn open(requested: &PreviewRequest) -> WorkshopState {
        WorkshopState::new(entries(), requested)
    }

    /// Runs one workshop after another, the first finding `kept` in its store and each of the others what the one before left there. Each has a thread of its own, as a run has its own signals.
    fn in_turn(kept: &[(&'static str, &str)], runs: &[fn()]) {
        let mut kept = [
            "workshop.selection",
            "workshop.sidebar.expanded",
            "workshop.sidebar.width",
            "workshop.panel.collapsed",
            "workshop.panel.position",
            "workshop.canvas.settings",
        ]
        .map(|key| {
            let held = kept.iter().find(|(held, _)| *held == key);
            (key, held.map(|(_, text)| (*text).to_owned()))
        });
        for run in runs {
            let left = std::thread::scope(|scope| {
                let running = scope.spawn(|| {
                    let store = telar::preference_store();
                    for (key, text) in &kept {
                        store.set(key, text.as_deref());
                    }
                    run();
                    telar::backend::tell_leaving();
                    kept.clone().map(|(key, _)| (key, store.get(key)))
                });
                running.join().expect("the workshop runs")
            });
            kept = left;
        }
    }

    fn select_the_field() {
        open(&PreviewRequest::default()).select("fake--field--empty");
    }

    #[test]
    fn a_restart_reopens_the_preview_panes_and_toolbar_with_the_args_at_their_defaults() {
        let arrange = || {
            let first = open(&PreviewRequest::default());
            first.select("fake--field--empty");
            first.expanded().set(HashSet::from([Arc::from("/Layout")]));
            first.sidebar_width().set(300.0);
            first.panel_collapsed().set(true);
            first.panel_position().set(PanelPosition::Right);
            first
                .canvas_settings()
                .update(|settings| settings.zoom = Zoom::Percent(50));
            let entry = first.selected().unwrap();
            first.args(&entry).set("n", ArgValue::Int(2)).unwrap();
        };
        let find = || {
            let next = open(&PreviewRequest::default());
            assert_eq!(
                next.selection().peek().as_deref(),
                Some("fake--field--empty")
            );
            assert_eq!(
                next.expanded().peek(),
                HashSet::from([Arc::from("/Layout")])
            );
            assert_eq!(next.sidebar_width().peek(), 300.0);
            assert!(next.panel_collapsed().peek());
            assert_eq!(next.panel_position().peek(), PanelPosition::Right);
            assert_eq!(
                next.canvas_settings().peek(),
                CanvasSettings {
                    zoom: Zoom::Percent(50),
                    ..CanvasSettings::default()
                }
            );
            let entry = next.selected().unwrap();
            assert!(next.args(&entry).overrides().is_empty());
        };
        in_turn(&[], &[arrange, find]);
    }

    #[test]
    fn a_layout_kept_with_no_version_is_found_and_kept_with_one() {
        let kept = [
            ("workshop.selection", "\"fake--field--empty\""),
            ("workshop.sidebar.expanded", "[\"/Layout\"]"),
            ("workshop.sidebar.width", "300.0"),
            (
                "workshop.panel.collapsed",
                r#"{"canvas":true,"matrix":true,"docs":false}"#,
            ),
            ("workshop.panel.position", "\"Right\""),
        ];
        let find = || {
            let next = open(&PreviewRequest::default());
            assert_eq!(
                next.selection().peek().as_deref(),
                Some("fake--field--empty")
            );
            assert_eq!(
                next.expanded().peek(),
                HashSet::from([Arc::from("/Layout")])
            );
            assert_eq!(next.sidebar_width().peek(), 300.0);
            assert!(next.panel_collapsed().peek());
            assert_eq!(next.panel_position().peek(), PanelPosition::Right);
        };
        let find_versions = || {
            let store = telar::preference_store();
            assert_eq!(
                store.get("workshop.sidebar.width").as_deref(),
                Some(r#"{"version":1,"value":300.0}"#)
            );
        };
        in_turn(&kept, &[find, find_versions]);
    }

    #[test]
    fn the_groups_a_search_opens_are_not_kept() {
        let search = || {
            let first = open(&PreviewRequest::default());
            first.expanded().set(HashSet::from([Arc::from("/Inputs")]));
            first.search().set("card".into());
            first.expanded().update(|open| {
                open.insert(Arc::from("/Layout"));
            });
        };
        let find = || {
            let next = open(&PreviewRequest::default());
            assert_eq!(
                next.expanded().peek(),
                HashSet::from([Arc::from("/Inputs")])
            );
        };
        in_turn(&[], &[search, find]);
    }

    #[test]
    fn a_requested_id_wins_over_the_stored_selection() {
        let ask = || {
            let next = open(&PreviewRequest::new(Some("fake--card--plain"), None));
            assert_eq!(
                next.selection().peek().as_deref(),
                Some("fake--card--plain")
            );
        };
        in_turn(&[], &[select_the_field, ask]);
    }

    #[test]
    fn a_requested_component_filters_the_sidebar_and_chooses_among_what_it_keeps() {
        let ask_for_what_holds_it = || {
            let next = open(&PreviewRequest::new(None, Some("Inputs")));
            assert_eq!(next.search().peek(), "Inputs");
            assert_eq!(
                next.selection().peek().as_deref(),
                Some("fake--field--empty"),
                "the stored selection is among what the filter keeps"
            );
        };
        let ask_for_another = || {
            let next = open(&PreviewRequest::new(None, Some("Card")));
            assert_eq!(
                next.selection().peek().as_deref(),
                Some("fake--card--plain"),
                "the stored selection is not"
            );
        };
        in_turn(
            &[],
            &[select_the_field, ask_for_what_holds_it, ask_for_another],
        );
    }
}
