//! What `cargo telar` and the application it builds and starts say to each other: the environment variables it sets and how each value is spelled in them, the lines it sends over the hot-reload channel, where a running workshop can be reached, the names a packaged page is marked with, and what a prerender is asked and answers.
//!
//! Every application links this, so it holds what both sides must spell alike and nothing that only one of them does: reading a project is `telar-project`, which an application never compiles for itself.

#![warn(missing_docs)]
#![warn(rustdoc::broken_intra_doc_links)]

mod page;
mod prerender;

use std::fmt;
use std::path::{Path, PathBuf};

use platform_core::{FullscreenMode, UnknownWindowOption, WindowPosition};
use serde::{Deserialize, Serialize};

pub use page::{
    ASSETS_META_NAME, FONT_FAMILY_ATTRIBUTE, FONT_STYLE_ATTRIBUTE, FONT_WEIGHT_ATTRIBUTE,
    HOST_ELEMENT_ID, PageRenderer, RENDERER_SETTING,
};
pub use prerender::{
    AnchorLink, DEFAULT_SURFACE, DEFAULT_WAIT, PRERENDER_ENV, PageDocument, PageLink, PageLocation,
    PageRequest, PageViews, Preferences, PrerenderRequest, PrerenderState, PrerenderedPage, Reader,
    STATE_ELEMENT_ID, STATE_VERSION, Surface, is_contained_segment,
};

/// The line every error that leaves a package without its modules ends with: `app!` and `rsx_modules!` wired nothing, so each name the package reaches through them is unresolved too. It tells whoever reads rustc's own output which error to fix, and `cargo telar` which of a package's errors to show.
pub const NOTHING_WIRED: &str = "None of this package's `.rsx` is compiled until this is fixed, so any other error in it may only follow from this one.";

/// A value no spelling of its kind matches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownValue {
    /// The text that was refused.
    pub value: String,
    /// The values that are accepted, as a sentence names them.
    pub expected: String,
}

impl fmt::Display for UnknownValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "unknown value `{}`, expected {}",
            self.value, self.expected
        )
    }
}

impl std::error::Error for UnknownValue {}

impl From<UnknownWindowOption> for UnknownValue {
    fn from(option: UnknownWindowOption) -> Self {
        Self {
            value: option.value,
            expected: option.expected,
        }
    }
}

/// The one of `all` that `as_str` spells as `word`.
pub(crate) fn parse_word<T: Copy>(
    all: &[T],
    as_str: fn(T) -> &'static str,
    word: &str,
) -> Result<T, UnknownValue> {
    all.iter()
        .copied()
        .find(|value| as_str(*value) == word)
        .ok_or_else(|| unknown_word(all, as_str, word))
}

fn unknown_word<T: Copy>(all: &[T], as_str: fn(T) -> &'static str, word: &str) -> UnknownValue {
    UnknownValue {
        value: word.to_string(),
        expected: one_of(&all.iter().map(|value| as_str(*value)).collect::<Vec<_>>()),
    }
}

fn one_of(words: &[&str]) -> String {
    let quoted: Vec<String> = words.iter().map(|word| format!("`{word}`")).collect();
    match quoted.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
        _ => quoted.concat(),
    }
}

/// Which renderer the built application selects at startup: what `telar.toml`'s `backend` says, what [`RENDERER_BACKEND_VAR`] carries into the build, and what the preference store keeps a person's switch as.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(try_from = "String")]
pub enum RendererChoice {
    /// Hardware, falling back to software where there is no adapter.
    #[default]
    Auto,
    /// Always the hardware adapter.
    Hardware,
    /// Always the software renderer.
    Software,
}

impl RendererChoice {
    /// Every backend, in a fixed order.
    pub const ALL: [Self; 3] = [Self::Auto, Self::Hardware, Self::Software];

