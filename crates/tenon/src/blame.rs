//! Blame lines to gutter rows. GPUI-free, so it is tested here; `ui/file_view.rs` draws it.

use tenon_model::{Blame, CommitId, Signature};

/// What the gutter of one line of the file shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LineMeta {
    /// Index into [`Blame::hunks`].
    pub(crate) hunk: usize,
    /// Only the first line of a hunk shows the commit, author and date.
    pub(crate) first: bool,
    /// Hunks alternate between two backgrounds.
    pub(crate) shaded: bool,
}

/// One entry per line of the file, in order. Lines not covered by any hunk (which a
/// well-formed blame never has) attach to the last hunk.
pub(crate) fn line_meta(blame: &Blame) -> Vec<LineMeta> {
    let mut meta = Vec::with_capacity(blame.lines.len());
    for (hunk_ix, hunk) in blame.hunks.iter().enumerate() {
        for offset in 0..hunk.len {
            if meta.len() >= blame.lines.len() {
                return meta;
            }
            meta.push(LineMeta {
                hunk: hunk_ix,
                first: offset == 0,
                shaded: hunk_ix % 2 == 1,
            });
        }
    }
    if let Some(last) = blame.hunks.len().checked_sub(1) {
        while meta.len() < blame.lines.len() {
            meta.push(LineMeta {
                hunk: last,
                first: false,
                shaded: last % 2 == 1,
            });
        }
    }
    meta
}

/// Lines `git blame` could not attribute to a commit yet carry the all-zero id.
pub(crate) fn is_uncommitted(id: &CommitId) -> bool {
    id.0.bytes().all(|b| b == b'0')
}

/// `YYYY-MM-DD` of a signature, in the signer's own time zone.
pub(crate) fn short_date(signature: &Signature) -> String {
    let full = crate::commits::format_date(signature);
    full.split(' ').next().unwrap_or_default().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tenon_model::BlameHunk;

    fn hunk(start: u32, len: u32, id: &str) -> BlameHunk {
        BlameHunk {
            start,
            len,
            commit: CommitId(id.repeat(40)),
            author: Signature {
                name: "A".into(),
                email: "a@example.com".into(),
                time: 86_400 * 365,
                offset: 0,
            },
            summary: "s".into(),
        }
    }

    #[test]
    fn groups_lines_by_hunk() {
        let blame = Blame {
            lines: vec!["a".into(), "b".into(), "c".into(), "d".into()],
            hunks: vec![hunk(0, 3, "1"), hunk(3, 1, "2")],
        };
        let meta = line_meta(&blame);
        assert_eq!(meta.len(), 4);
        assert!(meta[0].first && !meta[1].first && !meta[2].first && meta[3].first);
        assert_eq!(meta[2].hunk, 0);
        assert_eq!(meta[3].hunk, 1);
        assert!(!meta[0].shaded && meta[3].shaded);
    }

    #[test]
    fn empty_blame_has_no_lines() {
        let blame = Blame {
            lines: vec![],
            hunks: vec![],
        };
        assert!(line_meta(&blame).is_empty());
    }

    #[test]
    fn detects_uncommitted() {
        assert!(is_uncommitted(&CommitId("0".repeat(40))));
        assert!(!is_uncommitted(&CommitId("1".repeat(40))));
    }

    #[test]
    fn short_date_drops_the_time() {
        assert_eq!(short_date(&hunk(0, 1, "1").author), "1971-01-01");
    }
}
