//! Adds up what an operation moves, on a thread of its own.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use super::Known;
use crate::ops::{CancelToken, exec};

/// How long measuring may take. The history walk behind it is a few milliseconds for usual
/// operations; one that takes longer is for so many objects that git's own percentage, which
/// counts them, says enough.
pub(super) const MEASURE_LIMIT: Duration = Duration::from_secs(5);

/// What the pointer files git-lfs commits start with, and how large they get at most.
const POINTER_START: &[u8] = b"version https://git-lfs.github.com/spec/";
const POINTER_LIMIT: usize = 1024;

/// A file kept by git-lfs, as its pointer names it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Pointer {
    /// The SHA-256 of the content.
    pub oid: String,
    pub size: u64,
}

type Job<T> = Box<dyn FnOnce(&CancelToken) -> Option<T> + Send>;

/// Something found out once it is asked for. Dropping it stops the search.
pub(super) struct Measure<T> {
    state: State<T>,
    cancel: CancelToken,
}

enum State<T> {
    NotAsked(Job<T>),
    Running(Receiver<Option<T>>, Instant),
    Known(T),
    Unknown,
}

impl<T: Send + 'static> Measure<T> {
    pub(super) fn new(job: impl FnOnce(&CancelToken) -> Option<T> + Send + 'static) -> Self {
        Self {
            state: State::NotAsked(Box::new(job)),
            cancel: CancelToken::default(),
        }
    }

    pub(super) fn get(&mut self) -> Known<&T> {
        self.state = match std::mem::replace(&mut self.state, State::Unknown) {
            State::NotAsked(job) => {
                let (tx, rx) = mpsc::channel();
                let cancel = self.cancel.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(job(&cancel));
                });
                State::Running(rx, Instant::now())
            }
            State::Running(rx, since) => match rx.try_recv() {
                Ok(Some(found)) => State::Known(found),
                Err(TryRecvError::Empty) if since.elapsed() < MEASURE_LIMIT => {
                    State::Running(rx, since)
                }
                _ => {
                    self.cancel.cancel();
                    State::Unknown
                }
            },
            state => state,
        };
        match &self.state {
            State::Known(found) => Known::Yes(found),
            State::NotAsked(_) | State::Running(..) => Known::NotYet,
            State::Unknown => Known::Never,
        }
    }
}

impl<T> Drop for Measure<T> {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

/// What `git rev-list <options> <revisions>` prints.
fn rev_list(
    workdir: &Path,
    options: &[&str],
    revisions: &[String],
    cancel: &CancelToken,
) -> Option<Vec<u8>> {
    // A partial clone must not download objects only to measure them.
    let args: Vec<String> = ["rev-list", "--objects", "--missing=allow-any"]
        .iter()
        .chain(options)
        .map(|arg| (*arg).to_owned())
        .chain(revisions.iter().cloned())
        .collect();
    output(workdir, &args, None, cancel)
}

fn output(
    workdir: &Path,
    args: &[String],
    stdin: Option<&[u8]>,
    cancel: &CancelToken,
) -> Option<Vec<u8>> {
    let finished = exec(workdir, args, stdin, &[], cancel, &mut |_| {}).ok()?;
    finished.success().then_some(finished.stdout)
}

/// The size of the objects of `revisions` as they are stored, which is about what is sent.
pub(super) fn object_bytes(workdir: PathBuf, revisions: Vec<String>) -> Measure<u64> {
    Measure::new(move |cancel| {
        let size = rev_list(&workdir, &["--disk-usage"], &revisions, cancel)?;
        std::str::from_utf8(&size).ok()?.trim().parse().ok()
    })
}

/// The files that the git-lfs pointers in `revisions` stand for, each once.
pub(super) fn pointers(workdir: PathBuf, revisions: Vec<String>) -> Measure<Vec<Pointer>> {
    Measure::new(move |cancel| read_pointers(&workdir, &revisions, cancel))
}

pub(super) fn read_pointers(
    workdir: &Path,
    revisions: &[String],
    cancel: &CancelToken,
) -> Option<Vec<Pointer>> {
    let small_files = format!("--filter=combine:object:type=blob+blob:limit={POINTER_LIMIT}");
    let options = ["--no-object-names", &small_files];
    let ids = rev_list(workdir, &options, revisions, cancel)?;
    let args = ["cat-file", "--batch"].map(str::to_owned);
    let files = output(workdir, &args, Some(&ids), cancel)?;
    let mut pointers = parse_batch(&files);
    pointers.sort();
    pointers.dedup();
    Some(pointers)
}

/// The git-lfs pointers among the objects `git cat-file --batch` printed: `<id> <type>
/// <size>`, the content and a line end for each.
pub(super) fn parse_batch(mut batch: &[u8]) -> Vec<Pointer> {
    let mut pointers = Vec::new();
    while let Some(end) = batch.iter().position(|byte| *byte == b'\n') {
        let (header, rest) = (&batch[..end], &batch[end + 1..]);
        let size = std::str::from_utf8(header)
            .ok()
            .and_then(|header| header.rsplit(' ').next()?.parse::<usize>().ok());
        // `<id> missing` has no content.
        let Some(size) = size else {
            batch = rest;
            continue;
        };
        pointers.extend(parse_pointer(&rest[..size.min(rest.len())]));
        batch = rest.get(size + 1..).unwrap_or_default();
    }
    pointers
}

fn parse_pointer(content: &[u8]) -> Option<Pointer> {
    if !content.starts_with(POINTER_START) {
        return None;
    }
    let text = std::str::from_utf8(content).ok()?;
    let field = |name| text.lines().find_map(|line| line.strip_prefix(name));
    let oid = field("oid sha256:")?.trim();
    // It becomes a path.
    (oid.len() == 64 && oid.bytes().all(|byte| byte.is_ascii_hexdigit())).then_some(())?;
    Some(Pointer {
        oid: oid.to_owned(),
        size: field("size ")?.trim().parse().ok()?,
    })
}