    /// The word `telar.toml` and the environment spell the backend as.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Hardware => "hardware",
            Self::Software => "software",
        }
    }

    /// The backend spelled `word`, found while compiling where a build reads it from [`RENDERER_BACKEND_VAR`].
    pub const fn named(word: &str) -> Option<Self> {
        let mut index = 0;
        while index < Self::ALL.len() {
            if same_bytes(Self::ALL[index].as_str().as_bytes(), word.as_bytes()) {
                return Some(Self::ALL[index]);
            }
            index += 1;
        }
        None
    }

    /// The backend spelled `word`.
    pub fn parse(word: &str) -> Result<Self, UnknownValue> {
        Self::named(word).ok_or_else(|| unknown_word(&Self::ALL, Self::as_str, word))
    }
}

const fn same_bytes(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut index = 0;
    while index < a.len() {
        if a[index] != b[index] {
            return false;
        }
        index += 1;
    }
    true
}

impl TryFrom<String> for RendererChoice {
    type Error = UnknownValue;

    fn try_from(word: String) -> Result<Self, Self::Error> {
        Self::parse(&word)
    }
}

/// The name of [`RENDERER_BACKEND_VAR`] as a literal, which is all `option_env!` takes.
#[macro_export]
macro_rules! renderer_backend_var {
    () => {
        "TELAR_BACKEND"
    };
}

/// The env var every build `cargo telar` runs carries the configured [`RendererChoice`] in, which the runtime reads at compile time.
pub const RENDERER_BACKEND_VAR: &str = renderer_backend_var!();

/// The env var naming the dylib a `cargo telar dev` host loads the app from.
pub const HOT_LIB_VAR: &str = "TELAR_HOT_LIB";

/// The env var naming the loopback port of the hot-reload channel.
pub const HOT_PORT_VAR: &str = "TELAR_HOT_PORT";

/// The env var whose presence makes a preview build show its previews instead of starting the app.
pub const PREVIEW_VAR: &str = "TELAR_PREVIEW";

/// The env var naming the directory `cargo telar preview --png` has the app render every preview into.
pub const PREVIEW_PNG_VAR: &str = "TELAR_PREVIEW_PNG";

/// The env var turning the devtools overlay off when it is [`encode_flag`]`(false)`.
pub const DEVTOOLS_VAR: &str = "TELAR_DEVTOOLS";

/// The env var naming the [`Frontend`] a build carrying several runs.
pub const TARGET_VAR: &str = "TELAR_TARGET";

/// A frontend a binary that carries both a window and a terminal can be asked to run on through [`TARGET_VAR`], spelled as `cargo telar --target` names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Frontend {
    /// A native window.
    Desktop,
    /// The terminal the binary was launched from.
    Tui,
}

impl Frontend {
    /// Every frontend, in a fixed order.
    pub const ALL: [Self; 2] = [Self::Desktop, Self::Tui];

    /// The word `--target` and [`TARGET_VAR`] spell the frontend as.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Desktop => "desktop",
            Self::Tui => "tui",
        }
    }

    /// The frontend spelled `word`.
    pub fn parse(word: &str) -> Result<Self, UnknownValue> {
        parse_word(&Self::ALL, Self::as_str, word)
    }
}

/// The env var carrying the dev window's title.
pub const DEV_WINDOW_TITLE_VAR: &str = "TELAR_DEV_WINDOW_TITLE";
/// The env var carrying the dev window's width, in pixels.
pub const DEV_WINDOW_WIDTH_VAR: &str = "TELAR_DEV_WINDOW_WIDTH";
/// The env var carrying the dev window's height, in pixels.
pub const DEV_WINDOW_HEIGHT_VAR: &str = "TELAR_DEV_WINDOW_HEIGHT";
/// The env var carrying whether the dev window has its native frame, as [`encode_flag`] writes it.
pub const DEV_WINDOW_DECORATIONS_VAR: &str = "TELAR_DEV_WINDOW_DECORATIONS";
/// The env var carrying whether the dev window is resizable, as [`encode_flag`] writes it.
pub const DEV_WINDOW_RESIZABLE_VAR: &str = "TELAR_DEV_WINDOW_RESIZABLE";
/// The env var carrying whether the dev window is transparent, as [`encode_flag`] writes it.
pub const DEV_WINDOW_TRANSPARENT_VAR: &str = "TELAR_DEV_WINDOW_TRANSPARENT";
/// The env var carrying the dev window's fullscreen mode.
pub const DEV_WINDOW_FULLSCREEN_VAR: &str = "TELAR_DEV_WINDOW_FULLSCREEN";
/// The env var carrying the dev window's position.
pub const DEV_WINDOW_POSITION_VAR: &str = "TELAR_DEV_WINDOW_POSITION";

