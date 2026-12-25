//! The canvas toolbar: the controls that write [`CanvasSettings`]. The environment every preview is shown in is a menu in the top bar, and the size, zoom and rotation sit beside the canvas they act on, in its header.

use std::rc::Rc;

use telar::__markup::{MarkupCall, markup};
use telar::preview::{Matrices, PreviewEntry, ViewportPreset};
use telar::{
    AlignItems, Binding, Children, Container, Direction, Handler, LayoutError, LayoutItem,
    LayoutStyle, LocaleTag, Press, Reactive, RwSignal, Size, Tone, Variant, box_item, effect,
    signal,
};
use telar_components::markup::RowsSink;
use telar_components::{
    ButtonProps, GroupProps, ItemProps, ItemToggle, MenuProps, NoKey, OptionProps, RowKey, Rows,
    SelectProps, SeparatorProps, SubmenuProps, ToolbarProps, button, group, item, menu, option,
    select, separator, submenu, toolbar,
};
use telar_devtools::WORKBENCH_GRID;
use telar_icons::icon;

use crate::locale_dialog::{LocaleDialogProps, locale_dialog};
use crate::settings::{
    Background, CUSTOM_DEFAULT, CanvasSettings, CanvasSize, DEVICES, ModeChoice, PRESETS,
    ZOOM_STEPS, Zoom, mode_choices,
};
use crate::state::WorkshopState;
use crate::strings::{
    self, BACKGROUND, BACKGROUND_DARK, BACKGROUND_LIGHT, BACKGROUND_PREVIEW,
    BACKGROUND_TRANSPARENT, CANVAS_TOOLS, COPY_LINK, DEVICE_FRAMES, DIRECTION, DIRECTION_AUTO,
    DIRECTION_LTR, DIRECTION_RTL, GRID, HIGH_CONTRAST, LOCALE, LOCALE_DEFAULT, LOCALE_OTHER, MODE,
    PROJECT_VIEWPORTS, REDUCED_MOTION, REMOUNT, ROTATE, RULERS, SETTINGS, VIEWPORT,
    VIEWPORT_CUSTOM, VIEWPORT_FILL, VIEWPORT_PRESETS, VIEWPORT_PREVIEW, ZOOM, ZOOM_FIT,
    ZOOM_PERCENT,
};
use crate::tool_button::tool_button;

const NARROW: f32 = WORKBENCH_GRID * 11.0;
const REGULAR: f32 = WORKBENCH_GRID * 17.0;
const WIDE: f32 = WORKBENCH_GRID * 22.0;

/// The top bar's preview settings as one menu: the mode, locale, direction and background every canvas is shown in, each a row naming the one in use that opens a submenu of its choices, then reduced motion and high contrast, ticked while on.
pub(crate) fn environment_menu(state: &WorkshopState) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let other = signal(false);
    let settings: Rc<[Box<dyn Setting>]> = environment_settings(state, other).into();
    let canvas = state.canvas_settings();
    let asked = locale_dialog(
        LocaleDialogProps::props()
            .open(other)
            .show(move |locale: LocaleTag| canvas.update(|settings| settings.locale = Some(locale)))
            .build(),
    )?;
    let menu = menu(
        MenuProps::props()
            .trigger(Children::one(|| {
                button(
                    ButtonProps::props()
                        .label(Reactive::of(|| strings::text(SETTINGS)))
                        .variant(Variant::Ghost)
                        .tone(Tone::Ink)
                        .build(),
                )
            }))
            .children(markup(move |rows| {
                let mut after_choice = false;
                for setting in settings.iter() {
                    if setting.is_switch() && after_choice {
                        MarkupCall::call(rows, SeparatorProps::props().build(), separator)?;
                    }
                    after_choice = !setting.is_switch();
                    setting.menu_rows(rows)?;
                }
                Ok(())
            }))
            .build(),
    )?;
    let held = Container::new(
        LayoutStyle::row().align_items(AlignItems::CENTER),
        vec![menu, asked],
    )?;
    Ok(box_item(held))
}

