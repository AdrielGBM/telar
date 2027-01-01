//! What a host and the guests it loads share beyond the contract `platform_core::guest` declares, since it reaches into stores and a draw list that crate does not link: [`GuestLibrary`], which drives any guest a host loaded and keeps what it was served; [`ServedServices`], the backends a host serves through the contract's [`HostServices`] table, and [`install_host_services`], which fills a guest's own stores with backends that ask the host through it; and [`LentFrames`], the frames a guest's instance lends.
//!
//! A guest links its own copy of every store here, of `platform-core`'s and of the shaper's font database, and each starts empty: without the table a guest copies to no clipboard, opens no link, keeps no preference past its unload, has no directories of its own, sets its text in faces the host does not draw it in, and starts its threads with its own std, which keeps its library mapped for as long as the host thread that started one lives. Nothing owned crosses: each request and answer is spelled into bytes the spelling side lends, and the host's backends stay behind `data`, which the guest never reads.

mod frames;
mod library;

pub use frames::LentFrames;
pub use library::GuestLibrary;

use std::ffi::c_void;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock, mpsc};

use platform_core::build_report::SourceSpot;
use platform_core::guest::{
    ArgShape, HostServices, HostThread, LentBytes, Reply, Service, TypeLayout, UpperServices, serve,
};
use platform_core::{AppId, LocationFormat};
use reactive_local::threads::{Joinable, Spawner};
use renderer_core::{ExclusiveFontsError, FontAsset, FontConfig, FontHost, FontSources};
use semantics_core::{RouteAddress, Uri};
use wire_core::{Wire, wire_struct};

use crate::app_paths::Installed;
use crate::dialogs::Reply as DialogReply;
use crate::{
    AppPathsProvider, Clipboard, ClipboardContent, FileDialog, FileDialogs, PickedFile,
    PreferenceStore, SourceOpener, UriOpener, app_paths,
};

type LoopWaker = Arc<dyn Fn() + Send + Sync>;

/// The backends a host serves its guests, as it had them installed when it loaded one, behind the [`HostServices`] table [`table`](Self::table) builds over them.
///
/// The host keeps it until the guest it was handed to is unloaded, or for the rest of the process when that guest's threads could not be joined, as [`GuestLibrary`] does: the guest's backends call into it from any of the guest's threads until then. Each entry runs the host's backend under [`shield`](platform_core::guest::shield), so a panic in one stops on this side and the guest reads it as no answer.
pub struct ServedServices {
    backends: Box<Backends>,
}

struct Backends {
    clipboard: Option<Arc<dyn Clipboard>>,
    uri_opener: Option<Arc<dyn UriOpener>>,
    source_opener: Option<Arc<dyn SourceOpener>>,
    file_dialogs: Option<Arc<dyn FileDialogs>>,
    preferences: Arc<dyn PreferenceStore>,
    app_paths: Option<Installed>,
    location_format: Option<LocationFormat>,
    asset_base: Option<String>,
    loop_waker: Option<LoopWaker>,
    fonts: Option<Arc<dyn FontHost>>,
}

impl ServedServices {
    /// What this side has installed, served as it is now. `fonts` is this side's font database for a guest's shaper to defer to, `renderer_text::fonts::served()` in a build that links the shaper; `None` where there is none, and for a guest that is this process's own, whose text already sets in the one database.
    pub fn installed(fonts: Option<Arc<dyn FontHost>>) -> Self {
        Self {
            backends: Box::new(Backends {
                clipboard: crate::clipboard(),
                uri_opener: crate::uri_opener(),
                source_opener: crate::source_opener(),
                file_dialogs: crate::file_dialogs(),
                preferences: crate::preference_store(),
                app_paths: app_paths::installed(),
                location_format: platform_core::installed_location_format(),
                asset_base: platform_core::asset_base(),
                loop_waker: platform_core::loop_waker(),
                fonts,
            }),
        }
    }

