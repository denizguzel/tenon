//! Binary files described: what kind of file the bytes are, what a PDF or a font says
//! about itself, and what an archive (zip and its relatives, tar, tar.gz) contains.

use std::io::Read as _;

/// The most an archive inside gzip is unpacked to, to list it.
const MAX_UNPACKED_BYTES: u64 = 64 * 1024 * 1024;

/// The most entries read from an archive.
pub(crate) const MAX_ENTRIES: usize = 20_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Pdf,
    Zip,
    Tar,
    Gzip,
    SevenZip,
    Rar,
    Font,
    /// WOFF and WOFF2 web fonts (compressed; not read further).
    WebFont,
    Wasm,
    Sqlite,
    Elf,
    /// Windows executables and libraries.
    Executable,
    MachO,
    Unknown,
}

/// What `bytes` are, by their first bytes.
pub(crate) fn kind(bytes: &[u8]) -> Kind {
    let starts = |magic: &[u8]| bytes.starts_with(magic);
    if starts(b"%PDF-") {
        Kind::Pdf
    } else if starts(b"PK\x03\x04") || starts(b"PK\x05\x06") {
        Kind::Zip
    } else if bytes.get(257..262) == Some(b"ustar") {
        Kind::Tar
    } else if starts(&[0x1f, 0x8b]) {
        Kind::Gzip
    } else if starts(b"7z\xbc\xaf\x27\x1c") {
        Kind::SevenZip
    } else if starts(b"Rar!\x1a\x07") {
        Kind::Rar
    } else if starts(&[0, 1, 0, 0]) || starts(b"OTTO") || starts(b"true") || starts(b"ttcf") {
        Kind::Font
    } else if starts(b"wOFF") || starts(b"wOF2") {
        Kind::WebFont
    } else if starts(b"\0asm") {
        Kind::Wasm
    } else if starts(b"SQLite format 3\0") {
        Kind::Sqlite
    } else if starts(b"\x7fELF") {
        Kind::Elf
    } else if starts(b"MZ") {
        Kind::Executable
    } else if starts(&[0xfe, 0xed, 0xfa, 0xce])
        || starts(&[0xfe, 0xed, 0xfa, 0xcf])
        || starts(&[0xce, 0xfa, 0xed, 0xfe])
        || starts(&[0xcf, 0xfa, 0xed, 0xfe])
    {
        Kind::MachO
    } else {
        Kind::Unknown
    }
}

/// What a PDF says about itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PdfInfo {
    /// `1.7`, from the header.
    pub(crate) version: String,
    pub(crate) pages: Option<usize>,
    /// The document title, when it is stored as plain text.
    pub(crate) title: Option<String>,
}

