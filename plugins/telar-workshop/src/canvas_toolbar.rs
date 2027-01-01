//! The settings that write [`CanvasSettings`], as the menus and the toolbars show them: a choice of one value, a switch and what acts on the canvas at once. The environment every preview is shown in is a menu in the top bar, and the size, zoom and rotation sit beside the canvas they act on, in its header.

use std::rc::Rc;

use telar::preview::{Matrices, PreviewEntry, ViewportPreset};
use telar::{Binding, Direction, Handler, LocaleTag, Press, Reactive, RwSignal, Size};
use telar_components::RowKey;
use telar_icons::icon;

use crate::settings::{
    Background, CUSTOM_DEFAULT, CanvasSettings, CanvasSize, DEVICES, ModeChoice, PRESETS,
    ZOOM_STEPS, Zoom, mode_choices,
};
use crate::state::WorkshopState;
use crate::strings::{
    self, BACKGROUND, BACKGROUND_DARK, BACKGROUND_LIGHT, BACKGROUND_PREVIEW,
    BACKGROUND_TRANSPARENT, COPY_LINK, DEVICE_FRAMES, DIRECTION, DIRECTION_AUTO, DIRECTION_LTR,
    DIRECTION_RTL, GRID, HIGH_CONTRAST, LOCALE, LOCALE_DEFAULT, LOCALE_OTHER, MODE,
    PROJECT_VIEWPORTS, REDUCED_MOTION, REMOUNT, ROTATE, RULERS, VIEWPORT, VIEWPORT_CUSTOM,
    VIEWPORT_FILL, VIEWPORT_PRESETS, VIEWPORT_PREVIEW, ZOOM, ZOOM_FIT, ZOOM_PERCENT,
};

/// The environment every canvas is shown in: the mode, locale, direction and background, then reduced motion and high contrast.
#[derive(Clone)]
pub(crate) struct Environment {
    pub(crate) choices: Vec<Choice>,
    pub(crate) switches: Vec<Switch>,
}

impl Environment {
    /// The settings of `state`, whose locale opens `other` to ask for one it does not list.
    pub(crate) fn new(state: &WorkshopState, other: RwSignal<bool>) -> Self {
        let settings = state.canvas_settings();
        let choices = vec![
            mode(settings),
            locale(state, other),
            Choice::new(
                DIRECTION,
                vec![
                    Row::new(None, Label::Key(DIRECTION_AUTO)),
                    Row::new(Some(Direction::Ltr), Label::Key(DIRECTION_LTR)),
                    Row::new(Some(Direction::Rtl), Label::Key(DIRECTION_RTL)),
                ],
                settings.bind(
                    |settings| settings.direction,
                    |settings, direction| settings.direction = direction,
                ),
            ),
            Choice::new(
                BACKGROUND,
                vec![
                    Row::new(Background::Preview, Label::Key(BACKGROUND_PREVIEW)),
                    Row::new(Background::Transparent, Label::Key(BACKGROUND_TRANSPARENT)),
                    Row::new(Background::Light, Label::Key(BACKGROUND_LIGHT)),
                    Row::new(Background::Dark, Label::Key(BACKGROUND_DARK)),
                ],
                settings.bind(
                    |settings| settings.background,
                    |settings, background| settings.background = background,
                ),
            ),
        ];
        Self {
            choices,
            switches: vec![reduced_motion(settings), high_contrast(settings)],
        }
    }
}

/// The theme mode every canvas is shown in: the system's, each of the application's schemes and its other modes, and one restored from elsewhere that is none of them.
fn mode(settings: RwSignal<CanvasSettings>) -> Choice {
    let modes = mode_choices();
    let unlisted = Some(settings.peek().mode).filter(|current| !modes.contains(current));
    Choice::new(
        MODE,
        modes
            .into_iter()
            .chain(unlisted)
            .map(|mode| Row::new(mode.clone(), Label::Mode(mode)))
            .collect(),
        settings.bind(
            |settings| settings.mode.clone(),
            |settings, mode| settings.mode = mode,
        ),
    )
}

fn locale(state: &WorkshopState, other: RwSignal<bool>) -> Choice {
    let settings = state.canvas_settings();
    let state = state.clone();
    let choice = Choice::listing(
        LOCALE,
        move || {
            let listed = listed(locales(&state), settings.peek().locale);
            optional(LOCALE_DEFAULT, listed)
        },
        settings.bind(
            |settings| settings.locale.clone(),
            |settings, locale| settings.locale = locale,
        ),
    );
    Choice {
        other: Some(Other {
            name: LOCALE_OTHER,
            ask: Handler::from(move |_| other.set(true)),
        }),
        ..choice
    }
}