const FLAG_ON: &str = "1";
const FLAG_OFF: &str = "0";

/// The text an env var carries a flag as.
pub fn encode_flag(on: bool) -> &'static str {
    if on { FLAG_ON } else { FLAG_OFF }
}

/// The flag `text` carries, as [`encode_flag`] writes it.
pub fn decode_flag(text: &str) -> Result<bool, UnknownValue> {
    match text {
        FLAG_ON => Ok(true),
        FLAG_OFF => Ok(false),
        _ => Err(UnknownValue {
            value: text.to_string(),
            expected: one_of(&[FLAG_ON, FLAG_OFF]),
        }),
    }
}

fn decode_pixels(text: &str) -> Result<u32, UnknownValue> {
    text.parse().map_err(|_| UnknownValue {
        value: text.to_string(),
        expected: "a whole number of pixels".to_string(),
    })
}

/// An env var `cargo telar` sets whose value the app could not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvError {
    /// The env var that carried the value.
    pub var: &'static str,
    /// Why its value was refused.
    pub error: UnknownValue,
}

impl fmt::Display for EnvError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.var, self.error)
    }
}

impl std::error::Error for EnvError {}

/// The window a dev session opens, overriding what the application configured.
#[derive(Deserialize, Debug, Clone, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct WindowSection {
    /// The window title.
    pub title: Option<String>,
    /// The inner width in logical pixels.
    pub width: Option<u32>,
    /// The inner height in logical pixels.
    pub height: Option<u32>,
    /// Whether the window has its native frame.
    pub decorations: Option<bool>,
    /// Whether the user may resize the window.
    pub resizable: Option<bool>,
    /// Whether the window background may be transparent.
    pub transparent: Option<bool>,
    /// Whether, and how, the window opens fullscreen.
    pub fullscreen: Option<FullscreenMode>,
    /// Where the window opens on screen.
    pub position: Option<WindowPosition>,
}

/// The env vars `[telar.dev.window]` reaches a dev session's app through, one for each key it sets.
pub fn dev_window_env(window: &WindowSection) -> Vec<(&'static str, String)> {
    let WindowSection {
        title,
        width,
        height,
        decorations,
        resizable,
        transparent,
        fullscreen,
        position,
    } = window;
    let flag = |on: &Option<bool>| on.map(|on| encode_flag(on).to_string());
    [
        (DEV_WINDOW_TITLE_VAR, title.clone()),
        (DEV_WINDOW_WIDTH_VAR, width.map(|n| n.to_string())),
        (DEV_WINDOW_HEIGHT_VAR, height.map(|n| n.to_string())),
        (DEV_WINDOW_DECORATIONS_VAR, flag(decorations)),
        (DEV_WINDOW_RESIZABLE_VAR, flag(resizable)),
        (DEV_WINDOW_TRANSPARENT_VAR, flag(transparent)),
        (
            DEV_WINDOW_FULLSCREEN_VAR,
            fullscreen.map(|mode| mode.as_str().to_string()),
        ),
        (
            DEV_WINDOW_POSITION_VAR,
            position.map(WindowPosition::encode),
        ),
    ]
    .into_iter()
    .filter_map(|(var, value)| Some((var, value?)))
    .collect()
}