/// The header, page count and title of a PDF. Pages are counted from the page objects
/// when they are readable, otherwise from the page tree's largest `/Count`.
pub(crate) fn pdf_info(bytes: &[u8]) -> PdfInfo {
    let version = bytes
        .get(5..)
        .map(|rest| {
            rest.iter()
                .take_while(|b| b.is_ascii_digit() || **b == b'.')
                .map(|b| *b as char)
                .collect()
        })
        .unwrap_or_default();
    let mut pages = 0;
    let mut largest_count = None;
    let mut at = 0;
    while let Some(found) = find(&bytes[at..], b"/Type") {
        let rest = &bytes[at + found + 5..];
        let rest = skip_space(rest);
        if rest.starts_with(b"/Pages") {
            if let Some(count) = number_after(bytes, at + found, b"/Count") {
                largest_count = largest_count.max(Some(count));
            }
        } else if rest.starts_with(b"/Page")
            && !rest.get(5).is_some_and(|b| b.is_ascii_alphanumeric())
        {
            pages += 1;
        }
        at += found + 5;
    }
    let pages = if pages > 0 {
        Some(pages)
    } else {
        largest_count
    };
    let title = find(bytes, b"/Title").and_then(|found| {
        let rest = skip_space(&bytes[found + 6..]);
        let rest = rest.strip_prefix(b"(")?;
        let end = rest.iter().position(|b| *b == b')')?;
        let text = String::from_utf8(rest[..end].to_vec()).ok()?;
        let text = text.trim().to_owned();
        (!text.is_empty() && text.chars().all(|c| !c.is_control())).then_some(text)
    });
    PdfInfo {
        version,
        pages,
        title,
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn skip_space(bytes: &[u8]) -> &[u8] {
    let start = bytes
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(bytes.len());
    &bytes[start..]
}

/// The number after `key` in the dictionary around `at` (within 512 bytes either side).
fn number_after(bytes: &[u8], at: usize, key: &[u8]) -> Option<usize> {
    let start = at.saturating_sub(512);
    let end = (at + 512).min(bytes.len());
    let window = &bytes[start..end];
    let found = find(window, key)?;
    let rest = skip_space(&window[found + key.len()..]);
    let digits: String = rest
        .iter()
        .take_while(|b| b.is_ascii_digit())
        .map(|b| *b as char)
        .collect();
    digits.parse().ok()
}

/// What a font file says about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FontInfo {
    pub(crate) family: String,
    /// `Bold Italic`.
    pub(crate) style: String,
    /// `Version 4.001`.
    pub(crate) version: Option<String>,
    pub(crate) glyphs: u16,
}

/// The names and glyph count of a TrueType or OpenType font (the first in a collection).
pub(crate) fn font_info(bytes: &[u8]) -> Option<FontInfo> {
    let face = ttf_parser::Face::parse(bytes, 0).ok()?;
    let name = |id: u16| {
        face.names()
            .into_iter()
            .filter(|name| name.name_id == id)
            .find_map(|name| name.to_string())
    };
    Some(FontInfo {
        family: name(ttf_parser::name_id::TYPOGRAPHIC_FAMILY)
            .or_else(|| name(ttf_parser::name_id::FAMILY))?,
        style: name(ttf_parser::name_id::TYPOGRAPHIC_SUBFAMILY)
            .or_else(|| name(ttf_parser::name_id::SUBFAMILY))
            .unwrap_or_default(),
        version: name(ttf_parser::name_id::VERSION),
        glyphs: face.number_of_glyphs(),
    })
}

/// A file in an archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) name: String,
    pub(crate) size: u64,
    /// The CRC-32 a zip stores, to tell changed files of the same size apart.
    pub(crate) crc: Option<u32>,
}

