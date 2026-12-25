//! Matrices: one preview rendered across several environments at once.
//!
//! A matrix is one grid or several: a grid is a list of [`Axis`] values, each varying one global of the canvas or one arg, and the preview is rendered once per combination of their values: a [`MatrixCell`]. A preview writes a grid inline with [`Matrix::Axes`], names one with [`Matrix::Named`] (one of the package's `[telar.previews.matrices]`, which `app!` installs as the binary loads, or the built-in [`NamedMatrix::THEMES`]), or lists several with [`Matrix::Grids`].

use std::fmt;
use std::sync::{PoisonError, RwLock};

use crate::{Direction, LocaleTag, ModeId, Size, UnknownMode};

use super::args::unbuilt_control;
use super::host::{ArgError, Args};
use super::{ArgValue, Globals, PreviewContext, PreviewEntry};

/// How many cells a matrix view mounts before it stops and says how many it left out. Expanding a matrix is never capped: snapshots and the test runner take every cell.
pub const MATRIX_CELL_CAP: usize = 64;

/// The cells a preview is rendered across.
///
/// `const` all the way down, so a generated table and a Rust preview both write one in place: `.matrix(Matrix::Axes(&[Axis::Mode(&["light", "dark"]), Axis::Arg("size", &["12", "16"])]))`.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Matrix {
    /// A matrix the package names under `[telar.previews.matrices]`, or a built-in one such as `themes`.
    Named(&'static str),
    /// The axes themselves, the first outermost.
    Axes(&'static [Axis]),
    /// Several grids, each expanded on its own and their cells listed one grid after another: a size grid and a tone grid, without the product of the two.
    Grids(&'static [Grid]),
}

/// One grid of a [`Matrix::Grids`]: a named matrix or axes written in place.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grid {
    /// A matrix the package names under `[telar.previews.matrices]`, or a built-in one such as `themes`.
    Named(&'static str),
    /// The axes themselves, the first outermost.
    Axes(&'static [Axis]),
}

impl Grid {
    /// The axes this grid varies.
    pub fn axes(&self, matrices: &Matrices) -> Result<&'static [Axis], MatrixError> {
        match *self {
            Self::Axes(axes) => Ok(axes),
            Self::Named(name) => matrices.get(name).ok_or(MatrixError::Unknown { name }),
        }
    }
}

/// One thing a matrix varies, and the values it takes.
///
/// Every value is a literal, so an inline matrix stays a promotable constant inside a fn body.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// Modes the application registers, by name.
    Mode(&'static [&'static str]),
    /// Every mode registered when the matrix is expanded, as [`Matrices::installed`] reads them or [`Matrices::with_modes`] lists them.
    RegisteredModes,
    /// Locales, written in a fn body inside `const { .. }`, since a [`LocaleTag`] is not promoted to a constant on its own: `Axis::Locale(const { &[locale_tag!("en"), locale_tag!("ar")] })`.
    Locale(&'static [LocaleTag]),
    /// Every locale the application's catalog has, as [`Matrices::installed`] reads them or [`Matrices::with_locales`] lists them.
    CatalogLocales,
    /// Writing directions.
    Dir(&'static [Direction]),
    /// Canvas sizes, each written `"390x844"` or named in `[telar.previews.viewports]`.
    Viewport(&'static [&'static str]),
    /// Every viewport `[telar.previews.viewports]` names, by name, as [`Matrices::installed`] reads them.
    ProjectViewports,
    /// An arg, by name, and its values in [`ArgValue`]'s text form: `"12"`, `"true"`, `"Primary"`, `"\"Save\""`.
    Arg(&'static str, &'static [&'static str]),
    /// An arg, by name, across every value its control picks among before the preview is built: its prop's variants, or `false` and `true`.
    ArgValues(&'static str),
    /// Axes that vary together rather than across each other, each with as many values: the first value of each in one cell, the second of each in the next, as `(dir locale):[(ltr en) (rtl ar)]` pairs each direction with a locale written in it. A cell's id and a grid's headers name each of them.
    Together(&'static [Axis]),
}

impl Axis {
    /// The names a cell id and a grid header give the axis: the global's key in `[telar.previews.matrices]`, or the arg's name, or each of the axes varying together.
    pub fn names(&self) -> Vec<&'static str> {
        match self {
            Self::Mode(_) | Self::RegisteredModes => vec!["mode"],
            Self::Locale(_) | Self::CatalogLocales => vec!["locale"],
            Self::Dir(_) => vec!["dir"],
            Self::Viewport(_) | Self::ProjectViewports => vec!["viewport"],
            Self::Arg(name, _) | Self::ArgValues(name) => vec![name],
            Self::Together(axes) => axes.iter().flat_map(Axis::names).collect(),
        }
    }

    fn len(&self, entry: &PreviewEntry, matrices: &Matrices) -> usize {
        match self {
            Self::Mode(values) | Self::Viewport(values) => values.len(),
            Self::Locale(values) => values.len(),
            Self::RegisteredModes => matrices.modes.len(),
            Self::CatalogLocales => matrices.locales.len(),
            Self::ProjectViewports => matrices.viewports.len(),
            Self::Dir(values) => values.len(),
            Self::Arg(_, values) => values.len(),
            Self::ArgValues(name) => arg_values(entry, name).map_or(0, <[_]>::len),
            Self::Together(axes) => axes
                .iter()
                .map(|axis| axis.len(entry, matrices))
                .min()
                .unwrap_or(0),
        }
    }

    fn settings(
        &self,
        entry: &PreviewEntry,
        matrices: &Matrices,
    ) -> Result<Vec<Setting>, MatrixError> {
        Ok(match *self {
            Self::Mode(modes) => modes
                .iter()
                .map(|name| {
                    ModeId::registered(name)
                        .map(Setting::Mode)
                        .map_err(|_| MatrixError::Mode { name })
                })
                .collect::<Result<_, _>>()?,
            Self::RegisteredModes => matrices.modes.iter().cloned().map(Setting::Mode).collect(),
            Self::Locale(locales) => locale_settings(locales),
            Self::CatalogLocales => locale_settings(matrices.locales),
            Self::Dir(directions) => directions.iter().copied().map(Setting::Dir).collect(),
            Self::Viewport(viewports) => viewports
                .iter()
                .map(|text| {
                    matrices
                        .viewport(text)
                        .map(|size| Setting::Viewport(text, size))
                        .ok_or(MatrixError::Viewport { text })
                })
                .collect::<Result<_, _>>()?,
            Self::ProjectViewports => matrices
                .viewports
                .iter()
                .map(|preset| Setting::Viewport(preset.name, preset.size))
                .collect(),
            Self::Arg(name, texts) => arg_settings(name, texts)?,
            Self::ArgValues(name) => arg_settings(
                name,
                arg_values(entry, name).ok_or(MatrixError::NoFixedValues { axis: name })?,
            )?,
            Self::Together(_) => return Err(MatrixError::NestedTogether),
        })
    }

    /// The values a cell takes on this axis, one row a cell, each with the name of the axis it sets: one value a row, or one of each of the axes varying together.
    fn rows(
        &self,
        entry: &PreviewEntry,
        matrices: &Matrices,
    ) -> Result<Vec<Vec<(&'static str, Setting)>>, MatrixError> {
        let Self::Together(axes) = *self else {
            let name = self.names()[0];
            return Ok(self
                .settings(entry, matrices)?
                .into_iter()
                .map(|setting| vec![(name, setting)])
                .collect());
        };
        let mut rows: Vec<Vec<(&'static str, Setting)>> = Vec::new();
        for (index, axis) in axes.iter().enumerate() {
            let name = axis.names()[0];
            let settings = axis.settings(entry, matrices)?;
            if index > 0 && settings.len() != rows.len() {
                return Err(MatrixError::Uneven { axis: name });
            }
            rows.resize_with(settings.len(), Vec::new);
            for (row, setting) in rows.iter_mut().zip(settings) {
                row.push((name, setting));
            }
        }
        Ok(rows)
    }
}

fn locale_settings(locales: &[LocaleTag]) -> Vec<Setting> {
    locales.iter().cloned().map(Setting::Locale).collect()
}

fn arg_values(entry: &PreviewEntry, name: &str) -> Option<&'static [&'static str]> {
    unbuilt_control(entry, name)?.fixed_values()
}

fn arg_settings(
    name: &'static str,
    texts: &'static [&'static str],
) -> Result<Vec<Setting>, MatrixError> {
    texts
        .iter()
        .map(|text| {
            text.parse()
                .map(|value| Setting::Arg(name, value))
                .map_err(|_| MatrixError::ArgValue { axis: name, text })
        })
        .collect()
}

/// One value of an axis, as a cell applies it.
#[derive(Clone, Debug)]
enum Setting {
    Mode(ModeId),
    Locale(LocaleTag),
    Dir(Direction),
    Viewport(&'static str, Size),
    Arg(&'static str, ArgValue),
}

impl Setting {
    fn label(&self) -> String {
        match self {
            Self::Mode(mode) => mode.name().to_string(),
            Self::Locale(locale) => locale.to_string(),
            Self::Dir(direction) => direction_word(*direction).to_string(),
            Self::Viewport(text, _) => text.trim().to_string(),
            Self::Arg(_, value) => value.to_string(),
        }
    }

    fn apply(&self, cell: &mut MatrixCell) {
        let globals = &mut cell.globals;
        match self {
            Self::Mode(mode) => globals.mode = Some(mode.clone()),
            Self::Locale(locale) => globals.locale = Some(locale.clone()),
            Self::Dir(direction) => globals.direction = Some(*direction),
            Self::Viewport(_, size) => globals.viewport = Some(*size),
            Self::Arg(name, value) => cell.args.push((*name, value.clone())),
        }
    }
}

const DIRECTION_WORDS: [(&str, Direction); 2] = [("ltr", Direction::Ltr), ("rtl", Direction::Rtl)];

fn word_of<T: Copy + PartialEq>(words: &[(&'static str, T)], value: T) -> &'static str {
    words
        .iter()
        .find(|(_, held)| *held == value)
        .map_or("", |(word, _)| word)
}

fn value_of<T: Copy>(words: &[(&str, T)], word: &str) -> Option<T> {
    words
        .iter()
        .find(|(held, _)| *held == word)
        .map(|(_, value)| *value)
}

/// The word a matrix's `dir` axis and a workshop link write `direction` as: `ltr` or `rtl`.
pub fn direction_word(direction: Direction) -> &'static str {
    word_of(&DIRECTION_WORDS, direction)
}

/// The direction [`direction_word`] writes as `word`.
pub fn parse_direction(word: &str) -> Option<Direction> {
    value_of(&DIRECTION_WORDS, word)
}

/// A matrix a preview names rather than writes out.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NamedMatrix {
    /// The name a preview refers to the matrix by.
    pub name: &'static str,
    /// The axes the matrix varies, the first outermost.
    pub axes: &'static [Axis],
}

impl NamedMatrix {
    /// Every registered mode, side by side: the matrix a widget's look is checked across. A package's own `themes` takes its place.
    pub const THEMES: Self = Self::new("themes", &[Axis::RegisteredModes]);

    /// A matrix called `name` varying `axes`.
    pub const fn new(name: &'static str, axes: &'static [Axis]) -> Self {
        Self { name, axes }
    }
}

/// A canvas size named in `[telar.previews.viewports]`.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewportPreset {
    /// The name a viewport axis value refers to the size by.
    pub name: &'static str,
    /// In logical px.
    pub size: Size,
}

impl ViewportPreset {
    /// A viewport called `name` of `width` by `height` logical px.
    pub const fn new(name: &'static str, width: f32, height: f32) -> Self {
        Self {
            name,
            size: Size::new(width, height),
        }
    }
}

/// What a matrix is expanded against: the matrices and viewports the package names, the modes registered for [`Axis::RegisteredModes`] and the catalog's locales for [`Axis::CatalogLocales`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Matrices {
    named: &'static [NamedMatrix],
    viewports: &'static [ViewportPreset],
    modes: Vec<ModeId>,
    locales: &'static [LocaleTag],
}

#[derive(Clone, Copy)]
struct Installed {
    named: &'static [NamedMatrix],
    viewports: &'static [ViewportPreset],
}

// A process-wide static rather than a thread local: a constructor installs it before any thread exists, and a hot-reload dylib carries its own copy, installed as it loads.
static INSTALLED: RwLock<Option<Installed>> = RwLock::new(None);

impl Matrices {
    /// Matrices over `named` and `viewports`, with no modes and no locales listed.
    pub fn new(named: &'static [NamedMatrix], viewports: &'static [ViewportPreset]) -> Self {
        Self {
            named,
            viewports,
            modes: Vec::new(),
            locales: &[],
        }
    }

    /// The matrices and viewports the application's `telar.toml` names, as `app!` installed them, or none, with the modes registered now and the catalog's locales, which [`Self::with_modes`] and [`Self::with_locales`] override.
    pub fn installed() -> Self {
        let installed = *INSTALLED.read().unwrap_or_else(PoisonError::into_inner);
        let matrices = installed.map_or_else(Self::default, |installed| {
            Self::new(installed.named, installed.viewports)
        });
        matrices
            .with_modes(theme_core::registered_modes())
            .with_locales(i18n_core::catalog().map_or(&[], |catalog| catalog.locales))
    }

    /// The modes [`Axis::RegisteredModes`] takes, in order.
    pub fn with_modes(self, modes: impl IntoIterator<Item = ModeId>) -> Self {
        Self {
            modes: modes.into_iter().collect(),
            ..self
        }
    }

    /// The locales [`Axis::CatalogLocales`] takes, in order.
    pub fn with_locales(self, locales: &'static [LocaleTag]) -> Self {
        Self { locales, ..self }
    }

    /// The matrix `name` names: the package's, or else a built-in one.
    pub fn get(&self, name: &str) -> Option<&'static [Axis]> {
        self.named
            .iter()
            .chain([&NamedMatrix::THEMES])
            .find(|matrix| matrix.name == name)
            .map(|matrix| matrix.axes)
    }

    /// The size a viewport axis value stands for: `"390x844"`, or a name in `[telar.previews.viewports]`.
    pub fn viewport(&self, text: &str) -> Option<Size> {
        let text = text.trim();
        self.viewports
            .iter()
            .find(|preset| preset.name == text)
            .map(|preset| preset.size)
            .or_else(|| parse_size(text))
    }

    /// The matrices the package names.
    pub fn named(&self) -> &'static [NamedMatrix] {
        self.named
    }

    /// The viewports the package names.
    pub fn viewports(&self) -> &'static [ViewportPreset] {
        self.viewports
    }

    /// The modes `Axis::RegisteredModes` takes.
    pub fn modes(&self) -> &[ModeId] {
        &self.modes
    }

    /// The locales `Axis::CatalogLocales` takes.
    pub fn locales(&self) -> &'static [LocaleTag] {
        self.locales
    }
}

