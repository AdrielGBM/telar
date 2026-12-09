//! The running workshop's channel: how a later `cargo telar preview`, or the editor, reaches the workshop a session already runs for the package, instead of opening a second one.
//!
//! The session that runs a workshop in a window listens on a loopback port from the moment it starts, before anything is built, and writes it to `<workspace>/.telar/workshop/<package>.channel` with an id drawn for the session. A connection opens with a hello naming the id the file named, which the session answers with its own; then a request is one line, `goto:<location>` or `focus`, answered `ok` once the session has taken it. What arrives before the workshop is up waits for it, and a later location replaces one still waiting. Anything else — no file, a port nobody listens on, a listener that answers with another id, with something else or not at all — means no workshop is running: the invocation removes the file if it still names the session it read there, and opens one.
//!
//! The session serving the workshop as a page is reached in a browser instead. Before it builds anything it claims `<package>.server` by locking `<package>.server.lock` for as long as it runs, and writes `starting <pid>` there, then its address once it serves, which answers for as long as the page is served. A later invocation that finds the lock held says where that session serves, or that it is starting, instead of starting a second one. Both files naming a session are removed when it ends, interrupted or not; one that is killed outright leaves its pid for the editor to find dead, and its lock released.

use std::fs::{File, OpenOptions, TryLockError};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
#[cfg(test)]
use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use telar_project::protocol::{
    HotEvent, ServerFile, WorkshopChannelFile, WorkshopSession, parse_server_file,
    preview_location, starting_server_line,
};

use super::interrupt::{TakenBackOnInterrupt, take_back_on_interrupt};

const ANSWER_TIMEOUT: Duration = Duration::from_secs(2);
/// How many connections the session answers at once. One past them is closed unanswered, so a flood of connections cannot spend the session's threads.
const CONNECTION_LIMIT: usize = 16;
/// The longest line either end of the channel reads, so a process that took over a stale port cannot hold a client reading forever.
const LINE_LIMIT: u64 = 64 * 1024;
const ACCEPTED: &str = "ok";
const REFUSED: &str = "no";

/// What `cargo telar preview <target>` asks the workshop to open: a link it copied, which already is a location, or a preview's id.
pub(crate) fn location_of(target: &str) -> String {
    if is_preview_id(target) {
        preview_location(target)
    } else {
        target.to_string()
    }
}

/// Whether `target` is a preview's id rather than a copied link.
pub(crate) fn is_preview_id(target: &str) -> bool {
    !target.starts_with('/')
}

/// Asks the workshop the channel at `file` names to open `location`, and answers whether it took the request.
pub(crate) fn goto(file: &Path, location: &str) -> bool {
    request(file, &HotEvent::Goto(location.to_owned()))
}

/// Asks the workshop the channel at `file` names to bring its window forward, and answers whether it took the request.
pub(crate) fn focus(file: &Path) -> bool {
    request(file, &HotEvent::Focus)
}

/// Sends `event` to the session the channel at `file` names. A file left behind by a session that is gone is removed.
fn request(file: &Path, event: &HotEvent) -> bool {
    let Some(named) = read_channel_file(file) else {
        return false;
    };
    let Ok(line) = event.line() else {
        return false;
    };
    match greet(&named) {
        Some(session) => ask(session, &line),
        None => {
            retire(file, &named.session);
            false
        }
    }
}

fn read_channel_file(file: &Path) -> Option<WorkshopChannelFile> {
    WorkshopChannelFile::parse(&std::fs::read_to_string(file).ok()?)
}

/// A connection to the session `named` names, once it has answered the hello with its own id. `None` when nothing listens on its port, or what does answers otherwise or not in time: the file was left by a session that is gone.
fn greet(named: &WorkshopChannelFile) -> Option<BufReader<Connection>> {
    let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, named.port)).ok()?;
    let mut session = BufReader::new(Connection::new(stream));
    writeln!(session.get_mut(), "{}", named.session.hello_line()).ok()?;
    let answer = read_line(&mut session)?;
    (WorkshopSession::from_hello(&answer).as_ref() == Some(&named.session)).then_some(session)
}

