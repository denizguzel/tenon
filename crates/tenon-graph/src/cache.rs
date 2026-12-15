//! A graph saved to a file, so that opening the repository again reads one file instead
//! of building everything: the commit arrays, the rows, the lane copies and the starting
//! points they were made from.
//!
//! Nothing in the file is trusted beyond what cannot change: the commit arrays are only
//! facts about object ids (and the file records where gix read them from, which must still
//! be the same), and the rows are brought up to date with [`crate::Graph::update`] right
//! after loading, exactly like an open graph after the refs moved. A file of another
//! format, query or layout option, a truncated file or one whose checksum does not match
//! is ignored.

use std::path::Path;

use gix::ObjectId;
use tenon_model::{Error, Result};

const MAGIC: &[u8; 8] = b"TNGRAPH\0";
const VERSION: u32 = 4;

/// Appends values in little-endian order.
#[derive(Debug, Default)]
pub(crate) struct Writer {
    pub(crate) bytes: Vec<u8>,
}

impl Writer {
    pub(crate) fn u8(&mut self, v: u8) {
        self.bytes.push(v);
    }

    pub(crate) fn u32(&mut self, v: u32) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    pub(crate) fn u64(&mut self, v: u64) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    pub(crate) fn len(&mut self, n: usize) {
        self.u64(n as u64);
    }

    pub(crate) fn bytes(&mut self, v: &[u8]) {
        self.len(v.len());
        self.bytes.extend_from_slice(v);
    }

    pub(crate) fn str(&mut self, v: &str) {
        self.bytes(v.as_bytes());
    }

    pub(crate) fn u32s(&mut self, v: &[u32]) {
        self.len(v.len());
        self.bytes.reserve(v.len() * 4);
        for x in v {
            self.bytes.extend_from_slice(&x.to_le_bytes());
        }
    }

    pub(crate) fn u64s(&mut self, v: &[u64]) {
        self.len(v.len());
        self.bytes.reserve(v.len() * 8);
        for x in v {
            self.bytes.extend_from_slice(&x.to_le_bytes());
        }
    }

    pub(crate) fn i64s(&mut self, v: &[i64]) {
        self.len(v.len());
        self.bytes.reserve(v.len() * 8);
        for x in v {
            self.bytes.extend_from_slice(&x.to_le_bytes());
        }
    }

    pub(crate) fn oids(&mut self, v: &[ObjectId]) {
        self.len(v.len());
        self.bytes.reserve(v.len() * 20);
        for id in v {
            self.bytes.extend_from_slice(id.as_bytes());
        }
    }
}

/// Reads what [`Writer`] wrote; every read checks the bounds.
#[derive(Debug)]
pub(crate) struct Reader<'a> {
    bytes: &'a [u8],
}

fn corrupt() -> Error {
    Error::internal("the graph cache file is damaged")
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        if n > self.bytes.len() {
            return Err(corrupt());
        }
        let (head, rest) = self.bytes.split_at(n);
        self.bytes = rest;
        Ok(head)
    }

    pub(crate) fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    pub(crate) fn u32(&mut self) -> Result<u32> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub(crate) fn u64(&mut self) -> Result<u64> {
        let b = self.take(8)?;
        let mut a = [0u8; 8];
        a.copy_from_slice(b);
        Ok(u64::from_le_bytes(a))
    }

    pub(crate) fn len(&mut self) -> Result<usize> {
        usize::try_from(self.u64()?).map_err(|_| corrupt())
    }

    pub(crate) fn bytes(&mut self) -> Result<&'a [u8]> {
        let n = self.len()?;
        self.take(n)
    }

    pub(crate) fn str(&mut self) -> Result<String> {
        String::from_utf8(self.bytes()?.to_vec()).map_err(|_| corrupt())
    }

    /// The bytes of an array of `width`-byte items, to decode elsewhere (for example on
    /// another thread) with [`decode_u32s`] and friends.
    pub(crate) fn array(&mut self, width: usize) -> Result<&'a [u8]> {
        let n = self.len()?;
        self.take(n.checked_mul(width).ok_or_else(corrupt)?)
    }

    pub(crate) fn u32s(&mut self) -> Result<Vec<u32>> {
        Ok(decode_u32s(self.array(4)?))
    }

    pub(crate) fn u64s(&mut self) -> Result<Vec<u64>> {
        let (chunks, _) = self.array(8)?.as_chunks::<8>();
        Ok(chunks.iter().map(|b| u64::from_le_bytes(*b)).collect())
    }

    pub(crate) fn oids(&mut self) -> Result<Vec<ObjectId>> {
        decode_oids(self.array(20)?)
    }

    pub(crate) fn finished(&self) -> bool {
        self.bytes.is_empty()
    }
}

pub(crate) fn decode_u32s(bytes: &[u8]) -> Vec<u32> {
    let (chunks, _) = bytes.as_chunks::<4>();
    chunks.iter().map(|b| u32::from_le_bytes(*b)).collect()
}

pub(crate) fn decode_i64s(bytes: &[u8]) -> Vec<i64> {
    let (chunks, _) = bytes.as_chunks::<8>();
    chunks.iter().map(|b| i64::from_le_bytes(*b)).collect()
}

pub(crate) fn decode_oids(bytes: &[u8]) -> Result<Vec<ObjectId>> {
    let (chunks, _) = bytes.as_chunks::<20>();
    Ok(chunks.iter().map(|b| ObjectId::from(*b)).collect())
}

/// A checksum of `bytes`, eight bytes at a time (to notice damaged or cut files, not
/// tampering).
fn checksum(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0x243F_6A88_85A3_08D3 ^ bytes.len() as u64;
    let (chunks, rest) = bytes.as_chunks::<8>();
    for chunk in chunks {
        h = (h ^ u64::from_le_bytes(*chunk))
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            .rotate_left(29);
    }
    for &b in rest {
        h = (h ^ u64::from(b)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
    h
}

/// Writes `body` (made by `fill`) to `file` atomically: a temporary file next to it, then
/// a rename.
pub(crate) fn save(file: &Path, fill: impl FnOnce(&mut Writer)) -> Result<()> {
    let mut w = Writer::default();
    w.bytes.extend_from_slice(MAGIC);
    w.u32(VERSION);
    fill(&mut w);
    let sum = checksum(&w.bytes);
    w.u64(sum);
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(Error::internal)?;
    }
    let tmp = file.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&tmp, &w.bytes).map_err(Error::internal)?;
    std::fs::rename(&tmp, file).map_err(|err| {
        let _ = std::fs::remove_file(&tmp);
        Error::internal(err)
    })
}

/// Reads `file` and hands its body to `parse`; `None` if there is no usable file.
pub(crate) fn load<T>(file: &Path, parse: impl FnOnce(&mut Reader<'_>) -> Result<T>) -> Option<T> {
    let bytes = std::fs::read(file).ok()?;
    if bytes.len() < MAGIC.len() + 4 + 8 || &bytes[..MAGIC.len()] != MAGIC {
        return None;
    }
    let (body, sum) = bytes.split_at(bytes.len() - 8);
    let mut a = [0u8; 8];
    a.copy_from_slice(sum);
    if checksum(body) != u64::from_le_bytes(a) {
        return None;
    }
    let mut r = Reader {
        bytes: &body[MAGIC.len()..],
    };
    if r.u32().ok()? != VERSION {
        return None;
    }
    let value = parse(&mut r).ok()?;
    r.finished().then_some(value)
}
