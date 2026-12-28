//! Reading a project's configuration: `telar.toml` and the manifest fields the bundlers need.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use clap::ValueEnum;
use serde::Deserialize;

pub(crate) use telar_project::TelarSection;
use telar_project::protocol::RendererChoice;
use telar_project::{CargoManifest, TelarManifest};

use super::cargo_args::selected_package;
use super::cli::{Target, WebRenderer};

/// The three words the `--backend` flag takes.
///
/// A CLI vocabulary, not a config one: [`RendererChoice`] is the same three words parsed by serde out of `telar.toml`, and this is what clap parses out of an argument. They convert; they are not one type because `ValueEnum` cannot be derived for a type from another crate.
#[derive(Clone, Copy, ValueEnum)]
pub(crate) enum BackendArg {
    Auto,
    Hardware,
    Software,
}

impl From<BackendArg> for RendererChoice {
    fn from(arg: BackendArg) -> Self {
        match arg {
            BackendArg::Auto => Self::Auto,
            BackendArg::Hardware => Self::Hardware,
            BackendArg::Software => Self::Software,
        }
    }
}

#[derive(Deserialize, Default)]
pub(crate) struct CargoWorkspace {
    pub(crate) package: Option<CargoWorkspacePackage>,
}
// `[workspace.package]` — the values a member inherits with `field.workspace = true`.
#[derive(Deserialize, Default, Clone)]
pub(crate) struct CargoWorkspacePackage {
    #[serde(default)]
    pub(crate) version: Option<String>,
    #[serde(default)]
    pub(crate) authors: Vec<String>,
    #[serde(default)]
    pub(crate) description: Option<String>,
}
#[derive(Deserialize, Default)]
pub(crate) struct ManifestView {
    pub(crate) workspace: Option<CargoWorkspace>,
    pub(crate) package: Option<CargoPackage>,
    pub(crate) lib: Option<CargoLib>,
    // Only the names are read: what a feature turns on is cargo's business, and all this has to know is whether the package named one.
    #[serde(default)]
    pub(crate) features: BTreeMap<String, toml::Value>,
}
#[derive(Deserialize, Default)]
pub(crate) struct CargoLib {
    #[serde(default, rename = "crate-type")]
    pub(crate) crate_type: Vec<String>,
}
#[derive(Deserialize, Default)]
pub(crate) struct CargoPackage {
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) version: Inheritable<String>,
    #[serde(default)]
    pub(crate) authors: Inheritable<Vec<String>>,
    #[serde(default)]
    pub(crate) description: Inheritable<String>,
    pub(crate) metadata: Option<CargoPackageMetadata>,
}

// Inherited is kept apart from absent because only the inherited case has an answer in the workspace manifest; collapsing the two let a member's real version reach a `.deb` as the hardcoded fallback.
#[derive(Default, Debug, PartialEq)]
pub(crate) enum Inheritable<T> {
    #[default]
    Absent,
    FromWorkspace,
    Set(T),
}

impl<'de, T: serde::de::DeserializeOwned> Deserialize<'de> for Inheritable<T> {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = toml::Value::deserialize(deserializer)?;
        if value.get("workspace").and_then(toml::Value::as_bool) == Some(true) {
            return Ok(Self::FromWorkspace);
        }
        T::deserialize(value)
            .map(Self::Set)
            .map_err(serde::de::Error::custom)
    }
}

impl<T: Clone> Inheritable<T> {
    fn resolve(&self, inherited: impl FnOnce() -> Option<T>) -> Option<T> {
        match self {
            Self::Set(value) => Some(value.clone()),
            Self::FromWorkspace => inherited(),
            Self::Absent => None,
        }
    }
}
#[derive(Deserialize, Default)]
pub(crate) struct CargoPackageMetadata {
    pub(crate) android: Option<AndroidMetadata>,
}
/// The part of `[package.metadata.android]`, cargo-apk's configuration, that cargo-telar reads too.
#[derive(Deserialize, Default)]
pub(crate) struct AndroidMetadata {
    pub(crate) package: Option<String>,
    #[serde(default)]
    pub(crate) sdk: AndroidSdk,
    #[serde(default)]
    pub(crate) application: AndroidApplication,
    /// The keystore each profile is signed with, by profile name, when no `CARGO_APK_<PROFILE>_KEYSTORE` names one.
    #[serde(default)]
    pub(crate) signing: BTreeMap<String, AndroidSigning>,
}
#[derive(Deserialize, Default)]
pub(crate) struct AndroidSdk {
    pub(crate) min_sdk_version: Option<u32>,
}
#[derive(Deserialize, Default)]
pub(crate) struct AndroidApplication {
    #[serde(default)]
    pub(crate) has_code: bool,
    #[serde(default)]
    pub(crate) activity: AndroidActivity,
}
#[derive(Deserialize, Default)]
pub(crate) struct AndroidActivity {
    pub(crate) name: Option<String>,
    pub(crate) launch_mode: Option<String>,
}
#[derive(Deserialize)]
pub(crate) struct AndroidSigning {
    /// Relative to the package's directory.
    pub(crate) path: PathBuf,
    pub(crate) keystore_password: String,
}