    /// The table a guest is handed, valid for as long as `self` lives; an entry is missing where this side has no such backend.
    pub fn table(&self) -> HostServices<UpperTable> {
        let backends = &*self.backends;
        HostServices {
            data: std::ptr::from_ref(backends).cast(),
            // Missing where the host reads it only as something is pasted, which is how the guest knows.
            clipboard_text: some(
                backends
                    .clipboard
                    .as_ref()
                    .is_some_and(|clipboard| clipboard.reads_on_demand()),
                clipboard_text,
            ),
            open_uri: some(backends.uri_opener.is_some(), open_uri),
            open_beside: some(backends.uri_opener.is_some(), open_beside),
            stored_preference: Some(stored_preference),
            store_preference: Some(store_preference),
            location_format: Some(location_format),
            asset_base: Some(asset_base),
            wake_loop: some(backends.loop_waker.is_some(), wake_loop),
            spawn_thread: Some(platform_core::guest::spawn_thread),
            join_thread: Some(platform_core::guest::join_thread),
            detach_thread: Some(platform_core::guest::detach_thread),
            upper: UpperTable {
                copy: some(backends.clipboard.is_some(), copy),
                open_files: some(backends.file_dialogs.is_some(), open_files),
                open_folder: some(backends.file_dialogs.is_some(), open_folder),
                save_file: some(backends.file_dialogs.is_some(), save_file),
                app_paths: Some(app_dirs),
                install_fonts: some(backends.fonts.is_some(), install_fonts),
                add_font_faces: some(backends.fonts.is_some(), add_font_faces),
                install_only_fonts: some(backends.fonts.is_some(), install_only_fonts),
                open_source: some(backends.source_opener.is_some(), open_source),
            },
        }
    }
}

fn some<Entry>(present: bool, entry: Entry) -> Option<Entry> {
    present.then_some(entry)
}

/// What installing only some faces answers: the sources then, or why they could not be the only ones; `None` where the host has no font database.
type OnlyFonts = Option<Result<FontSources, ExclusiveFontsError>>;

/// The services of [`HostServices`] whose values live above `platform-core`: what a copy carries, file dialogs, the app's name and directories, and the font database, each typed like the rest of the table.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct UpperTable {
    pub(crate) copy: Service<ClipboardContent, ()>,
    pub(crate) open_files: Service<(FileDialog, bool), Vec<PathBuf>>,
    pub(crate) open_folder: Service<FileDialog, Option<PathBuf>>,
    pub(crate) save_file: Service<(FileDialog, Vec<u8>), bool>,
    pub(crate) app_paths: Service<(), Option<AppDirs>>,
    pub(crate) install_fonts: Service<FontConfig, Option<FontSources>>,
    pub(crate) add_font_faces: Service<Vec<FontAsset>, Option<FontSources>>,
    pub(crate) install_only_fonts: Service<(Vec<FontAsset>, Vec<String>), OnlyFonts>,
    pub(crate) open_source: Service<SourceSpot, bool>,
}

impl UpperServices for UpperTable {
    const NONE: Self = Self {
        copy: None,
        open_files: None,
        open_folder: None,
        save_file: None,
        app_paths: None,
        install_fonts: None,
        add_font_faces: None,
        install_only_fonts: None,
        open_source: None,
    };
    const LAYOUT: TypeLayout = platform_core::type_layout!(UpperTable {
        copy,
        open_files,
        open_folder,
        save_file,
        app_paths,
        install_fonts,
        add_font_faces,
        install_only_fonts,
        open_source,
    });
}

impl ArgShape for UpperTable {
    const ARG_SHAPE: u64 = <Self as UpperServices>::LAYOUT.shape;
}

unsafe extern "C" fn clipboard_text(
    data: *const c_void,
    request: LentBytes<()>,
    reply: Reply<Option<String>>,
) {
    unsafe {
        serve(data, request, reply, |host: &Backends, ()| {
            host.clipboard
                .as_ref()
                .and_then(|clipboard| clipboard.text())
        })
    }
}

unsafe extern "C" fn copy(
    data: *const c_void,
    request: LentBytes<ClipboardContent>,
    reply: Reply<()>,
) {
    unsafe {
        serve(
            data,
            request,
            reply,
            |host: &Backends, content: ClipboardContent| {
                if let Some(clipboard) = &host.clipboard {
                    clipboard.put(&content);
                }
            },
        )
    }
}

