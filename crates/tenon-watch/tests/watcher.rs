#![allow(clippy::unwrap_used)] // Test helpers may panic; that is how tests fail.

use std::path::Path;
use std::time::Duration;

use tenon_git::GitRepo;
use tenon_test_support::{git, write};
use tenon_watch::{RepoWatcher, Strategy, WatchConfig, WatchSignal};

const SIGNAL_TIMEOUT: Duration = Duration::from_secs(2);
const SILENCE: Duration = Duration::from_millis(300);

struct Fixture {
    dir: tempfile::TempDir,
    signals: flume::Receiver<WatchSignal>,
    _watcher: RepoWatcher,
}

impl Fixture {
    fn new(strategy: Strategy) -> Self {
        let dir = tempfile::tempdir().unwrap();
        git(dir.path(), &["init", "-q"]);
        write(dir.path(), ".gitignore", "target/\n*.log\n");
        write(dir.path(), "src/main.rs", "fn main() {}\n");
        write(dir.path(), "target/debug/out", "binary\n");
        git(dir.path(), &["add", "."]);
        git(dir.path(), &["commit", "-q", "-m", "init"]);

        let (tx, signals) = flume::unbounded();
        let config = WatchConfig {
            strategy,
            ..WatchConfig::default()
        };
        let watcher =
            RepoWatcher::start(GitRepo::discover(dir.path()).unwrap(), config, move |s| {
                let _ = tx.send(s);
            })
            .unwrap();
        Self {
            dir,
            signals,
            _watcher: watcher,
        }
    }

    fn path(&self) -> &Path {
        self.dir.path()
    }

    #[track_caller]
    fn expect_changed(&self, what: &str) {
        match self.signals.recv_timeout(SIGNAL_TIMEOUT) {
            Ok(WatchSignal::Changed { .. }) => {}
            other => panic!("expected a change after {what}, got {other:?}"),
        }
        // Drain the rest of the burst so the next expectation starts clean.
        while self
            .signals
            .recv_timeout(Duration::from_millis(100))
            .is_ok()
        {}
    }

    /// Waits until the watcher has been quiet for a moment. A watcher may still report
    /// what happened right before it started (FSEvents on macOS replays the fixture's own
    /// commit now and then), which is harmless in the app but not what the scenario tests.
    fn settle(&self) {
        let deadline = std::time::Instant::now() + SIGNAL_TIMEOUT;
        while std::time::Instant::now() < deadline && self.signals.recv_timeout(SILENCE).is_ok() {}
    }

    #[track_caller]
    fn expect_silence(&self, what: &str) {
        if let Ok(signal) = self.signals.recv_timeout(SILENCE) {
            panic!("expected no signal after {what}, got {signal:?}");
        }
    }
}

fn scenario(strategy: Strategy) {
    let f = Fixture::new(strategy);
    f.settle();
    f.expect_silence("start");

    write(f.path(), "src/main.rs", "fn main() { println!(); }\n");
    f.expect_changed("editing a tracked file");

    git(f.path(), &["add", "src/main.rs"]);
    f.expect_changed("git add");

    write(f.path(), "target/debug/out", "rebuilt\n");
    write(f.path(), "target/new/deep/file", "x\n");
    write(f.path(), "src/debug.log", "noise\n");
    f.expect_silence("writing ignored files");

    write(f.path(), ".git/objects/zz/not-really-an-object", "x\n");
    f.expect_silence("writing into .git/objects");

    std::fs::create_dir_all(f.path().join("docs/guide")).unwrap();
    f.expect_changed("creating a directory");
    write(f.path(), "docs/guide/intro.md", "# Intro\n");
    f.expect_changed("writing into a new directory");

    git(f.path(), &["checkout", "-q", "-b", "feature"]);
    f.expect_changed("switching branches");

    write(f.path(), ".gitignore", "target/\n");
    f.expect_changed("editing .gitignore");
    write(f.path(), "src/debug.log", "now visible\n");
    f.expect_changed("writing a file that is no longer ignored");
}

#[test]
fn per_directory_strategy() {
    scenario(Strategy::PerDirectory);
}

#[test]
fn recursive_strategy() {
    scenario(Strategy::Recursive);
}
