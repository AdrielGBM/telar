//! `cargo telar dev`: the watch loop, the rebuild, and the hot-reload channel to the running app.

use std::collections::VecDeque;
use std::env::consts::DLL_EXTENSION;
use std::io::{BufRead, BufReader};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use notify::{Config as NotifyConfig, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use telar_project::{AssetKind, DEVTOOLS_PACKAGE, ManifestError, TelarManifest, WORKSHOP_PACKAGE};
use telar_protocol::{
    BuildReport, DEVTOOLS_VAR, Frontend, HOT_LIB_VAR, HOT_PORT_VAR, HOT_REPLIES_LINE,
    HOT_TOKEN_VAR, HotEvent, HotOutcome, HotReply, HotRequest, PREVIEW_VAR, RENDERER_BACKEND_VAR,
    TARGET_VAR, TEST_TARGET_DIR_VAR, WORKSPACE_DIR_VAR, dev_window_env, encode_flag,
};

use super::android::{android_install_and_launch, build_apk};
use super::artifacts::{self, build_with_diagnostics, with_json_messages};
use super::cargo_args::split_app_args;
use super::config::{
    ResolvedPackage, TelarSection, missing_devtools_note, resolve_package, split_android_flag,
    warn_if_tooling_unlocked,
};
use super::editor::Editor;
use super::sources::BuildSources;
use super::workshop_channel::WorkshopChannel;

fn inject_feature(args: &mut Vec<String>, feature: &str) {
    args.push("--features".to_string());
    args.push(feature.to_string());
}

/// The dylib build, from the binary's own invocation.
///
/// Every argument comes along verbatim — `--target`, a `-F`, anything after `--` — because the two halves are swapped into one process, and a dylib built from another feature set is an application the host cannot drive.
fn make_lib_build_args(args: &[String], features: &[&str]) -> Vec<String> {
    let mut lib_build_args = vec!["build".to_string(), "--lib".to_string()];
    lib_build_args.extend(args.iter().cloned());
    for feature in features {
        inject_feature(&mut lib_build_args, feature);
    }
    with_json_messages(&mut lib_build_args);
    lib_build_args
}

fn is_asset_extension(ext: &str) -> bool {
    AssetKind::ALL
        .into_iter()
        .any(|kind| kind.extensions().contains(&ext))
}

/// Everything an edit that should rebuild can come from.
pub(crate) struct WatchSet {
    /// Watched recursively: each package's `src/`, asset root and catalog directory.
    dirs: Vec<PathBuf>,
    /// Every `telar.toml` a package's settings are read from, present or not. A `prelude` or `theme` changes the Rust every `.rsx` becomes, so an edit there is a source edit.
    manifests: Vec<PathBuf>,
}

impl WatchSet {
    /// Canonical, because an event spells a path as it was watched, and one directory watched under two spellings would raise every edit twice.
    pub(crate) fn collect(workspace_root: &Path) -> Result<Self, ManifestError> {
        let canonical = |path: PathBuf| path.canonicalize().unwrap_or(path);
        let packages = BuildSources::of(workspace_root).packages();
        Ok(Self {
            dirs: collect_watch_dirs(&packages)?
                .into_iter()
                .map(canonical)
                .collect(),
            manifests: collect_watch_manifests(workspace_root, packages)
                .into_iter()
                .map(|manifest| match (manifest.parent(), manifest.file_name()) {
                    (Some(parent), Some(name)) => canonical(parent.to_path_buf()).join(name),
                    _ => manifest,
                })
                .collect(),
        })
    }
}

impl WatchScope for WatchSet {
    /// Assets need no special handling: the macro emits an `include_bytes!` per baked asset, so cargo sees the edit as a real dependency, and the bake before each rebuild refreshes the artifact it reads.
    ///
    /// A manifest's directory is watched only for the manifest, so anything else changing beside it — a `Cargo.lock` cargo rewrote, an editor's swap file — is not an edit to the project.
    fn wants(&self, event: &notify::Event) -> bool {
        if !matches!(
            event.kind,
            EventKind::Modify(_) | EventKind::Create(_) | EventKind::Remove(_)
        ) {
            return false;
        }
        event.paths.iter().any(|p| {
            if self.manifests.contains(p) {
                return true;
            }
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
            self.dirs.iter().any(|dir| p.starts_with(dir))
                && (matches!(ext, "rs" | "rsx" | "toml") || is_asset_extension(ext))
        })
    }

    /// A manifest is watched through its directory rather than as a file, because an editor that saves by writing a new file and renaming it over the old one would end a watch on the file itself; and not at all when a recursive watch already covers it.
    fn watches(&self) -> Vec<(PathBuf, RecursiveMode)> {
        let mut parents: Vec<PathBuf> = self
            .manifests
            .iter()
            .filter_map(|manifest| manifest.parent().map(Path::to_path_buf))
            .filter(|parent| parent.is_dir())
            .filter(|parent| !self.dirs.iter().any(|dir| parent.starts_with(dir)))
            .collect();
        parents.sort();
        parents.dedup();
        self.dirs
            .iter()
            .map(|dir| (dir.clone(), RecursiveMode::Recursive))
            .chain(
                parents
                    .into_iter()
                    .map(|parent| (parent, RecursiveMode::NonRecursive)),
            )
            .collect()
    }
}

/// The `telar.toml` of every package and of the workspace root — the files [`telar_project::TelarManifest::files`] reads for any member — whether or not each exists yet, so creating one is noticed too.
fn collect_watch_manifests(workspace_root: &Path, packages: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut manifests: Vec<PathBuf> = packages
        .into_iter()
        .chain(std::iter::once(workspace_root.to_path_buf()))
        .map(|dir| dir.join(telar_project::MANIFEST_FILENAME))
        .collect();
    manifests.sort();
    manifests.dedup();
    manifests
}

// Every directory an edit can come from: each package's `src/`, the asset root, and the catalog directory. The last two sit outside `src/` by default, so watching only `src/` meant editing an asset or a translation raised no event at all — not one that was handled badly, one that never arrived.
fn collect_watch_dirs(packages: &[PathBuf]) -> Result<Vec<PathBuf>, ManifestError> {
    let mut dirs = Vec::new();
    for package in packages {
        let telar = TelarManifest::load(package)?.telar;
        dirs.push(package.join("src"));
        dirs.push(telar.assets_root(package));
        dirs.extend(telar.locales_root(package));
        // The application's own icons, not its Iconify sets: those usually live in `node_modules`, which is no tree to watch recursively.
        dirs.extend(telar.icons.and_then(|icons| icons.svg_dir(package)));
    }
    dirs.retain(|dir| dir.is_dir());
    dirs.sort();
    dirs.dedup();
    // Each watch is recursive, and `[telar] assets` may point inside `src/` — watching both would deliver every edit twice and rebuild twice for one keystroke.
    let nested: Vec<PathBuf> = dirs
        .iter()
        .filter(|dir| {
            dirs.iter()
                .any(|other| *dir != other && dir.starts_with(other))
        })
        .cloned()
        .collect();
    dirs.retain(|dir| !nested.contains(dir));
    Ok(dirs)
}

// TCP loopback rather than a unix socket, so hot reload works on non-Unix hosts. cargo-telar binds and the app connects once at startup, opens with the token, then reads line events and writes back what it did with each reload.
struct HotChannel {
    adopted: mpsc::Receiver<TcpStream>,
    stream: Option<TcpStream>,
    port: u16,
    /// What the app is handed in [`HOT_TOKEN_VAR`] and has to open the channel with: any local process can reach a loopback port, and only the app was told this.
    token: String,
    reloads: Reloads,
}

impl HotChannel {
    /// Binds the channel; what the app asks to open in the editor is opened with `editor`.
    fn bind(editor: Editor) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .expect("[cargo-telar] failed to bind hot reload port");
        let port = listener
            .local_addr()
            .expect("[cargo-telar] failed to read hot reload port")
            .port();
        let token = hot_token();
        let (handed, adopted) = mpsc::channel();
        let (heard_tx, heard) = mpsc::channel();
        let expected = token.clone();
        std::thread::Builder::new()
            .name("cargo-telar-hot-accept".to_string())
            .spawn(move || {
                adopt_first_authenticated(listener, &expected, &handed, &heard_tx, &editor)
            })
            .expect("[cargo-telar] failed to start the hot reload listener");
        HotChannel {
            adopted,
            stream: None,
            port,
            token,
            reloads: Reloads::new(heard),
        }
    }

    fn notify_hot_reload(&mut self, lib_path: &Path) {
        if self.send(&HotEvent::Reload(lib_path.to_path_buf())) {
            self.reloads
                .sent(&lib_path.to_string_lossy(), Instant::now());
        }
    }

    fn notify_building(&mut self) {
        self.send(&HotEvent::Building);
    }

    fn notify_build_failed(&mut self, report: BuildReport) {
        self.send(&HotEvent::BuildFailed(report));
    }

    /// Answers whether the event reached the app. An event with no line, a library path that is not text, is reported and not sent.
    fn send(&mut self, event: &HotEvent) -> bool {
        let line = match event.line() {
            Ok(line) => line,
            Err(error) => {
                eprintln!("[cargo-telar] Not sent to the app: {error}.");
                return false;
            }
        };
        self.accept_waiting();
        if self.stream.is_none() {
            eprintln!("[cargo-telar] App not connected to the hot reload channel.");
            return false;
        }
        self.write_line(&line)
    }

    /// [`Self::send`] for an event that waits for the app: not having connected yet is not worth saying, and one with no line is dropped rather than waited on forever.
    fn deliver(&mut self, event: &HotEvent) -> bool {
        match event.line() {
            Ok(line) => self.write_line(&line),
            Err(_) => true,
        }
    }

    fn write_line(&mut self, message: &str) -> bool {
        use std::io::Write;
        self.accept_waiting();
        let Some(stream) = &mut self.stream else {
            return false;
        };
        match writeln!(stream, "{message}") {
            Ok(()) => true,
            Err(e) => {
                eprintln!("[cargo-telar] Failed to write to hot reload channel: {e}");
                self.stream = None;
                false
            }
        }
    }

    fn accept_waiting(&mut self) {
        if let Ok(stream) = self.adopted.try_recv() {
            self.stream = Some(stream);
        }
    }
}

