//! [`PreviewEntry`]: everything the runner, the test harness and the workshop know about one preview.

use std::ops::Range;
use std::rc::Rc;

use reactive_core::RwSignal;

use crate::{
    Children, Color, Container, Direction, Insets, LayoutError, LayoutItem, LayoutStyle,
    LinkFollowing, LocaleTag, NestedCanvas, Size, SurfaceFade, SurfaceTransition, UnknownMode,
};

use super::a11y::Rule;
use super::args::ArgError;
use super::host::Args;
use super::snapshot::SnapshotAt;
use super::{ActionLog, ArgSpec, BuiltinTag, Globals, Matrix, PlayFn, PreviewArg, PropsSchema};

/// What a preview's build fn is handed: the canvas it is built for, which it reads its args from, logs its callbacks' calls to and takes its environment from.
///
/// A host makes one for an entry with [`PreviewContext::for_entry`], or from the canvas's [`Args`] with `PreviewContext::from`, and hands it the action log and the globals it shares with its panels through [`with_actions`](Self::with_actions) and [`with_globals`](Self::with_globals). `PreviewContext::default` holds everything in memory only.
#[derive(Clone, Debug, Default)]
pub struct PreviewContext {
    args: Args,
    actions: ActionLog,
    globals: Globals,
}

impl PreviewContext {
    /// The canvas `entry` mounts in: its args persisted under its id, a fresh action log, and globals seeded from its [`canvas_env`](PreviewEntry::canvas_env), or why it cannot be: the env names a mode the application has not registered.
    pub fn for_entry(entry: &PreviewEntry) -> Result<Self, UnknownMode> {
        Self::for_entry_with(entry, Args::for_entry(entry))
    }

    /// The canvas `entry` mounts in with `args`: a fresh action log, and globals seeded from its [`canvas_env`](PreviewEntry::canvas_env), or why it cannot be, as [`Self::for_entry`] says.
    pub fn for_entry_with(entry: &PreviewEntry, args: Args) -> Result<Self, UnknownMode> {
        Ok(Self::from(args).with_globals(Globals::seeded(&entry.canvas_env())?))
    }

    /// What `entry` mounts in as another canvas: the values of these args and globals on signals of their own, and an action log of its own, so what runs on the one cannot be seen from the other.
    pub(super) fn detached(&self, entry: &PreviewEntry) -> Result<Self, ArgError> {
        Ok(Self {
            args: self.args.detached_for(entry)?,
            actions: ActionLog::new(),
            globals: self.globals.detached(),
        })
    }

    /// This canvas with `actions` as its action log.
    pub fn with_actions(self, actions: ActionLog) -> Self {
        Self { actions, ..self }
    }

    /// This canvas with `globals` as its environment.
    pub fn with_globals(self, globals: Globals) -> Self {
        Self { globals, ..self }
    }

    /// The log the preview's callbacks record their calls in.
    pub fn actions(&self) -> ActionLog {
        self.actions
    }

    /// The environment the canvas is given.
    pub fn globals(&self) -> Globals {
        self.globals
    }

    /// Builds `build`'s content on a new canvas of `size` in the environment the [globals](Self::globals) hold, so what the content reads of it while building is the canvas's and not the host's, and keeps the canvas's mode, direction, locale, high contrast, safe area and, while one is set, size in step with them for as long as the current owner lives.
    ///
    /// Nothing followed on the canvas leaves it: every link is recorded in the [action log](Self::actions) instead, whether it points at a route, a locale or an address outside the app, in place or beside, and an anchor is revealed only where a box on the canvas answers to it: the host's history and locale and the system's opener are never reached from the canvas.
    ///
    /// The background is left to the host: it is drawn around the canvas rather than set on it.
    ///
    /// The canvas is a [`NestedCanvas`], as every preview canvas is drawn inside a tree around it: Tab past its last focusable leaves nothing focused rather than wrapping, the same in the workshop as in a play run headless.
    pub fn canvas(
        &self,
        size: Size,
        build: impl FnOnce() -> Result<Box<dyn LayoutItem>, LayoutError>,
    ) -> Result<Rc<NestedCanvas>, LayoutError> {
        let links = LinkFollowing::Caught(self.actions.link_catcher());
        self.globals.canvas(size, links, build)
    }