/// The theme mode every canvas is shown in: the system's, each of the application's schemes and its other modes, and one restored from elsewhere that is none of them.
fn mode(settings: RwSignal<CanvasSettings>) -> Choice<ModeChoice> {
    let modes = mode_choices();
    let unlisted = Some(settings.peek().mode).filter(|current| !modes.contains(current));
    Choice::new(
        MODE,
        REGULAR,
        modes
            .into_iter()
            .chain(unlisted)
            .map(|mode| Row::choice(mode.clone(), Label::Mode(mode)))
            .collect(),
        settings.bind(
            |settings| settings.mode.clone(),
            |settings, mode| settings.mode = mode,
        ),
    )
}

fn environment_settings(state: &WorkshopState, other: RwSignal<bool>) -> Vec<Box<dyn Setting>> {
    let settings = state.canvas_settings();
    let state = state.clone();
    vec![
        Box::new(mode(settings)),
        Box::new(Choice::listing(
            LOCALE,
            REGULAR,
            move || {
                let locales = listed(locales(&state), settings.peek().locale);
                let mut rows = optional(LOCALE_DEFAULT, locales);
                rows.push(Row::Action {
                    label: Label::Key(LOCALE_OTHER),
                    act: Handler::from(move |_| other.set(true)),
                });
                rows
            },
            settings.bind(
                |settings| settings.locale.clone(),
                |settings, locale| settings.locale = locale,
            ),
        )),
        Box::new(Choice::new(
            DIRECTION,
            WIDE,
            vec![
                Row::choice(None, Label::Key(DIRECTION_AUTO)),
                Row::choice(Some(Direction::Ltr), Label::Key(DIRECTION_LTR)),
                Row::choice(Some(Direction::Rtl), Label::Key(DIRECTION_RTL)),
            ],
            settings.bind(
                |settings| settings.direction,
                |settings, direction| settings.direction = direction,
            ),
        )),
        Box::new(Choice::new(
            BACKGROUND,
            WIDE,
            vec![
                Row::choice(Background::Preview, Label::Key(BACKGROUND_PREVIEW)),
                Row::choice(Background::Transparent, Label::Key(BACKGROUND_TRANSPARENT)),
                Row::choice(Background::Light, Label::Key(BACKGROUND_LIGHT)),
                Row::choice(Background::Dark, Label::Key(BACKGROUND_DARK)),
            ],
            settings.bind(
                |settings| settings.background,
                |settings, background| settings.background = background,
            ),
        )),
        Box::new(reduced_motion(settings)),
        Box::new(high_contrast(settings)),
    ]
}

/// What acts on the mounted preview from its header: its size and zoom while it is framed, the marks drawn over it, and what acts on the canvas itself. Each shows in place, or, where the header has no room for them, as rows of one menu.
pub(crate) struct HeaderTools {
    frame: Vec<Box<dyn Setting>>,
    look: Vec<Box<dyn Setting>>,
    marks: Vec<Box<dyn Setting>>,
    acts: Vec<Box<dyn Setting>>,
}