/// A size written `WIDTHxHEIGHT`, each a finite number of logical px above zero, as a viewport is in a matrix and in a link.
pub fn parse_size(text: &str) -> Option<Size> {
    let (width, height) = text.split_once(['x', 'X'])?;
    let side = |text: &str| {
        text.trim()
            .parse::<f32>()
            .ok()
            .filter(|side| side.is_finite() && *side > 0.0)
    };
    Some(Size::new(side(width)?, side(height)?))
}

/// Installs the matrices and viewports an application's `telar.toml` names, from the constructor `app!` emits.
#[doc(hidden)]
pub fn __install_matrices(named: &'static [NamedMatrix], viewports: &'static [ViewportPreset]) {
    *INSTALLED.write().unwrap_or_else(PoisonError::into_inner) =
        Some(Installed { named, viewports });
}

/// [`__install_matrices`], unless an application installed its own: what `rsx_modules!` emits, so the one `app!` installs wins whichever constructor runs first.
#[doc(hidden)]
pub fn __install_matrices_if_unset(
    named: &'static [NamedMatrix],
    viewports: &'static [ViewportPreset],
) {
    INSTALLED
        .write()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert(Installed { named, viewports });
}

impl Matrix {
    /// The grids this matrix is: itself where it is one, else each it lists.
    pub fn grids(&self) -> Vec<Grid> {
        match *self {
            Self::Named(name) => vec![Grid::Named(name)],
            Self::Axes(axes) => vec![Grid::Axes(axes)],
            Self::Grids(grids) => grids.to_vec(),
        }
    }