    /// The value `name`'s control holds, or `default`, in `default`'s own type, so a setter coerces it exactly as it would the literal.
    ///
    /// Reading an arg this way registers it as one whose change builds the preview again: a value handed to a prop once, at build, cannot follow a control any other way. Use [`Self::signal`] for a value the tree reads as it runs.
    pub fn arg<T: PreviewArg>(&self, name: &'static str, default: T) -> T {
        self.args.arg(name, default)
    }

    /// A signal shared with `name`'s control: a control's change reaches the tree as it runs, without building it again, and the tree's writes reach the control.
    ///
    /// The same signal comes back for as long as the canvas lives, so its value survives the preview being built again for another arg.
    pub fn signal<T: PreviewArg>(&self, name: &'static str, default: T) -> RwSignal<T> {
        self.args.signal(name, default)
    }

    /// The args behind this canvas, which a host's controls list and set.
    pub fn args(&self) -> &Args {
        &self.args
    }
}

impl From<Args> for PreviewContext {
    fn from(args: Args) -> Self {
        Self {
            args,
            actions: ActionLog::new(),
            globals: Globals::new(),
        }
    }
}

/// Builds a preview's tree against the canvas it is mounted in.
pub type BuildFn = fn(&PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError>;

/// Wraps a preview's root, handed over as the children of whatever the decorator builds: a component call with its props fixed, `|children| card(CardProps::props().children(children).build())`.
///
/// The root is built where the decorator places its children, so it sees every theme and context the decorator provides.
pub type Decorator = fn(Children) -> Result<Box<dyn LayoutItem>, LayoutError>;

/// How the canvas places a preview.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Layout {
    /// Top-start, with the canvas's padding around it.
    #[default]
    Padded,
    /// Centered in the canvas, at its own size.
    Centered,
    /// Filling the canvas edge to edge, with no frame.
    Fullscreen,
}

/// What a preview's canvas is given by a compositor when the preview is a *surface* rather than a tree — `[preview "…" surface:360x240]`.
///
/// A tree preview answers "does this component look right"; a surface preview answers "does this *window* look right": a definite size the content lays out against, and the enter transition it plays with a [`SurfaceFade`](crate::SurfaceFade).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PreviewSurface {
    /// The size the compositor would give the surface, in logical px.
    pub width: f32,
    /// The height the compositor would give the surface, in logical px.
    pub height: f32,
    /// Play the surface's enter transition, so a transition that never settles shows up as a window still half-transparent when the frames run out.
    pub animate: bool,
}

impl PreviewSurface {
    /// A surface of `width` by `height` logical px whose enter transition is not played.
    pub const fn new(width: f32, height: f32) -> Self {
        Self {
            width,
            height,
            animate: false,
        }
    }

    /// This surface with its enter transition played.
    pub const fn animate(self) -> Self {
        Self {
            animate: true,
            ..self
        }
    }

    /// The canvas a page placing the surface as `layout` asks needs to show it whole: the surface, with the page's padding around it where the layout pads.
    fn canvas(self, layout: Layout) -> Size {
        let padding = match layout {
            Layout::Padded => 2.0 * super::host::PAGE_PADDING,
            Layout::Centered | Layout::Fullscreen => 0.0,
        };
        Size::new(self.width + padding, self.height + padding)
    }

    /// `content` given the two things a compositor would give a surface: a definite size, which it fills as a window's content fills the window (see [`App::root`](crate::App::root)), and the enter transition it plays.
    fn mount(self, content: Box<dyn LayoutItem>) -> Result<Box<dyn LayoutItem>, LayoutError> {
        let content: Box<dyn LayoutItem> = if self.animate {
            Box::new(SurfaceFade::new(content, SurfaceTransition::enter()))
        } else {
            content
        };
        // A grid's one cell stretches an auto-sized item over both axes and is what a percent size is a fraction of, as the window is for a layout root.
        Ok(Box::new(Container::new(
            LayoutStyle::new()
                .display_grid()
                .width(self.width)
                .height(self.height),
            vec![content],
        )?))
    }
}

/// The environment a preview asks its canvas for. `None` leaves the canvas's own setting in place.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PreviewEnv {
    /// The canvas size, in logical px.
    pub viewport: Option<Size>,
    /// The canvas background color.
    pub background: Option<Color>,
    /// The name of a mode the application registers, looked up when a canvas is seeded from the environment.
    pub mode: Option<&'static str>,
    /// The locale the canvas is shown in.
    pub locale: Option<&'static LocaleTag>,
    /// The writing direction, whatever the locale's own.
    pub direction: Option<Direction>,
    /// `Some(true)` to show the preview with more contrast, `Some(false)` with the regular palette.
    pub high_contrast: Option<bool>,
    /// How far in from each edge the system keeps the canvas for itself, as a device's notch and home indicator do.
    pub safe_area: Option<Insets>,
}