/// How long a connection has to send its token before it is dropped. The app sends it as soon as it connects.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(2);

/// 256 bits from the system's randomness, as hex.
fn hot_token() -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes)
        .expect("[cargo-telar] could not draw the hot reload token from the system's randomness");
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Takes connections until one opens with `token`, hands that one on and stops listening, so nothing can connect once the app has; then hears out what the app says on that one connection, and only on it.
fn adopt_first_authenticated(
    listener: TcpListener,
    token: &str,
    handed: &mpsc::Sender<TcpStream>,
    heard_tx: &mpsc::Sender<Heard>,
    editor: &Editor,
) {
    let Some(stream) = listener
        .incoming()
        .flatten()
        .find(|stream| opens_with(stream, token))
    else {
        return;
    };
    drop(listener);
    let reader = stream.try_clone();
    if handed.send(stream).is_err() {
        return;
    }
    match reader {
        Ok(reader) => hear_out(reader, heard_tx, editor),
        Err(e) => eprintln!(
            "[cargo-telar] warning: the app's answers to reloads cannot be read ({e}); whether a reload loads will not be known."
        ),
    }
}

#[derive(Debug, PartialEq)]
enum Heard {
    AnswersReloads,
    Reply(HotReply),
}

/// `None` for a line of another version of the replies, which is skipped.
fn heard_from(line: &str) -> Option<Heard> {
    if line == HOT_REPLIES_LINE {
        return Some(Heard::AnswersReloads);
    }
    HotReply::parse(line).map(Heard::Reply)
}