unsafe extern "C" fn open_uri(data: *const c_void, request: LentBytes<Uri>, reply: Reply<bool>) {
    unsafe {
        serve(data, request, reply, |host: &Backends, uri: Uri| {
            host.uri_opener
                .as_ref()
                .is_some_and(|opener| opener.open(&uri))
        })
    }
}

unsafe extern "C" fn open_source(
    data: *const c_void,
    request: LentBytes<SourceSpot>,
    reply: Reply<bool>,
) {
    unsafe {
        serve(data, request, reply, |host: &Backends, spot: SourceSpot| {
            host.source_opener
                .as_ref()
                .is_some_and(|opener| opener.open(&spot))
        })
    }
}

unsafe extern "C" fn open_beside(
    data: *const c_void,
    request: LentBytes<RouteAddress>,
    reply: Reply<bool>,
) {
    unsafe {
        serve(
            data,
            request,
            reply,
            |host: &Backends, address: RouteAddress| {
                host.uri_opener
                    .as_ref()
                    .is_some_and(|opener| opener.open_beside(&address))
            },
        )
    }
}

unsafe extern "C" fn open_files(
    data: *const c_void,
    request: LentBytes<(FileDialog, bool)>,
    reply: Reply<Vec<PathBuf>>,
) {
    unsafe {
        serve(
            data,
            request,
            reply,
            |host: &Backends, (dialog, multiple): (FileDialog, bool)| {
                host.file_dialogs.as_ref().map_or_else(Vec::new, |dialogs| {
                    wait_for(|reply| dialogs.open(dialog, multiple, reply))
                        .unwrap_or_default()
                        .iter()
                        .filter_map(|file| file.path().map(Path::to_path_buf))
                        .collect()
                })
            },
        )
    }
}

unsafe extern "C" fn open_folder(
    data: *const c_void,
    request: LentBytes<FileDialog>,
    reply: Reply<Option<PathBuf>>,
) {
    unsafe {
        serve(
            data,
            request,
            reply,
            |host: &Backends, dialog: FileDialog| {
                let dialogs = host.file_dialogs.as_ref()?;
                wait_for(|reply| dialogs.open_folder(dialog, reply)).flatten()
            },
        )
    }
}

unsafe extern "C" fn save_file(
    data: *const c_void,
    request: LentBytes<(FileDialog, Vec<u8>)>,
    reply: Reply<bool>,
) {
    unsafe {
        serve(
            data,
            request,
            reply,
            |host: &Backends, (dialog, contents): (FileDialog, Vec<u8>)| {
                host.file_dialogs.as_ref().is_some_and(|dialogs| {
                    wait_for(|reply| dialogs.save(dialog, contents, reply)).unwrap_or(false)
                })
            },
        )
    }
}

/// Asks a backend that answers through a reply and waits here for it: the guest asks on a worker of its own, which may block, and its request is answered when the call returns. `None` when the backend dropped the reply unanswered.
fn wait_for<T: Send + 'static>(ask: impl FnOnce(DialogReply<T>)) -> Option<T> {
    let (answered, answer) = mpsc::channel();
    ask(Box::new(move |value| {
        let _ = answered.send(value);
    }));
    answer.recv().ok()
}

unsafe extern "C" fn stored_preference(
    data: *const c_void,
    request: LentBytes<String>,
    reply: Reply<Option<String>>,
) {
    unsafe {
        serve(data, request, reply, |host: &Backends, key: String| {
            host.preferences.get(&key)
        })
    }
}

unsafe extern "C" fn store_preference(
    data: *const c_void,
    request: LentBytes<(String, Option<String>)>,
    reply: Reply<()>,
) {
    unsafe {
        serve(
            data,
            request,
            reply,
            |host: &Backends, (key, value): (String, Option<String>)| {
                host.preferences.set(&key, value.as_deref());
            },
        )
    }
}

unsafe extern "C" fn app_dirs(
    data: *const c_void,
    request: LentBytes<()>,
    reply: Reply<Option<AppDirs>>,
) {
    unsafe {
        serve(data, request, reply, |host: &Backends, ()| {
            host.app_paths.as_ref().map(AppDirs::of)
        })
    }
}