/// What acts on the mounted preview from its header: its size and zoom while it is framed, the theme mode, the marks drawn over it, and what acts on the canvas itself.
#[derive(Clone)]
pub(crate) struct HeaderTools {
    pub(crate) frame: Vec<Choice>,
    pub(crate) mode: Choice,
    pub(crate) marks: Vec<Switch>,
    pub(crate) acts: Vec<Action>,
}

impl HeaderTools {
    pub(crate) fn new(state: &WorkshopState, entry: &PreviewEntry, framed: bool) -> Self {
        let settings = state.canvas_settings();
        let asked = entry.canvas_env().viewport;
        let project = Matrices::installed().viewports();
        let mut frame = Vec::new();
        let mut marks = Vec::new();
        if framed {
            let zooms = std::iter::once(Row::new(Zoom::Fit, Label::Key(ZOOM_FIT)))
                .chain(
                    ZOOM_STEPS
                        .iter()
                        .map(|&percent| Row::new(Zoom::Percent(percent), Label::Percent(percent))),
                )
                .collect();
            frame.push(Choice::new(
                VIEWPORT,
                size_rows(asked, project),
                settings.bind(
                    |settings| SizeChoice::of(&settings.size),
                    move |settings, choice: SizeChoice| choice.apply(settings, asked, project),
                ),
            ));
            frame.push(Choice::new(
                ZOOM,
                zooms,
                settings.bind(
                    |settings| settings.zoom,
                    |settings, zoom| settings.zoom = zoom,
                ),
            ));
            let turns = Switch::new(
                icon!("lucide:rotate-ccw-square"),
                ROTATE,
                settings.bind(|s| s.rotated, |s, on| s.rotated = on),
            );
            marks.push(Switch {
                disabled: Reactive::of(move || {
                    settings.with(|settings| settings.upright_size(asked, project).is_none())
                }),
                ..turns
            });
        }
        marks.push(Switch::new(
            icon!("lucide:grid-3x3"),
            GRID,
            settings.bind(|s| s.grid, |s, on| s.grid = on),
        ));
        if framed {
            marks.push(Switch::new(
                icon!("lucide:ruler"),
                RULERS,
                settings.bind(|s| s.rulers, |s, on| s.rulers = on),
            ));
        }
        let (remounting, linking) = (state.clone(), state.clone());
        let acts = vec![
            Action::new(icon!("lucide:rotate-cw"), REMOUNT, move |_| {
                remounting.remount()
            }),
            Action::new(icon!("lucide:link"), COPY_LINK, move |_| {
                linking.copy_link()
            }),
        ];
        Self {
            frame,
            mode: mode(settings),
            marks,
            acts,
        }
    }
}

fn reduced_motion(settings: RwSignal<CanvasSettings>) -> Switch {
    Switch::new(
        icon!("lucide:snail"),
        REDUCED_MOTION,
        settings.bind(|s| s.reduced_motion, |s, on| s.reduced_motion = on),
    )
}

/// Shows every canvas in high contrast while on; off, each canvas is left to its preview and the application.
fn high_contrast(settings: RwSignal<CanvasSettings>) -> Switch {
    Switch::new(
        icon!("lucide:contrast"),
        HIGH_CONTRAST,
        settings.bind(
            |s| s.high_contrast == Some(true),
            |s, on| s.high_contrast = on.then_some(true),
        ),
    )
}

/// A setting turned on and off: an icon button pressed while on, or a menu row with a switch.
#[derive(Clone)]
pub(crate) struct Switch {
    pub(crate) icon: telar::IconName,
    /// The [`crate::strings`] key that names it.
    pub(crate) name: &'static str,
    pub(crate) state: Binding<bool>,
    pub(crate) disabled: Reactive<bool>,
}

impl Switch {
    fn new(icon: telar::IconName, name: &'static str, state: Binding<bool>) -> Self {
        Self {
            icon,
            name,
            state,
            disabled: Reactive::constant(false),
        }
    }
}

/// Something done to the canvas at once: an icon button, or a menu row.
#[derive(Clone)]
pub(crate) struct Action {
    pub(crate) icon: telar::IconName,
    /// The [`crate::strings`] key that names it.
    pub(crate) name: &'static str,
    pub(crate) act: Handler<fn(Press)>,
}

impl Action {
    fn new(icon: telar::IconName, name: &'static str, act: impl Fn(Press) + 'static) -> Self {
        Self {
            icon,
            name,
            act: Handler::from(act),
        }
    }
}