    /// The axes of each of its grids, in order.
    pub fn grid_axes(&self, matrices: &Matrices) -> Result<Vec<&'static [Axis]>, MatrixError> {
        self.grids()
            .iter()
            .map(|grid| grid.axes(matrices))
            .collect()
    }

    /// How many cells [`Self::cells`] would expand to, without expanding them: what a view checks against [`MATRIX_CELL_CAP`]. Saturates rather than overflowing.
    pub fn cell_count(
        &self,
        entry: &PreviewEntry,
        matrices: &Matrices,
    ) -> Result<usize, MatrixError> {
        Ok(self
            .grid_axes(matrices)?
            .into_iter()
            .map(|axes| Self::count(axes, entry, matrices))
            .fold(0, usize::saturating_add))
    }

    /// One cell per combination of the axes' values, the first axis outermost, each with the id `<preview-id>--<axis>=<value>…` that deep links and snapshot files name it by.
    ///
    /// An axis with no values, such as [`Axis::RegisteredModes`] before any mode is registered, varies nothing and is left out; a matrix left with no axis has no cells.
    pub fn cells(
        &self,
        entry: &PreviewEntry,
        matrices: &Matrices,
    ) -> Result<Vec<MatrixCell>, MatrixError> {
        let mut cells: Vec<MatrixCell> = Vec::new();
        for axes in self.grid_axes(matrices)? {
            for cell in Self::expand(axes, entry, matrices)? {
                if !cells.iter().any(|held| held.id == cell.id) {
                    cells.push(cell);
                }
            }
        }
        Ok(cells)
    }

    /// [`Self::cell_count`] for axes chosen as the program runs, as a workshop's ad-hoc matrix is.
    pub fn count(axes: &[Axis], entry: &PreviewEntry, matrices: &Matrices) -> usize {
        axes.iter()
            .map(|axis| axis.len(entry, matrices))
            .filter(|len| *len > 0)
            .reduce(usize::saturating_mul)
            .unwrap_or(0)
    }

    /// [`Self::cells`] for axes chosen as the program runs, as a workshop's ad-hoc matrix is: the same cells, named the same way, as a matrix written with those axes.
    pub fn expand(
        axes: &[Axis],
        entry: &PreviewEntry,
        matrices: &Matrices,
    ) -> Result<Vec<MatrixCell>, MatrixError> {
        let mut seen: Vec<&'static str> = Vec::new();
        let mut expanded: Vec<Vec<Vec<AxisValue>>> = Vec::new();
        for axis in axes {
            for name in axis.names() {
                if seen.contains(&name) {
                    return Err(MatrixError::RepeatedAxis { axis: name });
                }
                seen.push(name);
            }
            let mut rows: Vec<Vec<AxisValue>> = Vec::new();
            for row in axis.rows(entry, matrices)? {
                let mut values = Vec::new();
                for (name, setting) in row {
                    let label = setting.label();
                    let segment = id_segment(&label);
                    if segment.is_empty() {
                        return Err(MatrixError::Unnamed {
                            axis: name,
                            value: label,
                        });
                    }
                    values.push(AxisValue {
                        axis: name,
                        segment,
                        label,
                        setting,
                    });
                }
                if rows.iter().any(|held| AxisValue::same_cell(held, &values)) {
                    return Err(MatrixError::RepeatedValue {
                        axis: values.first().map_or("", |value| value.axis),
                        value: AxisValue::labels(&values),
                    });
                }
                rows.push(values);
            }
            expanded.push(rows);
        }
        expanded.retain(|rows| !rows.is_empty());
        if expanded.is_empty() {
            return Ok(Vec::new());
        }
        let mut cells = vec![MatrixCell::of(entry)];
        for rows in &expanded {
            cells = cells
                .iter()
                .flat_map(|cell| {
                    rows.iter().map(|row| {
                        let mut cell = row
                            .iter()
                            .fold(cell.clone(), |cell, value| value.extend(&cell));
                        cell.coordinates.push(
                            row.iter()
                                .map(|value| (value.axis, value.label.clone()))
                                .collect(),
                        );
                        cell
                    })
                })
                .collect();
        }
        Ok(cells)
    }
}