fn find_package_dir_in_workspace(workspace_root: &Path, package_name: &str) -> Option<PathBuf> {
    telar_project::workspace_member_dirs(workspace_root)
        .into_iter()
        .find(|member| {
            CargoManifest::read(member)
                .is_some_and(|manifest| manifest.package_name() == Some(package_name))
        })
}

/// What a command run without `-p` is about.
pub(crate) enum Here {
    /// The package the current directory is in.
    Package(PathBuf),
    /// The root of a workspace that has no package of its own.
    Workspace(PathBuf),
}

impl Here {
    pub(crate) fn find() -> Self {
        Self::at(find_package_dir(&[]))
    }

    fn at(dir: PathBuf) -> Self {
        let is_virtual = CargoManifest::read(&dir)
            .is_some_and(|manifest| manifest.is_workspace() && manifest.package_name().is_none());
        match is_virtual {
            true => Self::Workspace(dir),
            false => Self::Package(dir),
        }
    }
}

/// The package called `name` in the workspace of the current directory, or that directory's own when it is a lone package.
pub(crate) fn package_named(name: &str) -> Option<PathBuf> {
    let here = find_package_dir(&[]);
    let root = telar_project::find_workspace_root(&here).unwrap_or(here);
    find_package_dir_in_workspace(&root, name)
}

pub(crate) fn find_package_dir(args: &[String]) -> PathBuf {
    if let Some(name) = selected_package(args) {
        let cwd = std::env::current_dir().unwrap_or_default();
        if let Some(root) = telar_project::find_workspace_root(&cwd)
            && let Some(dir) = find_package_dir_in_workspace(&root, name)
        {
            return dir;
        }
    }

    let mut dir = std::env::current_dir().unwrap_or_default();
    loop {
        if dir.join("Cargo.toml").exists() {
            return dir;
        }
        match dir.parent() {
            Some(parent) => dir = parent.to_path_buf(),
            None => return std::env::current_dir().unwrap_or_default(),
        }
    }
}

fn read_manifest_in(dir: &Path) -> Option<ManifestView> {
    CargoManifest::read(dir)?.view().ok()
}

pub(crate) fn read_package_manifest_in(dir: &Path) -> Option<CargoPackage> {
    read_manifest_in(dir)?.package
}

pub(crate) struct ResolvedPackage {
    pub(crate) workspace_root: PathBuf,
    pub(crate) package_dir: PathBuf,
    pub(crate) name: String,
    pub(crate) version: String,
    pub(crate) package: CargoPackage,
    // Read once here rather than per getter, since a member that inherits one field usually inherits several.
    pub(crate) workspace_package: Option<CargoWorkspacePackage>,
    // Hot reload dlopens the package's own cdylib, and without `crate-type = ["cdylib", ..]` cargo never emits one, so the dylib build is dead weight and the runner falls back to process restart.
    pub(crate) produces_cdylib: bool,
    // What the frontend selection reads before deciding it may turn the package's defaults off.
    pub(crate) features: BTreeMap<String, toml::Value>,
    pub(crate) default_run: Option<String>,
}

impl ResolvedPackage {
    // Debian's `Maintainer` and Cargo's `authors` share the `Name <email>` shape, so the manifest is the one source. There is no honest default: a placeholder address ships inside the package.
    pub(crate) fn maintainer(&self) -> Option<Maintainer> {
        self.package
            .authors
            .resolve(|| Some(self.workspace_package.as_ref()?.authors.clone()))
            .and_then(|authors| authors.first().cloned())
            .map(|value| Maintainer {
                value,
                source: MaintainerSource::CargoAuthors,
            })
            .or_else(maintainer_from_env)
    }

