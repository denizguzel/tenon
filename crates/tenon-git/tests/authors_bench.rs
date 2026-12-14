//! How long [`GitRepo::log_authors`] takes on a large repository:
//! `TENON_BENCH_REPO=<path> cargo test --release -p tenon-git --test authors_bench -- --ignored --nocapture`

use std::time::Instant;

use tenon_git::GitRepo;

#[test]
#[ignore = "needs TENON_BENCH_REPO, a large repository"]
fn time_log_authors() {
    let Ok(path) = std::env::var("TENON_BENCH_REPO") else {
        return;
    };
    let repo = GitRepo::discover(std::path::Path::new(&path)).unwrap();
    for _ in 0..3 {
        let start = Instant::now();
        let authors = repo.log_authors().unwrap();
        let commits: u64 = authors.iter().map(|a| u64::from(a.commits)).sum();
        println!(
            "log_authors: {} authors, {commits} commits in {:?}; top: {:?}",
            authors.len(),
            start.elapsed(),
            authors
                .iter()
                .take(3)
                .map(|a| (&a.name, a.commits))
                .collect::<Vec<_>>()
        );
    }
}
