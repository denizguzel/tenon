//! Follows what git-lfs downloads. As git's filter (a pull, a clone) it says nothing before a
//! file is through, but the bytes gather in `lfs/incomplete`, in files named after the
//! content they will hold.

use std::fs::{self, Metadata};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use tenon_model::Transfer;

use super::Known;
use super::measure::{Measure, Pointer, read_pointers};

/// How often the folder is looked at, at most.
const LOOK_EVERY: Duration = Duration::from_millis(250);

pub(super) struct Download {
    /// git-lfs's folder in the repository.
    storage: PathBuf,
    started: SystemTime,
    /// The files this operation fetches.
    wanted: Measure<Vec<Pointer>>,
    /// git-lfs says itself how far it is, so there is nothing to look for.
    reported: bool,
    next_look: Instant,
    /// When the first look was, and the bytes there were then.
    first: Option<(Instant, u64)>,
    last: u64,
}

impl Download {
    /// `revisions` name what is checked out in the end, once git-lfs starts.
    pub(super) fn new(workdir: PathBuf, storage: PathBuf, revisions: Vec<String>) -> Self {
        // File times may lag behind the clock by a tick.
        let started = SystemTime::now() - Duration::from_millis(20);
        let folder = storage.clone();
        let wanted = Measure::new(move |cancel| {
            let mut files = read_pointers(&workdir, &revisions, cancel)?;
            // What was there before is not fetched.
            files.retain(|file| {
                fs::metadata(object(&folder, &file.oid))
                    .map_or(true, |found| is_new(&found, started))
            });
            Some(files)
        });
        Self {
            storage,
            started,
            wanted,
            reported: false,
            next_look: Instant::now(),
            first: None,
            last: 0,
        }
    }

    /// git-lfs reports its progress itself (`git lfs pull`).
    pub(super) fn is_reported(&mut self) {
        self.reported = true;
    }

    pub(super) fn wanted(&mut self) -> Known<&Vec<Pointer>> {
        self.wanted.get()
    }

    /// Whether [`Self::look`] has reported something.
    pub(super) fn is_followed(&self) -> bool {
        self.first.is_some()
    }

    /// The bytes there are now and how many there will be, when they are more than at the
    /// last look.
    pub(super) fn look(&mut self) -> Option<(Transfer, u64)> {
        let now = Instant::now();
        if self.reported || now < self.next_look {
            return None;
        }
        let found = self.count();
        // Thousands of files take a moment; that must not slow down reading git's output.
        self.next_look = Instant::now() + LOOK_EVERY.max(now.elapsed() * 20);
        let (bytes, total) = found?;
        let (since, before) = *self.first.get_or_insert((now, bytes));
        if bytes <= self.last {
            return None;
        }
        self.last = bytes;
        let elapsed = now.duration_since(since).as_secs_f64();
        let speed = (elapsed >= 1.).then(|| (bytes.saturating_sub(before) as f64 / elapsed) as u64);
        let transfer = Transfer {
            bytes,
            total: None,
            per_second: speed,
        };
        Some((transfer, total))
    }

    fn count(&mut self) -> Option<(u64, u64)> {
        let arriving = arriving(&self.storage, self.started);
        // Until git-lfs starts, git may not know yet what it will check out.
        if arriving.is_empty() && !self.is_followed() {
            return None;
        }
        let Known::Yes(wanted) = self.wanted.get() else {
            return None;
        };
        let (mut bytes, mut total) = (0_u64, 0_u64);
        for file in wanted {
            total = total.saturating_add(file.size);
            let here = if object(&self.storage, &file.oid).exists() {
                file.size
            } else {
                arriving
                    .iter()
                    .filter(|(name, _)| name.starts_with(&file.oid))
                    .map(|(_, size)| *size)
                    .max()
                    .unwrap_or_default()
                    .min(file.size)
            };
            bytes = bytes.saturating_add(here);
        }
        (total > 0).then_some((bytes, total))
    }
}

/// Where git-lfs keeps the content `oid`.
fn object(storage: &Path, oid: &str) -> PathBuf {
    let objects = storage.join("objects");
    objects.join(&oid[..2]).join(&oid[2..4]).join(oid)
}

fn is_new(file: &Metadata, started: SystemTime) -> bool {
    file.modified().is_ok_and(|modified| modified >= started)
}

/// The names and sizes of the files being downloaded, without what an earlier download that
/// was stopped left behind.
fn arriving(storage: &Path, started: SystemTime) -> Vec<(String, u64)> {
    let Ok(files) = fs::read_dir(storage.join("incomplete")) else {
        return Vec::new();
    };
    files
        .filter_map(|file| {
            let file = file.ok()?;
            // Not the folder's entry, whose size Windows updates only once a file is closed.
            let found = fs::metadata(file.path()).ok()?;
            let name = file.file_name().into_string().ok()?;
            is_new(&found, started).then_some((name, found.len()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tenon_test_support::{commit_all, git_trimmed, init, write};

    fn pointer(oid: &str, size: u64) -> String {
        format!("version https://git-lfs.github.com/spec/v1\noid sha256:{oid}\nsize {size}\n")
    }

    /// Looks until there is something to report.
    fn wait(download: &mut Download) -> (Transfer, u64) {
        let start = Instant::now();
        loop {
            if let Some(found) = download.look() {
                return found;
            }
            assert!(start.elapsed() < Duration::from_secs(5), "nothing reported");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_download_is_followed_by_its_files() {
        let dir = init();
        let storage = dir.path().join(".git").join("lfs");
        let [kept, one, two, old] = ["a", "b", "c", "d"].map(|c| c.repeat(64));
        write(dir.path(), "old.bin", &pointer(&old, 9_000));
        commit_all(dir.path(), "before");
        let before = git_trimmed(dir.path(), &["rev-parse", "HEAD"]);
        write(dir.path(), "kept.bin", &pointer(&kept, 5_000));
        write(dir.path(), "one.bin", &pointer(&one, 1_000));
        write(dir.path(), "copy.bin", &pointer(&one, 1_000));
        write(dir.path(), "two.bin", &pointer(&two, 3_000));
        commit_all(dir.path(), "fetched");

        let store = |oid: &str, size: usize| {
            let path = object(&storage, oid);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, vec![0; size]).unwrap();
        };
        let incomplete = storage.join("incomplete");
        fs::create_dir_all(&incomplete).unwrap();
        store(&kept, 5_000);
        fs::write(incomplete.join(format!("{two}111")), [0; 2_900]).unwrap();
        std::thread::sleep(Duration::from_millis(60));

        let revisions = vec!["HEAD^{tree}".to_owned(), format!("^{before}^{{tree}}")];
        let mut download = Download::new(dir.path().to_owned(), storage.clone(), revisions);
        // Only what an earlier download left.
        assert!(download.look().is_none());
        assert!(!download.is_followed());

        std::thread::sleep(Duration::from_millis(30));
        fs::write(incomplete.join(format!("{one}222")), [0; 400]).unwrap();
        let (transfer, total) = wait(&mut download);
        assert_eq!((transfer.bytes, total), (400, 4_000));
        assert!(download.is_followed());

        // One through, the other half there.
        store(&one, 1_000);
        fs::remove_file(incomplete.join(format!("{one}222"))).unwrap();
        fs::write(incomplete.join(format!("{two}333")), [0; 1_500]).unwrap();
        let (transfer, total) = wait(&mut download);
        assert_eq!((transfer.bytes, total), (2_500, 4_000));
    }
}