/// The `[telar.dev.window]` [`dev_window_env`] wrote, read through `var`.
pub fn dev_window_from_env(
    var: impl Fn(&str) -> Option<String>,
) -> Result<WindowSection, EnvError> {
    Ok(WindowSection {
        title: var(DEV_WINDOW_TITLE_VAR),
        width: decoded(&var, DEV_WINDOW_WIDTH_VAR, decode_pixels)?,
        height: decoded(&var, DEV_WINDOW_HEIGHT_VAR, decode_pixels)?,
        decorations: decoded(&var, DEV_WINDOW_DECORATIONS_VAR, decode_flag)?,
        resizable: decoded(&var, DEV_WINDOW_RESIZABLE_VAR, decode_flag)?,
        transparent: decoded(&var, DEV_WINDOW_TRANSPARENT_VAR, decode_flag)?,
        fullscreen: decoded(&var, DEV_WINDOW_FULLSCREEN_VAR, FullscreenMode::parse)?,
        position: decoded(&var, DEV_WINDOW_POSITION_VAR, WindowPosition::parse)?,
    })
}

fn decoded<T, E: Into<UnknownValue>>(
    var: &impl Fn(&str) -> Option<String>,
    name: &'static str,
    decode: fn(&str) -> Result<T, E>,
) -> Result<Option<T>, EnvError> {
    var(name)
        .map(|text| {
            decode(&text).map_err(|error| EnvError {
                var: name,
                error: error.into(),
            })
        })
        .transpose()
}

/// The env var naming the preview to open first.
pub const PREVIEW_ID_VAR: &str = "TELAR_PREVIEW_ID";

/// The env var `cargo telar preview --component` sets: the component a host opens on, and what a workshop narrows its list to.
pub const PREVIEW_COMPONENT_VAR: &str = "TELAR_PREVIEW_COMPONENT";

/// The env var `cargo telar preview` sets to the workspace it runs from, where a workshop keeps what it remembers between runs.
pub const WORKSPACE_DIR_VAR: &str = "TELAR_WORKSPACE_DIR";

/// The env var `cargo telar dev` hands the app the hot-reload channel's secret in. The app sends it as the channel's first line, and a connection that does not is never adopted, so no other local process can drive the app.
pub const HOT_TOKEN_VAR: &str = "TELAR_HOT_TOKEN";

const HOT_RELOAD_PREFIX: &str = "hot:";

const BUILD_ERROR_PREFIX: &str = "err:";

const GOTO_PREFIX: &str = "goto:";

const FOCUS_LINE: &str = "focus";

const BUILDING_LINE: &str = "building";

pub use platform_core::build_report::{
    BuildError, BuildNote, BuildReport, NoteKind, SourceExcerpt, SourceSpot,
};

/// What `cargo telar dev` sends the running app: a rebuild started, landed or failed, a location to open, or a request to come forward. One event is one channel line, and a workshop channel request is the same line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotEvent {
    /// A change was saved and the app is being rebuilt; what that comes to follows.
    Building,
    /// The app was rebuilt and its library at this path is ready to load.
    Reload(PathBuf),
    /// A rebuild did not compile, and what the compiler said.
    BuildFailed(BuildReport),
    /// A location reference, as `LocationFormat::parse` reads one, to open as a link into the running app would: `cargo telar preview <ID>` moving the workshop already open.
    Goto(String),
    /// `cargo telar preview` finding the workshop already open: its window comes forward, showing what it was.
    Focus,
}

/// A path the channel cannot carry, because it is not text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NonUtf8Path(pub PathBuf);

impl fmt::Display for NonUtf8Path {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} is not valid UTF-8", self.0.display())
    }
}

impl std::error::Error for NonUtf8Path {}

