//! Reading a handful of objects at once, without setting up gix's object store.
//!
//! The first time gix's object store looks an object up it checks every pack index it
//! opens, which reads the index's whole offset table: 15 ms for the Linux kernel's 418 MB
//! index, longer than everything else the first screen needs. The first screen reads a
//! few dozen commits and peels a few tags, so this looks them up directly: the index's
//! fan-out table, a binary search with small positioned reads, then the pack entry (deltas
//! resolved), or the loose object file. Objects in alternates are found too.
//!
//! Anything unusual (a version 1 index, a damaged entry, an object not found) gives
//! `None`, and the caller falls back to gix, so this can only be faster, never different:
//! an object id names the same bytes wherever they are stored.

use std::fs::File;
use std::path::{Path, PathBuf};

use gix::ObjectId;
use gix::object::Kind;

/// The object directories of a repository: its packs (by index) and its loose objects.
#[derive(Debug, Default)]
pub(crate) struct Quick {
    packs: Vec<Pack>,
    /// `objects` directories, the repository's first, then its alternates.
    dirs: Vec<PathBuf>,
}

#[derive(Debug)]
struct Pack {
    idx: File,
    pack: File,
    fan: [u32; 256],
}

const IDX_HEADER: u64 = 8 + 256 * 4;
/// Longest delta chain followed.
const MAX_DEPTH: u32 = 128;

impl Quick {
    /// The objects of the repository whose `objects` directory is `objects`.
    pub(crate) fn open(objects: &Path) -> Self {
        let mut quick = Quick::default();
        quick.add(objects, 0);
        quick
    }

    fn add(&mut self, dir: &Path, depth: u32) {
        if depth > 5 || self.dirs.iter().any(|d| d == dir) {
            return;
        }
        self.dirs.push(dir.to_path_buf());
        if let Ok(entries) = std::fs::read_dir(dir.join("pack")) {
            let mut idx_files: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|e| e == "idx"))
                .collect();
            idx_files.sort();
            for path in idx_files {
                if let Some(pack) = Pack::open(&path) {
                    self.packs.push(pack);
                }
            }
        }
        if let Ok(text) = std::fs::read_to_string(dir.join("info").join("alternates")) {
            for line in text.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let alt = dir.join(line);
                self.add(&alt, depth + 1);
            }
        }
    }

    /// The kind of object `id`, if it is found.
    pub(crate) fn kind(&self, id: &gix::oid) -> Option<Kind> {
        for pack in &self.packs {
            if let Some(offset) = pack.find(id) {
                return pack.kind_at(offset, self, 0);
            }
        }
        let (kind, _) = self.loose(id, true)?;
        Some(kind)
    }

    /// Object `id`'s kind and contents, if it is found.
    pub(crate) fn read(&self, id: &gix::oid) -> Option<(Kind, Vec<u8>)> {
        self.read_depth(id, 0)
    }

    fn read_depth(&self, id: &gix::oid, depth: u32) -> Option<(Kind, Vec<u8>)> {
        for pack in &self.packs {
            if let Some(offset) = pack.find(id) {
                return pack.read_at(offset, self, depth);
            }
        }
        self.loose(id, false)
    }

    /// A loose object: its kind, and its contents unless `kind_only`.
    fn loose(&self, id: &gix::oid, kind_only: bool) -> Option<(Kind, Vec<u8>)> {
        let hex = id.to_hex().to_string();
        for dir in &self.dirs {
            let Ok(compressed) = std::fs::read(dir.join(&hex[..2]).join(&hex[2..])) else {
                continue;
            };
            let mut head = [0u8; 64];
            let (_, _, written) = gix::zlib::Inflate::default()
                .once(&compressed, &mut head)
                .ok()?;
            let head = &head[..written];
            let nul = head.iter().position(|&b| b == 0)?;
            let header = std::str::from_utf8(&head[..nul]).ok()?;
            let (kind, size) = header.split_once(' ')?;
            let kind = Kind::from_bytes(kind.as_bytes()).ok()?;
            if kind_only {
                return Some((kind, Vec::new()));
            }
            let size: usize = size.parse().ok()?;
            let mut out = vec![0u8; nul + 1 + size + 1];
            let (_, _, written) = gix::zlib::Inflate::default()
                .once(&compressed, &mut out)
                .ok()?;
            if written != nul + 1 + size {
                return None;
            }
            out.truncate(written);
            out.drain(..nul + 1);
            return Some((kind, out));
        }
        None
    }
}