fn ask(mut session: BufReader<Connection>, line: &str) -> bool {
    writeln!(session.get_mut(), "{line}").is_ok()
        && read_line(&mut session).is_some_and(|answer| answer == ACCEPTED)
}

/// One connection of the channel, which reads nothing once [`ANSWER_TIMEOUT`] has passed since it opened: a peer that trickles bytes holds it no longer than one that stays silent.
struct Connection {
    stream: TcpStream,
    deadline: Instant,
}

impl Connection {
    fn new(stream: TcpStream) -> Self {
        Self {
            stream,
            deadline: Instant::now() + ANSWER_TIMEOUT,
        }
    }
}

impl Read for Connection {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let left = self.deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        self.stream.set_read_timeout(Some(left))?;
        self.stream.read(buf)
    }
}

impl Write for Connection {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.stream.write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.stream.flush()
    }
}

/// One whole line of at most [`LINE_LIMIT`] bytes without its line break, or `None` when the peer closes, fails, goes quiet or runs past the limit first.
fn read_line(reader: &mut BufReader<Connection>) -> Option<String> {
    let mut line = String::new();
    reader.by_ref().take(LINE_LIMIT).read_line(&mut line).ok()?;
    let line = line.strip_suffix('\n')?;
    Some(line.strip_suffix('\r').unwrap_or(line).to_owned())
}

/// Removes the channel file at `file` if it still names `session`, and leaves one a later session wrote.
fn retire(file: &Path, session: &WorkshopSession) {
    let Ok(_lock) = lock_channel_file(file) else {
        return;
    };
    if read_channel_file(file).is_some_and(|named| named.session == *session) {
        let _ = std::fs::remove_file(file);
    }
}

/// Writes `named` to the channel file at `file`, replacing whatever it held in one step.
fn publish(file: &Path, named: &WorkshopChannelFile) -> std::io::Result<()> {
    let _lock = lock_channel_file(file)?;
    telar_project::write_if_changed_atomic(file, &named.text())
}

/// The lock every write and removal of the channel file at `file` holds, so a removal that read a stale session cannot remove what a new session writes before it removes. Released when the returned file closes, or by the system when the process ends.
fn lock_channel_file(file: &Path) -> std::io::Result<File> {
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(file.with_extension("channel.lock"))?;
    lock.lock()?;
    Ok(lock)
}

fn draw_session() -> Option<WorkshopSession> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).ok()?;
    Some(WorkshopSession::from_bytes(bytes))
}

fn is_request(event: &HotEvent) -> bool {
    matches!(event, HotEvent::Goto(_) | HotEvent::Focus)
}

/// The request to hand the workshop once it can take one, after `event` arrives with `waiting` not yet handed over: the newer, except that a `focus` does not replace a location, which brings the window forward too.
pub(crate) fn supersede(waiting: Option<HotEvent>, event: HotEvent) -> Option<HotEvent> {
    match waiting {
        Some(waiting) if event == HotEvent::Focus => Some(waiting),
        _ => Some(event),
    }
}

/// The listening half, held by the session running a workshop in a window. Requests are answered on threads of their own, so one sent while the session is still building is taken rather than left to time out, and each connection apart from the others, so one that stays silent holds up no other. Dropping it removes the file that names the port while that file still names this session, and so does an interruption.
pub(crate) struct WorkshopChannel {
    requests: mpsc::Receiver<HotEvent>,
    file: PathBuf,
    session: WorkshopSession,
    _taken_back: TakenBackOnInterrupt,
}