impl HotEvent {
    /// The event as one channel line, its free text escaped by [`escape_lines`] so no value can start a line of its own. A reload of a path that is not UTF-8 has no line.
    pub fn line(&self) -> Result<String, NonUtf8Path> {
        Ok(match self {
            Self::Reload(path) => {
                let text = path.to_str().ok_or_else(|| NonUtf8Path(path.clone()))?;
                format!("{HOT_RELOAD_PREFIX}{}", escape_lines(text))
            }
            Self::BuildFailed(report) => format!(
                "{BUILD_ERROR_PREFIX}{}",
                escape_lines(&serde_json::to_string(report).expect("a build report is plain data"))
            ),
            Self::Goto(reference) => format!("{GOTO_PREFIX}{}", escape_lines(reference)),
            Self::Focus => FOCUS_LINE.to_owned(),
            Self::Building => BUILDING_LINE.to_owned(),
        })
    }

    /// The event one line carries, or `None` for a line this version does not know.
    pub fn parse(line: &str) -> Option<Self> {
        if let Some(path) = line.strip_prefix(HOT_RELOAD_PREFIX) {
            Some(Self::Reload(PathBuf::from(unescape_lines(path))))
        } else if let Some(report) = line.strip_prefix(BUILD_ERROR_PREFIX) {
            serde_json::from_str(&unescape_lines(report))
                .ok()
                .map(Self::BuildFailed)
        } else if let Some(reference) = line.strip_prefix(GOTO_PREFIX) {
            Some(Self::Goto(unescape_lines(reference)))
        } else {
            match line {
                FOCUS_LINE => Some(Self::Focus),
                BUILDING_LINE => Some(Self::Building),
                _ => None,
            }
        }
    }
}

const OPEN_PREFIX: &str = "open:";

/// What the running app asks of `cargo telar` on its own account, beside answering its reloads: one line each, like the events.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotRequest {
    /// Open this place in the editor the person works in.
    Open(SourceSpot),
}

impl HotRequest {
    /// The line that carries the request, without its line break.
    pub fn line(&self) -> String {
        match self {
            Self::Open(spot) => format!(
                "{OPEN_PREFIX}{}",
                escape_lines(&serde_json::to_string(spot).expect("a place is plain data"))
            ),
        }
    }

    /// The request one line carries, or `None` for a line that is none.
    pub fn parse(line: &str) -> Option<Self> {
        let spot = line.strip_prefix(OPEN_PREFIX)?;
        serde_json::from_str(&unescape_lines(spot))
            .ok()
            .map(Self::Open)
    }
}

/// The line the app sends right after its token when it answers each [`HotEvent::Reload`] line with one [`HotReply`]; a `cargo telar` that does not know this version treats the app as one that does not answer.
pub const HOT_REPLIES_LINE: &str = "replies:3";

/// Starts the line that answers a reload the host loaded.
pub const HOT_LOADED_PREFIX: &str = "loaded:";

/// Starts the line that answers a reload whose build panicked.
pub const HOT_PANICKED_PREFIX: &str = "panicked:";

/// Starts the line that answers a reload the host refused.
pub const HOT_REFUSED_PREFIX: &str = "refused:";

/// Starts the line that answers a reload whose answers the host could not read.
pub const HOT_UNREADABLE_PREFIX: &str = "unreadable:";

/// A host's answer to one [`HotEvent::Reload`] line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotReply {
    /// The path exactly as the reload line named it, so `cargo telar` can tell which reload this answers.
    pub library: String,
    /// What the host did with the build.
    pub outcome: HotOutcome,
}

/// What a host did with a reloaded build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotOutcome {
    /// The build is running.
    Loaded,
    /// The panic's report: nothing of the app runs until a later build loads.
    Panicked(String),
    /// Why, while the app keeps running the build before.
    Refused(String),
    /// What the host could not read of the build's answers: built from sources the host was not, nothing of it runs until the session restarts.
    Unreadable(String),
}

impl HotReply {
    /// The prefix, then the library and any report as [`escape_lines`] fields split by a tab, which escaping leaves in neither.
    pub fn line(&self) -> String {
        let library = escape_lines(&self.library);
        match &self.outcome {
            HotOutcome::Loaded => format!("{HOT_LOADED_PREFIX}{library}"),
            HotOutcome::Panicked(report) => {
                format!("{HOT_PANICKED_PREFIX}{library}\t{}", escape_lines(report))
            }
            HotOutcome::Refused(reason) => {
                format!("{HOT_REFUSED_PREFIX}{library}\t{}", escape_lines(reason))
            }
            HotOutcome::Unreadable(report) => {
                format!("{HOT_UNREADABLE_PREFIX}{library}\t{}", escape_lines(report))
            }
        }
    }

