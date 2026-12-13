//! `git bisect run`: whether a bisect can be run, and why a run stopped.

use tenon_model::{BisectRunStop, Error, ErrorKind, Result};

use crate::GitRepo;
use crate::ops::{CancelToken, Finished};

impl GitRepo {
    /// Fails with [`BisectRunStop::NotReady`] unless a bisect is in progress with a good
    /// and a bad commit marked; `git bisect run` fails without a word otherwise.
    pub(crate) fn check_bisect_ready(&self, cancel: &CancelToken) -> Result<()> {
        // `git bisect start --term-old/--term-new` renames both; the bad term comes first.
        let terms = std::fs::read_to_string(self.git_dir().join("BISECT_TERMS"));
        let terms = terms.as_deref().unwrap_or("bad\ngood\n");
        let mut lines = terms.lines();
        let bad = lines.next().unwrap_or("bad");
        let good = lines.next().unwrap_or("good");
        let refs = self.query(
            &["for-each-ref", "--format=%(refname)", "refs/bisect/"],
            cancel,
        )?;
        let refs = String::from_utf8_lossy(&refs);
        let has_bad = refs
            .lines()
            .any(|name| name == format!("refs/bisect/{bad}"));
        let good_prefix = format!("refs/bisect/{good}-");
        let has_good = refs.lines().any(|name| name.starts_with(&good_prefix));
        if has_bad && has_good {
            Ok(())
        } else {
            Err(Error::new(
                ErrorKind::BisectRunStopped {
                    reason: BisectRunStop::NotReady,
                },
                format!(
                    "bisect run needs a {bad} and a {good} commit (bad: {has_bad}, good: {has_good})"
                ),
            ))
        }
    }
}

/// The error for a `git bisect run` that exited unsuccessfully, read from its output (git
/// runs with `LC_ALL=C`). Anything unrecognized is an ordinary git failure.
pub(crate) fn run_failure(finished: Finished) -> Error {
    let stdout = String::from_utf8_lossy(&finished.stdout).into_owned();
    let output = format!("{}\n{stdout}", finished.stderr);
    let detail = |what: &str| format!("git bisect run exited with {:?}: {what}", finished.code);
    if let Some(reason) = stop_reason(&output) {
        let detail = detail(finished.stderr.trim());
        return Error::new(ErrorKind::BisectRunStopped { reason }, detail);
    }
    finished.into_error("bisect")
}

fn stop_reason(output: &str) -> Option<BisectRunStop> {
    if output.contains("There are only 'skip'ped commits left to test.") {
        let candidates = output
            .lines()
            // Newer git quotes the term: "The first 'bad' commit could be any of:".
            .skip_while(|line| !line.ends_with(" commit could be any of:"))
            .skip(1)
            .map(str::trim)
            .take_while(|line| line.len() >= 7 && line.chars().all(|c| c.is_ascii_hexdigit()))
            .map(str::to_owned)
            .collect();
        return Some(BisectRunStop::OnlySkipped { candidates });
    }
    // "bisect run failed: exit code 130 from 'eval' '...' is < 0 or >= 128" and
    // "bogus exit code 127 for good revision".
    output.lines().find_map(|line| {
        let rest = line
            .split_once("bisect run failed: exit code ")
            .or_else(|| line.split_once("bogus exit code "))?
            .1;
        let end = rest
            .char_indices()
            .find(|&(ix, c)| !(c.is_ascii_digit() || (ix == 0 && c == '-')))
            .map_or(rest.len(), |(ix, _)| ix);
        let code = rest[..end].parse().ok()?;
        Some(BisectRunStop::CommandFailed { code })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_why_a_run_stopped() {
        let skipped = "running 'eval' 'exit 125'\n\
            There are only 'skip'ped commits left to test.\n\
            The first 'bad' commit could be any of:\n\
            3ddc314b69639fcf8e63088b05aef42d1c772e81\n\
            4379588bfbf1fa047c6d85d4333dea7c5798d837\n\
            We cannot bisect more!\n\
            error: bisect run cannot continue any more\n";
        assert_eq!(
            stop_reason(skipped),
            Some(BisectRunStop::OnlySkipped {
                candidates: vec![
                    "3ddc314b69639fcf8e63088b05aef42d1c772e81".into(),
                    "4379588bfbf1fa047c6d85d4333dea7c5798d837".into(),
                ]
            })
        );
        assert_eq!(
            stop_reason(
                "error: bisect run failed: exit code 130 from 'eval' 'exit 130' is < 0 or >= 128\n"
            ),
            Some(BisectRunStop::CommandFailed { code: 130 })
        );
        assert_eq!(
            stop_reason("error: bogus exit code 127 for 'good' revision\n"),
            Some(BisectRunStop::CommandFailed { code: 127 })
        );
        assert_eq!(stop_reason("fatal: something else\n"), None);
    }
}