    pub(crate) fn description(&self) -> Option<String> {
        self.package
            .description
            .resolve(|| self.workspace_package.as_ref()?.description.clone())
    }

    /// Whether the package's `default` turns `wanted` on, in either spelling and through however many of its own features it takes to get there.
    fn default_names(&self, wanted: &str) -> bool {
        let enabled = closure(&self.features, feature_list(self.features.get(DEFAULT)));
        enabled.contains(wanted) || enabled.contains(&format!("telar/{wanted}"))
    }

    /// What a command builds for this package: what it was told, and for what it was not, what the package's `default` names.
    ///
    /// A `default` naming several targets means desktop when that is one of them, as a binary carrying a window and another frontend opens the window. Without desktop among them there is no telling which is meant.
    pub(crate) fn choose_target(
        &self,
        target: Option<Target>,
        renderer: Option<WebRenderer>,
    ) -> Result<Chosen, SeveralTargets> {
        let target = match target {
            Some(target) => target,
            None => {
                let named: Vec<Target> = Target::value_variants()
                    .iter()
                    .copied()
                    .filter(|target| {
                        FRONTENDS
                            .iter()
                            .any(|wanted| target.answers_to(wanted) && self.default_names(wanted))
                    })
                    .collect();
                match named.as_slice() {
                    [] => Target::Desktop,
                    [only] => *only,
                    several if several.contains(&Target::Desktop) => Target::Desktop,
                    _ => {
                        return Err(SeveralTargets {
                            package: self.name.clone(),
                            named,
                        });
                    }
                }
            }
        };
        let renderer = renderer.unwrap_or_else(|| {
            match self.default_names(Target::Web.feature(WebRenderer::Canvas)) {
                true => WebRenderer::Canvas,
                false => WebRenderer::Dom,
            }
        });
        Ok(Chosen { target, renderer })
    }

    /// Whether this package can be built for the browser at all — its `default` names one of the two web
    /// frontends, or it declares a feature for one that a `--target web` build would reach. What decides
    /// whether `[profile.web]` (see [`WEB_PROFILE_TOML`]) is this project's problem to have.
    pub(crate) fn targets_web(&self) -> bool {
        self.features.contains_key("web")
            || self.features.contains_key("web-dom")
            || self.default_names("web")
            || self.default_names("web-dom")
    }

    /// How this package reaches `wanted`, which is the frontend feature a `--target` asked for.
    pub(crate) fn frontend_feature(&self, wanted: &str) -> FrontendFeature {
        if self.default_names(wanted) {
            return FrontendFeature::AlreadyDefault;
        }
        if !self.features.contains_key(wanted) {
            return FrontendFeature::Telar(format!("telar/{wanted}"));
        }
        let name = &self.name;
        let mut named = vec![format!("{name}/{wanted}")];
        named.extend(
            feature_list(self.features.get(DEFAULT))
                .into_iter()
                .filter(|feature| !enables_frontend(&self.features, feature))
                .map(|feature| match feature.contains('/') {
                    true => feature,
                    false => format!("{name}/{feature}"),
                }),
        );
        FrontendFeature::Package(named)
    }
}

/// The target and renderer a command builds for; see [`ResolvedPackage::choose_target`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Chosen {
    pub(crate) target: Target,
    pub(crate) renderer: WebRenderer,
}

/// A package whose `default` names several targets, desktop not among them, run without `--target`.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct SeveralTargets {
    pub(crate) package: String,
    pub(crate) named: Vec<Target>,
}

impl std::fmt::Display for SeveralTargets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let flags: Vec<String> = self
            .named
            .iter()
            .filter_map(|target| target.to_possible_value())
            .map(|value| format!("`--target {}`", value.get_name()))
            .collect();
        write!(
            f,
            "the `default` feature of `{}` names several targets; say which with {}",
            self.package,
            flags.join(" or ")
        )
    }
}

/// How a build reaches the frontend a `--target` named.
///
/// A project says which frontend it builds in its `default` — that is what `cargo telar new` writes into it — so naming another one means turning that default off. Adding it on top instead is what made `--target tui` compile a desktop stack beside the terminal one: harmless on a machine that can build both, and the whole of the failure on one that cannot.
pub(crate) enum FrontendFeature {
    /// The package's `default` already turns it on, so the build says nothing and keeps every default it has.
    AlreadyDefault,
    /// The package declares a feature for it. The rest of its `default` is re-named alongside, because `--no-default-features` is the only lever cargo has and it takes the whole list — only the *other* frontends in there are dropped.
    Package(Vec<String>),
    /// The package names no such feature, so the dependency's is what turns the frontend on and the defaults stay as they are. What lets any project build for a target without first declaring one.
    Telar(String),
}