/// Returns once the app closes the channel, which drops `heard_tx`. A place the app asks to open is opened with `editor` here, from the directory `cargo telar` runs in, which the app's places are named from.
fn hear_out(stream: TcpStream, heard_tx: &mpsc::Sender<Heard>, editor: &Editor) {
    let root = std::env::current_dir().unwrap_or_default();
    for line in BufReader::new(stream).lines() {
        let Ok(line) = line else { break };
        if let Some(HotRequest::Open(spot)) = HotRequest::parse(&line) {
            editor.open(&spot, &root);
            continue;
        }
        if let Some(heard) = heard_from(&line)
            && heard_tx.send(heard).is_err()
        {
            break;
        }
    }
}

/// A window that is hidden may not load a reload until it is shown, so an answer after this is still printed.
const REPLY_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, PartialEq)]
enum ReloadOutcome {
    Answered(HotOutcome),
    Unanswered { app_answers: bool },
    ChannelClosed,
}

impl ReloadOutcome {
    fn message(&self) -> String {
        match self {
            ReloadOutcome::Answered(HotOutcome::Loaded) => "Hot reloaded.".to_owned(),
            ReloadOutcome::Answered(HotOutcome::Panicked(report)) => {
                format!("The rebuilt library loaded, but the app panicked while starting: {report}")
            }
            ReloadOutcome::Answered(HotOutcome::Refused(reason)) => {
                format!("Hot reload refused, the app keeps running the build before: {reason}")
            }
            ReloadOutcome::Answered(HotOutcome::Unreadable(report)) => format!(
                "The rebuilt library loaded, but the app cannot read what it answers, so nothing of it runs; restart `cargo telar` to build both from the same sources: {report}"
            ),
            ReloadOutcome::Unanswered { app_answers: true } => format!(
                "The app has not said within {}s whether it loaded the rebuilt library; its answer is printed when it comes.",
                REPLY_TIMEOUT.as_secs()
            ),
            ReloadOutcome::Unanswered { app_answers: false } => "Rebuilt library sent; this app does not say whether it loads one (it is built against a telar from before reload answers).".to_owned(),
            ReloadOutcome::ChannelClosed => "The hot reload channel closed before the app said whether it loaded the rebuilt library.".to_owned(),
        }
    }
}

struct PendingReload {
    library: String,
    deadline: Instant,
    overdue: bool,
}

/// The reloads sent that the app has not answered yet, oldest first, each settled by the first answer that names its library.
struct Reloads {
    heard: mpsc::Receiver<Heard>,
    app_answers: bool,
    pending: VecDeque<PendingReload>,
}

impl Reloads {
    fn new(heard: mpsc::Receiver<Heard>) -> Self {
        Self {
            heard,
            app_answers: false,
            pending: VecDeque::new(),
        }
    }

    fn sent(&mut self, library: &str, now: Instant) {
        self.pending.push_back(PendingReload {
            library: library.to_owned(),
            deadline: now + REPLY_TIMEOUT,
            overdue: false,
        });
    }