impl HeaderTools {
    pub(crate) fn new(state: &WorkshopState, entry: &PreviewEntry, framed: bool) -> Self {
        let settings = state.canvas_settings();
        let asked = entry.canvas_env().viewport;
        let project = Matrices::installed().viewports();
        let mut frame: Vec<Box<dyn Setting>> = Vec::new();
        let mut marks: Vec<Box<dyn Setting>> = Vec::new();
        if framed {
            let zooms =
                std::iter::once(Row::choice(Zoom::Fit, Label::Key(ZOOM_FIT)))
                    .chain(ZOOM_STEPS.iter().map(|&percent| {
                        Row::choice(Zoom::Percent(percent), Label::Percent(percent))
                    }))
                    .collect();
            frame.push(Box::new(Choice::new(
                VIEWPORT,
                WIDE,
                size_rows(asked, project),
                settings.bind(
                    |settings| SizeChoice::of(&settings.size),
                    move |settings, choice: SizeChoice| choice.apply(settings, asked, project),
                ),
            )));
            frame.push(Box::new(Choice::new(
                ZOOM,
                NARROW,
                zooms,
                settings.bind(
                    |settings| settings.zoom,
                    |settings, zoom| settings.zoom = zoom,
                ),
            )));
            marks.push(Box::new(
                Switch::new(
                    icon!("lucide:rotate-ccw-square"),
                    ROTATE,
                    settings.bind(|s| s.rotated, |s, on| s.rotated = on),
                )
                .enabled(move || {
                    settings.with(|settings| settings.upright_size(asked, project).is_some())
                }),
            ));
        }
        marks.push(Box::new(Switch::new(
            icon!("lucide:grid-3x3"),
            GRID,
            settings.bind(|s| s.grid, |s, on| s.grid = on),
        )));
        if framed {
            marks.push(Box::new(Switch::new(
                icon!("lucide:ruler"),
                RULERS,
                settings.bind(|s| s.rulers, |s, on| s.rulers = on),
            )));
        }
        let (remounting, linking) = (state.clone(), state.clone());
        let acts: Vec<Box<dyn Setting>> = vec![
            Box::new(Action::new(icon!("lucide:rotate-cw"), REMOUNT, move |_| {
                remounting.remount()
            })),
            Box::new(Action::new(icon!("lucide:link"), COPY_LINK, move |_| {
                linking.copy_link()
            })),
        ];
        let look: Vec<Box<dyn Setting>> = vec![Box::new(mode(settings))];
        Self {
            frame,
            look,
            marks,
            acts,
        }
    }

    /// The marks and the canvas's own actions as one toolbar of icon buttons.
    pub(crate) fn toolbar(self: &Rc<Self>) -> Result<Box<dyn LayoutItem>, LayoutError> {
        let tools = Rc::clone(self);
        toolbar(
            ToolbarProps::props()
                .label(Reactive::of(|| strings::text(CANVAS_TOOLS)))
                .children(Children::new(move || {
                    tools
                        .marks
                        .iter()
                        .chain(&tools.acts)
                        .map(|setting| setting.inline())
                        .collect()
                }))
                .build(),
        )
    }