impl PreviewEnv {
    /// An environment that asks for nothing.
    pub const NONE: Self = Self {
        viewport: None,
        background: None,
        mode: None,
        locale: None,
        direction: None,
        high_contrast: None,
        safe_area: None,
    };

    /// This environment asking for a canvas of `width` by `height` logical px.
    pub const fn viewport(self, width: f32, height: f32) -> Self {
        Self {
            viewport: Some(Size::new(width, height)),
            ..self
        }
    }

    /// This environment asking for `color` as the canvas background.
    pub const fn background(self, color: Color) -> Self {
        Self {
            background: Some(color),
            ..self
        }
    }

    /// This environment asking for the mode registered under the id `mode`.
    pub const fn mode(self, mode: &'static str) -> Self {
        Self {
            mode: Some(mode),
            ..self
        }
    }

    /// This environment asking for `locale`.
    pub const fn locale(self, locale: &'static LocaleTag) -> Self {
        Self {
            locale: Some(locale),
            ..self
        }
    }

    /// This environment asking for `direction` as the writing direction.
    pub const fn direction(self, direction: Direction) -> Self {
        Self {
            direction: Some(direction),
            ..self
        }
    }

    /// This environment asking for more contrast when `high` is true, the regular palette when it is false.
    pub const fn high_contrast(self, high: bool) -> Self {
        Self {
            high_contrast: Some(high),
            ..self
        }
    }

    /// This environment asking the canvas to keep `insets` in from its edges for the system.
    pub const fn safe_area(self, insets: Insets) -> Self {
        Self {
            safe_area: Some(insets),
            ..self
        }
    }
}

/// A byte range of [`PreviewEntry::source`] and the 1-based line of the source file it starts on.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceSpan {
    /// Byte offset into the source where the range starts.
    pub start: u32,
    /// Byte offset into the source where the range ends.
    pub end: u32,
    /// 1-based line of the source file the range starts on.
    pub line: u32,
}

impl SourceSpan {
    /// The range of `start` to `end` that begins on `line`.
    pub const fn new(start: u32, end: u32, line: u32) -> Self {
        Self { start, end, line }
    }
}

/// One preview: where it is written, how its canvas is set up, and the fn that builds it.
///
/// Built with [`PreviewEntry::new`] and the `const` setters, so a generated table stays a `const` and a field added later is not a breaking change. A Rust preview starts from [`preview!`](super::preview) instead, which fills in the id, the package, the location, the source and the props, and goes on with the same setters.
///
/// Two are equal when they share an id, which names one preview.
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct PreviewEntry {
    /// `<crate>--<component>--<slug(name)>`: stable across builds, and what deep links and snapshot files are named by.
    pub id: &'static str,
    /// The package the preview is written in, as `Cargo.toml` names it: what a workshop showing the previews of more than one package lists it under, and what its docs address starts with. `None` when unknown.
    pub package: Option<&'static str>,
    /// The `Group/Title` path the preview is listed under. Defaults to [`Self::component`].
    pub title: &'static str,
    /// Prose about the component, shown at the top of its docs page: the body of a `.rsx` file's `[previews]` section, which every preview of the file carries. Empty when there is none.
    pub docs: &'static str,
    /// The component under preview, by name.
    pub component: &'static str,
    /// The variant's name.
    pub name: &'static str,
    /// The absolute path of the file the preview is written in, as an editor opens it: its package's `CARGO_MANIFEST_DIR` joined to the path within the package, for a `.rsx` preview and a Rust one alike. Empty when unknown.
    pub file: &'static str,
    /// 1-based line of the preview in [`Self::file`], or 0 when unknown.
    pub line: u32,
    /// The preview's own source text, shown beside the canvas. Empty when not captured.
    pub source: &'static str,
    /// The parts of `source` that belong to each preview written in it.
    pub source_spans: &'static [SourceSpan],
    /// The bytes of `source` where its markup names a handle bare, with no `$` to tell it by. Empty for a Rust preview.
    pub source_handles: &'static [Range<usize>],
    /// Free-form labels the workshop filters by.
    pub tags: &'static [&'static str],
    /// How the canvas places the preview.
    pub layout: Layout,
    /// The environment the preview declares. A host reads it through [`Self::canvas_env`], which sizes the canvas for the surface too.
    pub env: PreviewEnv,
    /// Mount the preview the way a runner mounts a surface rather than as a tree, on a canvas that shows the surface whole unless [`Self::env`] names a viewport.
    pub surface: Option<PreviewSurface>,
    /// The matrix the preview is rendered across, once per cell, when it has one.
    pub matrix: Option<Matrix>,
    /// The args the preview declares, each of which gets a control.
    pub args: &'static [ArgSpec],
    /// Builds the bare tree. A host mounts [`Self::build_root`] instead, which applies [`Self::decorator`] and [`Self::surface`].
    pub build: BuildFn,
    /// Wraps the root in the tree it builds, when set.
    pub decorator: Option<Decorator>,
    /// Scripts an interaction against the mounted preview, when set.
    pub play: Option<PlayFn>,
    /// Which moments of the play its snapshots keep: the canvas as the play leaves it, unless set otherwise.
    pub snapshot: SnapshotAt,
    /// The accessibility rules the preview knowingly breaks, which its checks leave out.
    pub a11y_ignore: &'static [Rule],
    /// The props of the component under preview, for its docs and controls.
    pub props: Option<fn() -> &'static PropsSchema>,
    /// The built-in tag under preview, for its docs. `None` for a component, whose docs are its [`Self::props`].
    pub builtin: Option<&'static BuiltinTag>,
}