impl FrontendFeature {
    /// Appends what cargo needs to build exactly this frontend.
    pub(crate) fn push_to(&self, args: &mut Vec<String>) {
        match self {
            Self::AlreadyDefault => {}
            Self::Package(features) => {
                args.push("--no-default-features".to_string());
                args.push("--features".to_string());
                args.push(features.join(","));
            }
            Self::Telar(feature) => {
                args.push("--features".to_string());
                args.push(feature.clone());
            }
        }
    }
}

const DEFAULT: &str = "default";

/// Every frontend a package can name a feature for, in the spelling `telar` gives it. What a retained default is filtered against, so `--target tui` drops the other targets out of `default` and keeps everything else in it.
const FRONTENDS: [&str; 6] = ["desktop", "tui", "web", "web-dom", "android", "headless"];

fn feature_list(value: Option<&toml::Value>) -> Vec<String> {
    value
        .and_then(toml::Value::as_array)
        .map(|entries| {
            entries
                .iter()
                .filter_map(|entry| entry.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// Every feature `roots` turn on, including the ones reached through another of the package's own — a `default` that names one feature which names a frontend is still a project that chose that frontend.
fn closure(features: &BTreeMap<String, toml::Value>, roots: Vec<String>) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut queue = roots;
    while let Some(feature) = queue.pop() {
        if !seen.insert(feature.clone()) {
            continue;
        }
        queue.extend(feature_list(features.get(&feature)));
    }
    seen
}

fn enables_frontend(features: &BTreeMap<String, toml::Value>, feature: &str) -> bool {
    closure(features, vec![feature.to_string()])
        .iter()
        .any(|enabled| FRONTENDS.contains(&enabled.trim_start_matches("telar/")))
}

// Cargo.lock only pins what some workspace feature reaches, so a feature named only on the command line resolves against whatever copy of the crates.io index this machine last fetched.
pub(crate) const TOOLING_FEATURES: [&str; 6] = [
    "telar/dev",
    "telar/hot-reload",
    "telar/previews",
    "telar/preview",
    "telar/preview-headless",
    "telar/preview-snapshots",
];

pub(crate) fn tooling_feature_entry() -> String {
    let features = TOOLING_FEATURES
        .map(|feature| format!("\"{feature}\""))
        .join(", ");
    format!("tooling = [{features}]")
}

fn names_feature(features: &BTreeMap<String, toml::Value>, wanted: &str) -> bool {
    let weak = wanted.replacen('/', "?/", 1);
    features
        .values()
        .flat_map(|value| feature_list(Some(value)))
        .any(|feature| feature == wanted || feature == weak)
}

pub(crate) fn unlocked_tooling_note(
    declared: &[BTreeMap<String, toml::Value>],
    injected: &[&str],
) -> Option<String> {
    let unlocked: Vec<String> = injected
        .iter()
        .filter(|feature| {
            !declared
                .iter()
                .any(|features| names_feature(features, feature))
        })
        .map(|feature| format!("`{feature}`"))
        .collect();
    if unlocked.is_empty() {
        return None;
    }
    Some(format!(
        "[cargo-telar] warning: no `[features]` entry in this workspace names {}, so Cargo.lock does not pin what it brings in and a telar upgrade can fail to resolve it. Add this under the app's `[features]`:\n    {}",
        unlocked.join(", "),
        tooling_feature_entry()
    ))
}

pub(crate) fn warn_if_tooling_unlocked(args: &[String], injected: &[&str]) {
    let dir = find_package_dir(args);
    let root = telar_project::find_workspace_root(&dir).unwrap_or(dir);
    let declared: Vec<_> = telar_project::workspace_member_dirs(&root)
        .iter()
        .filter_map(|member| read_manifest_in(member))
        .map(|manifest| manifest.features)
        .collect();
    if let Some(note) = unlocked_tooling_note(&declared, injected) {
        eprintln!("{note}");
    }
}

/// What a package that declares no optional `telar-devtools` is told: the overlay is the application's own dependency, never `telar`'s, so nothing else would explain why a dev session runs without it.
pub(crate) fn missing_devtools_note(package: &str) -> String {
    let devtools = telar_project::DEVTOOLS_PACKAGE;
    format!(
        "`{package}` declares no optional `{devtools}` dependency, so no devtools overlay is built in. Add it with `cargo add -p {package} {devtools} --optional`."
    )
}

/// Why `cargo telar preview` cannot show `resolved`'s previews, with the command that fixes it, or `None` when the package declares the `telar-workshop` they open in with its feature.
///
/// Optional, never a dev-dependency: the preview builds the package's own library, which cannot see dev-dependencies, and a shipping build leaves the feature off. `cargo add --optional` also writes the feature that turns it on.
pub(crate) fn missing_workshop(resolved: &ResolvedPackage) -> Option<String> {
    let workshop = telar_project::WORKSHOP_PACKAGE;
    if telar_project::declares_tooling_dependency(&resolved.package_dir, workshop) {
        return None;
    }
    let package = &resolved.name;
    Some(format!(
        "`{package}` declares no optional `{workshop}` dependency, which `cargo telar preview` shows the previews in. Add it with `cargo add -p {package} {workshop} --optional`."
    ))
}

/// A `telar` feature that is a crate of its own now.
struct MovedFeature {
    feature: &'static str,
    package: &'static str,
}

const COMPONENTS: &str = "telar-components";

/// A plugin with no `.rsx` tags, so moving to it adds nothing to a `prelude`.
const WATCH: &str = "telar-watch";

const MOVED_FEATURES: [MovedFeature; 7] = [
    MovedFeature {
        feature: "components",
        package: COMPONENTS,
    },
    MovedFeature {
        feature: "components-base",
        package: COMPONENTS,
    },
    MovedFeature {
        feature: "components-overlays",
        package: COMPONENTS,
    },
    MovedFeature {
        feature: "components-chrome",
        package: COMPONENTS,
    },
    MovedFeature {
        feature: "components-advanced",
        package: COMPONENTS,
    },
    MovedFeature {
        feature: "navigate",
        package: "telar-navigate",
    },
    MovedFeature {
        feature: "watch",
        package: WATCH,
    },
];

const DEPENDENCY_TABLES: [&str; 3] = ["dependencies", "dev-dependencies", "build-dependencies"];

/// The moved `telar` features `manifest` turns on: in a `telar` dependency's `features`, or in a `[features]` entry naming `telar/<feature>`. `workspace_dependencies` answers for a `telar = { workspace = true }`, whose features the workspace's own entry carries.
pub(crate) fn moved_telar_features(
    manifest: &CargoManifest,
    workspace_dependencies: Option<&toml::Table>,
) -> BTreeSet<&'static str> {
    let tables: Vec<&toml::Table> = DEPENDENCY_TABLES
        .iter()
        .flat_map(|kind| manifest.dependency_tables(kind))
        .collect();

    let mut keys = BTreeSet::from(["telar".to_string()]);
    let mut named: Vec<String> = Vec::new();
    for (key, dependency) in tables.iter().flat_map(|table| table.iter()) {
        let package = dependency.get("package").and_then(toml::Value::as_str);
        if package.unwrap_or(key) != "telar" {
            continue;
        }
        keys.insert(key.clone());
        named.extend(feature_list(dependency.get("features")));
        if dependency.get("workspace").and_then(toml::Value::as_bool) == Some(true) {
            named.extend(feature_list(
                workspace_dependencies
                    .and_then(|deps| deps.get(key))
                    .and_then(|dependency| dependency.get("features")),
            ));
        }
    }
    let features = manifest
        .table()
        .get("features")
        .and_then(toml::Value::as_table);
    for entry in features
        .into_iter()
        .flat_map(|features| features.values())
        .flat_map(|value| feature_list(Some(value)))
    {
        if let Some((dependency, feature)) = entry.split_once('/')
            && keys.contains(dependency.trim_end_matches('?'))
        {
            named.push(feature.to_string());
        }
    }
    MOVED_FEATURES
        .iter()
        .map(|moved| moved.feature)
        .filter(|feature| named.iter().any(|name| name == feature))
        .collect()
}

/// What to run instead of naming `moved`, for `package`, whose prelude is `prelude` today.
///
/// Cargo's own error says only that `telar` has no such feature, which is true and leaves the author to find out where the widgets went. The `[telar] prelude` line repeats the entries already there, so pasting it over the old one loses nothing.
pub(crate) fn moved_features_hint(
    package: &str,
    moved: &BTreeSet<&str>,
    prelude: &[telar_project::PreludeEntry],
) -> Option<String> {
    if moved.is_empty() {
        return None;
    }
    let moved: Vec<&MovedFeature> = MOVED_FEATURES
        .iter()
        .filter(|m| moved.contains(m.feature))
        .collect();
    let mut commands: Vec<String> = Vec::new();
    let mut entries: Vec<String> = prelude.iter().map(ToString::to_string).collect();
    for crate_package in [COMPONENTS, "telar-navigate", WATCH] {
        if !moved.iter().any(|m| m.package == crate_package) {
            continue;
        }
        commands.push(format!("cargo add -p {package} {crate_package}"));
        let crate_name = crate_package.replace('-', "_");
        if crate_package != WATCH && !entries.contains(&crate_name) {
            entries.push(crate_name);
        }
    }
    let features = moved
        .iter()
        .map(|m| format!("`{}`", m.feature))
        .collect::<Vec<_>>()
        .join(", ");
    let mut hint = format!(
        "`{package}` turns on `telar` features that are crates of their own now: {features}. Drop them from its `telar` dependency, then run:\n    {}",
        commands.join("\n    ")
    );
    if entries.len() > prelude.len() {
        let quoted = entries
            .iter()
            .map(|entry| format!("\"{entry}\""))
            .collect::<Vec<_>>()
            .join(", ");
        hint.push_str(&format!(
            "\nand name their tags in its telar.toml:\n    [telar]\n    prelude = [{quoted}]"
        ));
    }
    Some(hint)
}

/// [`moved_features_hint`] for the package at `dir`, reading its manifest, its workspace's `[workspace.dependencies]` and its prelude.
pub(crate) fn moved_features_hint_for(dir: &Path) -> Option<String> {
    let manifest = CargoManifest::read(dir)?;
    let workspace =
        telar_project::find_workspace_root(dir).and_then(|root| CargoManifest::read(&root));
    let workspace_dependencies = workspace
        .as_ref()
        .and_then(CargoManifest::workspace_dependencies);
    let moved = moved_telar_features(&manifest, workspace_dependencies);
    let package = manifest.package_name()?;
    let prelude = telar_project::resolve_prelude(dir).unwrap_or_default();
    moved_features_hint(package, &moved, &prelude)
}

/// Prints [`moved_features_hint_for`] for every member of the workspace `args` select.
pub(crate) fn warn_if_features_moved(args: &[String]) {
    let dir = find_package_dir(args);
    let root = telar_project::find_workspace_root(&dir).unwrap_or(dir);
    for member in telar_project::workspace_member_dirs(&root) {
        if let Some(hint) = moved_features_hint_for(&member) {
            eprintln!("[cargo-telar] warning: {hint}");
        }
    }
}

// dpkg reads the maintainer from `DEBFULLNAME`/`DEBEMAIL`, so honor the same pair: cargo stopped emitting `authors` years ago, and refusing every manifest without it would rule out most projects.
fn maintainer_from_env() -> Option<Maintainer> {
    maintainer_from(
        std::env::var("DEBFULLNAME").ok(),
        std::env::var("DEBEMAIL").ok(),
    )
}

// Only spaces are trimmed: a newline or tab in the environment must reach the control-character check rather than vanish here.
pub(crate) fn maintainer_from(name: Option<String>, email: Option<String>) -> Option<Maintainer> {
    let email = email?.trim_matches(' ').to_string();
    if email.is_empty() {
        return None;
    }
    let value = match name.map(|name| name.trim_matches(' ').to_string()) {
        Some(name) if !name.is_empty() => format!("{name} <{email}>"),
        _ => email,
    };
    Some(Maintainer {
        value,
        source: MaintainerSource::DebEnv,
    })
}

#[derive(Debug, PartialEq)]
pub(crate) enum MaintainerSource {
    CargoAuthors,
    DebEnv,
}

#[derive(Debug, PartialEq)]
pub(crate) struct Maintainer {
    pub(crate) value: String,
    pub(crate) source: MaintainerSource,
}

/// Why the package a command is about could not be resolved.
#[derive(Debug)]
pub(crate) enum PackageError {
    NoManifest { dir: PathBuf },
    Manifest(telar_project::ManifestError),
    Invalid { path: PathBuf, message: String },
    NoPackage { path: PathBuf },
    NoVersion { path: PathBuf, name: String },
}

impl PackageError {
    pub(crate) fn exit(self) -> ! {
        eprintln!("[cargo-telar] {self}");
        std::process::exit(2);
    }
}

impl std::fmt::Display for PackageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoManifest { dir } => write!(f, "no Cargo.toml in {}", dir.display()),
            Self::Manifest(error) => error.fmt(f),
            Self::Invalid { path, message } => write!(f, "{}: {message}", path.display()),
            Self::NoPackage { path } => write!(f, "{} declares no `[package]`", path.display()),
            Self::NoVersion { path, name } => write!(
                f,
                "{}: package `{name}` has no `version`, and the workspace declares none to inherit",
                path.display()
            ),
        }
    }
}