/// One value of an axis, with the axis it sets and what a cell id and a grid header call it.
struct AxisValue {
    axis: &'static str,
    segment: String,
    label: String,
    setting: Setting,
}

impl AxisValue {
    /// Whether two rows of one axis name the same cell.
    fn same_cell(one: &[Self], other: &[Self]) -> bool {
        one.len() == other.len()
            && one
                .iter()
                .zip(other)
                .all(|(one, other)| one.segment == other.segment)
    }

    /// A row's labels, as an error names it.
    fn labels(row: &[Self]) -> String {
        let labels: Vec<&str> = row.iter().map(|value| value.label.as_str()).collect();
        labels.join(" ")
    }

    fn extend(&self, cell: &MatrixCell) -> MatrixCell {
        let axis = self.axis;
        let mut cell = cell.clone();
        cell.id = format!("{}--{axis}={}", cell.id, self.segment);
        self.setting.apply(&mut cell);
        cell
    }
}

/// `text` as a cell id carries it: letters, digits, `.`, `_`, `-` and `+` kept as written, and every run of anything else, quotes and spaces included, made one `-` between them.
fn id_segment(text: &str) -> String {
    let mut segment = String::with_capacity(text.len());
    let mut gap = false;
    for c in text.chars() {
        if c.is_alphanumeric() || matches!(c, '.' | '_' | '-' | '+') {
            if gap && !segment.is_empty() && !segment.ends_with('-') && c != '-' {
                segment.push('-');
            }
            gap = false;
            segment.push(c);
        } else {
            gap = true;
        }
    }
    segment
}