/// A setting that takes one of several values: a menu row showing the one it holds, which opens a submenu of a row per value with that one ticked.
#[derive(Clone)]
pub(crate) struct Choice {
    /// The [`crate::strings`] key that names it.
    pub(crate) name: &'static str,
    /// What it holds now, in the words of its row, and nothing for a value no row has.
    pub(crate) shown: Reactive<String>,
    /// What asks for a value none of its rows holds.
    pub(crate) other: Option<Other>,
    runs: Rc<dyn Fn() -> Vec<Run>>,
}

/// The row of a [`Choice`] that asks for a value no other row holds.
#[derive(Clone)]
pub(crate) struct Other {
    /// The [`crate::strings`] key that names it.
    pub(crate) name: &'static str,
    pub(crate) ask: Handler<fn(Press)>,
}

/// The values of a [`Choice`] in a row under one heading, or under none.
struct Run {
    heading: Option<&'static str>,
    offers: Vec<Offer>,
}

#[derive(Clone)]
pub(crate) struct Headed {
    /// The [`crate::strings`] key of the words over the values.
    pub(crate) heading: &'static str,
    pub(crate) offers: Vec<Offer>,
}

/// One value a [`Choice`] can take.
#[derive(Clone)]
pub(crate) struct Offer {
    pub(crate) label: Label,
    /// Quiet text after the label, such as a size.
    pub(crate) detail: Option<Reactive<String>>,
    /// Whether the setting holds it, which picking it makes so.
    pub(crate) picked: Binding<bool>,
}

impl Choice {
    fn new<T: RowKey>(name: &'static str, rows: Vec<Row<T>>, value: Binding<T>) -> Self {
        Self::listing(name, move || rows.clone(), value)
    }

    /// A choice whose rows `rows` lists each time they are shown, so a value set from elsewhere is among them.
    fn listing<T: RowKey>(
        name: &'static str,
        rows: impl Fn() -> Vec<Row<T>> + 'static,
        value: Binding<T>,
    ) -> Self {
        let rows = Rc::new(rows);
        let held = Rc::clone(&rows);
        let shown = Reactive::of(move || {
            let current = value.get();
            held()
                .iter()
                .find(|row| row.value == current)
                .map(|row| row.label.text())
                .unwrap_or_default()
        });
        Self {
            name,
            shown,
            other: None,
            runs: Rc::new(move || {
                rows()
                    .chunk_by(|one, next| one.heading == next.heading)
                    .map(|run| Run {
                        heading: run[0].heading,
                        offers: run.iter().map(|row| row.offer(value)).collect(),
                    })
                    .collect()
            }),
        }
    }

    /// The values it can take now that stand under no heading, before those that do.
    pub(crate) fn loose(&self) -> Vec<Offer> {
        (self.runs)()
            .into_iter()
            .filter(|run| run.heading.is_none())
            .flat_map(|run| run.offers)
            .collect()
    }

    /// The values it can take now under each heading.
    pub(crate) fn headed(&self) -> Vec<Headed> {
        (self.runs)()
            .into_iter()
            .filter_map(|run| {
                Some(Headed {
                    heading: run.heading?,
                    offers: run.offers,
                })
            })
            .collect()
    }
}

/// What the size setting offers: each size the settings name, and every custom size as one choice.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum SizeChoice {
    Preview,
    Fill,
    Preset(String),
    Project(String),
    Device(String),
    Custom,
}

impl SizeChoice {
    fn of(size: &CanvasSize) -> Self {
        match size {
            CanvasSize::Preview => Self::Preview,
            CanvasSize::Fill => Self::Fill,
            CanvasSize::Preset(id) => Self::Preset(id.clone()),
            CanvasSize::Project(name) => Self::Project(name.clone()),
            CanvasSize::Device(id) => Self::Device(id.clone()),
            CanvasSize::Custom { .. } => Self::Custom,
        }
    }

    /// Picks this size. Picking the custom one keeps a custom size as it is, and otherwise starts one at the size the canvas has, upright.
    fn apply(
        &self,
        settings: &mut CanvasSettings,
        asked: Option<Size>,
        project: &[ViewportPreset],
    ) {
        settings.size = match self {
            Self::Preview => CanvasSize::Preview,
            Self::Fill => CanvasSize::Fill,
            Self::Preset(id) => CanvasSize::Preset(id.clone()),
            Self::Project(name) => CanvasSize::Project(name.clone()),
            Self::Device(id) => CanvasSize::Device(id.clone()),
            Self::Custom if matches!(settings.size, CanvasSize::Custom { .. }) => return,
            Self::Custom => {
                let size = settings
                    .fixed_size(asked, project)
                    .unwrap_or(CUSTOM_DEFAULT);
                settings.rotated = false;
                CanvasSize::Custom {
                    width: size.width,
                    height: size.height,
                }
            }
        };
    }
}