impl std::error::Error for PackageError {}

const CARGO_MANIFEST: &str = "Cargo.toml";

// Resolved in a single pass, so the packaging paths stop re-deriving them at each call site.
pub(crate) fn resolve_package(args: &[String]) -> Result<ResolvedPackage, PackageError> {
    resolve_package_in(find_package_dir(args))
}

pub(crate) fn resolve_package_in(dir: PathBuf) -> Result<ResolvedPackage, PackageError> {
    let workspace_root = telar_project::find_workspace_root(&dir).unwrap_or_else(|| dir.clone());
    let path = dir.join(CARGO_MANIFEST);
    let cargo_manifest = CargoManifest::load(&dir)
        .map_err(PackageError::Manifest)?
        .ok_or_else(|| PackageError::NoManifest { dir: dir.clone() })?;
    let default_run = cargo_manifest.default_run().map(str::to_string);
    let manifest = cargo_manifest
        .view::<ManifestView>()
        .map_err(|e| PackageError::Invalid {
            path: path.clone(),
            message: e.to_string(),
        })?;
    let produces_cdylib = manifest
        .lib
        .as_ref()
        .is_some_and(|lib| lib.crate_type.iter().any(|kind| kind == "cdylib"));
    // The member's own manifest when it is also the workspace root, so a single-crate project inherits from itself without a second read.
    let workspace_package = if workspace_root == dir {
        manifest.workspace.as_ref().and_then(|w| w.package.clone())
    } else {
        None
    }
    .or_else(|| read_manifest_in(&workspace_root)?.workspace?.package);
    let package = manifest
        .package
        .ok_or_else(|| PackageError::NoPackage { path: path.clone() })?;
    let version = package
        .version
        .resolve(|| workspace_package.as_ref()?.version.clone())
        .ok_or_else(|| PackageError::NoVersion {
            path,
            name: package.name.clone(),
        })?;
    Ok(ResolvedPackage {
        workspace_root,
        package_dir: dir,
        name: package.name.clone(),
        version,
        package,
        workspace_package,
        produces_cdylib,
        features: manifest.features,
        default_run,
    })
}

