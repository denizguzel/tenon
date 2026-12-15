//! The engine against today's log and layout, and updates against builds from scratch, on
//! real repositories made with the git CLI.

#![allow(clippy::unwrap_used)]

mod common;

use std::path::Path;

use tenon_graph::{Graph, GraphQuery};
use tenon_model::{LogOrder, LogQuery};
use tenon_test_support::{command, git, git_trimmed, init};

/// Commits (empty) with author and committer time `time` (seconds).
fn commit_at(dir: &Path, message: &str, time: i64) {
    let date = format!("{time} +0000");
    let out = command(dir, &["commit", "-q", "--allow-empty", "-m", message])
        .env("GIT_AUTHOR_DATE", &date)
        .env("GIT_COMMITTER_DATE", &date)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A merge of `branches` into the current branch at `time`.
fn merge_at(dir: &Path, branches: &[&str], time: i64) {
    let date = format!("{time} +0000");
    let mut args = vec!["merge", "-q", "--no-ff", "-m", "merge"];
    args.extend(branches);
    let out = command(dir, &args)
        .env("GIT_AUTHOR_DATE", &date)
        .env("GIT_COMMITTER_DATE", &date)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A history with merges, an octopus merge, clock skew, equal times, tags (one annotated,
/// on an old commit, one on a tree), an orphan branch and a remote-tracking ref.
fn rich_repo(dir: &Path) {
    let t = 1_700_000_000;
    commit_at(dir, "root", t);
    commit_at(dir, "a1", t + 10);
    git(dir, &["tag", "-a", "-m", "old", "v-old"]);
    git(dir, &["branch", "side"]);
    git(dir, &["branch", "two"]);
    git(dir, &["branch", "three"]);
    commit_at(dir, "a2", t + 20);
    git(dir, &["checkout", "-q", "side"]);
    commit_at(dir, "s1", t + 15);
    // Clock skew: a child older than its parent.
    commit_at(dir, "s2 skewed", t + 5);
    git(dir, &["checkout", "-q", "two"]);
    // Equal committer times on several lines.
    commit_at(dir, "two-1", t + 30);
    commit_at(dir, "two-2", t + 30);
    git(dir, &["checkout", "-q", "three"]);
    commit_at(dir, "three-1", t + 30);
    commit_at(dir, "three-2", t + 30);
    git(dir, &["checkout", "-q", "master"]);
    merge_at(dir, &["side"], t + 40);
    merge_at(dir, &["two", "three"], t + 50);
    commit_at(dir, "a3", t + 30);
    git(dir, &["checkout", "-q", "--orphan", "orphan"]);
    commit_at(dir, "orphan-1", t + 25);
    commit_at(dir, "orphan-2", t + 45);
    git(dir, &["checkout", "-q", "master"]);
    let tree = git_trimmed(dir, &["rev-parse", "HEAD^{tree}"]);
    git(dir, &["tag", "tree-tag", &tree]);
    let side = git_trimmed(dir, &["rev-parse", "side~1"]);
    git(dir, &["update-ref", "refs/remotes/origin/side", &side]);
    git(dir, &["tag", "light", "side~1"]);
}

fn queries() -> Vec<LogQuery> {
    let mut out = Vec::new();
    for order in [LogOrder::Date, LogOrder::Topological] {
        for first_parent in [false, true] {
            out.push(LogQuery {
                order,
                first_parent,
                ..LogQuery::default()
            });
        }
        out.push(LogQuery {
            order,
            hidden: vec!["refs/heads/orphan".into(), "refs/heads/two".into()],
            ..LogQuery::default()
        });
        out.push(LogQuery {
            order,
            only: vec!["refs/heads/side".into(), "refs/tags/v-old".into()],
            ..LogQuery::default()
        });
        out.push(LogQuery {
            order,
            reflog: true,
            ..LogQuery::default()
        });
    }
    out
}

#[test]
fn matches_todays_log_and_layout() {
    let repo = init();
    let dir = repo.path();
    rich_repo(dir);
    for query in queries() {
        let graph = common::open(dir, &query);
        common::assert_matches_today(dir, &graph, &query);
    }
}

#[test]
fn matches_with_a_commit_graph_and_commits_outside_it() {
    let repo = init();
    let dir = repo.path();
    rich_repo(dir);
    git(dir, &["commit-graph", "write", "--reachable"]);
    for query in queries() {
        common::assert_matches_today(dir, &common::open(dir, &query), &query);
    }
    // New commits the file does not have.
    commit_at(dir, "after the file 1", 1_700_000_100);
    git(dir, &["checkout", "-q", "side"]);
    commit_at(dir, "after the file 2", 1_700_000_090);
    git(dir, &["checkout", "-q", "master"]);
    merge_at(dir, &["side"], 1_700_000_110);
    for query in queries() {
        let graph = common::open(dir, &query);
        common::assert_matches_today(dir, &graph, &query);
        common::assert_streaming(dir, &graph);
    }
}

#[test]
fn empty_and_unborn_repositories() {
    let repo = init();
    let dir = repo.path();
    let query = LogQuery::default();
    let mut graph = common::open(dir, &query);
    assert!(graph.is_empty());
    assert!(graph.rows(0..10, u32::MAX).is_empty());
    commit_at(dir, "first", 1_700_000_000);
    let update = graph.update().unwrap();
    assert!(update.changed);
    assert_eq!(graph.len(), 1);
    common::assert_same_as_fresh(dir, &graph);
}

#[test]
fn filtered_queries_are_refused() {
    let query = LogQuery {
        path: Some("src".into()),
        ..LogQuery::default()
    };
    assert!(GraphQuery::from_log_query(&query).is_err());
}

/// Applies `change` to the repository, updates `graph` and checks it against a fresh
/// build and against today's log.
fn check_update(dir: &Path, graph: &mut Graph, query: &LogQuery, change: impl FnOnce(&Path)) {
    change(dir);
    common::update_streaming(graph, 6);
    common::assert_same_as_fresh(dir, graph);
    common::assert_matches_today(dir, graph, query);
    common::assert_streaming(dir, graph);
}

#[test]
fn updates_equal_fresh_builds() {
    for with_file in [false, true] {
        for query in queries() {
            let repo = init();
            let dir = repo.path();
            rich_repo(dir);
            if with_file {
                git(dir, &["commit-graph", "write", "--reachable"]);
            }
            let mut graph = common::open(dir, &query);
            let t = 1_700_001_000;
            // A new commit on the checked-out branch.
            check_update(dir, &mut graph, &query, |d| commit_at(d, "new", t));
            // Nothing changed.
            let update = graph.update().unwrap();
            assert!(!update.changed);
            // A "fetch": new commits on a remote-tracking ref, older than the newest.
            check_update(dir, &mut graph, &query, |d| {
                git(d, &["checkout", "-q", "--detach", "side"]);
                commit_at(d, "fetched 1", t - 500);
                commit_at(d, "fetched 2", t - 400);
                let head = git_trimmed(d, &["rev-parse", "HEAD"]);
                git(d, &["checkout", "-q", "master"]);
                git(d, &["update-ref", "refs/remotes/origin/side", &head]);
            });
            // A branch created at an old commit, and a tag on an old commit.
            check_update(dir, &mut graph, &query, |d| {
                git(d, &["branch", "old-branch", "master~3"]);
                git(d, &["tag", "-a", "-m", "late", "late-tag", "side~1"]);
            });
            // A deleted branch: its own commits disappear.
            check_update(dir, &mut graph, &query, |d| {
                git(d, &["branch", "-D", "orphan"]);
            });
            // A force-push: a branch rewritten to a different line.
            check_update(dir, &mut graph, &query, |d| {
                git(d, &["checkout", "-q", "side"]);
                git(d, &["reset", "-q", "--hard", "side~1"]);
                commit_at(d, "rewritten", t + 50);
                git(d, &["checkout", "-q", "master"]);
            });
            // The commit-graph file rewritten.
            check_update(dir, &mut graph, &query, |d| {
                git(d, &["commit-graph", "write", "--reachable"]);
            });
            // Equal times on new lines.
            check_update(dir, &mut graph, &query, |d| {
                git(d, &["checkout", "-q", "-b", "tie", "master~2"]);
                commit_at(d, "tie 1", t);
                commit_at(d, "tie 2", t);
                git(d, &["checkout", "-q", "master"]);
                commit_at(d, "tie 3", t);
            });
        }
    }
}

/// A small deterministic generator for the property test.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
}

fn branches(dir: &Path) -> Vec<String> {
    git_trimmed(
        dir,
        &["for-each-ref", "--format=%(refname:short)", "refs/heads"],
    )
    .lines()
    .map(str::to_owned)
    .collect()
}

/// Random changes to a repository, each followed by an update that must equal a build from
/// scratch (and, now and then, today's log).
#[test]
fn random_changes_update_like_fresh_builds() {
    for (seed, first_parent, reflog) in [
        (1u64, false, false),
        (7, false, false),
        (42, false, false),
        (3, true, false),
        (12, false, true),
    ] {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let repo = init();
        let dir = repo.path();
        let mut t = 1_700_000_000i64;
        commit_at(dir, "root", t);
        let query = LogQuery {
            order: if seed % 2 == 0 {
                LogOrder::Topological
            } else {
                LogOrder::Date
            },
            first_parent,
            reflog,
            ..LogQuery::default()
        };
        let mut graph = common::open(dir, &query);
        for step in 0..40 {
            let names = branches(dir);
            let pick = names[rng.below(names.len() as u64) as usize].clone();
            // Times mostly increase, with ties and skew.
            t += rng.below(5) as i64 - 1;
            match rng.below(9) {
                0..=2 => {
                    git(dir, &["checkout", "-q", &pick]);
                    commit_at(dir, &format!("c{step}"), t);
                }
                3 => {
                    let name = format!("b{step}");
                    let back = rng.below(3);
                    let start = format!("{pick}~{back}");
                    if command(dir, &["rev-parse", "-q", "--verify", &start])
                        .output()
                        .unwrap()
                        .status
                        .success()
                    {
                        git(dir, &["branch", &name, &start]);
                    }
                }
                4 if names.len() > 1 => {
                    let other = names
                        .iter()
                        .find(|n| **n != pick)
                        .cloned()
                        .unwrap_or_default();
                    git(dir, &["checkout", "-q", &pick]);
                    merge_at(dir, &[&other], t);
                }
                5 if names.len() > 1 && pick != "master" => {
                    git(dir, &["checkout", "-q", "master"]);
                    git(dir, &["branch", "-D", &pick]);
                }
                6 => {
                    git(dir, &["checkout", "-q", &pick]);
                    let back = rng.below(2) + 1;
                    let _ =
                        command(dir, &["reset", "-q", "--hard", &format!("HEAD~{back}")]).output();
                    commit_at(dir, &format!("rewrite{step}"), t);
                }
                7 => {
                    git(dir, &["tag", &format!("t{step}"), &pick]);
                }
                _ => {
                    git(dir, &["commit-graph", "write", "--reachable"]);
                }
            }
            common::update_streaming(&mut graph, 1 + step % 9);
            common::assert_same_as_fresh(dir, &graph);
            common::assert_streaming(dir, &graph);
            if step % 10 == 9 {
                common::assert_matches_today(dir, &graph, &query);
            }
        }
    }
}

#[test]
fn shallow_clones_match() {
    let origin = init();
    rich_repo(origin.path());
    let clone = tempfile::tempdir().unwrap();
    let url = format!("file://{}", origin.path().display());
    git(
        clone.path(),
        &[
            "clone",
            "-q",
            "--depth",
            "2",
            "--no-single-branch",
            &url,
            ".",
        ],
    );
    let query = LogQuery::default();
    let graph = common::open(clone.path(), &query);
    common::assert_matches_today(clone.path(), &graph, &query);
}

#[test]
fn a_saved_graph_reopens_like_a_fresh_build() {
    for with_file in [false, true] {
        let repo = init();
        let dir = repo.path();
        rich_repo(dir);
        if with_file {
            git(dir, &["commit-graph", "write", "--reachable"]);
        }
        let cache = tempfile::tempdir().unwrap();
        let query = LogQuery::default();
        let graph_query = GraphQuery::from_log_query(&query).unwrap();
        let file = cache
            .path()
            .join(tenon_graph::cache_file_name(dir, &graph_query));
        let graph = common::open(dir, &query);
        graph.save(&file).unwrap();

        // The first screen, from the small file.
        let screen = Graph::cached_first_screen(dir, &graph_query, common::options(), &file, 5)
            .unwrap()
            .expect("unchanged repository");
        let fresh = common::open(dir, &query);
        assert_eq!(screen.len(), 5.min(fresh.len()));
        let summaries = fresh.summaries(0..5).unwrap();
        let rows = fresh.rows(0..5, u32::MAX);
        for (ix, row) in screen.iter().enumerate() {
            assert_eq!(row.summary, summaries[ix]);
            assert_eq!(row.graph, rows[ix]);
        }

        // Unchanged.
        let (reopened, used) =
            Graph::open_cached(dir, graph_query.clone(), common::options(), &file).unwrap();
        assert!(used);
        common::assert_same_as_fresh(dir, &reopened);

        // Changed since it was saved: new commits, a deleted branch.
        commit_at(dir, "after saving", 1_700_002_000);
        git(dir, &["branch", "-D", "orphan"]);
        assert!(
            Graph::cached_first_screen(dir, &graph_query, common::options(), &file, 5)
                .unwrap()
                .is_none()
        );
        let (reopened, used) =
            Graph::open_cached(dir, graph_query.clone(), common::options(), &file).unwrap();
        assert!(used);
        common::assert_same_as_fresh(dir, &reopened);
        common::assert_matches_today(dir, &reopened, &query);

        // Another query does not use it.
        let other = GraphQuery {
            first_parent: true,
            ..graph_query.clone()
        };
        let (_, used) = Graph::open_cached(dir, other, common::options(), &file).unwrap();
        assert!(!used);

        // The commit-graph file rewritten: built again.
        git(dir, &["commit-graph", "write", "--reachable"]);
        let (reopened, used) =
            Graph::open_cached(dir, graph_query.clone(), common::options(), &file).unwrap();
        assert!(!used);
        common::assert_same_as_fresh(dir, &reopened);

        // A damaged file is ignored.
        let mut bytes = std::fs::read(&file).unwrap();
        let middle = bytes.len() / 2;
        bytes[middle] ^= 0x40;
        std::fs::write(&file, &bytes).unwrap();
        let (reopened, used) =
            Graph::open_cached(dir, graph_query.clone(), common::options(), &file).unwrap();
        assert!(!used);
        common::assert_same_as_fresh(dir, &reopened);
        std::fs::write(&file, &bytes[..middle]).unwrap();
        let (_, used) = Graph::open_cached(dir, graph_query, common::options(), &file).unwrap();
        assert!(!used);
    }
}

/// Many starting points, many equal committer times and old tags: the lazy walk must
/// resolve uncertain starting points, detect ties and start over, and still give exactly
/// the full walk's rows.
#[test]
fn lazy_first_screens_survive_ties_and_old_tags() {
    let mut restarted = 0;
    for seed in 1..=6u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let repo = init();
        let dir = repo.path();
        let t = 1_700_000_000i64;
        commit_at(dir, "root", t);
        for i in 0..30 {
            let names = branches(dir);
            let pick = names[rng.below(names.len() as u64) as usize].clone();
            git(dir, &["checkout", "-q", &pick]);
            // Few distinct times: ties everywhere, sometimes older than the parent.
            let time = t + (rng.below(4) as i64) * 10 + i64::from(i / 10) * 5;
            match rng.below(6) {
                0 => git(dir, &["branch", &format!("b{i}")]),
                1 => git(dir, &["tag", &format!("old{i}"), &format!("{pick}~0")]),
                2 if names.len() > 1 => {
                    let other = names
                        .iter()
                        .find(|n| **n != pick)
                        .cloned()
                        .unwrap_or_default();
                    merge_at(dir, &[&other], time);
                }
                _ => commit_at(dir, &format!("c{i}"), time),
            }
        }
        // Tags on the oldest commits, which only resolve at the end of the walk.
        git(dir, &["tag", "-a", "-m", "first", "first-tag", "master~0"]);
        // Corrected commit dates (generation numbers v2) or topological levels (v1).
        let version = if seed % 2 == 0 { "1" } else { "2" };
        git(
            dir,
            &[
                "-c",
                &format!("commitGraph.generationVersion={version}"),
                "commit-graph",
                "write",
                "--reachable",
            ],
        );
        let file = std::fs::read(dir.join(".git/objects/info/commit-graph")).unwrap();
        let chunks = &file[..8 + 12 * (usize::from(file[6]) + 1)];
        assert_eq!(
            chunks.windows(4).any(|w| w == b"GDA2"),
            version == "2",
            "generation data chunk"
        );
        commit_at(dir, "after the file", t + 7);
        for first_parent in [false, true] {
            let query = LogQuery {
                first_parent,
                ..LogQuery::default()
            };
            let graph = common::open(dir, &query);
            common::assert_matches_today(dir, &graph, &query);
            common::assert_streaming(dir, &graph);
            if let Some((_, exact)) = Graph::first_ids(dir, graph.query(), usize::MAX).unwrap() {
                restarted += usize::from(exact);
            }
        }
    }
    assert!(
        restarted > 0,
        "no walk started over: the tie path is not covered"
    );
}