    /// What is known by `now`: each answer in the order it came, a late one included, then each reload that went past its deadline unanswered, or all of them once the channel closed.
    fn settle(&mut self, now: Instant) -> Vec<ReloadOutcome> {
        let mut outcomes = Vec::new();
        loop {
            match self.heard.try_recv() {
                Ok(Heard::AnswersReloads) => self.app_answers = true,
                Ok(Heard::Reply(reply)) => {
                    self.answered(&reply.library);
                    outcomes.push(ReloadOutcome::Answered(reply.outcome));
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.give_up(&mut outcomes);
                    return outcomes;
                }
            }
        }
        for reload in &mut self.pending {
            if !reload.overdue && now >= reload.deadline {
                reload.overdue = true;
                outcomes.push(ReloadOutcome::Unanswered {
                    app_answers: self.app_answers,
                });
            }
        }
        if !self.app_answers {
            self.pending.retain(|reload| !reload.overdue);
        }
        outcomes
    }

    /// [`Self::settle`] for an app that has exited: whatever it left unanswered it never will answer.
    fn finish(&mut self) -> Vec<ReloadOutcome> {
        let mut outcomes = self.settle(Instant::now());
        self.give_up(&mut outcomes);
        outcomes
    }

    fn answered(&mut self, library: &str) {
        if let Some(index) = self
            .pending
            .iter()
            .position(|reload| reload.library == library)
        {
            self.pending.remove(index);
        }
    }

    fn give_up(&mut self, outcomes: &mut Vec<ReloadOutcome>) {
        if !self.pending.is_empty() {
            outcomes.push(ReloadOutcome::ChannelClosed);
        }
        self.pending.clear();
    }
}

fn report_reloads(outcomes: Vec<ReloadOutcome>) {
    for outcome in outcomes {
        eprintln!("[cargo-telar] {}", outcome.message());
    }
}

fn opens_with(mut stream: &TcpStream, token: &str) -> bool {
    use std::io::Read;
    if stream.set_read_timeout(Some(HANDSHAKE_TIMEOUT)).is_err() {
        return false;
    }
    let mut line = Vec::with_capacity(token.len());
    let mut byte = [0u8];
    while line.len() <= token.len() {
        match stream.read(&mut byte) {
            Ok(1) if byte[0] == b'\n' => break,
            Ok(1) => line.push(byte[0]),
            _ => return false,
        }
    }
    let matches = line.len() == token.len()
        && line
            .iter()
            .zip(token.as_bytes())
            .fold(0, |differ, (a, b)| differ | (a ^ b))
            == 0;
    matches && stream.set_read_timeout(None).is_ok()
}

/// How long a burst of file events has to go quiet before it is acted on: an editor saving one file raises several, and a tool rewriting a directory raises one per file.
const DEBOUNCE: Duration = Duration::from_millis(200);

/// How long a loop waits on the watcher before it looks at the app again.
const POLL: Duration = Duration::from_millis(50);

/// What a watch loop watches: the directories it hands the watcher, and which of their events call for a rebuild.
pub(crate) trait WatchScope {
    fn watches(&self) -> Vec<(PathBuf, RecursiveMode)>;
    fn wants(&self, event: &notify::Event) -> bool;
}

/// A watcher over a [`WatchScope`] and the messages it sends. Every loop reads them through here, so none drops a watcher failure or a notice that events were lost.
pub(crate) struct ChangeFeed<S> {
    scope: S,
    messages: mpsc::Receiver<notify::Result<notify::Event>>,
    _watcher: RecommendedWatcher,
}

impl<S: WatchScope> ChangeFeed<S> {
    /// Fails only when no watcher can be made at all; a directory that cannot be watched is reported and left out.
    pub(crate) fn start(scope: S) -> notify::Result<Self> {
        let (tx, messages) = mpsc::channel();
        let mut watcher = RecommendedWatcher::new(tx, NotifyConfig::default())?;
        for (dir, mode) in scope.watches() {
            if let Err(error) = watcher.watch(&dir, mode) {
                let error = match error.paths.is_empty() {
                    true => error.add_path(dir),
                    false => error,
                };
                eprintln!("[cargo-telar] {}", watch_failure(&error));
            }
        }
        Ok(Self {
            scope,
            messages,
            _watcher: watcher,
        })
    }

    /// Blocks until a change arrives.
    pub(crate) fn wait(&self) {
        loop {
            match self.messages.recv() {
                Ok(message) if self.is_change(&message) => return,
                Ok(_) => {}
                Err(_) => {
                    eprintln!(
                        "[cargo-telar] warning: the file watcher stopped; edits are no longer picked up."
                    );
                    idle();
                }
            }
        }
    }

    /// Whether a change arrives within `timeout`.
    pub(crate) fn changed_within(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        while let Some(left) = deadline.checked_duration_since(Instant::now()) {
            match self.messages.recv_timeout(left) {
                Ok(message) if self.is_change(&message) => return true,
                Ok(_) => {}
                Err(_) => return false,
            }
        }
        false
    }

    /// Takes every message already waiting and answers whether any was a change.
    pub(crate) fn drain(&self) -> bool {
        let mut changed = false;
        for message in self.messages.try_iter() {
            changed |= self.is_change(&message);
        }
        changed
    }

    /// Takes messages until none has arrived for `quiet`, so one burst of edits makes one rebuild.
    pub(crate) fn settle(&self, quiet: Duration) {
        while let Ok(message) = self.messages.recv_timeout(quiet) {
            self.is_change(&message);
        }
    }