unsafe extern "C" fn location_format(
    data: *const c_void,
    request: LentBytes<()>,
    reply: Reply<Option<LocationFormat>>,
) {
    unsafe {
        serve(data, request, reply, |host: &Backends, ()| {
            host.location_format.clone()
        })
    }
}

unsafe extern "C" fn asset_base(
    data: *const c_void,
    request: LentBytes<()>,
    reply: Reply<Option<String>>,
) {
    unsafe {
        serve(data, request, reply, |host: &Backends, ()| {
            host.asset_base.clone()
        })
    }
}

unsafe extern "C" fn wake_loop(data: *const c_void, request: LentBytes<()>, reply: Reply<()>) {
    unsafe {
        serve(data, request, reply, |host: &Backends, ()| {
            if let Some(wake) = &host.loop_waker {
                wake();
            }
        })
    }
}

unsafe extern "C" fn install_fonts(
    data: *const c_void,
    request: LentBytes<FontConfig>,
    reply: Reply<Option<FontSources>>,
) {
    unsafe {
        serve(
            data,
            request,
            reply,
            |host: &Backends, config: FontConfig| {
                host.fonts.as_ref().and_then(|fonts| fonts.install(config))
            },
        )
    }
}

unsafe extern "C" fn add_font_faces(
    data: *const c_void,
    request: LentBytes<Vec<FontAsset>>,
    reply: Reply<Option<FontSources>>,
) {
    unsafe {
        serve(
            data,
            request,
            reply,
            |host: &Backends, faces: Vec<FontAsset>| {
                host.fonts.as_ref().and_then(|fonts| fonts.add_faces(faces))
            },
        )
    }
}

unsafe extern "C" fn install_only_fonts(
    data: *const c_void,
    request: LentBytes<(Vec<FontAsset>, Vec<String>)>,
    reply: Reply<OnlyFonts>,
) {
    unsafe {
        serve(
            data,
            request,
            reply,
            |host: &Backends, (faces, families): (Vec<FontAsset>, Vec<String>)| {
                host.fonts
                    .as_ref()
                    .and_then(|fonts| fonts.install_only(faces, families))
            },
        )
    }
}

/// The host's app name and the directories its provider answered, read once: a guest nests its own under the same name, so both keep their files in one place.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct AppDirs {
    name: String,
    system_id: Option<AppId>,
    config: Option<PathBuf>,
    data: Option<PathBuf>,
    cache: Option<PathBuf>,
    state: Option<PathBuf>,
    runtime: Option<PathBuf>,
    system_fonts: Option<PathBuf>,
    sans_serif_candidates: Vec<String>,
}

wire_struct!(AppDirs {
    name,
    system_id,
    config,
    data,
    cache,
    state,
    runtime,
    system_fonts,
    sans_serif_candidates
});

impl AppDirs {
    fn of(installed: &Installed) -> Self {
        let provider = installed.provider.as_ref();
        Self {
            name: installed.name.clone(),
            system_id: installed.system_id().cloned(),
            config: provider.config_dir(),
            data: provider.data_dir(),
            cache: provider.cache_dir(),
            state: provider.state_dir(),
            runtime: provider.runtime_dir(),
            system_fonts: provider.system_fonts_dir(),
            sans_serif_candidates: provider.sans_serif_candidates(),
        }
    }
}

impl AppPathsProvider for AppDirs {
    fn config_dir(&self) -> Option<PathBuf> {
        self.config.clone()
    }

    fn data_dir(&self) -> Option<PathBuf> {
        self.data.clone()
    }

    fn cache_dir(&self) -> Option<PathBuf> {
        self.cache.clone()
    }

    fn reaches_system(&self) -> bool {
        self.system_id.is_some()
    }

    fn state_dir(&self) -> Option<PathBuf> {
        self.state.clone()
    }

    fn runtime_dir(&self) -> Option<PathBuf> {
        self.runtime.clone()
    }

    fn system_fonts_dir(&self) -> Option<PathBuf> {
        self.system_fonts.clone()
    }

    fn sans_serif_candidates(&self) -> Vec<String> {
        self.sans_serif_candidates.clone()
    }
}