impl WorkshopChannel {
    /// Listens on a free loopback port and names it and a session drawn for this one in `file`. `None` when any of that fails: the workshop runs on, and a later invocation opens a window of its own.
    pub(crate) fn open(file: PathBuf) -> Option<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
        let port = listener.local_addr().ok()?.port();
        std::fs::create_dir_all(file.parent()?).ok()?;
        let session = draw_session()?;
        let (taken, requests) = mpsc::channel();
        let (left, ours) = (file.clone(), session.clone());
        let taken_back = take_back_on_interrupt(move || retire(&left, &ours));
        let channel = Self {
            requests,
            file,
            session,
            _taken_back: taken_back,
        };
        let named = WorkshopChannelFile {
            port,
            session: channel.session.clone(),
        };
        publish(&channel.file, &named).ok()?;
        std::thread::Builder::new()
            .name("telar-workshop-channel".to_string())
            .spawn(move || listen(listener, named.session, taken))
            .ok()?;
        Some(channel)
    }

    /// `waiting` with every request taken since folded in by [`supersede`]. Never blocks.
    pub(crate) fn take(&self, waiting: Option<HotEvent>) -> Option<HotEvent> {
        self.requests.try_iter().fold(waiting, supersede)
    }
}

/// Answers each connection to `listener` on a thread of its own, at most [`CONNECTION_LIMIT`] at once, until one finds the session no longer taking requests.
fn listen(listener: TcpListener, session: WorkshopSession, taken: mpsc::Sender<HotEvent>) {
    let answering = Arc::new(AtomicUsize::new(0));
    let stopped = Arc::new(AtomicBool::new(false));
    for stream in listener.incoming().flatten() {
        if stopped.load(Ordering::Relaxed) {
            return;
        }
        let Some(slot) = AnsweringSlot::take(&answering) else {
            continue;
        };
        let (session, taken, stopped) = (session.clone(), taken.clone(), stopped.clone());
        let _ = std::thread::Builder::new()
            .name("telar-workshop-request".to_string())
            .spawn(move || {
                let _slot = slot;
                if !answer(stream, &session, &taken) {
                    stopped.store(true, Ordering::Relaxed);
                }
            });
    }
}

/// One of the [`CONNECTION_LIMIT`] connections answered at once, given back when dropped.
struct AnsweringSlot(Arc<AtomicUsize>);

impl AnsweringSlot {
    fn take(answering: &Arc<AtomicUsize>) -> Option<Self> {
        answering
            .try_update(Ordering::AcqRel, Ordering::Acquire, |held| {
                (held < CONNECTION_LIMIT).then_some(held + 1)
            })
            .ok()
            .map(|_| Self(answering.clone()))
    }
}

impl Drop for AnsweringSlot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Answers a hello on `stream` with `session`, then reads one request, passes it to `taken` and answers whether it was. A connection that opens with anything else is closed unanswered. `false` once the session has stopped taking requests.
fn answer(stream: TcpStream, session: &WorkshopSession, taken: &mpsc::Sender<HotEvent>) -> bool {
    let mut client = BufReader::new(Connection::new(stream));
    let greeted = read_line(&mut client)
        .and_then(|hello| WorkshopSession::from_hello(&hello))
        .is_some();
    if !greeted || writeln!(client.get_mut(), "{}", session.hello_line()).is_err() {
        return true;
    }
    let Some(line) = read_line(&mut client) else {
        return true;
    };
    let (accepted, open) = match HotEvent::parse(&line).filter(is_request) {
        Some(event) => match taken.send(event) {
            Ok(()) => (true, true),
            Err(_) => (false, false),
        },
        None => (false, true),
    };
    let _ = writeln!(
        client.get_mut(),
        "{}",
        if accepted { ACCEPTED } else { REFUSED }
    );
    open
}

impl Drop for WorkshopChannel {
    fn drop(&mut self) {
        retire(&self.file, &self.session);
    }
}

/// The hold a session serving the workshop as a page has on the package's server file, from before it builds anything until it ends: no other session serves the package's workshop meanwhile. Dropping it removes the file, and an interruption removes it too.
pub(crate) struct ServerClaim {
    file: PathBuf,
    _lock: Option<File>,
    _taken_back: TakenBackOnInterrupt,
}

/// The live session another one found serving the package's workshop as a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ServedElsewhere {
    /// Serving at this address.
    Serving(String),
    /// Still building, as process `pid` once its file names it.
    Starting { pid: Option<u32> },
}