impl PartialEq for PreviewEntry {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for PreviewEntry {}

impl PreviewEntry {
    /// A preview with the given id, component, variant name and builder, and every other setting at its default.
    pub const fn new(
        id: &'static str,
        component: &'static str,
        name: &'static str,
        build: BuildFn,
    ) -> Self {
        Self {
            id,
            package: None,
            title: component,
            docs: "",
            component,
            name,
            file: "",
            line: 0,
            source: "",
            source_spans: &[],
            source_handles: &[],
            tags: &[],
            layout: Layout::Padded,
            env: PreviewEnv::NONE,
            surface: None,
            matrix: None,
            args: &[],
            build,
            decorator: None,
            play: None,
            snapshot: SnapshotAt::End,
            a11y_ignore: &[],
            props: None,
            builtin: None,
        }
    }

    /// This entry with `package` as the package it is written in.
    pub const fn package(self, package: &'static str) -> Self {
        Self {
            package: Some(package),
            ..self
        }
    }

    /// The `Group/Title` path to list the preview under.
    pub const fn title(self, title: &'static str) -> Self {
        Self { title, ..self }
    }

    /// Prose about the component for the top of its docs page, which its other previews may carry too.
    pub const fn docs(self, docs: &'static str) -> Self {
        Self { docs, ..self }
    }

    /// This entry with the absolute path `file` and 1-based `line` it is written at.
    pub const fn location(self, file: &'static str, line: u32) -> Self {
        Self { file, line, ..self }
    }

    /// This entry with its source text and the spans of it each preview owns.
    pub const fn source(self, source: &'static str, spans: &'static [SourceSpan]) -> Self {
        Self {
            source,
            source_spans: spans,
            ..self
        }
    }

    /// This entry with `handles` as the places its source names a handle bare.
    pub const fn source_handles(self, handles: &'static [Range<usize>]) -> Self {
        Self {
            source_handles: handles,
            ..self
        }
    }

    /// Free-form labels the workshop filters by.
    pub const fn tags(self, tags: &'static [&'static str]) -> Self {
        Self { tags, ..self }
    }

    /// This entry with `layout` as the way its canvas places it.
    pub const fn layout(self, layout: Layout) -> Self {
        Self { layout, ..self }
    }

    /// This entry asking `env` of its canvas, replacing what it asked before.
    pub const fn env(self, env: PreviewEnv) -> Self {
        Self { env, ..self }
    }

    /// The canvas size, in logical px.
    pub const fn viewport(self, width: f32, height: f32) -> Self {
        let env = self.env.viewport(width, height);
        Self { env, ..self }
    }

    /// The canvas background. Named `bg` after the `.rsx` preview header's key.
    pub const fn bg(self, color: Color) -> Self {
        let env = self.env.background(color);
        Self { env, ..self }
    }

    /// The name of a mode the application registers.
    pub const fn mode(self, mode: &'static str) -> Self {
        let env = self.env.mode(mode);
        Self { env, ..self }
    }

    /// The locale the preview is shown in.
    pub const fn locale(self, locale: &'static LocaleTag) -> Self {
        let env = self.env.locale(locale);
        Self { env, ..self }
    }