/// An entry's header: its type number, its (inflated) size and where its data starts.
struct Entry {
    kind: u8,
    size: usize,
    data: u64,
    /// For an offset delta, the base entry's offset; for a ref delta, the base's id.
    base: Base,
}

enum Base {
    None,
    Offset(u64),
    Id(ObjectId),
}

impl Pack {
    fn open(idx_path: &Path) -> Option<Self> {
        let idx = File::open(idx_path).ok()?;
        let pack = File::open(idx_path.with_extension("pack")).ok()?;
        let mut header = vec![0u8; IDX_HEADER as usize];
        read_exact_at(&idx, &mut header, 0)?;
        // Version 2 only.
        if header[..8] != [0xff, b't', b'O', b'c', 0, 0, 0, 2] {
            return None;
        }
        let mut fan = [0u32; 256];
        for (ix, chunk) in header[8..].as_chunks::<4>().0.iter().enumerate() {
            fan[ix] = u32::from_be_bytes(*chunk);
        }
        Some(Self { idx, pack, fan })
    }

    fn count(&self) -> u64 {
        u64::from(self.fan[255])
    }

    /// The offset of `id` in the pack.
    fn find(&self, id: &gix::oid) -> Option<u64> {
        let bytes = id.as_bytes();
        if bytes.len() != 20 {
            return None;
        }
        let first = bytes[0] as usize;
        let mut lo = if first == 0 {
            0
        } else {
            u64::from(self.fan[first - 1])
        };
        let mut hi = u64::from(self.fan[first]);
        let mut probe = [0u8; 20];
        // Narrow down with single reads, then read what is left at once.
        while hi - lo > 32 {
            let mid = lo + (hi - lo) / 2;
            read_exact_at(&self.idx, &mut probe, IDX_HEADER + mid * 20)?;
            match probe.as_slice().cmp(bytes) {
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
                std::cmp::Ordering::Equal => return self.offset(mid),
            }
        }
        let mut rest = vec![0u8; ((hi - lo) * 20) as usize];
        read_exact_at(&self.idx, &mut rest, IDX_HEADER + lo * 20)?;
        let at = rest.as_chunks::<20>().0.iter().position(|c| c == bytes)?;
        self.offset(lo + at as u64)
    }

    fn offset(&self, ix: u64) -> Option<u64> {
        let n = self.count();
        let mut word = [0u8; 4];
        read_exact_at(&self.idx, &mut word, IDX_HEADER + n * 24 + ix * 4)?;
        let small = u32::from_be_bytes(word);
        if small & 0x8000_0000 == 0 {
            return Some(u64::from(small));
        }
        let large = u64::from(small & 0x7fff_ffff);
        let mut long = [0u8; 8];
        read_exact_at(&self.idx, &mut long, IDX_HEADER + n * 28 + large * 8)?;
        Some(u64::from_be_bytes(long))
    }

    fn entry(&self, offset: u64) -> Option<Entry> {
        let mut head = [0u8; 64];
        let got = read_at(&self.pack, &mut head, offset)?;
        let head = &head[..got];
        let mut at = 0;
        let mut byte = *head.get(at)?;
        at += 1;
        let kind = (byte >> 4) & 7;
        let mut size = usize::from(byte & 15);
        let mut shift = 4;
        while byte & 0x80 != 0 {
            byte = *head.get(at)?;
            at += 1;
            if shift > 56 {
                return None;
            }
            size |= usize::from(byte & 0x7f) << shift;
            shift += 7;
        }
        let base = match kind {
            6 => {
                let mut byte = *head.get(at)?;
                at += 1;
                let mut rel = u64::from(byte & 0x7f);
                while byte & 0x80 != 0 {
                    byte = *head.get(at)?;
                    at += 1;
                    rel = rel.checked_add(1)?.checked_mul(128)? | u64::from(byte & 0x7f);
                }
                Base::Offset(offset.checked_sub(rel)?)
            }
            7 => {
                let id = ObjectId::try_from(head.get(at..at + 20)?).ok()?;
                at += 20;
                Base::Id(id)
            }
            1..=4 => Base::None,
            _ => return None,
        };
        Some(Entry {
            kind,
            size,
            data: offset + at as u64,
            base,
        })
    }