fn size_rows(asked: Option<Size>, project: &'static [ViewportPreset]) -> Vec<Row<SizeChoice>> {
    let presets = PRESETS.iter().map(|preset| {
        let id = SizeChoice::Preset(preset.id.into());
        Row::new(id, Label::Key(preset.name))
            .sized(Some(preset.size))
            .under(VIEWPORT_PRESETS)
    });
    let viewports = project.iter().map(|preset| {
        let name = SizeChoice::Project(preset.name.into());
        Row::new(name, Label::Text(preset.name.into()))
            .sized(Some(preset.size))
            .under(PROJECT_VIEWPORTS)
    });
    let devices = DEVICES.iter().map(|device| {
        let id = SizeChoice::Device(device.id.into());
        Row::new(id, Label::Key(device.name))
            .sized(Some(device.size))
            .under(DEVICE_FRAMES)
    });
    [
        Row::new(SizeChoice::Preview, Label::Key(VIEWPORT_PREVIEW)).sized(asked),
        Row::new(SizeChoice::Fill, Label::Key(VIEWPORT_FILL)),
    ]
    .into_iter()
    .chain(presets)
    .chain(viewports)
    .chain(devices)
    .chain([Row::new(SizeChoice::Custom, Label::Key(VIEWPORT_CUSTOM)).under(DEVICE_FRAMES)])
    .collect()
}

fn dimensions(size: Size) -> String {
    format!("{} × {}", size.width.round(), size.height.round())
}

/// The locales a canvas can be shown in: the application catalog's, then those the device prefers, then any a preview asks for.
pub(crate) fn locales(state: &WorkshopState) -> Vec<LocaleTag> {
    let catalog = telar::i18n::catalog().map_or(&[][..], |catalog| catalog.locales);
    let device = telar::untrack(telar::use_preferred_locales);
    let asked = state.entries().iter().filter_map(|entry| entry.env.locale);
    listed_all(catalog.iter().cloned().chain(device).chain(asked.cloned()))
}

/// `options`, with `current` after them when it is not among them, so a setting restored from elsewhere still shows.
fn listed<T: PartialEq>(options: Vec<T>, current: Option<T>) -> Vec<T> {
    listed_all(options.into_iter().chain(current))
}

fn listed_all<T: PartialEq>(options: impl IntoIterator<Item = T>) -> Vec<T> {
    let mut listed: Vec<T> = Vec::new();
    for option in options {
        if !listed.contains(&option) {
            listed.push(option);
        }
    }
    listed
}

/// A row leaving the setting to the preview, then one per option.
fn optional(unset: &'static str, options: Vec<LocaleTag>) -> Vec<Row<Option<LocaleTag>>> {
    std::iter::once(Row::new(None, Label::Key(unset)))
        .chain(options.into_iter().map(|option| {
            let label = Label::Text(option.to_string());
            Row::new(Some(option), label)
        }))
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Label {
    /// A [`crate::strings`] key.
    Key(&'static str),
    Text(String),
    Percent(u16),
    Mode(ModeChoice),
}

impl Label {
    pub(crate) fn text(&self) -> String {
        match self {
            Self::Key(key) => strings::text(key),
            Self::Text(text) => text.clone(),
            Self::Percent(percent) => strings::text_with(ZOOM_PERCENT, &percent.to_string()),
            Self::Mode(mode) => mode.label(),
        }
    }
}

/// One value of a setting, before what type it is is left behind.
#[derive(Clone)]
struct Row<T> {
    value: T,
    label: Label,
    detail: Option<String>,
    heading: Option<&'static str>,
}

impl<T: RowKey> Row<T> {
    fn new(value: T, label: Label) -> Self {
        Self {
            value,
            label,
            detail: None,
            heading: None,
        }
    }

    /// The row with `size` after its label.
    fn sized(self, size: Option<Size>) -> Self {
        Self {
            detail: size.map(dimensions),
            ..self
        }
    }

    /// The row among those `heading` stands over.
    fn under(self, heading: &'static str) -> Self {
        Self {
            heading: Some(heading),
            ..self
        }
    }

    fn offer(&self, value: Binding<T>) -> Offer {
        Offer {
            label: self.label.clone(),
            detail: self.detail.clone().map(Reactive::constant),
            picked: value.is(self.value.clone()),
        }
    }
}

#[cfg(test)]
#[path = "canvas_toolbar.test.rs"]
mod tests;