    /// The writing direction, whatever the locale's own. Named `dir` after the `.rsx` preview header's key.
    pub const fn dir(self, direction: Direction) -> Self {
        let env = self.env.direction(direction);
        Self { env, ..self }
    }

    /// `true` to show the preview with more contrast, `false` with the regular palette, whatever the application and the system say.
    pub const fn high_contrast(self, high: bool) -> Self {
        let env = self.env.high_contrast(high);
        Self { env, ..self }
    }

    /// How far in from each edge the system keeps the canvas for itself, as a device's notch and home indicator do: `.safe_area(Insets::new(47.0, 0.0, 34.0, 0.0))` for a preview showing what clears them. A device the workshop's toolbar shows the canvas as brings its own instead.
    pub const fn safe_area(self, insets: Insets) -> Self {
        let env = self.env.safe_area(insets);
        Self { env, ..self }
    }

    /// This entry mounted as `surface` rather than as a tree.
    pub const fn surface(self, surface: PreviewSurface) -> Self {
        Self {
            surface: Some(surface),
            ..self
        }
    }

    /// Renders the preview once per cell of `matrix`: `.matrix(Matrix::Named("themes"))`, or inline, `.matrix(Matrix::Axes(&[Axis::Dir(&[Direction::Ltr, Direction::Rtl])]))`.
    pub const fn matrix(self, matrix: Matrix) -> Self {
        Self {
            matrix: Some(matrix),
            ..self
        }
    }

    /// This entry declaring `args`, each of which gets a control.
    pub const fn args(self, args: &'static [ArgSpec]) -> Self {
        Self { args, ..self }
    }

    /// Scripts an interaction against the mounted preview: `.play(|canvas| …)`.
    pub const fn play(self, play: PlayFn) -> Self {
        Self {
            play: Some(play),
            ..self
        }
    }

    /// Which moments of the play the snapshots keep: `.snapshot(SnapshotAt::Both)` for a preview whose canvas as it opens is worth keeping beside the one its play leaves. A preview with no play is snapshotted as it opens whatever this says.
    pub const fn snapshot(self, snapshot: SnapshotAt) -> Self {
        Self { snapshot, ..self }
    }

    /// Leaves `rules` out of the preview's accessibility checks, replacing any it left out before: `.a11y_ignore(&[Rule::TargetSize])` for a preview that shows a dense layout on purpose.
    pub const fn a11y_ignore(self, rules: &'static [Rule]) -> Self {
        Self {
            a11y_ignore: rules,
            ..self
        }
    }

    /// This entry with `props` giving the schema of the component under preview.
    pub const fn props(self, props: fn() -> &'static PropsSchema) -> Self {
        Self {
            props: Some(props),
            ..self
        }
    }

    /// This entry with `tag` describing the built-in tag under preview.
    pub const fn builtin(self, tag: &'static BuiltinTag) -> Self {
        Self {
            builtin: Some(tag),
            ..self
        }
    }

    /// Wraps the root in `decorator`, replacing any decorator set before.
    pub const fn decorator(self, decorator: Decorator) -> Self {
        Self {
            decorator: Some(decorator),
            ..self
        }
    }

    /// The environment the preview asks its canvas for: [`Self::env`], sized to show its [`surface`](Self::surface) whole where the env names no viewport. What every host, the workshop, `cargo telar test` and the snapshots alike, gives the canvas it mounts the preview on.
    pub fn canvas_env(&self) -> PreviewEnv {
        let surface = self.surface.map(|surface| surface.canvas(self.layout));
        PreviewEnv {
            viewport: self.env.viewport.or(surface),
            ..self.env
        }
    }

    /// Builds the preview against `ctx`, inside its decorator when it has one, and mounted as a surface when it is one: what every host mounts.
    pub fn build_root(&self, ctx: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
        let root = match self.decorator {
            None => (self.build)(ctx)?,
            Some(decorator) => {
                let build = self.build;
                let ctx = ctx.clone();
                decorator(Children::one(move || build(&ctx)))?
            }
        };
        match self.surface {
            None => Ok(root),
            Some(surface) => surface.mount(root),
        }
    }
}

impl std::fmt::Debug for PreviewEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PreviewEntry")
            .field("id", &self.id)
            .field("title", &self.title)
            .field("file", &self.file)
            .field("line", &self.line)
            .finish_non_exhaustive()
    }
}