    /// A rescan notice means the platform dropped events, any of which may have been an edit, so it counts as one.
    fn is_change(&self, message: &notify::Result<notify::Event>) -> bool {
        match message {
            Ok(event) if event.need_rescan() => {
                eprintln!(
                    "[cargo-telar] The file watcher lost events; rebuilding in case one was an edit."
                );
                true
            }
            Ok(event) => self.scope.wants(event),
            Err(error) => {
                eprintln!("[cargo-telar] {}", watch_failure(error));
                false
            }
        }
    }
}

/// What to tell the developer about a watcher failure: where, why, and, for the inotify limit, how to raise it.
fn watch_failure(error: &notify::Error) -> String {
    let reason = match &error.kind {
        notify::ErrorKind::Generic(message) => message.clone(),
        notify::ErrorKind::Io(io) => io.to_string(),
        notify::ErrorKind::PathNotFound => "it does not exist".to_string(),
        notify::ErrorKind::WatchNotFound => "it is not being watched".to_string(),
        notify::ErrorKind::InvalidConfig(config) => {
            format!("the watcher configuration {config:?} is invalid")
        }
        notify::ErrorKind::MaxFilesWatch => {
            let limit = max_user_watches().map_or_else(String::new, |limit| format!(" ({limit})"));
            let raise = match cfg!(target_os = "macos") {
                true => "the open file limit with `ulimit -n`",
                false => "`fs.inotify.max_user_watches` with sysctl",
            };
            format!("the system limit on watched directories{limit} is reached; raise {raise}")
        }
        notify::ErrorKind::WatchStartFailed => "the system did not start the watch".to_string(),
        kind => format!("{kind:?}"),
    };
    let paths: Vec<String> = error
        .paths
        .iter()
        .map(|path| path.display().to_string())
        .collect();
    match paths.is_empty() {
        true => format!(
            "warning: the file watcher failed: {reason}. Some edits may not trigger a rebuild."
        ),
        false => format!(
            "warning: could not watch {}: {reason}. Edits there will not trigger a rebuild.",
            paths.join(", ")
        ),
    }
}

fn max_user_watches() -> Option<String> {
    std::fs::read_to_string("/proc/sys/fs/inotify/max_user_watches")
        .ok()
        .map(|limit| limit.trim().to_string())
}

/// Parks the thread for good: what a loop does once it can never act again, leaving the process to whatever else it serves until it is interrupted.
pub(crate) fn idle() -> ! {
    loop {
        std::thread::park();
    }
}

/// The app the hot-reload loop runs: the binary and what it is started with.
struct HotLaunch {
    package_dir: PathBuf,
    bin_path: PathBuf,
    lib_path: PathBuf,
    args: Vec<String>,
    envs: Vec<(String, String)>,
}

fn watch_and_hot_reload(
    build_args: Vec<String>,
    launch: HotLaunch,
    mut channel: HotChannel,
    workshop: Option<WorkshopChannel>,
    changes: ChangeFeed<WatchSet>,
) -> ! {
    let HotLaunch {
        package_dir,
        bin_path,
        lib_path,
        args,
        envs,
    } = launch;

    eprintln!("[cargo-telar] Starting with hot reload...");
    let mut child = Command::new(&bin_path)
        .args(&args)
        .env(HOT_LIB_VAR, lib_path.to_str().unwrap_or_default())
        .env(HOT_PORT_VAR, channel.port.to_string())
        .env(HOT_TOKEN_VAR, &channel.token)
        .envs(envs.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .spawn()
        .expect("[cargo-telar] failed to spawn app binary");

    let mut last_event = Instant::now();
    let mut pending_rebuild = false;
    let mut waiting = None;

    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                report_reloads(channel.reloads.finish());
                if status.success() {
                    eprintln!("[cargo-telar] App exited.");
                } else {
                    eprintln!("[cargo-telar] App exited abnormally ({status}).");
                }
                // `exit` runs no destructors, and the channel's removes the file naming a workshop that is gone.
                drop(workshop);
                std::process::exit(if status.success() { 0 } else { 1 });
            }
            Ok(None) => {}
            Err(e) => eprintln!("[cargo-telar] error: {e}"),
        }

        if let Some(workshop) = &workshop {
            waiting = workshop.take(waiting);
            if waiting.as_ref().is_some_and(|event| channel.deliver(event)) {
                waiting = None;
            }
        }

        report_reloads(channel.reloads.settle(Instant::now()));

        if changes.drain() {
            last_event = Instant::now();
            pending_rebuild = true;
        }

        if pending_rebuild && last_event.elapsed() >= DEBOUNCE {
            pending_rebuild = false;
            eprintln!("[cargo-telar] Change detected, rebuilding...");
            channel.notify_building();
            // `super::run` prepares once, before the loop starts. Every rebuild after that invokes cargo directly, so without this an edited asset compiles against the artifact from startup — and since the macro checks its hash, that is a build failure rather than a stale drawing.
            if let Err(reason) = super::sources::prepare_rebuild() {
                channel.notify_build_failed(BuildReport::from_text(reason));
                continue;
            }
            let mut cmd = Command::new("cargo");
            cmd.args(&build_args)
                .envs(envs.iter().map(|(k, v)| (k.as_str(), v.as_str())));
            let (succeeded, report) = build_with_diagnostics(&mut cmd);
            match (
                succeeded,
                artifacts::cdylib(report.artifacts(), &package_dir, DLL_EXTENSION),
            ) {
                (true, Some(rebuilt)) => {
                    channel.notify_hot_reload(&rebuilt);
                }
                (true, None) => eprintln!(
                    "[cargo-telar] The rebuild succeeded but cargo reported no dynamic library for the package in {}, so nothing was reloaded.",
                    package_dir.display()
                ),
                (false, _) => {
                    eprintln!("[cargo-telar] Build failed, waiting for changes...");
                    channel.notify_build_failed(report.build_report());
                }
            }
        }

        if changes.changed_within(POLL) {
            last_event = Instant::now();
            pending_rebuild = true;
        }
    }
}

