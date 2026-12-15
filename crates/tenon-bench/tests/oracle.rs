//! The harness on a small real repository: every scenario's change, the baseline's
//! update, and the oracle's verdicts.

use tenon_bench::baseline::{Baseline, Transport};
use tenon_bench::oracle::{check_against_git, compare};
use tenon_bench::scenario::{Scenario, copy_repo, make_tiny};
use tenon_bench::{GraphEngine, LogOrder, LogQuery};

#[test]
fn every_scenario_updates_to_what_a_fresh_build_shows() {
    let work = tempfile::tempdir().expect("a temp dir");
    let source = make_tiny(&work.path().join("tiny")).expect("the tiny repository");
    let query = LogQuery::default();
    for scenario in Scenario::ALL {
        let repo = work.path().join(scenario.name());
        copy_repo(&source, &repo).expect("a copy");
        scenario.prepare(&repo).expect("prepared");
        let mut engine = Baseline::open_with(&repo, &query, Transport::Local).expect("opens");
        let before = engine.full().expect("built");
        assert!(engine.first_screen(100).expect("first screen") >= 100);
        scenario.change(&repo).expect("changed");
        engine.update().expect("updated");
        let after = engine.full().expect("built again");
        if scenario == Scenario::Fetch {
            assert!(after >= before + 2_000, "{after} rows after the fetch");
        }

        let mut fresh = Baseline::open_with(&repo, &query, Transport::Local).expect("opens");
        fresh.full().expect("built");
        let comparison = compare(&mut fresh, &mut engine).expect("compared");
        assert!(
            comparison.identical(),
            "{}: {}",
            scenario.name(),
            comparison.summary()
        );

        let check = check_against_git(&repo, LogOrder::Date, &mut engine).expect("git log");
        assert!(check.valid(), "{}: {}", scenario.name(), check.summary());
        assert_eq!(check.git_rows, after);
    }
}

#[test]
fn the_oracle_sees_a_missed_change() {
    let work = tempfile::tempdir().expect("a temp dir");
    let source = make_tiny(&work.path().join("tiny")).expect("the tiny repository");
    let repo = work.path().join("copy");
    copy_repo(&source, &repo).expect("a copy");
    let query = LogQuery::default();
    let mut stale = Baseline::open_with(&repo, &query, Transport::Local).expect("opens");
    stale.full().expect("built");
    Scenario::Merge.prepare(&repo).expect("prepared");
    Scenario::Merge.change(&repo).expect("changed");
    // No update: the graph misses the new commits.
    let mut fresh = Baseline::open_with(&repo, &query, Transport::Local).expect("opens");
    fresh.full().expect("built");
    let comparison = compare(&mut fresh, &mut stale).expect("compared");
    assert!(!comparison.identical());
    assert!(comparison.order > 0);
    let check = check_against_git(&repo, LogOrder::Date, &mut stale).expect("git log");
    assert!(!check.valid());
    assert!(check.missing > 0, "{}", check.summary());
}

#[test]
fn the_agent_transport_counts_the_pipe() {
    let work = tempfile::tempdir().expect("a temp dir");
    let source = make_tiny(&work.path().join("tiny")).expect("the tiny repository");
    let query = LogQuery::default();
    let mut local = Baseline::open_with(&source, &query, Transport::Local).expect("opens");
    let mut agent = Baseline::open_with(&source, &query, Transport::Agent).expect("opens");
    local.full().expect("built");
    agent.full().expect("built");
    let transfer = agent.transfer();
    assert!(
        transfer.frames >= 3 && transfer.bytes > 1_000,
        "{transfer:?}"
    );
    assert_eq!(local.transfer().bytes, 0);
    assert!(
        compare(&mut local, &mut agent)
            .expect("compared")
            .identical()
    );
}