/// The files in an archive of kind `kind`, or None when it is no archive that can be
/// listed (or is damaged).
pub(crate) fn entries(kind: Kind, bytes: &[u8]) -> Option<Vec<Entry>> {
    match kind {
        Kind::Zip => zip_entries(bytes),
        Kind::Tar => tar_entries(bytes),
        Kind::Gzip => {
            let mut unpacked = Vec::new();
            flate2::read::GzDecoder::new(bytes)
                .take(MAX_UNPACKED_BYTES)
                .read_to_end(&mut unpacked)
                .ok()?;
            match self::kind(&unpacked) {
                Kind::Tar => tar_entries(&unpacked),
                _ => None,
            }
        }
        _ => None,
    }
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// A zip's files, from its central directory.
fn zip_entries(bytes: &[u8]) -> Option<Vec<Entry>> {
    // The end of central directory record: 22 bytes plus a comment of up to 64 KiB.
    let search_from = bytes.len().saturating_sub(22 + 65_535);
    let end = (search_from..=bytes.len().checked_sub(22)?)
        .rev()
        .find(|at| bytes[*at..].starts_with(b"PK\x05\x06"))?;
    let count = u16_at(bytes, end + 10)? as usize;
    let mut at = u32_at(bytes, end + 16)? as usize;
    let mut entries = Vec::with_capacity(count.min(MAX_ENTRIES));
    for _ in 0..count.min(MAX_ENTRIES) {
        if !bytes.get(at..)?.starts_with(b"PK\x01\x02") {
            break;
        }
        let crc = u32_at(bytes, at + 16)?;
        let size = u32_at(bytes, at + 24)?;
        let name_len = u16_at(bytes, at + 28)? as usize;
        let extra_len = u16_at(bytes, at + 30)? as usize;
        let comment_len = u16_at(bytes, at + 32)? as usize;
        let name = bytes.get(at + 46..at + 46 + name_len)?;
        entries.push(Entry {
            name: String::from_utf8_lossy(name).into_owned(),
            size: u64::from(size),
            crc: Some(crc),
        });
        at += 46 + name_len + extra_len + comment_len;
    }
    Some(entries)
}

/// A tar's files, from its headers (ustar, with GNU long names).
fn tar_entries(bytes: &[u8]) -> Option<Vec<Entry>> {
    let octal = |field: &[u8]| -> u64 {
        let text: String = field
            .iter()
            .take_while(|b| **b != 0 && **b != b' ')
            .map(|b| *b as char)
            .collect();
        u64::from_str_radix(text.trim(), 8).unwrap_or(0)
    };
    let text = |field: &[u8]| -> String {
        let end = field.iter().position(|b| *b == 0).unwrap_or(field.len());
        String::from_utf8_lossy(&field[..end]).into_owned()
    };
    let mut entries = Vec::new();
    let mut at = 0;
    let mut long_name: Option<String> = None;
    while entries.len() < MAX_ENTRIES {
        let header = bytes.get(at..at + 512)?;
        if header.iter().all(|b| *b == 0) {
            break;
        }
        let size = octal(&header[124..136]);
        let flag = header[156];
        let data = at + 512;
        let next = data + size.div_ceil(512) as usize * 512;
        match flag {
            // A GNU long name: the next header's name.
            b'L' => long_name = Some(text(bytes.get(data..data + size as usize)?)),
            // Extended headers.
            b'x' | b'g' => {}
            _ => {
                let name = long_name.take().unwrap_or_else(|| {
                    let prefix = text(&header[345..500]);
                    let name = text(&header[..100]);
                    if prefix.is_empty() {
                        name
                    } else {
                        format!("{prefix}/{name}")
                    }
                });
                let is_dir = flag == b'5';
                if !is_dir {
                    entries.push(Entry {
                        name,
                        size,
                        crc: None,
                    });
                }
            }
        }
        at = next;
    }
    Some(entries)
}

/// How an archive's file changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum EntryChange {
    Added { name: String, size: u64 },
    Removed { name: String, size: u64 },
    Changed { name: String, old: u64, new: u64 },
}