/// One combination of a matrix's values: the preview rendered with these globals and args.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq)]
pub struct MatrixCell {
    /// `<preview-id>--<axis>=<value>…`, in axis order.
    pub id: String,
    /// This cell's place on each axis of the matrix, in axis order: the name and value of the one global or arg the axis varies, or of each of the axes varying together, which take one place between them. What a grid's headers show.
    pub coordinates: Vec<Vec<(&'static str, String)>>,
    /// The globals the cell sets over the preview's own [`PreviewEnv`](super::PreviewEnv).
    pub globals: CellGlobals,
    /// The args the cell sets, in axis order.
    pub args: Vec<(&'static str, ArgValue)>,
}

/// The globals a [`MatrixCell`] sets. `None` leaves the preview's own setting, or the host's, in place.
#[non_exhaustive]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CellGlobals {
    /// A mode the application registered.
    pub mode: Option<ModeId>,
    /// The locale the cell is shown in.
    pub locale: Option<LocaleTag>,
    /// The writing direction, whatever the locale's own.
    pub direction: Option<Direction>,
    /// The canvas size, in logical px.
    pub viewport: Option<Size>,
}

impl MatrixCell {
    fn of(entry: &PreviewEntry) -> Self {
        Self {
            id: entry.id.to_string(),
            coordinates: Vec::new(),
            globals: CellGlobals::default(),
            args: Vec::new(),
        }
    }