/// The table as a guest holds it, shared by every backend [`install_host_services`] makes of it and freed with the last of them.
struct Host(HostServices<UpperTable>);

impl Host {
    fn ask<Request: Wire, Answer: Wire>(
        &self,
        entry: fn(&HostServices<UpperTable>) -> Service<Request, Answer>,
        request: &Request,
    ) -> Option<Answer> {
        // The table came through `install_host_services`, whose caller vouched that the host keeps it until this copy is unloaded, and every backend holding this is freed by then.
        unsafe { self.0.ask(entry(&self.0), request) }
    }
}

/// The table every thread of a guest's is started through, kept as the plain data it is: what [`install_host_services`] routes this copy's spawns to holds nothing the host's unload has to free, so a thread started while the guest is being released still starts on the host.
struct HostThreads(RwLock<Option<HostServices<UpperTable>>>);

static HOST_THREADS: HostThreads = HostThreads(RwLock::new(None));

// Each body goes to the host's `spawn_thread`, which runs it once or answers that it never will, and is dropped here then; joining waits on the host's own handle.
unsafe impl Spawner for HostThreads {
    fn spawn(&self, name: String, main: Box<dyn FnOnce() + Send>) -> io::Result<Box<dyn Joinable>> {
        let table = self
            .0
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .unwrap_or(HostServices::NONE);
        // The table came through `install_host_services`, whose caller vouched that the host keeps it until this copy is unloaded, and every thread this copy started is joined or let go by then.
        let thread = unsafe { HostThread::start(&table, &name, main) }
            .ok_or_else(|| io::Error::other("the host could not start the thread"))?;
        Ok(Box::new(OnHost {
            table,
            thread: Some(thread),
        }))
    }
}

/// A thread the host started for this copy, handed back to it exactly once: joined, or let go when dropped unjoined.
struct OnHost {
    table: HostServices<UpperTable>,
    thread: Option<HostThread>,
}

impl Joinable for OnHost {
    fn join(mut self: Box<Self>) {
        if let Some(thread) = self.thread.take() {
            unsafe { thread.join(&self.table) }
        }
    }
}

impl Drop for OnHost {
    fn drop(&mut self) {
        if let Some(thread) = self.thread.take() {
            unsafe { thread.detach(&self.table) }
        }
    }
}

struct HostClipboard(Arc<Host>);

impl Clipboard for HostClipboard {
    fn text(&self) -> Option<String> {
        self.0.ask(|table| table.clipboard_text, &()).flatten()
    }

    fn reads_on_demand(&self) -> bool {
        self.0.0.clipboard_text.is_some()
    }

    fn put(&self, content: &ClipboardContent) {
        self.0.ask(|table| table.upper.copy, content);
    }
}

struct HostUriOpener(Arc<Host>);

impl UriOpener for HostUriOpener {
    fn open(&self, uri: &Uri) -> bool {
        self.0.ask(|table| table.open_uri, uri).unwrap_or(false)
    }

    fn open_beside(&self, address: &RouteAddress) -> bool {
        self.0
            .ask(|table| table.open_beside, address)
            .unwrap_or(false)
    }
}

struct HostSourceOpener(Arc<Host>);

impl SourceOpener for HostSourceOpener {
    fn open(&self, spot: &SourceSpot) -> bool {
        self.0
            .ask(|table| table.upper.open_source, spot)
            .unwrap_or(false)
    }
}

struct HostFileDialogs(Arc<Host>);

impl FileDialogs for HostFileDialogs {
    fn open(&self, request: FileDialog, multiple: bool, reply: DialogReply<Vec<PickedFile>>) {
        let paths = self
            .0
            .ask(|table| table.upper.open_files, &(request, multiple))
            .unwrap_or_default();
        reply(paths.into_iter().map(PickedFile::from_path).collect());
    }

    fn open_folder(&self, request: FileDialog, reply: DialogReply<Option<PathBuf>>) {
        reply(
            self.0
                .ask(|table| table.upper.open_folder, &request)
                .flatten(),
        );
    }

    fn save(&self, request: FileDialog, contents: Vec<u8>, reply: DialogReply<bool>) {
        reply(
            self.0
                .ask(|table| table.upper.save_file, &(request, contents))
                .unwrap_or(false),
        );
    }
}