/// The files added, removed or changed (size or checksum) from `old` to `new`, by name.
pub(crate) fn entry_changes(old: &[Entry], new: &[Entry]) -> Vec<EntryChange> {
    use std::collections::BTreeMap;
    let index = |entries: &[Entry]| -> BTreeMap<String, (u64, Option<u32>)> {
        entries
            .iter()
            .map(|entry| (entry.name.clone(), (entry.size, entry.crc)))
            .collect()
    };
    let (old, new) = (index(old), index(new));
    let mut names: Vec<&String> = old.keys().chain(new.keys()).collect();
    names.sort();
    names.dedup();
    names
        .into_iter()
        .filter_map(|name| match (old.get(name), new.get(name)) {
            (Some(&(old, old_crc)), Some(&(new, new_crc))) => (old != new || old_crc != new_crc)
                .then(|| EntryChange::Changed {
                    name: name.clone(),
                    old,
                    new,
                }),
            (None, Some(&(size, _))) => Some(EntryChange::Added {
                name: name.clone(),
                size,
            }),
            (Some(&(size, _)), None) => Some(EntryChange::Removed {
                name: name.clone(),
                size,
            }),
            (None, None) => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A zip made by hand: stored (uncompressed) files.
    fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();
        for (name, data) in files {
            let offset = out.len() as u32;
            let crc = crc32(data);
            let local = |sig: &[u8], out: &mut Vec<u8>| {
                out.extend_from_slice(sig);
            };
            local(b"PK\x03\x04", &mut out);
            out.extend_from_slice(&[20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(data);
            central.extend_from_slice(b"PK\x01\x02");
            central.extend_from_slice(&[20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            central.extend_from_slice(&crc.to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(name.len() as u16).to_le_bytes());
            central.extend_from_slice(&[0; 12]);
            central.extend_from_slice(&offset.to_le_bytes());
            central.extend_from_slice(name.as_bytes());
        }
        let start = out.len() as u32;
        out.extend_from_slice(&central);
        out.extend_from_slice(b"PK\x05\x06\0\0\0\0");
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(central.len() as u32).to_le_bytes());
        out.extend_from_slice(&start.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    fn crc32(data: &[u8]) -> u32 {
        let mut crc = !0u32;
        for byte in data {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }

    fn tar(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        for (name, data) in files {
            let mut header = [0u8; 512];
            header[..name.len()].copy_from_slice(name.as_bytes());
            let size = format!("{:011o}\0", data.len());
            header[124..136].copy_from_slice(size.as_bytes());
            header[156] = b'0';
            header[257..263].copy_from_slice(b"ustar\0");
            out.extend_from_slice(&header);
            out.extend_from_slice(data);
            out.resize(out.len().div_ceil(512) * 512, 0);
        }
        out.extend_from_slice(&[0; 1024]);
        out
    }

    #[test]
    fn kinds_by_magic() {
        assert_eq!(kind(b"%PDF-1.7\n"), Kind::Pdf);
        assert_eq!(kind(&zip(&[("a", b"x")])), Kind::Zip);
        assert_eq!(kind(&tar(&[("a", b"x")])), Kind::Tar);
        assert_eq!(kind(b"\x7fELF\x02"), Kind::Elf);
        assert_eq!(kind(b"MZ\x90\0"), Kind::Executable);
        assert_eq!(kind(b"hello"), Kind::Unknown);
    }

    #[test]
    fn zip_changes() {
        let old = zip(&[
            ("README", b"hello"),
            ("lib/a.class", b"aaaa"),
            ("gone.txt", b"x"),
        ]);
        let new = zip(&[
            ("README", b"hellO"),
            ("lib/a.class", b"aaaa"),
            ("lib/b.class", b"bb"),
        ]);
        let changes = entry_changes(
            &entries(Kind::Zip, &old).unwrap(),
            &entries(Kind::Zip, &new).unwrap(),
        );
        assert_eq!(
            changes,
            [
                EntryChange::Changed {
                    name: "README".into(),
                    old: 5,
                    new: 5
                },
                EntryChange::Removed {
                    name: "gone.txt".into(),
                    size: 1
                },
                EntryChange::Added {
                    name: "lib/b.class".into(),
                    size: 2
                },
            ]
        );
    }

    #[test]
    fn tar_and_tar_gz() {
        let archive = tar(&[
            ("src/main.rs", b"fn main() {}\n"),
            ("Cargo.toml", b"[package]\n"),
        ]);
        let listed = entries(Kind::Tar, &archive).unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].name, "src/main.rs");
        assert_eq!(listed[0].size, 13);
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        std::io::Write::write_all(&mut gz, &archive).unwrap();
        let gz = gz.finish().unwrap();
        assert_eq!(kind(&gz), Kind::Gzip);
        assert_eq!(entries(Kind::Gzip, &gz).unwrap(), listed);
    }

    #[test]
    fn pdf_pages_and_title() {
        let pdf = b"%PDF-1.7\n1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n2 0 obj << /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >> endobj\n3 0 obj << /Type /Page /Parent 2 0 R >> endobj\n4 0 obj << /Type/Page /Parent 2 0 R >> endobj\n5 0 obj << /Title (Quarterly report) >> endobj\n";
        assert_eq!(
            pdf_info(pdf),
            PdfInfo {
                version: "1.7".into(),
                pages: Some(2),
                title: Some("Quarterly report".into())
            }
        );
        // Page objects hidden in compressed streams: the page tree's count.
        let compressed = b"%PDF-1.5\n2 0 obj << /Type /Pages /Count 12 /Kids [] >> endobj\n";
        assert_eq!(pdf_info(compressed).pages, Some(12));
    }
}
