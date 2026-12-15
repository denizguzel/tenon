//! Measures the engine on a large repository and, optionally, checks it against today's
//! log and layout and checks updates against builds from scratch.
//!
//! ```sh
//! cargo run --release -p tenon-graph --example kernel -- <repo> [<mutable copy>]
//! ```
//!
//! - `<repo>`: opened read-only; cold build, first screen, windows anywhere.
//!   `VERIFY=1` also compares every row with today's log walk and layout (slow).
//! - `<mutable copy>`: a repository the example may change (commits through
//!   `git commit-tree`, refs through `git update-ref`); each change is followed by an
//!   update, timed, and compared with a build from scratch.

#![allow(clippy::unwrap_used, unreachable_pub, dead_code)]

#[path = "../tests/common/reference.rs"]
mod reference;

use std::path::Path;
use std::process::Command;
use std::time::Instant;

use tenon_graph::{Graph, GraphQuery, Options};
use tenon_model::LogQuery;

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args([
            "-c",
            "user.name=Bench",
            "-c",
            "user.email=bench@example.com",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// A new commit with `parents` (and the first parent's tree), dated `time`.
fn commit(dir: &Path, parents: &[&str], message: &str, time: i64) -> String {
    let tree = git(dir, &["rev-parse", &format!("{}^{{tree}}", parents[0])]);
    let mut args = vec!["commit-tree".to_owned(), tree, "-m".into(), message.into()];
    for p in parents {
        args.push("-p".into());
        args.push((*p).to_owned());
    }
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let date = format!("{time} +0000");
    let out = Command::new("git")
        .args([
            "-c",
            "user.name=Bench",
            "-c",
            "user.email=bench@example.com",
        ])
        .args(&args)
        .env("GIT_AUTHOR_DATE", &date)
        .env("GIT_COMMITTER_DATE", &date)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success());
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

fn ms(d: std::time::Duration) -> String {
    format!("{:.1} ms", d.as_secs_f64() * 1000.0)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let repo = Path::new(&args[1]);
    let query = GraphQuery::default();

    // The first screen without building the graph, then the whole graph beside it.
    for _ in 0..3 {
        let clock = Instant::now();
        let screen = Graph::first_screen(repo, &query, Options::default(), 60, 32).unwrap();
        println!(
            "cold first screen alone (60 rows): {} ({} rows)",
            ms(clock.elapsed()),
            screen.map_or(0, |s| s.len())
        );
    }
    if std::env::var_os("FIRST_ONLY").is_some() {
        return;
    }
    for _ in 0..2 {
        let clock = Instant::now();
        let mut screen_at = None;
        let streamed =
            Graph::open_streaming(repo, query.clone(), Options::default(), 60, 32, |_| {
                screen_at = Some(clock.elapsed());
            })
            .unwrap();
        println!(
            "open_streaming: first screen {}, whole graph {} ({:?})",
            ms(screen_at.unwrap_or_default()),
            ms(clock.elapsed()),
            streamed.timings()
        );
    }

    let clock = Instant::now();
    let graph = Graph::open(repo, query.clone(), Options::default()).unwrap();
    let open = clock.elapsed();
    let clock = Instant::now();
    let rows = graph.rows(0..60, 32);
    let summaries = graph.summaries(0..60).unwrap();
    let first = clock.elapsed();
    println!(
        "cold open {} ({:?}); first screen (60 rows, lines + summaries) {}; total {}",
        ms(open),
        graph.timings(),
        ms(first),
        ms(open + first)
    );
    println!(
        "rows {}, widest {} lanes, {} checkpoints, {:.1} MB held",
        graph.len(),
        graph.max_lanes(),
        graph.checkpoints(),
        graph.heap_bytes() as f64 / 1e6
    );
    assert_eq!(rows.len(), summaries.len());
    // What one screen would cost over the pipe (postcard would be a bit smaller).
    let bytes: usize = rows.iter().map(|r| 4 + r.segments.len() * 5).sum::<usize>()
        + summaries
            .iter()
            .map(|s| {
                20 + 20 * s.parents.len()
                    + s.summary.len()
                    + s.author.name.len()
                    + s.author.email.len()
                    + 12
            })
            .sum::<usize>();
    println!("one screen of 60 rows: about {bytes} bytes to send");

    // Windows anywhere.
    let mut x: u64 = 0x2545_F491_4F6C_DD1D;
    let clock = Instant::now();
    let samples = 2000;
    for _ in 0..samples {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        let start = (x % graph.len() as u64) as usize;
        std::hint::black_box(graph.rows(start..start + 60, 32));
    }
    println!(
        "a 60-row window anywhere (lines only): {:.1} us on average",
        clock.elapsed().as_secs_f64() * 1e6 / f64::from(samples)
    );
    let clock = Instant::now();
    for _ in 0..200 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        let start = (x % graph.len() as u64) as usize;
        std::hint::black_box(graph.summaries(start..start + 60).unwrap());
    }
    println!(
        "60 summaries anywhere: {:.2} ms on average",
        clock.elapsed().as_secs_f64() * 1e3 / 200.0
    );

    // Saved and opened again.
    let cache = std::env::temp_dir().join(tenon_graph::cache_file_name(repo, &query));
    let clock = Instant::now();
    graph.save(&cache).unwrap();
    println!(
        "save {} ({:.1} MB)",
        ms(clock.elapsed()),
        std::fs::metadata(&cache).unwrap().len() as f64 / 1e6
    );
    for _ in 0..2 {
        let clock = Instant::now();
        let screen =
            Graph::cached_first_screen(repo, &query, Options::default(), &cache, 60).unwrap();
        println!(
            "first screen from the cache's small file: {} ({} rows)",
            ms(clock.elapsed()),
            screen.map_or(0, |s| s.len())
        );
        let clock = Instant::now();
        let (reopened, used) =
            Graph::open_cached(repo, query.clone(), Options::default(), &cache).unwrap();
        let open = clock.elapsed();
        let rows = reopened.rows(0..60, 32);
        let summaries = reopened.summaries(0..60).unwrap();
        println!(
            "open from the cache (used: {used}) {} ({:?}); with the first screen {}",
            ms(open),
            reopened.timings(),
            ms(clock.elapsed())
        );
        assert_eq!(rows, graph.rows(0..60, 32));
        assert_eq!(summaries.len(), 60);
    }
    let _ = std::fs::remove_file(&cache);
    let _ = std::fs::remove_file(cache.with_extension("head"));

    if std::env::var("VERIFY").is_ok() {
        let clock = Instant::now();
        let screen = Graph::first_screen(repo, &query, Options::default(), 2000, u32::MAX)
            .unwrap()
            .unwrap();
        let same = screen == graph.screen(2000, u32::MAX).unwrap();
        println!(
            "first 2000 rows (subjects, all lines) from the cold path equal: {same} ({})",
            ms(clock.elapsed())
        );
        let clock = Instant::now();
        let (ids, exact) = Graph::first_ids(repo, &query, usize::MAX).unwrap().unwrap();
        let all: Vec<_> = (0..graph.len()).map(|row| graph.id(row).unwrap()).collect();
        println!(
            "every prefix of the lazy walk over the file equals the full walk: {} (started over: {exact}, {})",
            ids == all,
            ms(clock.elapsed())
        );
        let clock = Instant::now();
        let (same, exact) = graph.check_lazy().unwrap();
        println!(
            "every prefix of the lazy walk over the arrays equals the full walk: {same} (started over: {exact}, {})",
            ms(clock.elapsed())
        );
        verify_against_today(repo, &graph);
    }

    if let Some(copy) = args.get(2) {
        updates(Path::new(copy));
    }
}

fn verify_against_today(repo: &Path, graph: &Graph) {
    let clock = Instant::now();
    let git = tenon_git::GitRepo::discover(repo).unwrap();
    let mut layout = reference::GraphLayout::new(8);
    let mut row = 0usize;
    let mut chunk = Vec::new();
    let mut chunk_start = 0;
    let mut widest = 0;
    let mut mismatches = 0;
    git.log_walk(&LogQuery::default(), 0, |step| {
        let tenon_git::LogStep::Match { summary, .. } = step else {
            return true;
        };
        if row == chunk_start + chunk.len() && row.is_multiple_of(4096) {
            chunk = graph.rows(row..row + 4096, 32);
            chunk_start = row;
        }
        let id = graph.id(row).map(|id| id.to_string());
        if id.as_deref() != Some(summary.id.0.as_str()) {
            mismatches += 1;
            if mismatches < 5 {
                println!("row {row}: {:?} vs today's {}", id, summary.id.0);
            }
        }
        let parents: Vec<String> = summary.parents.iter().map(|p| p.0.clone()).collect();
        let want = layout.push_drawn(&summary.id.0, &parents, 32);
        widest = widest.max(want.column + 1).max(layout.lanes());
        let ours = &chunk[row - chunk_start];
        let ours = reference::GraphRow {
            column: ours.column as usize,
            color: ours.color as usize,
            segments: ours
                .segments
                .iter()
                .map(|s| reference::RefSegment {
                    from: (s.from.0 as usize, s.from.1),
                    to: (s.to.0 as usize, s.to.1),
                    color: s.color as usize,
                })
                .collect(),
            is_merge: ours.is_merge,
        };
        if ours != want {
            mismatches += 1;
            if mismatches < 5 {
                println!("row {row}: layout differs");
            }
        }
        row += 1;
        true
    })
    .unwrap();
    println!(
        "verified {row} rows against today's log and layout in {}: {} mismatches, rows equal: {}",
        ms(clock.elapsed()),
        mismatches,
        row == graph.len()
    );
}

/// Compares `graph` with a fresh build: order and every 32-lane row (lines of all lanes
/// for a sample).
fn compare_fresh(dir: &Path, graph: &Graph) -> bool {
    let fresh = Graph::open(dir, graph.query().clone(), Options::default()).unwrap();
    if fresh.len() != graph.len() || fresh.max_lanes() != graph.max_lanes() {
        return false;
    }
    for row in 0..graph.len() {
        if graph.id(row) != fresh.id(row) {
            return false;
        }
    }
    let mut start = 0;
    while start < graph.len() {
        if graph.rows(start..start + 8192, 32) != fresh.rows(start..start + 8192, 32) {
            println!("rows from {start} differ");
            return false;
        }
        start += 8192;
    }
    for start in [0, graph.len() / 2, graph.len() - 100] {
        if graph.rows(start..start + 100, u32::MAX) != fresh.rows(start..start + 100, u32::MAX) {
            return false;
        }
    }
    true
}

fn updates(dir: &Path) {
    let mut graph = Graph::open(dir, GraphQuery::default(), Options::default()).unwrap();
    let head = git(dir, &["rev-parse", "HEAD"]);
    let branch = git(dir, &["symbolic-ref", "HEAD"]);
    let now = 1_800_000_000;
    let step = |name: &str, graph: &mut Graph, change: &dyn Fn()| {
        change();
        let clock = Instant::now();
        let mut screen_at = None;
        let mut streamed = Vec::new();
        let update = graph
            .update_streaming(60, 32, |screen| {
                screen_at = Some(clock.elapsed());
                streamed = screen;
            })
            .unwrap();
        let took = clock.elapsed();
        assert_eq!(streamed, graph.screen(60, 32).unwrap(), "streamed screen");
        println!(
            "  first screen streamed after {}",
            ms(screen_at.unwrap_or_default())
        );
        let rows = graph.rows(0..60, 32);
        let summaries = graph.summaries(0..60).unwrap();
        let screen = clock.elapsed();
        let same = if std::env::var("NO_COMPARE").is_ok() {
            "not compared".to_owned()
        } else {
            compare_fresh(dir, graph).to_string()
        };
        println!(
            "{name}: update {} (+ first screen: {}) {:?} {:?}; same as fresh: {same}",
            ms(took),
            ms(screen),
            update,
            graph.timings()
        );
        std::hint::black_box((rows, summaries));
    };
    step("nothing changed", &mut graph, &|| {});
    step("one commit on HEAD", &mut graph, &|| {
        let c = commit(dir, &["HEAD"], "bench: one commit", now);
        git(dir, &["update-ref", &branch, &c]);
    });
    step(
        "a fetch: 20 commits on a remote branch",
        &mut graph,
        &|| {
            let mut tip = git(dir, &["rev-parse", "refs/remotes/origin/master"]);
            for i in 0..20 {
                tip = commit(dir, &[&tip], &format!("bench: fetched {i}"), now + 10 + i);
            }
            git(dir, &["update-ref", "refs/remotes/origin/master", &tip]);
        },
    );
    step("a branch created at an old commit", &mut graph, &|| {
        git(dir, &["update-ref", "refs/heads/bench-old", "HEAD~5000"]);
    });
    step(
        "a commit on a branch 5000 commits back",
        &mut graph,
        &|| {
            let c = commit(dir, &["refs/heads/bench-old"], "bench: old line", now + 100);
            git(dir, &["update-ref", "refs/heads/bench-old", &c]);
        },
    );
    step("a tag on an old commit", &mut graph, &|| {
        git(dir, &["update-ref", "refs/tags/bench-tag", "HEAD~50000"]);
    });
    step("that branch deleted", &mut graph, &|| {
        git(dir, &["update-ref", "-d", "refs/heads/bench-old"]);
    });
    step("a force-push of HEAD's branch", &mut graph, &|| {
        let c = commit(dir, &["HEAD~3"], "bench: rewritten", now + 200);
        git(dir, &["update-ref", &branch, &c]);
    });
    step(
        "a commit on HEAD dated 2001 (clock skew)",
        &mut graph,
        &|| {
            let c = commit(dir, &["HEAD"], "bench: skewed", 978_307_200);
            git(dir, &["update-ref", &branch, &c]);
        },
    );
    step("a merge on HEAD", &mut graph, &|| {
        let c = commit(
            dir,
            &["HEAD", "refs/remotes/origin/master"],
            "bench: merge",
            now + 300,
        );
        git(dir, &["update-ref", &branch, &c]);
    });
    // Put the copy back.
    git(dir, &["update-ref", &branch, &head]);
    git(dir, &["update-ref", "-d", "refs/tags/bench-tag"]);
    let origin = git(dir, &["rev-parse", "refs/remotes/origin/master~20"]);
    git(dir, &["update-ref", "refs/remotes/origin/master", &origin]);
    let clock = Instant::now();
    let update = graph.update().unwrap();
    println!("restored: update {} {:?}", ms(clock.elapsed()), update);
}