/// The app the restarting loop runs: what its binary is started with, and the environment its build shares.
struct RestartLaunch {
    args: Vec<String>,
    envs: Vec<(String, String)>,
}

fn watch_and_run(
    build_args: Vec<String>,
    package: &ResolvedPackage,
    launch: RestartLaunch,
    changes: ChangeFeed<WatchSet>,
) -> ! {
    let RestartLaunch { args, envs } = launch;
    let envs = || envs.iter().map(|(k, v)| (k.as_str(), v.as_str()));
    loop {
        eprintln!("[cargo-telar] Starting...");
        let built = super::sources::prepare_rebuild().and_then(|()| {
            let mut build = Command::new("cargo");
            build.args(&build_args).envs(envs());
            artifacts::build_binary(&mut build, package)
                .inspect_err(|e| eprintln!("[cargo-telar] {e}"))
        });
        let binary = match built {
            Ok(binary) => binary,
            Err(_) => {
                eprintln!("[cargo-telar] Watching for changes...");
                changes.wait();
                changes.settle(DEBOUNCE);
                continue;
            }
        };
        let mut child = Command::new(&binary)
            .args(&args)
            .envs(envs())
            .spawn()
            .expect("[cargo-telar] failed to spawn app binary");

        let mut last_event = Instant::now();
        let mut pending_restart = false;

        'watch: loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    // No code means a signal ended it, as Ctrl-C does, and the shell expects 130 for that.
                    let Some(code) = status.code() else {
                        std::process::exit(130);
                    };
                    if code == 0 {
                        std::process::exit(0);
                    }
                    eprintln!("[cargo-telar] Process exited ({code}). Watching for changes...");
                    changes.wait();
                    changes.settle(DEBOUNCE);
                    eprintln!("[cargo-telar] Change detected, restarting...");
                    break 'watch;
                }
                Ok(None) => {}
                Err(e) => eprintln!("[cargo-telar] error: {e}"),
            }

            if changes.drain() {
                last_event = Instant::now();
                pending_restart = true;
            }

            if pending_restart && last_event.elapsed() >= DEBOUNCE {
                eprintln!("[cargo-telar] Change detected, restarting...");
                child.kill().ok();
                child.wait().ok();
                break 'watch;
            }

            if changes.changed_within(POLL) {
                last_event = Instant::now();
                pending_restart = true;
            }
        }
    }
}

pub(crate) enum HotMode {
    Dev,
    Preview,
}

impl HotMode {
    fn is_preview(&self) -> bool {
        matches!(self, HotMode::Preview)
    }

    /// What the loop builds with, on top of the frontend `select_frontend` already named.
    ///
    /// No window among them, or it would ride along into `--target tui` and link a windowing stack for a frame it never draws: the frontend is the target's business, and a build that names none reaches the same "no frontend to run on" panic `cargo telar build` produces.
    fn features(&self) -> &'static [&'static str] {
        match self {
            HotMode::Dev => &["telar/dev"],
            // `telar/preview` names `desktop-bare` itself: the preview host is a window by definition, and a `--target tui` preview still goes through it to reach the entry point that renders the blocks.
            HotMode::Preview => &["telar/preview", "telar/dev"],
        }
    }

    /// What the dylib half of the loop adds. Named on the build rather than pushed through `RUSTFLAGS` as a `--cfg`: rustflags are hashed into every unit in the graph, so a `--cfg` would recompile every dependency on each switch between this loop and `cargo telar check`, where a feature is scoped to the crates that enable it.
    fn hot_features(&self) -> &'static [&'static str] {
        match self {
            HotMode::Dev => &["telar/dev", "telar/hot-reload"],
            HotMode::Preview => &["telar/preview", "telar/dev", "telar/hot-reload"],
        }
    }

    /// What a browser build of the loop adds to the page's frontend: [`Self::features`] short of `telar/dev`, the dylib host, which a page cannot load and has no use for, since a rebuild reloads the whole page.
    fn web_features(&self) -> &'static [&'static str] {
        match self {
            HotMode::Dev => &[],
            HotMode::Preview => &["telar/preview"],
        }
    }
}

