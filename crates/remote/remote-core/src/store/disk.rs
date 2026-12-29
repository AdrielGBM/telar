//! [`DiskCache`]: bytes kept in a directory, so another run of the application finds them.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::SystemTime;

use reactive_core::{Canceled, run_on_worker, wall_now};
use sha2::{Digest, Sha256};

use super::{ByteStore, LASTING_BUDGET_BYTES, StoreKey};
use crate::LocalFuture;

/// What every record begins with, which nothing else in the directory does.
const MARK: &[u8; 4] = b"tlr1";

/// A [`ByteStore`] in a directory, one file to a record, for what is worth finding again the next time the application runs. It holds up to a budget, 64 MiB by default, and lets go first of what was read longest ago.
///
/// Create it under a directory the system means for what can be lost, which `telar::paths::cache()` answers. It is made as something is first written. Two applications, or two runs of one, may share it.
///
/// It is not there in a browser, which has no directory to write to: `BrowserCache` is.
#[derive(Clone)]
pub struct DiskCache(Arc<Disk>);

struct Disk {
    root: PathBuf,
    budget: u64,
    /// How many bytes the directory holds, as far as this process knows, `None` until it is counted. Held while a file changes, so two workers never make room at once.
    size: Mutex<Option<u64>>,
    /// The keys with a change on its way to a worker, each with the last one done to it.
    changing: Mutex<HashMap<StoreKey, Weak<AtomicU64>>>,
    asked: AtomicU64,
    has_warned: AtomicBool,
}

/// Something written or removed, numbered as it is asked for, since the worker one is handed to may be slower than that of the next.
struct Change {
    number: u64,
    last_done: Arc<AtomicU64>,
}

impl Change {
    /// Counts it as done. Answers whether one asked for after it was done before, which then stands.
    fn is_outdone(&self) -> bool {
        self.last_done.fetch_max(self.number, Ordering::Relaxed) > self.number
    }
}

impl DiskCache {
    /// A cache in the directory `root`.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self::of(root.into(), LASTING_BUDGET_BYTES)
    }

    /// The same directory, holding at most `bytes`.
    pub fn with_budget(self, bytes: u64) -> Self {
        Self::of(self.0.root.clone(), bytes)
    }

    fn of(root: PathBuf, budget: u64) -> Self {
        Self(Arc::new(Disk {
            root,
            budget,
            size: Mutex::new(None),
            changing: Mutex::default(),
            asked: AtomicU64::new(0),
            has_warned: AtomicBool::new(false),
        }))
    }

    /// The directory it writes in.
    pub fn root(&self) -> &Path {
        &self.0.root
    }

    fn on_worker<T: Send + 'static>(
        &self,
        fallback: T,
        work: impl FnOnce(&Disk) -> io::Result<T> + Send + 'static,
    ) -> LocalFuture<T> {
        let disk = Arc::clone(&self.0);
        let work = move |_: &Canceled| {
            work(&disk).unwrap_or_else(|error| {
                disk.warn(&error);
                fallback
            })
        };
        Box::pin(async { run_on_worker(work).await })
    }
}

impl ByteStore for DiskCache {
    fn read(&self, key: &StoreKey) -> LocalFuture<Option<Vec<u8>>> {
        let (key, now) = (key.clone(), wall_now());
        self.on_worker(None, move |disk| disk.read(&key, now))
    }

    fn write(&self, key: &StoreKey, bytes: Vec<u8>) -> LocalFuture<()> {
        let (change, key, now) = (self.0.change(key), key.clone(), wall_now());
        self.on_worker((), move |disk| disk.write(&change, &key, &bytes, now))
    }

    fn remove(&self, key: &StoreKey) -> LocalFuture<()> {
        let (change, key) = (self.0.change(key), key.clone());
        self.on_worker((), move |disk| disk.remove(&change, &key))
    }

    fn keys(&self, kind: &str) -> LocalFuture<Vec<StoreKey>> {
        let kind = kind.to_owned();
        self.on_worker(Vec::new(), move |disk| disk.keys(kind))
    }
}

/// A file of the directory, as far as making room goes.
struct Kept {
    path: PathBuf,
    len: u64,
    read_at: SystemTime,
}

impl Disk {
    fn path(&self, key: &StoreKey) -> PathBuf {
        self.root
            .join(file_name(&key.kind))
            .join(file_name(&key.name))
    }

    fn change(&self, key: &StoreKey) -> Change {
        let mut changing = self.changing.lock().unwrap_or_else(|e| e.into_inner());
        changing.retain(|_, last_done| last_done.strong_count() > 0);
        let on_its_way = changing.get(key).and_then(Weak::upgrade);
        Change {
            number: self.asked.fetch_add(1, Ordering::Relaxed),
            last_done: on_its_way.unwrap_or_else(|| {
                let last_done = Arc::default();
                changing.insert(key.clone(), Arc::downgrade(&last_done));
                last_done
            }),
        }
    }

    // A panic while it was held leaves a count that is only off, and is made again once it is over the budget.
    fn size(&self) -> MutexGuard<'_, Option<u64>> {
        self.size.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn warn(&self, error: &io::Error) {
        if !self.has_warned.swap(true, Ordering::Relaxed) {
            tracing::warn!(
                "the cache in {} cannot be used as it should, so what it holds may be asked for again: {error}",
                self.root.display()
            );
        }
    }

    fn read(&self, key: &StoreKey, now: SystemTime) -> io::Result<Option<Vec<u8>>> {
        let path = self.path(key);
        let Some(mut file) = found(File::open(&path))? else {
            return Ok(None);
        };
        if read_name(&mut file)?.as_deref() != Some(&*key.name) {
            return Ok(None);
        }
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        if let Err(error) = found(mark_read(&path, now)) {
            self.warn(&error);
        }
        Ok(Some(bytes))
    }

