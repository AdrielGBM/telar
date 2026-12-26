use telar::preview::a11y::Severity;
use telar::preview::{Matrices, Play, PreviewEntry};
use telar::testing::{live_cell_count, live_signal_count};
use telar::{ModeId, Size};

/// Every way the catalogue mounts `entry`: as written, and in each cell of its matrix.
fn mounts(entry: &PreviewEntry, matrices: &Matrices) -> Vec<(String, Play)> {
    let mount = |id: String, play: Result<Play, _>| {
        play.map(|play| (id.clone(), play))
            .unwrap_or_else(|error| panic!("`{id}` does not mount: {error}"))
    };
    let mut mounted = vec![mount(entry.id.to_string(), Play::mount(entry))];
    let cells = entry
        .matrix
        .map(|matrix| matrix.cells(entry, matrices))
        .transpose()
        .unwrap_or_else(|error| panic!("`{}` has no matrix: {error}", entry.id))
        .unwrap_or_default();
    for cell in cells {
        let ctx = cell
            .ctx(entry, &[])
            .unwrap_or_else(|error| panic!("`{}` has no canvas: {error}", cell.id));
        let play = Play::mount_with(entry, ctx, Play::DEFAULT_VIEWPORT);
        mounted.push(mount(cell.id, play));
    }
    mounted
}

#[test]
fn the_themes_matrix_spans_both_modes() {
    let modes = crate::theme::register_modes();
    assert_eq!(Matrices::installed().modes(), modes);
}

#[test]
fn no_preview_breaks_an_accessibility_rule_that_is_an_error_in_either_mode() {
    crate::theme::register_modes();
    telar::set_theme(crate::theme::AppTheme::light());
    let matrices = Matrices::installed();
    let mut broken = Vec::new();
    for entry in crate::__telar_app_previews() {
        for (id, play) in mounts(
            &entry.locale(const { &telar::locale_tag!("en") }),
            &matrices,
        ) {
            let errors: Vec<String> = play
                .check_a11y()
                .at_least(Severity::Error)
                .map(ToString::to_string)
                .collect();
            if !errors.is_empty() {
                broken.push(format!("{id}:\n  {}", errors.join("\n  ")));
            }
        }
    }
    assert!(broken.is_empty(), "{}", broken.join("\n"));
}

/// Shows `play` in every mode, in more contrast, in another locale and as narrow as a phone, one after the other, and then as it was.
fn shown_every_way(play: &mut Play, modes: &[ModeId]) {
    let globals = play.ctx().globals();
    let (mode, contrast) = (globals.mode(), globals.high_contrast());
    let (locale, viewport) = (globals.locale(), globals.viewport());
    let first = (mode.peek(), contrast.peek(), locale.peek(), viewport.peek());
    let mut settle = || play.settle().expect("the preview settles");
    for each in modes {
        mode.set(Some(each.clone()));
        settle();
    }
    contrast.set(Some(true));
    settle();
    locale.set(Some(telar::locale_tag!("ar")));
    settle();
    viewport.set(Some(Size::new(360.0, 640.0)));
    settle();
    mode.set(first.0);
    contrast.set(first.1);
    locale.set(first.2);
    viewport.set(first.3.or(Some(Play::DEFAULT_VIEWPORT)));
    settle();
}

/// What a component makes each time something it follows changes goes the next time it does, so a screen left open all day holds what it held as it opened.
#[test]
fn no_preview_keeps_more_each_time_what_it_follows_changes() {
    let modes = crate::theme::register_modes();
    let mut growing = Vec::new();
    for entry in crate::__telar_app_previews() {
        let mut play = Play::mount(&entry)
            .unwrap_or_else(|error| panic!("`{}` does not mount: {error}", entry.id));
        let held: [_; 3] = std::array::from_fn(|_| {
            shown_every_way(&mut play, &modes);
            (live_signal_count(), live_cell_count())
        });
        if held[0] != held[2] {
            growing.push(format!("{}: {held:?}", entry.id));
        }
    }
    assert!(growing.is_empty(), "{}", growing.join("\n"));
}

/// Every component, host and devtool the catalogue shows opens on a `Default` drawn left to right and right to left, each way in a locale written that way, so its own words read as they would there.
#[test]
fn every_component_host_and_tool_opens_on_a_default_shown_both_ways() {
    crate::theme::register_modes();
    let matrices = Matrices::installed();
    let entries: Vec<PreviewEntry> = crate::__telar_app_previews()
        .into_iter()
        .filter(|entry| {
            [
                "telar_components--",
                "telar_markdown--",
                "telar_navigate--",
                "telar_devtools--",
            ]
            .iter()
            .any(|package| entry.id.starts_with(package))
        })
        .collect();
    let mut titles: Vec<&str> = entries.iter().map(|entry| entry.title).collect();
    titles.dedup();
    assert!(!titles.is_empty());
    let mut unshown = Vec::new();
    for title in titles {
        let Some(default) = entries
            .iter()
            .find(|entry| entry.title == title && entry.name == "Default")
        else {
            unshown.push(format!("{title} has no Default"));
            continue;
        };
        let shown: Vec<(Option<telar::Direction>, Option<telar::Direction>)> = default
            .matrix
            .map(|matrix| matrix.cells(default, &matrices))
            .transpose()
            .unwrap_or_else(|error| panic!("{title}: {error}"))
            .unwrap_or_default()
            .into_iter()
            .map(|cell| {
                let written = cell
                    .globals
                    .locale
                    .as_ref()
                    .map(telar::Direction::for_locale);
                (cell.globals.direction, written)
            })
            .collect();
        for direction in [telar::Direction::Ltr, telar::Direction::Rtl] {
            if !shown.contains(&(Some(direction), Some(direction))) {
                unshown.push(format!(
                    "{title}'s Default is not shown {direction:?} in a locale written so"
                ));
            }
        }
    }
    assert!(unshown.is_empty(), "{}", unshown.join("\n"));
}