    fn inflate(&self, entry: &Entry) -> Option<Vec<u8>> {
        let mut window = (entry.size + entry.size / 2 + 64).max(256);
        loop {
            let mut input = vec![0u8; window];
            let got = read_at(&self.pack, &mut input, entry.data)?;
            input.truncate(got);
            let mut out = vec![0u8; entry.size + 1];
            let (_, consumed, written) =
                gix::zlib::Inflate::default().once(&input, &mut out).ok()?;
            if written == entry.size {
                out.truncate(written);
                return Some(out);
            }
            // Ran out of input: read more, unless the file has no more.
            if consumed < got || got < window || window > 1 << 28 {
                return None;
            }
            window *= 4;
        }
    }

    fn kind_at(&self, offset: u64, quick: &Quick, depth: u32) -> Option<Kind> {
        if depth > MAX_DEPTH {
            return None;
        }
        let entry = self.entry(offset)?;
        match entry.base {
            Base::None => kind_of(entry.kind),
            Base::Offset(base) => self.kind_at(base, quick, depth + 1),
            Base::Id(id) => match self.find(&id) {
                Some(base) => self.kind_at(base, quick, depth + 1),
                None => quick.kind(&id),
            },
        }
    }

    fn read_at(&self, offset: u64, quick: &Quick, depth: u32) -> Option<(Kind, Vec<u8>)> {
        if depth > MAX_DEPTH {
            return None;
        }
        let entry = self.entry(offset)?;
        let data = self.inflate(&entry)?;
        let (kind, base) = match entry.base {
            Base::None => return Some((kind_of(entry.kind)?, data)),
            Base::Offset(base) => self.read_at(base, quick, depth + 1)?,
            Base::Id(id) => match self.find(&id) {
                Some(base) => self.read_at(base, quick, depth + 1)?,
                None => quick.read_depth(&id, depth + 1)?,
            },
        };
        Some((kind, apply_delta(&base, &data)?))
    }
}

fn kind_of(n: u8) -> Option<Kind> {
    match n {
        1 => Some(Kind::Commit),
        2 => Some(Kind::Tree),
        3 => Some(Kind::Blob),
        4 => Some(Kind::Tag),
        _ => None,
    }
}

/// Applies a git delta to `base`.
fn apply_delta(base: &[u8], delta: &[u8]) -> Option<Vec<u8>> {
    let mut at = 0;
    let varint = |at: &mut usize| -> Option<usize> {
        let mut value = 0usize;
        let mut shift = 0;
        loop {
            let byte = *delta.get(*at)?;
            *at += 1;
            if shift > 56 {
                return None;
            }
            value |= usize::from(byte & 0x7f) << shift;
            shift += 7;
            if byte & 0x80 == 0 {
                return Some(value);
            }
        }
    };
    let source = varint(&mut at)?;
    let target = varint(&mut at)?;
    if source != base.len() {
        return None;
    }
    let mut out = Vec::with_capacity(target);
    while at < delta.len() {
        let op = delta[at];
        at += 1;
        if op & 0x80 != 0 {
            let mut offset = 0usize;
            let mut size = 0usize;
            for bit in 0..4 {
                if op & (1 << bit) != 0 {
                    offset |= usize::from(*delta.get(at)?) << (8 * bit);
                    at += 1;
                }
            }
            for bit in 0..3 {
                if op & (0x10 << bit) != 0 {
                    size |= usize::from(*delta.get(at)?) << (8 * bit);
                    at += 1;
                }
            }
            if size == 0 {
                size = 0x10000;
            }
            out.extend_from_slice(base.get(offset..offset.checked_add(size)?)?);
        } else if op != 0 {
            let len = usize::from(op);
            out.extend_from_slice(delta.get(at..at + len)?);
            at += len;
        } else {
            return None;
        }
    }
    (out.len() == target).then_some(out)
}