/// The package's own feature for the devtools overlay, qualified so it reaches the package from a workspace root too. `None` when the session turned the overlay off, or when the package declares no `telar-devtools` to turn on, which is said with the command that adds it.
fn devtools_feature(resolved: &ResolvedPackage, config: &TelarSection) -> Option<String> {
    if config.dev.devtools == Some(false) {
        return None;
    }
    let package = resolved.name.clone();
    if !telar_project::declares_tooling_dependency(&resolved.package_dir, DEVTOOLS_PACKAGE) {
        eprintln!("[cargo-telar] {}", missing_devtools_note(&package));
        return None;
    }
    Some(format!("{package}/{DEVTOOLS_PACKAGE}"))
}

/// The package's own feature for the workshop `cargo telar preview` shows the previews in, or `None` in a dev session. A package that does not declare it was refused before the preview built anything ([`missing_workshop`](super::config::missing_workshop)).
fn workshop_feature(mode: &HotMode, resolved: &ResolvedPackage) -> Option<String> {
    mode.is_preview()
        .then(|| format!("{}/{WORKSHOP_PACKAGE}", resolved.name.clone()))
}

fn with_tooling<'a>(features: &[&'a str], tooling: &[&'a str]) -> Vec<&'a str> {
    features.iter().chain(tooling).copied().collect()
}

/// `args` with what a browser build of `mode` turns on: [`HotMode::web_features`], the package's devtools in a dev session and its workshop in a preview, which an export publishes and so draws no overlay.
pub(crate) fn with_web_features(
    mode: &HotMode,
    config: &TelarSection,
    mut args: Vec<String>,
) -> Vec<String> {
    warn_if_tooling_unlocked(&args, mode.web_features());
    let resolved = resolve_package(&args).unwrap_or_else(|error| error.exit());
    let devtools = match mode {
        HotMode::Dev => devtools_feature(&resolved, config),
        HotMode::Preview => None,
    };
    let workshop = workshop_feature(mode, &resolved);
    for feature in mode
        .web_features()
        .iter()
        .copied()
        .chain(devtools.as_deref())
        .chain(workshop.as_deref())
    {
        inject_feature(&mut args, feature);
    }
    args
}

pub(crate) struct HotLoopOpts {
    pub(crate) args: Vec<String>,
    /// What the app binary itself is started with, after cargo's own arguments.
    pub(crate) app_args: Vec<String>,
    pub(crate) config: TelarSection,
    pub(crate) no_hot_reload: bool,
    /// Whether the app runs in the terminal this command was launched from.
    pub(crate) terminal: bool,
    /// Launch environment on top of what the loop derives itself, handed to every build and run of the app.
    pub(crate) envs: Vec<(String, String)>,
    /// The channel the session's workshop takes requests on, opened before anything was built. Handed requests on once the workshop runs under hot reload, and closed in a session that does not.
    pub(crate) workshop: Option<WorkshopChannel>,
}

/// What every build and run of the app is launched with.
fn launch_envs(
    config: &TelarSection,
    workspace_root: &Path,
    is_preview: bool,
    terminal: bool,
    extra: Vec<(String, String)>,
) -> Vec<(String, String)> {
    let backend = config.backend.unwrap_or_default().as_str();
    let mut envs = vec![(RENDERER_BACKEND_VAR.to_string(), backend.to_string())];
    if is_preview {
        envs.push((PREVIEW_VAR.to_string(), encode_flag(true).to_string()));
        envs.push((
            WORKSPACE_DIR_VAR.to_string(),
            workspace_root.display().to_string(),
        ));
        envs.push((
            TEST_TARGET_DIR_VAR.to_string(),
            telar_project::find_target_dir(workspace_root)
                .display()
                .to_string(),
        ));
    }
    if terminal {
        envs.push((TARGET_VAR.to_string(), Frontend::Tui.as_str().to_string()));
    }
    if config.dev.devtools == Some(false) {
        envs.push((DEVTOOLS_VAR.to_string(), encode_flag(false).to_string()));
    }
    if let Some(window) = &config.dev.window {
        envs.extend(
            dev_window_env(window)
                .into_iter()
                .map(|(var, value)| (var.to_string(), value)),
        );
    }
    envs.extend(extra);
    envs
}

pub(crate) fn run_hot_loop(mode: HotMode, opts: HotLoopOpts) -> ! {
    let HotLoopOpts {
        args,
        app_args,
        config,
        no_hot_reload,
        terminal,
        envs,
        workshop,
    } = opts;

    let (android, args) = split_android_flag(args);
    let (rest, forwarded) = split_app_args(args);
    let app_args = [forwarded, app_args].concat();
    let resolved = resolve_package(&rest).unwrap_or_else(|error| error.exit());
    let tooling_features: Vec<String> = devtools_feature(&resolved, &config)
        .into_iter()
        .chain(workshop_feature(&mode, &resolved))
        .collect();
    let tooling: Vec<&str> = tooling_features.iter().map(String::as_str).collect();
    let features = with_tooling(mode.features(), &tooling);
    let backend_value = config.backend.unwrap_or_default().as_str();
    let is_preview = mode.is_preview();

    if android {
        warn_if_tooling_unlocked(&rest, mode.features());
        // `cargo apk run --lib` crashes on UID parsing when launching; work around by doing build → adb install → adb shell am start manually.
        let mut build_args = rest.clone();
        for feature in &features {
            inject_feature(&mut build_args, feature);
        }
        build_apk(&resolved, &build_args, &config);
        android_install_and_launch(&rest, &config);
        std::process::exit(0);
    }

    let launch_envs = launch_envs(
        &config,
        &resolved.workspace_root,
        is_preview,
        terminal,
        envs,
    );

    let mut restart_build_args = vec!["build".to_string()];
    restart_build_args.extend(rest.clone());
    for feature in &features {
        inject_feature(&mut restart_build_args, feature);
    }
    with_json_messages(&mut restart_build_args);

    let workspace_root = resolved.workspace_root.clone();

    // Gated on the manifest rather than the built artifact: the dylib build differs in both RUSTFLAGS and generated sources, so running it for a package that can never produce one compiles the crate graph twice per `cargo telar dev` and leaves each half stale.
    let hot_reload = !no_hot_reload && resolved.produces_cdylib;
    if !no_hot_reload && !hot_reload {
        eprintln!(
            "[cargo-telar] Hot reload off: `{}` declares no `[lib] crate-type = [\"cdylib\", ..]`. Restarting the process on change instead.",
            resolved.name.clone()
        );
    }
    warn_if_tooling_unlocked(
        &rest,
        if hot_reload {
            mode.hot_features()
        } else {
            mode.features()
        },
    );

    let watched = match WatchSet::collect(&workspace_root) {
        Ok(watched) => watched,
        Err(e) => {
            eprintln!("[cargo-telar] error: {e}");
            drop(workshop);
            std::process::exit(1);
        }
    };
    let changes = match ChangeFeed::start(watched) {
        Ok(changes) => changes,
        Err(e) => {
            eprintln!("[cargo-telar] could not watch for changes: {e}");
            drop(workshop);
            std::process::exit(1);
        }
    };

    if hot_reload {
        let hot_features = with_tooling(mode.hot_features(), &tooling);
        let mut build_args = vec!["build".to_string()];
        build_args.extend(rest.clone());
        for feature in &hot_features {
            inject_feature(&mut build_args, feature);
        }
        with_json_messages(&mut build_args);
        let build_app = || {
            let mut build_cmd = Command::new("cargo");
            build_cmd
                .args(&build_args)
                // `telar`'s backend is resolved with `option_env!` and so is a tracked build input: omitting it would compile a different backend than the hot rebuilds.
                .env(RENDERER_BACKEND_VAR, backend_value);
            let (succeeded, report) = build_with_diagnostics(&mut build_cmd);
            succeeded.then_some(report)
        };
        eprintln!("[cargo-telar] Building...");
        let report = match build_app() {
            Some(report) => report,
            None => {
                eprintln!("[cargo-telar] Initial build failed. Watching for changes...");
                rebuild_until_built(&changes, || {
                    super::sources::prepare_rebuild().ok()?;
                    build_app()
                })
            }
        };

        let built = report.artifacts();
        let package_dir = resolved.package_dir.clone();
        let lib_path = artifacts::cdylib(built, &package_dir, DLL_EXTENSION);
        match (
            artifacts::binary(built, &package_dir, resolved.default_run.as_deref()),
            lib_path,
        ) {
            (Ok(bin_path), Some(lib_path)) => watch_and_hot_reload(
                make_lib_build_args(&rest, &hot_features),
                HotLaunch {
                    package_dir,
                    bin_path,
                    lib_path,
                    args: app_args,
                    envs: launch_envs,
                },
                HotChannel::bind(Editor::chosen(config.dev.editor.as_deref())),
                workshop,
                changes,
            ),
            (Err(e), _) => eprintln!(
                "[cargo-telar] Hot reload off: the build succeeded, but {e} Restarting the process on change instead."
            ),
            (Ok(_), None) => eprintln!(
                "[cargo-telar] Hot reload off: the build succeeded, but cargo reported no dynamic library for the package in {}. Restarting the process on change instead.",
                package_dir.display()
            ),
        }
    }

    // An app restarted on every change has no channel to hand a request on, so a later invocation is left to open a workshop of its own.
    drop(workshop);
    watch_and_run(
        restart_build_args,
        &resolved,
        RestartLaunch {
            args: app_args,
            envs: launch_envs,
        },
        changes,
    );
}

/// Rebuilds on every change until `rebuild` succeeds, so a session whose first build failed starts the app with hot reload once the error is fixed, instead of falling back to restarts for good.
fn rebuild_until_built<T>(
    changes: &ChangeFeed<impl WatchScope>,
    mut rebuild: impl FnMut() -> Option<T>,
) -> T {
    loop {
        changes.wait();
        changes.settle(DEBOUNCE);
        eprintln!("[cargo-telar] Change detected, rebuilding...");
        if let Some(built) = rebuild() {
            return built;
        }
        eprintln!("[cargo-telar] Build failed, waiting for changes...");
    }
}

#[cfg(test)]
#[path = "watch.test.rs"]
mod tests;
