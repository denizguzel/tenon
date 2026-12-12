//! Blame runs `git blame --porcelain` and parses it, instead of using gix-blame.
//!
//! gix-blame has no way to blame the worktree version of a file (uncommitted lines), which
//! the UI needs, and git's own implementation is the reference for move/copy heuristics.
//! The CLI is only used here for reading, which keeps the process cost to one spawn.

use std::collections::HashMap;

use gix::bstr::ByteSlice;
use tenon_model::{Blame, BlameHunk, CommitId, Error, ErrorKind, Result, Signature};

use crate::GitRepo;

impl GitRepo {
    /// Blames `path` as of commit `rev`, or of the worktree if `None`.
    pub fn blame(&self, path: &str, rev: Option<&CommitId>) -> Result<Blame> {
        let mut command = crate::process::command(crate::program::program());
        crate::env::apply(&mut command);
        command
            .current_dir(self.workdir())
            .env("LC_ALL", "C")
            .args(["blame", "--porcelain"]);
        if let Some(rev) = rev {
            // Validate through gix first so that an unknown id is a NotFound.
            self.find_commit(rev)?;
            command.arg(&rev.0);
        }
        command.arg("--").arg(path);

        let output = command.output().map_err(|err| {
            if err.kind() == std::io::ErrorKind::NotFound {
                Error::new(ErrorKind::GitNotFound, err.to_string())
            } else {
                Error::internal(err)
            }
        })?;
        if !output.status.success() {
            let message = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(if message.contains("no such path") {
                Error::new(
                    ErrorKind::NotFound {
                        what: path.to_string(),
                    },
                    message,
                )
            } else {
                Error::new(
                    ErrorKind::GitFailed {
                        command: "blame".into(),
                        reason: crate::failure::classify(&message),
                        message,
                    },
                    "git blame failed",
                )
            });
        }
        parse_porcelain(&output.stdout)
    }
}

struct CommitInfo {
    author: Signature,
    summary: String,
}

fn parse_porcelain(out: &[u8]) -> Result<Blame> {
    let bad = |what: &str| Error::internal(format!("unexpected git blame output: {what}"));
    let mut infos: HashMap<String, CommitInfo> = HashMap::new();
    let mut lines = Vec::new();
    let mut hunks: Vec<BlameHunk> = Vec::new();

    let mut current: Option<String> = None;
    // Metadata of a commit being read, which ends at the first content line.
    let mut pending = (String::new(), String::new(), 0i64, 0i32, String::new());

    for raw in out.split(|&b| b == b'\n') {
        if let Some(content) = raw.strip_prefix(b"\t") {
            let sha = current.take().ok_or_else(|| bad("content before header"))?;
            if !infos.contains_key(&sha) {
                let (name, email, time, offset, summary) = std::mem::take(&mut pending);
                infos.insert(
                    sha.clone(),
                    CommitInfo {
                        author: Signature {
                            name,
                            email,
                            time,
                            offset,
                        },
                        summary,
                    },
                );
            }
            let line_no = lines.len() as u32;
            lines.push(String::from_utf8_lossy(content).into_owned());
            match hunks.last_mut() {
                Some(last) if last.commit.0 == sha && last.start + last.len == line_no => {
                    last.len += 1;
                }
                _ => {
                    let info = &infos[&sha];
                    hunks.push(BlameHunk {
                        start: line_no,
                        len: 1,
                        commit: CommitId(sha),
                        author: info.author.clone(),
                        summary: info.summary.clone(),
                    });
                }
            }
            continue;
        }
        let text = raw.to_str_lossy();
        let first = text.split(' ').next().unwrap_or_default();
        if current.is_none() && first.len() >= 40 && first.bytes().all(|b| b.is_ascii_hexdigit()) {
            current = Some(first.to_string());
            continue;
        }
        if let Some(v) = text.strip_prefix("author ") {
            pending.0 = v.to_string();
        } else if let Some(v) = text.strip_prefix("author-mail ") {
            pending.1 = v.trim_start_matches('<').trim_end_matches('>').to_string();
        } else if let Some(v) = text.strip_prefix("author-time ") {
            pending.2 = v.parse().unwrap_or_default();
        } else if let Some(v) = text.strip_prefix("author-tz ") {
            pending.3 = parse_tz(v);
        } else if let Some(v) = text.strip_prefix("summary ") {
            pending.4 = v.to_string();
        }
    }
    Ok(Blame { lines, hunks })
}

/// `+0130` / `-0800` to seconds east of UTC.
fn parse_tz(tz: &str) -> i32 {
    let sign = if tz.starts_with('-') { -1 } else { 1 };
    let digits = tz.trim_start_matches(['+', '-']);
    let (Some(h), Some(m)) = (digits.get(..2), digits.get(2..4)) else {
        return 0;
    };
    sign * (h.parse::<i32>().unwrap_or(0) * 3600 + m.parse::<i32>().unwrap_or(0) * 60)
}