/// Reads up to `buf.len()` bytes at `offset`; how many were read (fewer at the end).
fn read_at(file: &File, buf: &mut [u8], offset: u64) -> Option<usize> {
    let mut done = 0;
    while done < buf.len() {
        match read_some(file, &mut buf[done..], offset + done as u64) {
            Ok(0) => break,
            Ok(n) => done += n,
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
    Some(done)
}

fn read_exact_at(file: &File, buf: &mut [u8], offset: u64) -> Option<()> {
    (read_at(file, buf, offset)? == buf.len()).then_some(())
}

#[cfg(unix)]
fn read_some(file: &File, buf: &mut [u8], offset: u64) -> std::io::Result<usize> {
    std::os::unix::fs::FileExt::read_at(file, buf, offset)
}

#[cfg(windows)]
fn read_some(file: &File, buf: &mut [u8], offset: u64) -> std::io::Result<usize> {
    std::os::windows::fs::FileExt::seek_read(file, buf, offset)
}

#[cfg(not(any(unix, windows)))]
fn read_some(_file: &File, _buf: &mut [u8], _offset: u64) -> std::io::Result<usize> {
    Err(std::io::Error::other("positioned reads are not supported"))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use tenon_test_support::{git, git_trimmed, init, write};

    /// Every object of the repository at `dir`, read quickly and through gix.
    fn compare_all(dir: &Path) -> usize {
        let repo = gix::open(dir).unwrap();
        let quick = Quick::open(repo.objects.store_ref().path());
        let mut ids: Vec<String> = git_trimmed(dir, &["rev-list", "--all", "--objects"])
            .lines()
            .map(|l| l.split(' ').next().unwrap_or_default().to_owned())
            .collect();
        ids.extend(
            git_trimmed(
                dir,
                &["for-each-ref", "--format=%(objectname)", "refs/tags"],
            )
            .lines()
            .map(str::to_owned),
        );
        for hex in &ids {
            let id = ObjectId::from_hex(hex.as_bytes()).unwrap();
            let object = repo.find_object(id).unwrap();
            let (kind, data) = quick.read(&id).expect("found quickly");
            assert_eq!(kind, object.kind, "{hex}");
            assert_eq!(data, object.data, "{hex}");
            assert_eq!(quick.kind(&id), Some(object.kind), "{hex}");
        }
        let missing = ObjectId::from_hex(b"0123456789012345678901234567890123456789").unwrap();
        assert!(quick.read(&missing).is_none());
        ids.len()
    }

    #[test]
    fn reads_like_gix_loose_packed_with_deltas_and_through_alternates() {
        let repo = init();
        let dir = repo.path();
        let long = "a long line that repeats so that git stores deltas\n".repeat(40);
        for i in 0..60 {
            write(dir, "file.txt", &format!("{long}{i}\n"));
            git(dir, &["add", "file.txt"]);
            git(
                dir,
                &["commit", "-q", "-m", &format!("commit {i}\n\n{long}")],
            );
            if i % 10 == 0 {
                git(
                    dir,
                    &[
                        "tag",
                        "-a",
                        "-m",
                        &format!("tag {i}\n{long}"),
                        &format!("v{i}"),
                    ],
                );
            }
        }
        compare_all(dir);
        git(dir, &["repack", "-adq", "--window=250", "--depth=50"]);
        let verify = git_trimmed(
            dir,
            &["verify-pack", "-v", &{
                let pack = std::fs::read_dir(dir.join(".git/objects/pack"))
                    .unwrap()
                    .flatten()
                    .map(|e| e.path())
                    .find(|p| p.extension().is_some_and(|e| e == "idx"))
                    .unwrap();
                pack.to_string_lossy().into_owned()
            }],
        );
        // Delta entries list a depth and a base.
        assert!(
            verify.lines().any(|l| l.split_whitespace().count() >= 7),
            "the pack has no deltas"
        );
        compare_all(dir);
        // Loose objects beside the pack.
        write(dir, "file.txt", "new\n");
        git(dir, &["commit", "-qam", "loose"]);
        compare_all(dir);
        // Through alternates.
        let clone = tempfile::tempdir().unwrap();
        git(
            clone.path(),
            &["clone", "-q", "--shared", &dir.to_string_lossy(), "."],
        );
        compare_all(clone.path());
    }
}