/// The `[profile.web]` entry `cargo telar new`/`init` writes for a web target, and what `doctor` and
/// `build --target web` point at when a project is missing it. Kept as one string so the three call sites
/// can never drift apart on what the fix is.
pub(crate) const WEB_PROFILE_TOML: &str =
    "[profile.web]\ninherits = \"release\"\nopt-level = \"z\"\npanic = \"abort\"\n";

/// Whether `workspace_root`'s Cargo.toml declares `[profile.web]`. Cargo only reads `[profile.*]` from the
/// manifest at the root of the build — a workspace root, or a standalone package's own manifest when it
/// is not part of one — so that is the one file worth checking regardless of which member is building.
pub(crate) fn has_web_profile(workspace_root: &Path) -> bool {
    CargoManifest::read(workspace_root).is_some_and(|manifest| manifest.has_profile("web"))
}

// The CLI flags are layered on by each command. A configuration that cannot be read stops the run: a project that misspelled a key has configured nothing, and carrying on would run a build the author did not ask for.
pub(crate) fn load_config(args: &[String]) -> TelarSection {
    match TelarManifest::load(&find_package_dir(args)) {
        Ok(manifest) => manifest.telar,
        Err(e) => {
            eprintln!("[cargo-telar] {e}");
            std::process::exit(2);
        }
    }
}

pub(crate) fn split_android_flag(args: Vec<String>) -> (bool, Vec<String>) {
    let android = args.contains(&"--android".to_string());
    let rest = args.into_iter().filter(|a| a != "--android").collect();
    (android, rest)
}

#[cfg(test)]
#[path = "config.test.rs"]
mod tests;