    /// The reply one line carries, or `None` for a line that is none.
    pub fn parse(line: &str) -> Option<Self> {
        let (library, outcome) = if let Some(library) = line.strip_prefix(HOT_LOADED_PREFIX) {
            (library, HotOutcome::Loaded)
        } else if let Some(fields) = line.strip_prefix(HOT_PANICKED_PREFIX) {
            let (library, report) = fields.split_once('\t')?;
            (library, HotOutcome::Panicked(unescape_lines(report)))
        } else if let Some(fields) = line.strip_prefix(HOT_UNREADABLE_PREFIX) {
            let (library, report) = fields.split_once('\t')?;
            (library, HotOutcome::Unreadable(unescape_lines(report)))
        } else {
            let (library, reason) = line.strip_prefix(HOT_REFUSED_PREFIX)?.split_once('\t')?;
            (library, HotOutcome::Refused(unescape_lines(reason)))
        };
        (!library.contains('\t')).then(|| HotReply {
            library: unescape_lines(library),
            outcome,
        })
    }
}

/// `message` as one field of a channel line: backslashes doubled, line breaks, carriage returns and tabs written as `\n`, `\r` and `\t`. Escaped rather than replaced: a code frame is full of `|`, so a ` | ` separator would be cut apart at every gutter.
pub fn escape_lines(message: &str) -> String {
    // Backslashes first, or an escape already in the message would decode as a line break.
    message
        .replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\t', "\\t")
        .replace('\r', "\\r")
}

/// Undoes [`escape_lines`]. A trailing lone backslash cannot come from it and is passed through rather than dropped, so a malformed message is still shown.
pub fn unescape_lines(message: &str) -> String {
    let mut out = String::with_capacity(message.len());
    let mut chars = message.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// The env var `cargo telar test` sets on the app it runs, which makes it test its previews instead of starting.
pub const TEST_VAR: &str = "TELAR_TEST";

/// The env var narrowing a test run to the previews, or matrix cells, whose id matches this glob (`*` and `?`).
pub const TEST_PREVIEW_VAR: &str = "TELAR_TEST_PREVIEW";

/// The env var saying what a test run does with accessibility findings: an [`A11yLevel`], by its [word](A11yLevel::as_str).
pub const TEST_A11Y_VAR: &str = "TELAR_TEST_A11Y";

/// What a test run does with the accessibility findings of each preview, as `cargo telar test --a11y` and [`TEST_A11Y_VAR`] say it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum A11yLevel {
    /// Checks nothing.
    Off,
    /// Reports every finding and fails nothing.
    Warn,
    /// Fails a preview on any error-level finding, and reports the warnings.
    #[default]
    Error,
}

impl A11yLevel {
    /// Every level, mildest first.
    pub const ALL: [Self; 3] = [Self::Off, Self::Warn, Self::Error];

    /// The word that names the level on the command line and in the environment.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Warn => "warn",
            Self::Error => "error",
        }
    }

    /// The level `word` names, or `None` when it names none.
    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|level| level.as_str() == word)
    }
}

impl fmt::Display for A11yLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The env var saying what a test run does with snapshots: `compare`, `update` or `off`.
pub const TEST_SNAPSHOTS_VAR: &str = "TELAR_TEST_SNAPSHOTS";

/// The env var naming the directory of the package under test, whose `snapshots/` holds the goldens.
pub const TEST_PACKAGE_DIR_VAR: &str = "TELAR_TEST_PACKAGE_DIR";

/// The env var naming the Cargo target directory, under which a test run writes `telar-snapshots/report.json` and its diffs.
pub const TEST_TARGET_DIR_VAR: &str = "TELAR_TEST_TARGET_DIR";