impl ServerClaim {
    /// Claims `file` for this session and marks it starting, or says which live session holds it. Where no lock can be taken at all, the session runs on unguarded rather than not at all.
    pub(crate) fn claim(file: &Path) -> Result<Self, ServedElsewhere> {
        let lock = match lock_server_file(file) {
            Ok(lock) => lock,
            Err(TryLockError::WouldBlock) => return Err(held_by(file)),
            Err(TryLockError::Error(_)) => None,
        };
        let left = file.to_path_buf();
        let taken_back = take_back_on_interrupt(move || {
            let _ = std::fs::remove_file(left);
        });
        if let Some(dir) = file.parent()
            && std::fs::create_dir_all(dir).is_ok()
        {
            let line = starting_server_line(std::process::id());
            let _ = telar_project::write_if_changed_atomic(file, &format!("{line}\n"));
        }
        Ok(Self {
            file: file.to_path_buf(),
            _lock: lock,
            _taken_back: taken_back,
        })
    }

    /// Names `address` in the file once the session serves the workshop there. Every other server file naming the same address is removed: the session could only listen there because nothing else does, so those were left by sessions that are gone.
    pub(crate) fn serve(&self, address: &str) {
        let Some(dir) = self.file.parent() else {
            return;
        };
        let stale = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                *path != self.file && path.extension().is_some_and(|ext| ext == "server")
            })
            .filter(|path| {
                std::fs::read_to_string(path).is_ok_and(|named| named.trim() == address)
            });
        for path in stale {
            let _ = std::fs::remove_file(path);
        }
        let _ = telar_project::write_if_changed_atomic(&self.file, &format!("{address}\n"));
    }
}

impl Drop for ServerClaim {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.file);
    }
}

/// Locks the file guarding the server file at `file`, held for as long as the returned file is open and released by the system when the process ends, however it ends. `Ok(None)` where no lock file can be made.
fn lock_server_file(file: &Path) -> Result<Option<File>, TryLockError> {
    let opened = file
        .parent()
        .filter(|dir| std::fs::create_dir_all(dir).is_ok())
        .and_then(|_| {
            OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .open(file.with_extension("server.lock"))
                .ok()
        });
    let Some(lock) = opened else {
        return Ok(None);
    };
    lock.try_lock()?;
    Ok(Some(lock))
}

/// What the server file at `file` says of the live session holding its lock. An address that does not answer is one that session has not overwritten yet, or is about to serve.
fn held_by(file: &Path) -> ServedElsewhere {
    let named = std::fs::read_to_string(file)
        .ok()
        .and_then(|text| parse_server_file(&text));
    match named {
        Some(ServerFile::Serving(address)) if answers(&address) => {
            ServedElsewhere::Serving(address)
        }
        Some(ServerFile::Starting { pid }) => ServedElsewhere::Starting { pid: Some(pid) },
        _ => ServedElsewhere::Starting { pid: None },
    }
}

/// Whether a server at `address`, an `http://` address on this machine, answers the build counter every page served for development polls.
fn answers(address: &str) -> bool {
    let Some(port) = address
        .strip_prefix("http://")
        .and_then(|rest| rest.split('/').next())
        .and_then(|authority| authority.rsplit_once(':'))
        .and_then(|(_, port)| port.parse::<u16>().ok())
    else {
        return false;
    };
    let at = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let Ok(mut stream) = TcpStream::connect_timeout(&at, ANSWER_TIMEOUT) else {
        return false;
    };
    if stream.set_read_timeout(Some(ANSWER_TIMEOUT)).is_err()
        || stream
            .write_all(b"GET /telar-build HTTP/1.1\r\nhost: localhost\r\nconnection: close\r\n\r\n")
            .is_err()
    {
        return false;
    }
    let mut status = [0; 12];
    stream.read_exact(&mut status).is_ok() && status.ends_with(b" 200")
}

#[cfg(test)]
#[path = "workshop_channel.test.rs"]
mod tests;

/// A child forked while a lock is held keeps it until it execs, so a test that expects a lock to be free again takes the read side and every test that starts a process takes the write side.
#[cfg(test)]
pub(crate) static CHILD_PROCESSES: RwLock<()> = RwLock::new(());
