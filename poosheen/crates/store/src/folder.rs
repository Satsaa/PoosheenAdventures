//! Packs as files of a folder. Any number of programs may share one: a file is written beside, then named, and never
//! changed; who finds one gone makes its things anew.

use crate::digest::digest;
use crate::pack::{Head, Squeezed};
use crate::shelf::{Shelf, too_many};
use crate::{Mark, Name};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const KIND: &str = "pack";
/// One that is being written. After a while nobody is any more.
const HALF: &str = "half";
const STALE: Duration = Duration::from_secs(3600);
/// How often a file is noted as used, at most: which goes first need not be known to the second.
const NOTED: Duration = Duration::from_secs(600);

pub struct Folder {
    at: PathBuf,
    mark: Mark,
    cap: u64,
    shelf: Mutex<Shelf<PathBuf>>,
}

fn seconds(t: SystemTime) -> f64 {
    t.duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

fn head(file: &Path) -> Option<Vec<u8>> {
    let mut f = File::open(file).ok()?;
    let mut out = vec![0; 24];
    f.read_exact(&mut out).ok()?;
    let size = Head::size(&out)?;
    if size as u64 > f.metadata().ok()?.len() {
        return None;
    }
    out.resize(size, 0);
    f.read_exact(&mut out[24..]).ok()?;
    Some(out)
}

impl Folder {
    /// Looks what is there for a program, and clears away what is for others or damaged. All together may take `cap`
    /// bytes. A folder that cannot be had is an empty one.
    pub fn open(at: PathBuf, mark: Mark, cap: u64) -> Self {
        let _ = fs::create_dir_all(&at);
        let mut shelf = Shelf::new(mark);
        for file in fs::read_dir(&at).into_iter().flatten().flatten() {
            let path = file.path();
            let is = |kind| path.extension().is_some_and(|e| e == kind);
            let old = || {
                let changed = file.metadata().and_then(|m| m.modified()).ok();
                changed.is_none_or(|t| t.elapsed().is_ok_and(|e| e > STALE))
            };
            let useful = is(KIND) && head(&path).is_some_and(|h| shelf.learn(path.clone(), &h));
            if is(KIND) && !useful || is(HALF) && old() {
                let _ = fs::remove_file(&path);
            }
        }
        let own = Self {
            at,
            mark,
            cap,
            shelf: Mutex::new(shelf),
        };
        own.trim();
        own
    }

    fn lock(&self) -> MutexGuard<'_, Shelf<PathBuf>> {
        self.shelf.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// All that is on the disk counts, whoever put it there.
    fn trim(&self) {
        let files = fs::read_dir(&self.at).into_iter().flatten().flatten();
        let packs = files.filter(|f| f.path().extension().is_some_and(|e| e == KIND));
        let all = packs.filter_map(|f| {
            let m = f.metadata().ok()?;
            Some((seconds(m.modified().ok()?), m.len(), f.path()))
        });
        for gone in too_many(all.collect(), self.cap) {
            let _ = fs::remove_file(&gone);
            self.lock().lose_pack(&gone);
        }
    }

    pub fn find(&self, name: Name) -> Option<Vec<u8>> {
        let (path, entry) = self.lock().find(name)?;
        let read = || {
            let mut f = File::open(&path).ok()?;
            f.seek(SeekFrom::Start(u64::from(entry.from))).ok()?;
            let mut own = Vec::new();
            Read::take(&mut f, u64::from(entry.len))
                .read_to_end(&mut own)
                .ok()?;
            let used = f.metadata().and_then(|m| m.modified());
            if used.is_ok_and(|t| t.elapsed().is_ok_and(|e| e > NOTED)) {
                // Opened anew, as one that was opened to be read may not be changed.
                let noted = File::options().append(true).open(&path);
                let _ = noted.and_then(|n| n.set_modified(SystemTime::now()));
            }
            entry.read(&own)
        };
        let found = read();
        if found.is_none() {
            self.lock().lose(name);
        }
        found
    }

    /// Keeps something. It may take until [`Folder::flush`] before it is on the disk.
    pub fn put(&self, name: Name, raw: &[u8], step: u8) {
        // Squeezed before anybody else has to wait.
        if let Some(thing) = Squeezed::new(name, raw, step) {
            self.lock().put(thing);
            self.write(false);
        }
    }

    pub fn flush(&self) {
        self.write(true);
    }

    fn write(&self, all: bool) {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let name = || {
            let own = (
                std::process::id(),
                COUNT.fetch_add(1, Ordering::Relaxed),
                SystemTime::now(),
            );
            let id = digest(format!("{own:?}").as_bytes()) as u64;
            self.at
                .join(format!("{:016x}-{id:016x}.{KIND}", self.mark as u64))
        };
        let Some(full) = self.lock().fill(name, all) else {
            return;
        };
        let half = full.id.with_extension(HALF);
        let write = || {
            let mut f = File::create(&half)?;
            f.write_all(&full.pack.bytes)?;
            // One that was named but not all written after a crash is found by its checks.
            fs::rename(&half, &full.id)
        };
        if write().is_err() {
            // Full, or not ours to write: then it is made again next time.
            let _ = fs::remove_file(&half);
            return;
        }
        self.lock()
            .learn(full.id, &full.pack.bytes[..full.pack.head]);
        self.trim();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        self.flush();
    }
}