struct HostPreferenceStore(Arc<Host>);

impl PreferenceStore for HostPreferenceStore {
    fn get(&self, key: &str) -> Option<String> {
        self.0
            .ask(|table| table.stored_preference, &key.to_owned())
            .flatten()
    }

    fn set(&self, key: &str, value: Option<&str>) {
        self.0.ask(
            |table| table.store_preference,
            &(key.to_owned(), value.map(str::to_owned)),
        );
    }
}

struct HostFonts(Arc<Host>);

impl FontHost for HostFonts {
    fn install(&self, config: FontConfig) -> Option<FontSources> {
        self.0
            .ask(|table| table.upper.install_fonts, &config)
            .flatten()
    }

    fn add_faces(&self, faces: Vec<FontAsset>) -> Option<FontSources> {
        self.0
            .ask(|table| table.upper.add_font_faces, &faces)
            .flatten()
    }

    fn install_only(
        &self,
        faces: Vec<FontAsset>,
        families: Vec<String>,
    ) -> Option<Result<FontSources, ExclusiveFontsError>> {
        self.0
            .ask(|table| table.upper.install_only_fonts, &(faces, families))
            .flatten()
    }
}

/// Installs, in this copy's own stores, a backend per entry `table` has, each asking the host through it, and the values the host serves: its app name, id and directories, location format and asset base. A store whose entry is missing keeps what this copy had. Every thread this copy's runtime starts from then on (`reactive_local::threads`) is started by the host, with its own std.
///
/// Answers with the host's font database, as a [`FontHost`] this copy's shaper is to defer to (`renderer_text::fonts::defer_to`), or `None` where the host serves none: the shaper is the one store this crate cannot reach.
///
/// What it installs is freed when the host unloads this copy, through the stores' own release, since each is a static of this copy that registered one when it was filled.
///
/// # Safety
///
/// `table` must be a host's [`ServedServices::table`], and the host must keep that [`ServedServices`] until it has unloaded this copy. Call it after the guest's `loaded` entry has run, so what it installs is released before the library is unmapped.
pub unsafe fn install_host_services(table: HostServices<UpperTable>) -> Option<Arc<dyn FontHost>> {
    let host = Arc::new(Host(table));
    if table.upper.copy.is_some() {
        crate::set_clipboard(Arc::new(HostClipboard(host.clone())));
    }
    if table.open_uri.is_some() {
        crate::set_uri_opener(Arc::new(HostUriOpener(host.clone())));
    }
    if table.upper.open_source.is_some() {
        crate::set_source_opener(Arc::new(HostSourceOpener(host.clone())));
    }
    if table.upper.open_files.is_some() {
        crate::set_file_dialogs(Arc::new(HostFileDialogs(host.clone())));
    }
    if table.stored_preference.is_some() {
        crate::set_preference_store(Arc::new(HostPreferenceStore(host.clone())));
    }
    if let Some(dirs) = host.ask(|table| table.upper.app_paths, &()).flatten() {
        app_paths::install(dirs.name.clone(), dirs.system_id.clone(), Arc::new(dirs));
    }
    if let Some(format) = host.ask(|table| table.location_format, &()).flatten() {
        platform_core::set_location_format(format);
    }
    if let Some(base) = host.ask(|table| table.asset_base, &()).flatten() {
        platform_core::set_asset_base(&base);
    }
    if table.spawn_thread.is_some() && table.join_thread.is_some() && table.detach_thread.is_some()
    {
        *HOST_THREADS
            .0
            .write()
            .unwrap_or_else(PoisonError::into_inner) = Some(table);
        reactive_local::threads::set_spawner(&HOST_THREADS);
    }
    if table.wake_loop.is_some() {
        let waker = host.clone();
        platform_core::set_loop_waker(Arc::new(move || {
            waker.ask(|table| table.wake_loop, &());
        }));
    }
    table
        .upper
        .install_fonts
        .is_some()
        .then(|| Arc::new(HostFonts(host)) as Arc<dyn FontHost>)
}

#[cfg(test)]
#[path = "guest.test.rs"]
mod tests;
