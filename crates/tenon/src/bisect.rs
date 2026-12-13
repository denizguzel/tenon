//! `git bisect`: the arguments of each step and what its output says. GPUI-free.

/// A step of a bisect, from the Repository menu, the bisect banner or a commit's menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Start,
    Good,
    Bad,
    Skip,
    Reset,
}

/// The git arguments of `step`, on `commit` (the checked-out one when `None`).
pub(crate) fn arguments(step: Step, commit: Option<&str>) -> Vec<String> {
    let verb = match step {
        Step::Start => "start",
        Step::Good => "good",
        Step::Bad => "bad",
        Step::Skip => "skip",
        Step::Reset => "reset",
    };
    let mut args = vec!["bisect".to_owned(), verb.to_owned()];
    if matches!(step, Step::Good | Step::Bad | Step::Skip)
        && let Some(commit) = commit
    {
        args.push(commit.to_owned());
    }
    args
}

/// Where a bisect stands after a step, read from git's output (git runs with `LC_ALL=C`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// git checked out the next commit to test.
    Testing { revisions: u32, steps: u32 },
    /// The first bad commit was found.
    Found { commit: String, subject: String },
    /// Still waiting for a good or a bad commit.
    Waiting,
}

/// Where a bisect stands, from what a step printed or from `git bisect log` (which ends
/// in `# first bad commit: [<id>] <subject>` once the commit is found, e.g. by
/// `git bisect run`).
pub(crate) fn outcome(output: &str) -> Outcome {
    let mut lines = output.lines();
    while let Some(line) = lines.next() {
        // Some git versions quote the term: `# first 'bad' commit: [...]`.
        if let Some(rest) = line.strip_prefix("# first ")
            && let Some((_, rest)) = rest.split_once(" commit: [")
            && let Some((commit, subject)) = rest.split_once(']')
        {
            return Outcome::Found {
                commit: commit.trim().to_owned(),
                subject: subject.trim().to_owned(),
            };
        }
        // Newer git quotes the term: "<id> is the first 'bad' commit".
        if let Some(commit) = line
            .strip_suffix(" is the first bad commit")
            .or_else(|| line.strip_suffix(" is the first 'bad' commit"))
        {
            // The commit follows as `git show` prints it; its subject is the first
            // indented line.
            let subject = lines
                .find_map(|line| line.strip_prefix("    "))
                .unwrap_or_default()
                .trim()
                .to_owned();
            return Outcome::Found {
                commit: commit.trim().to_owned(),
                subject,
            };
        }
    }
    // "Bisecting: 3 revisions left to test after this (roughly 2 steps)"; the last one
    // counts when several steps ran.
    let testing = output.lines().rev().find_map(|line| {
        let rest = line.strip_prefix("Bisecting: ")?;
        let mut numbers = rest
            .split(|c: char| !c.is_ascii_digit())
            .filter(|part| !part.is_empty())
            .map(|part| part.parse::<u32>().ok());
        let revisions = numbers.next()??;
        let steps = numbers.next()??;
        Some(Outcome::Testing { revisions, steps })
    });
    testing.unwrap_or(Outcome::Waiting)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_name_the_commit_only_where_git_takes_one() {
        assert_eq!(arguments(Step::Start, Some("abc")), ["bisect", "start"]);
        assert_eq!(arguments(Step::Good, None), ["bisect", "good"]);
        assert_eq!(arguments(Step::Bad, Some("abc")), ["bisect", "bad", "abc"]);
        assert_eq!(arguments(Step::Reset, Some("abc")), ["bisect", "reset"]);
    }

    #[test]
    fn reads_what_a_step_did() {
        assert_eq!(
            outcome("status: waiting for good commit(s), bad commit known\n"),
            Outcome::Waiting
        );
        assert_eq!(
            outcome(
                "Bisecting: 3 revisions left to test after this (roughly 2 steps)\n\
                 [222068b3e2d491950cf200e940a7e8d70f454d70] c4\n"
            ),
            Outcome::Testing {
                revisions: 3,
                steps: 2
            }
        );
        assert_eq!(
            outcome(
                "9bee3c6b is the first bad commit\ncommit 9bee3c6b\nAuthor: A <a@b>\n\
                 Date:   Fri Dec 11 04:46:04 2026 +0300\n\n    c7\n\n f | 2 +-\n"
            ),
            Outcome::Found {
                commit: "9bee3c6b".into(),
                subject: "c7".into()
            }
        );
        assert_eq!(
            outcome(
                "git bisect start\n# bad: [9bee3c6b] c12\ngit bisect bad 9bee3c6b\n\
                 # first bad commit: [4379588b] c7 [with brackets]\n"
            ),
            Outcome::Found {
                commit: "4379588b".into(),
                subject: "c7 [with brackets]".into()
            }
        );
        assert_eq!(
            outcome("4379588b is the first 'bad' commit\ncommit 4379588b\n\n    c7\n"),
            Outcome::Found {
                commit: "4379588b".into(),
                subject: "c7".into()
            }
        );
        assert_eq!(
            outcome("# first 'bad' commit: [4379588b] c7\n"),
            Outcome::Found {
                commit: "4379588b".into(),
                subject: "c7".into()
            }
        );
    }
}