    /// The rows of the menu, a group to a stretch between separators: the size and zoom of a framed preview and the theme mode, and with `all` every other tool too, for a header with no room for the toolbar.
    pub(crate) fn menu_rows(self: &Rc<Self>, all: bool) -> Rows<NoKey> {
        let tools = Rc::clone(self);
        markup(move |rows| {
            let none = Vec::new();
            let (marks, acts) = match all {
                true => (&tools.marks, &tools.acts),
                false => (&none, &none),
            };
            let groups = [&tools.frame, &tools.look, marks, acts];
            let mut after_one = false;
            for group in groups.into_iter().filter(|group| !group.is_empty()) {
                if after_one {
                    MarkupCall::call(rows, SeparatorProps::props().build(), separator)?;
                }
                after_one = true;
                for setting in group.iter() {
                    setting.menu_rows(rows)?;
                }
            }
            Ok(())
        })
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

/// One canvas setting, shown in place as a control of its own or as rows of a menu.
trait Setting {
    fn inline(&self) -> Result<Box<dyn LayoutItem>, LayoutError>;

    fn menu_rows(&self, rows: &mut RowsSink<NoKey>) -> Result<(), LayoutError>;

    fn is_switch(&self) -> bool {
        false
    }
}

/// A setting turned on and off: an icon button pressed while on, or a menu row with a switch.
struct Switch {
    icon: telar::IconName,
    name: &'static str,
    state: Binding<bool>,
    enabled: Option<Rc<dyn Fn() -> bool>>,
}

impl Switch {
    fn new(icon: telar::IconName, name: &'static str, state: Binding<bool>) -> Self {
        Self {
            icon,
            name,
            state,
            enabled: None,
        }
    }

    fn label(&self) -> Reactive<String> {
        let name = self.name;
        Reactive::of(move || strings::text(name))
    }

    /// Off, and shown so, while `enabled` reads false.
    fn enabled(mut self, enabled: impl Fn() -> bool + 'static) -> Self {
        self.enabled = Some(Rc::new(enabled));
        self
    }

    fn is_disabled(&self) -> Reactive<bool> {
        let enabled = self.enabled.clone();
        Reactive::of(move || enabled.as_ref().is_some_and(|enabled| !enabled()))
    }
}

impl Setting for Switch {
    fn inline(&self) -> Result<Box<dyn LayoutItem>, LayoutError> {
        tool_button(
            ButtonProps::props()
                .icon(self.icon.clone())
                .label(self.label())
                .selected(self.state.clone())
                .disabled(self.is_disabled())
                .build(),
        )
    }

    fn menu_rows(&self, rows: &mut RowsSink<NoKey>) -> Result<(), LayoutError> {
        let row = ItemProps::props()
            .label(self.label())
            .selected(self.state.clone())
            .toggle(ItemToggle::Switch)
            .disabled(self.is_disabled())
            .build();
        MarkupCall::call(rows, row, item)
    }

    fn is_switch(&self) -> bool {
        true
    }
}

/// Something done to the canvas at once: an icon button, or a menu row.
struct Action {
    icon: telar::IconName,
    name: &'static str,
    act: Handler<fn(Press)>,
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

impl Setting for Action {
    fn inline(&self) -> Result<Box<dyn LayoutItem>, LayoutError> {
        let name = self.name;
        tool_button(
            ButtonProps::props()
                .icon(self.icon.clone())
                .label(Reactive::of(move || strings::text(name)))
                .maybe_on_press(Some(self.act.clone()))
                .build(),
        )
    }

    fn menu_rows(&self, rows: &mut RowsSink<NoKey>) -> Result<(), LayoutError> {
        let name = self.name;
        let row = ItemProps::props()
            .label(Reactive::of(move || strings::text(name)))
            .maybe_on_press(Some(self.act.clone()))
            .build();
        MarkupCall::call(rows, row, item)
    }
}

/// A setting that takes one of `rows`' values: a select named `name` and `width` wide, or a menu row named `name` and showing the value `value` binds, which opens a submenu of a row per value with that one ticked. Either writes the value of the row picked through `value`. The rows are listed again each time they are shown, so a value set from elsewhere is among them.
struct Choice<T: 'static> {
    name: &'static str,
    width: f32,
    rows: Rc<dyn Fn() -> Vec<Row<T>>>,
    value: Binding<T>,
}

impl<T: RowKey> Choice<T> {
    fn new(name: &'static str, width: f32, rows: Vec<Row<T>>, value: Binding<T>) -> Self {
        Self::listing(name, width, move || rows.clone(), value)
    }

    /// A choice whose rows `rows` lists each time they are shown.
    fn listing(
        name: &'static str,
        width: f32,
        rows: impl Fn() -> Vec<Row<T>> + 'static,
        value: Binding<T>,
    ) -> Self {
        Self {
            name,
            width,
            rows: Rc::new(rows),
            value,
        }
    }

    /// What the setting holds now, in the words of its row: the detail its submenu's row shows.
    fn shown(&self) -> Reactive<String> {
        let (rows, value) = (Rc::clone(&self.rows), self.value.clone());
        Reactive::of(move || {
            let current = value.get();
            rows()
                .iter()
                .find_map(|row| match row {
                    Row::Choice { value, label, .. } if *value == current => Some(label.text()),
                    _ => None,
                })
                .unwrap_or_default()
        })
    }

    /// The rows of its submenu: one per value, the one it holds ticked, and the headings between them.
    fn choices(&self) -> Rows<NoKey> {
        let value = self.value.clone();
        self.grouped(
            move |rows, of, label, detail| choice_row(rows, of, label, detail, &value),
            |rows, label, act| {
                let row = ItemProps::props()
                    .label(label.reactive())
                    .maybe_on_press(Some(act.clone()))
                    .build();
                MarkupCall::call(rows, row, item)
            },
        )
    }

    /// The options of its select, one per value: a select only picks a value, so a row that acts is left out of it.
    fn options(&self) -> Rows<T> {
        self.grouped(
            |rows, value, label, detail| {
                let props = OptionProps::props()
                    .value(value.clone())
                    .label(label.reactive());
                let props = match detail.clone() {
                    Some(detail) => props.detail(detail).build(),
                    None => props.build(),
                };
                MarkupCall::call(rows, props, option)
            },
            |_, _, _| Ok(()),
        )
    }

    /// The rows `row` declares for each value and `action` for each row that acts, under a group for each heading, as rows keyed by a `K`.
    fn grouped<K: RowKey>(
        &self,
        row: impl Fn(&mut RowsSink<K>, &T, &Label, &Option<String>) -> Result<(), LayoutError> + 'static,
        action: impl Fn(&mut RowsSink<K>, &Label, &Handler<fn(Press)>) -> Result<(), LayoutError>
        + 'static,
    ) -> Rows<K> {
        let (listed, row, action) = (Rc::clone(&self.rows), Rc::new(row), Rc::new(action));
        markup(move |sink| {
            let rows: Rc<[Row<T>]> = listed().into();
            let mut at = 0;
            while at < rows.len() {
                let heading = match &rows[at] {
                    Row::Heading(label) => {
                        at += 1;
                        Some(label.reactive())
                    }
                    Row::Choice { .. } | Row::Action { .. } => None,
                };
                let end = rows[at..]
                    .iter()
                    .position(|row| matches!(row, Row::Heading(_)))
                    .map_or(rows.len(), |found| at + found);
                let run = {
                    let (rows, row, action, run) = (
                        Rc::clone(&rows),
                        Rc::clone(&row),
                        Rc::clone(&action),
                        at..end,
                    );
                    move |sink: &mut RowsSink<K>| {
                        for listed in &rows[run.clone()] {
                            match listed {
                                Row::Choice {
                                    value,
                                    label,
                                    detail,
                                } => row(sink, value, label, detail)?,
                                Row::Action { label, act } => action(sink, label, act)?,
                                Row::Heading(_) => {}
                            }
                        }
                        Ok(())
                    }
                };
                match heading {
                    Some(label) => {
                        let held = GroupProps::props()
                            .label(label)
                            .children(markup(run))
                            .build();
                        MarkupCall::call(sink, held, group)?;
                    }
                    None => run(sink)?,
                }
                at = end;
            }
            Ok(())
        })
    }
}

/// One value of a setting as a row of its submenu, one of a set with the value held ticked.
fn choice_row<T: RowKey>(
    rows: &mut RowsSink<NoKey>,
    value: &T,
    label: &Label,
    detail: &Option<String>,
    bound: &Binding<T>,
) -> Result<(), LayoutError> {
    let props = ItemProps::props()
        .label(label.reactive())
        .selected(bound.clone().is(value.clone()))
        .toggle(ItemToggle::Radio);
    let props = match detail.clone() {
        Some(detail) => props.detail(Reactive::of(move || detail.clone())),
        None => props,
    };
    MarkupCall::call(rows, props.build(), item)
}

impl<T: RowKey> Setting for Choice<T> {
    fn inline(&self) -> Result<Box<dyn LayoutItem>, LayoutError> {
        let bound = self.value.clone();
        let value = signal(Some(bound.peek()));
        effect(move || {
            value.set_if_changed(Some(bound.get()));
        });
        let (bound, name) = (self.value.clone(), self.name);
        let field = select(
            SelectProps::props()
                .value(value)
                .label(Reactive::of(move || strings::text(name)))
                .label_hidden(true)
                .placeholder(Reactive::of(move || strings::text(name)))
                .on_change(move |picked: T| bound.set(picked))
                .children(self.options())
                .build(),
        )?;
        let width = self.width;
        telar::place_item(field.layout_node(), move |style| {
            style.width(width).flex_shrink(0.0)
        })?;
        Ok(field)
    }

    fn menu_rows(&self, rows: &mut RowsSink<NoKey>) -> Result<(), LayoutError> {
        let name = self.name;
        let row = SubmenuProps::props()
            .label(Reactive::of(move || strings::text(name)))
            .detail(self.shown())
            .children(self.choices())
            .build();
        MarkupCall::call(rows, row, submenu)
    }
}

/// What a viewport select shows: each size the settings name, and every custom size as one choice.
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
    let named = |value: SizeChoice, label: Label, detail: Option<Size>| Row::Choice {
        value,
        label,
        detail: detail.map(dimensions),
    };
    let mut rows = vec![
        named(SizeChoice::Preview, Label::Key(VIEWPORT_PREVIEW), asked),
        named(SizeChoice::Fill, Label::Key(VIEWPORT_FILL), None),
        Row::Heading(Label::Key(VIEWPORT_PRESETS)),
    ];
    rows.extend(PRESETS.iter().map(|preset| {
        named(
            SizeChoice::Preset(preset.id.into()),
            Label::Key(preset.name),
            Some(preset.size),
        )
    }));
    if !project.is_empty() {
        rows.push(Row::Heading(Label::Key(PROJECT_VIEWPORTS)));
        rows.extend(project.iter().map(|preset| {
            named(
                SizeChoice::Project(preset.name.into()),
                Label::Text(preset.name.into()),
                Some(preset.size),
            )
        }));
    }
    rows.push(Row::Heading(Label::Key(DEVICE_FRAMES)));
    rows.extend(DEVICES.iter().map(|device| {
        named(
            SizeChoice::Device(device.id.into()),
            Label::Key(device.name),
            Some(device.size),
        )
    }));
    rows.push(Row::choice(SizeChoice::Custom, Label::Key(VIEWPORT_CUSTOM)));
    rows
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
    std::iter::once(Row::choice(None, Label::Key(unset)))
        .chain(options.into_iter().map(|option| {
            let label = Label::Text(option.to_string());
            Row::choice(Some(option), label)
        }))
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
enum Label {
    /// A [`crate::strings`] key.
    Key(&'static str),
    Text(String),
    Percent(u16),
    Mode(ModeChoice),
}

impl Label {
    fn text(&self) -> String {
        match self {
            Self::Key(key) => strings::text(key),
            Self::Text(text) => text.clone(),
            Self::Percent(percent) => strings::text_with(ZOOM_PERCENT, &percent.to_string()),
            Self::Mode(mode) => mode.label(),
        }
    }

    fn reactive(&self) -> Reactive<String> {
        let label = self.clone();
        Reactive::of(move || label.text())
    }
}

/// One row of a settings select: a value it sets, a heading over the values after it, or something done from its submenu, as asking for a value none of its rows holds.
#[derive(Clone)]
enum Row<T> {
    Choice {
        value: T,
        label: Label,
        /// Quiet text after the label, such as a size.
        detail: Option<String>,
    },
    Heading(Label),
    Action {
        label: Label,
        act: Handler<fn(Press)>,
    },
}

impl<T: PartialEq> Row<T> {
    fn choice(value: T, label: Label) -> Self {
        Self::Choice {
            value,
            label,
            detail: None,
        }
    }
}

#[cfg(test)]
#[path = "canvas_toolbar.test.rs"]
mod tests;