/// The env var with the per-channel snapshot tolerance `[telar.previews.snapshots]` sets, 0–255.
pub const TEST_TOLERANCE_CHANNEL_VAR: &str = "TELAR_TEST_TOLERANCE_CHANNEL";

/// The env var with how many pixels may differ in a snapshot that still matches, from `[telar.previews.snapshots]`.
pub const TEST_TOLERANCE_PIXELS_VAR: &str = "TELAR_TEST_TOLERANCE_PIXELS";

/// The directory under the Cargo target directory where a test run writes its report and what did not match.
pub const TEST_OUT_DIR: &str = "telar-snapshots";

/// The report a test run writes in [`TEST_OUT_DIR`].
pub const TEST_REPORT_FILE: &str = "report.json";

/// The name of the test `library_previews!` emits in a library's preview build, which `cargo telar test -p <library>` runs by this name alone, wherever the macro sits in the module tree: no other test should contain it.
pub const LIBRARY_TEST_NAME: &str = "__telar_library_previews";

/// Where the session running `package`'s workshop names the loopback port it takes [`HotEvent::Goto`] and [`HotEvent::Focus`] requests on, and itself, as a [`WorkshopChannelFile`].
pub fn workshop_channel_file(workspace_root: &Path, package: &str) -> PathBuf {
    workshop_dir(workspace_root).join(format!("{package}.channel"))
}

/// Starts the line a connection to a workshop channel opens with, naming the session its file named, and the line the session answers with, naming itself. The number is the channel's version: a session that does not know it closes the connection, and a client that does not know the answer takes the file for one a session that is gone left behind.
pub const WORKSHOP_HELLO_PREFIX: &str = "hello:1:";

/// The id a workshop session draws for itself as it opens its channel, so a client can tell that session from whatever else listens on the port its file names now. Lowercase hex, which no separator of the file or the channel's lines can split.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkshopSession(String);

impl WorkshopSession {
    /// The session these drawn bytes name.
    pub fn from_bytes(bytes: [u8; 16]) -> Self {
        Self(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
    }

    /// The session `text` names, or `None` when it is no id.
    pub fn parse(text: &str) -> Option<Self> {
        let is_id = !text.is_empty()
            && text
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
        is_id.then(|| Self(text.to_owned()))
    }

    /// The id as written.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The hello naming this session, without its line break.
    pub fn hello_line(&self) -> String {
        format!("{WORKSHOP_HELLO_PREFIX}{}", self.0)
    }

    /// The session a hello of this version names, or `None` for any other line.
    pub fn from_hello(line: &str) -> Option<Self> {
        Self::parse(line.strip_prefix(WORKSHOP_HELLO_PREFIX)?)
    }
}

/// What a workshop channel file says: the loopback port its session listens on, and the session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkshopChannelFile {
    /// The loopback port the session takes requests on.
    pub port: u16,
    /// The session that wrote the file.
    pub session: WorkshopSession,
}

impl WorkshopChannelFile {
    /// The file's text: one line, the port and the session split by a space.
    pub fn text(&self) -> String {
        format!("{} {}\n", self.port, self.session.as_str())
    }

    /// What the text of a channel file says, or `None` when it names no port and session.
    pub fn parse(text: &str) -> Option<Self> {
        let (port, session) = text.trim().split_once(' ')?;
        Some(Self {
            port: port.parse().ok()?,
            session: WorkshopSession::parse(session)?,
        })
    }
}

/// Where `cargo telar preview --target web` names the address it serves `package`'s workshop at, one line like `http://localhost:8080/`, which a location such as [`preview_location`] is appended to. While the session is still building it holds [`starting_server_line`] instead, so the editor can tell a session that is booting from one that died.
pub fn workshop_server_file(workspace_root: &Path, package: &str) -> PathBuf {
    workshop_dir(workspace_root).join(format!("{package}.server"))
}

/// Starts the line a session writes to its server file as it launches, before it serves anything.
pub const SERVER_STARTING_PREFIX: &str = "starting ";