    fn remove(&self, change: &Change, key: &StoreKey) -> io::Result<()> {
        let mut size = self.size();
        match change.is_outdone() {
            true => Ok(()),
            false => remove(&self.path(key), &mut size),
        }
    }

    fn write(
        &self,
        change: &Change,
        key: &StoreKey,
        bytes: &[u8],
        now: SystemTime,
    ) -> io::Result<()> {
        let path = self.path(key);
        let record = record(&key.name, bytes);
        let mut size = self.size();
        if change.is_outdone() {
            return Ok(());
        }
        if record.len() as u64 > self.budget {
            return remove(&path, &mut size);
        }
        let replaced = found(fs::metadata(&path))?.map_or(0, |metadata| metadata.len());
        fs_atomic::write_atomically(&path, &record)?;
        found(mark_read(&path, now))?;
        let held = match *size {
            Some(held) => held.saturating_sub(replaced) + record.len() as u64,
            None => self.records()?.iter().map(|kept| kept.len).sum(),
        };
        *size = Some(held);
        if held > self.budget {
            *size = Some(self.make_room()?);
        }
        Ok(())
    }

    /// Lets go of what was read longest ago until an eighth of the budget is free, so the next few writes need not look at the directory again, and answers what is left.
    fn make_room(&self) -> io::Result<u64> {
        let mut records = self.records()?;
        records.sort_by_key(|kept| kept.read_at);
        let mut held: u64 = records.iter().map(|kept| kept.len).sum();
        // What was just written stays, whatever the rest comes to.
        records.pop();
        for kept in records {
            if held <= self.budget - self.budget / 8 {
                break;
            }
            found(fs::remove_file(&kept.path))?;
            held -= kept.len;
        }
        Ok(held)
    }

    fn records(&self) -> io::Result<Vec<Kept>> {
        let mut records = Vec::new();
        for kind in entries(&self.root)? {
            for path in entries(&kind)? {
                if let Some(metadata) = found(fs::metadata(&path))? {
                    records.push(Kept {
                        path,
                        len: metadata.len(),
                        read_at: metadata.modified()?,
                    });
                }
            }
        }
        Ok(records)
    }

    fn keys(&self, kind: String) -> io::Result<Vec<StoreKey>> {
        let mut keys = Vec::new();
        for path in entries(&self.root.join(file_name(&kind)))? {
            let Some(mut file) = found(File::open(&path))? else {
                continue;
            };
            if let Some(name) = read_name(&mut file)? {
                keys.push(StoreKey::new(kind.clone(), name));
            }
        }
        Ok(keys)
    }
}

/// `None` in place of the error of something that is not there, as when another run of the application let go of it.
fn found<T>(result: io::Result<T>) -> io::Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

fn entries(directory: &Path) -> io::Result<Vec<PathBuf>> {
    let Some(entries) = found(fs::read_dir(directory))? else {
        return Ok(Vec::new());
    };
    entries.map(|entry| Ok(entry?.path())).collect()
}

fn remove(path: &Path, size: &mut Option<u64>) -> io::Result<()> {
    let Some(metadata) = found(fs::metadata(path))? else {
        return Ok(());
    };
    found(fs::remove_file(path))?;
    *size = size.map(|held| held.saturating_sub(metadata.len()));
    Ok(())
}

/// Has `path` count as read at `now`, in the time of its last change, since most systems no longer write down that of its last read.
fn mark_read(path: &Path, now: SystemTime) -> io::Result<()> {
    File::options().write(true).open(path)?.set_modified(now)
}

/// The name before the bytes, since the file's own does not say it.
fn record(name: &str, bytes: &[u8]) -> Vec<u8> {
    let length = u32::try_from(name.len()).expect("a name is shorter than 4 GiB");
    [MARK, &length.to_le_bytes(), name.as_bytes(), bytes].concat()
}

/// Reads the name a record begins with, `None` for a file that is no record, leaving `file` where its bytes begin.
fn read_name(file: &mut File) -> io::Result<Option<String>> {
    let mut start = [0; 8];
    if let Err(error) = file.read_exact(&mut start) {
        return match error.kind() {
            ErrorKind::UnexpectedEof => Ok(None),
            _ => Err(error),
        };
    }
    let (mark, length) = start.split_at(MARK.len());
    if mark != MARK {
        return Ok(None);
    }
    let length = u32::from_le_bytes(length.try_into().expect("four bytes are left"));
    let mut name = Vec::new();
    file.take(u64::from(length)).read_to_end(&mut name)?;
    let is_whole = name.len() as u64 == u64::from(length);
    Ok(String::from_utf8(name).ok().filter(|_| is_whole))
}

/// A file name for `name` on every system: the hash tells apart what a file system without case would not, keeps clear of the names Windows reserves, and leaves no way out of the directory.
fn file_name(name: &str) -> String {
    let mut file_name: String = name
        .chars()
        .map(|c| match c.is_ascii_alphanumeric() {
            true => c.to_ascii_lowercase(),
            false => '_',
        })
        .take(16)
        .collect();
    if file_name.is_empty() {
        file_name.push('_');
    }
    file_name.push('-');
    for byte in &Sha256::digest(name.as_bytes())[..16] {
        write!(file_name, "{byte:02x}").expect("writing to a String cannot fail");
    }
    file_name
}

#[cfg(test)]
#[path = "disk.test.rs"]
mod tests;