    #[cfg(any(feature = "preview-snapshots", not(target_os = "android")))]
    /// The axis and value pairs a report records for `cell`, in axis order; none for the preview itself.
    pub(crate) fn owned_coordinates(cell: Option<&Self>) -> Vec<(String, String)> {
        cell.map_or_else(Vec::new, |cell| {
            cell.coordinates
                .iter()
                .flatten()
                .map(|(axis, value)| (axis.to_string(), value.clone()))
                .collect()
        })
    }

    /// Sets each global the cell names, and leaves the ones it does not.
    pub fn seed(&self, globals: &Globals) {
        let CellGlobals {
            mode,
            locale,
            direction,
            viewport,
        } = &self.globals;
        if let Some(mode) = mode {
            globals.mode().set(Some(mode.clone()));
        }
        if let Some(locale) = locale {
            globals.locale().set(Some(locale.clone()));
        }
        if let Some(direction) = direction {
            globals.direction().set(Some(*direction));
        }
        if let Some(viewport) = viewport {
            globals.viewport().set(Some(*viewport));
        }
    }

    /// The canvas this cell mounts `entry` in: args held in memory only, linked to its props and with its declared args listed, set to `under`, the values edited for the whole matrix, then to the cell's own; globals seeded from its [`canvas_env`](PreviewEntry::canvas_env), then from the cell.
    pub fn ctx(
        &self,
        entry: &PreviewEntry,
        under: &[(&'static str, ArgValue)],
    ) -> Result<PreviewContext, CellError> {
        let args = Args::new();
        if let Some(props) = entry.props {
            args.link_props(props());
        }
        args.declare(entry.args);
        for (name, value) in under.iter().chain(&self.args) {
            args.set(name, value.clone())?;
        }
        let globals = Globals::seeded(&entry.canvas_env())?;
        self.seed(&globals);
        Ok(PreviewContext::from(args).with_globals(globals))
    }
}

/// Why a matrix has no cells to give.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MatrixError {
    /// [`Matrix::Named`] names a matrix neither the package nor Telar has.
    Unknown {
        /// The name that matches no matrix.
        name: &'static str,
    },
    /// Two axes vary the same thing.
    RepeatedAxis {
        /// The name of the axis that appears twice.
        axis: &'static str,
    },
    /// One axis lists a value twice, or two values that name the same cell.
    RepeatedValue {
        /// The name of the axis that lists the value.
        axis: &'static str,
        /// The value listed more than once.
        value: String,
    },
    /// A value with no letter or digit to name its cell by.
    Unnamed {
        /// The name of the axis that lists the value.
        axis: &'static str,
        /// The value that cannot name a cell.
        value: String,
    },
    /// A viewport that is neither a size nor a name in `[telar.previews.viewports]`.
    Viewport {
        /// The viewport as written.
        text: &'static str,
    },
    /// An arg value that is not in [`ArgValue`]'s text form.
    ArgValue {
        /// The name of the arg the value was listed for.
        axis: &'static str,
        /// The value as written.
        text: &'static str,
    },
    /// [`Axis::Mode`] names a mode the application has not registered.
    Mode {
        /// The name as written.
        name: &'static str,
    },
    /// [`Axis::ArgValues`] names an arg whose control, as its declaration or its prop gives it, picks from no fixed set of values.
    NoFixedValues {
        /// The name of the arg.
        axis: &'static str,
    },
    /// Axes varying together that list different numbers of values.
    Uneven {
        /// The first axis whose count differs from those before it.
        axis: &'static str,
    },
    /// [`Axis::Together`] holding another, which pairs nothing that listing all of them in one would not.
    NestedTogether,
}

impl fmt::Display for MatrixError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown { name } => write!(
                f,
                "no matrix is named `{name}`: name one in `[telar.previews.matrices]`"
            ),
            Self::RepeatedAxis { axis } => write!(f, "the matrix varies `{axis}` twice"),
            Self::RepeatedValue { axis, value } => {
                write!(f, "matrix axis `{axis}` lists `{value}` more than once")
            }
            Self::Unnamed { axis, value } => write!(
                f,
                "matrix axis `{axis}` value `{value}` needs a letter or digit to name its cell"
            ),
            Self::Viewport { text } => write!(
                f,
                "matrix viewport \"{text}\" is neither a size like \"390x844\" nor a name in `[telar.previews.viewports]`"
            ),
            Self::ArgValue { axis, text } => {
                write!(f, "matrix axis `{axis}` value `{text}` is not an arg value")
            }
            Self::Mode { name } => write!(f, "matrix mode `{name}` is not a registered mode"),
            Self::NoFixedValues { axis } => write!(
                f,
                "matrix axis `{axis}` lists no values, and the preview has no prop `{axis}` that picks among a fixed set: list them, like `{axis}:[a b]`"
            ),
            Self::Uneven { axis } => write!(
                f,
                "matrix axis `{axis}` varies together with others but lists a different number of values"
            ),
            Self::NestedTogether => write!(
                f,
                "matrix axes varying together hold others varying together: list them all in one, like (dir locale):[(ltr en) (rtl ar)]"
            ),
        }
    }
}

impl std::error::Error for MatrixError {}

/// Why [`MatrixCell::ctx`] could not set up a cell's canvas.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq)]
pub enum CellError {
    /// The cell sets an arg to a value it cannot hold.
    Arg(ArgError),
    /// The preview's environment names a mode the application has not registered.
    Mode(UnknownMode),
}

impl fmt::Display for CellError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Arg(error) => error.fmt(f),
            Self::Mode(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for CellError {}

impl From<ArgError> for CellError {
    fn from(error: ArgError) -> Self {
        Self::Arg(error)
    }
}

impl From<UnknownMode> for CellError {
    fn from(error: UnknownMode) -> Self {
        Self::Mode(error)
    }
}

#[cfg(test)]
#[path = "matrix.test.rs"]
mod tests;