/// What a server file says about the session that wrote it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerFile {
    /// Still building, as the process `pid`.
    Starting {
        /// The process id of the session.
        pid: u32,
    },
    /// Serving the workshop at this address.
    Serving(String),
}

/// The line, without its line break, that a session of process `pid` writes to its server file as it launches.
pub fn starting_server_line(pid: u32) -> String {
    format!("{SERVER_STARTING_PREFIX}{pid}")
}

/// What the text of a server file says, or `None` when it says neither.
pub fn parse_server_file(text: &str) -> Option<ServerFile> {
    let line = text.trim();
    if let Some(pid) = line.strip_prefix(SERVER_STARTING_PREFIX) {
        return pid
            .trim()
            .parse()
            .ok()
            .map(|pid| ServerFile::Starting { pid });
    }
    (!line.is_empty()).then(|| ServerFile::Serving(line.to_string()))
}

fn workshop_dir(workspace_root: &Path) -> PathBuf {
    workspace_root.join(".telar").join("workshop")
}

/// The location a workshop opens to show the preview `id`.
pub fn preview_location(id: &str) -> String {
    let mut location = String::from("/preview/");
    for byte in id.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~' | b'=' | b'+') {
            location.push(byte as char);
        } else {
            location.push_str(&format!("%{byte:02X}"));
        }
    }
    location
}

/// The env var asking the app to list its previews and exit instead of starting.
pub const PREVIEW_LIST_VAR: &str = "TELAR_PREVIEW_LIST";

/// The env var naming a file a listing writes as a JSON array of [`ListedPreview`], in place of printing one id per line.
pub const PREVIEW_LIST_FILE_VAR: &str = "TELAR_PREVIEW_LIST_FILE";

/// A preview as a listing written to [`PREVIEW_LIST_FILE_VAR`] names it.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct ListedPreview {
    /// The preview's id.
    pub id: String,
    /// The package the preview is written in, `None` when unknown.
    #[serde(default)]
    pub package: Option<String>,
    /// The `Group/Title` path the preview is listed under.
    pub title: String,
}

/// The groups a preview title is listed under, outermost first: it is cut at each `/`, each piece trimmed and the empty ones dropped. The sidebar, the docs address and the export all name a title by this path.
pub fn title_path(title: &str) -> impl Iterator<Item = &str> {
    title
        .split('/')
        .map(str::trim)
        .filter(|segment| !segment.is_empty())
}

/// Where the docs page of the component `package` lists under `title` stands below `docs`: the package, unless it is unknown, then the title's [`title_path`]. Empty when the title is, which has no docs page.
pub fn docs_path<'a>(package: Option<&'a str>, title: &'a str) -> Vec<&'a str> {
    let title: Vec<&str> = title_path(title).collect();
    if title.is_empty() {
        return title;
    }
    package.into_iter().chain(title).collect()
}

/// The key a title's docs are stored under: the segments of [`docs_path`] joined by `/`.
pub fn docs_key(package: Option<&str>, title: &str) -> String {
    docs_path(package, title).join("/")
}

/// Every page a workshop showing `previews` stands on below its root, in the order the previews are listed: each preview's canvas and matrix, and the docs of each component.
pub fn workshop_pages(previews: &[ListedPreview]) -> Vec<PageLocation> {
    let mut pages = Vec::new();
    let mut add = |page: PageLocation| {
        if !pages.contains(&page) {
            pages.push(page);
        }
    };
    for preview in previews {
        for kind in ["preview", "matrix"] {
            add(page_at([kind, preview.id.as_str()]));
        }
        let docs = docs_path(preview.package.as_deref(), &preview.title);
        if !docs.is_empty() {
            add(page_at(std::iter::once("docs").chain(docs)));
        }
    }
    pages
}

fn page_at<'a>(segments: impl IntoIterator<Item = &'a str>) -> PageLocation {
    PageLocation {
        segments: segments.into_iter().map(str::to_string).collect(),
        locale: None,
    }
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
