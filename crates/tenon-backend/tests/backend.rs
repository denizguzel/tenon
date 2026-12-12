//! The same scenario runs against a `LocalBackend` and against a `RemoteBackend` talking to
//! `serve` over in-memory pipes, proving both paths behave identically.

#![allow(clippy::unwrap_used)] // Test helpers may panic; that is how tests fail.
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use tenon_backend::{Backend, LocalBackend, RemoteBackend, serve};
use tenon_model::{ErrorKind, FileChange, Head, RepoEvent, RepoId, RepoStatus};
use tenon_watch::WatchConfig;

const EVENT_TIMEOUT: Duration = Duration::from_secs(3);

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args([
            "-c",
            "init.defaultBranch=master",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git must be installed to run these tests");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn repo_with_one_commit() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q"]);
    std::fs::write(dir.path().join("README.md"), "hello\n").unwrap();
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-q", "-m", "init"]);
    dir
}

#[track_caller]
fn next_status(events: &flume::Receiver<RepoEvent>, repo: RepoId) -> RepoStatus {
    loop {
        match events.recv_timeout(EVENT_TIMEOUT) {
            Ok(RepoEvent::StatusChanged {
                repo: r, status, ..
            }) if r == repo => return status,
            Ok(_) => {}
            Err(err) => panic!("no status change within {EVENT_TIMEOUT:?}: {err}"),
        }
    }
}

fn scenario(backend: &dyn Backend) {
    let dir = repo_with_one_commit();
    let events = backend.subscribe();

    let info = backend.open_repo(dir.path().to_str().unwrap()).unwrap();
    let status = backend.status(info.id).unwrap();
    assert_eq!(status.head, Head::Branch("master".into()));
    assert!(status.entries.is_empty());

    std::fs::write(dir.path().join("README.md"), "changed\n").unwrap();
    let status = next_status(&events, info.id);
    assert_eq!(status.entries.len(), 1);
    assert_eq!(status.entries[0].unstaged, Some(FileChange::Modified));

    // Editing the already modified file again keeps the status but is still reported.
    std::fs::write(dir.path().join("README.md"), "changed again\n").unwrap();
    loop {
        match events.recv_timeout(EVENT_TIMEOUT) {
            Ok(RepoEvent::FilesChanged { repo }) if repo == info.id => break,
            Ok(RepoEvent::StatusChanged { .. }) => panic!("the status did not change"),
            Ok(_) => {}
            Err(err) => panic!("no FilesChanged within {EVENT_TIMEOUT:?}: {err}"),
        }
    }

    std::fs::write(dir.path().join("README.md"), "hello\n").unwrap();
    assert!(next_status(&events, info.id).entries.is_empty());

    let metrics = backend.metrics(info.id).unwrap();
    assert_eq!(metrics.tracked_files, 1);
    assert_eq!(metrics.commits, 1);
    assert_eq!(metrics.os, std::env::consts::OS);
    if cfg!(target_os = "linux") {
        assert!(metrics.watched_dirs.unwrap() >= 1);
        assert!(metrics.watch_limit.is_some());
    }

    backend
        .write_probe_file(info.id, "probe.txt".into(), Some(b"x".to_vec()))
        .unwrap();
    assert!(
        next_status(&events, info.id)
            .entries
            .iter()
            .any(|entry| entry.path == "probe.txt")
    );
    backend
        .write_probe_file(info.id, "probe.txt".into(), None)
        .unwrap();
    assert!(next_status(&events, info.id).entries.is_empty());

    let missing = tempfile::tempdir().unwrap();
    let err = backend
        .open_repo(missing.path().to_str().unwrap())
        .unwrap_err();
    assert!(
        matches!(err.kind, ErrorKind::NotARepository { .. }),
        "{err}"
    );

    backend.close_repo(info.id).unwrap();
    let err = backend.status(info.id).unwrap_err();
    assert_eq!(err.kind, ErrorKind::UnknownRepo);
}

#[test]
fn local_backend() {
    scenario(&LocalBackend::new(WatchConfig::default()));
}

#[test]
fn remote_backend_over_pipes() {
    let (client_rx, server_tx) = std::io::pipe().unwrap();
    let (server_rx, client_tx) = std::io::pipe().unwrap();
    let server = std::thread::spawn(move || {
        serve(
            &LocalBackend::new(WatchConfig::default()),
            server_rx,
            server_tx,
        )
    });

    let remote = RemoteBackend::connect(client_rx, client_tx).unwrap();
    assert_eq!(remote.agent_version(), env!("CARGO_PKG_VERSION"));
    scenario(&remote);

    // Dropping the client closes the pipe, which must shut the server down cleanly.
    let events = remote.subscribe();
    drop(remote);
    server.join().unwrap().unwrap();
    assert!(
        events.recv().is_err(),
        "event stream must end with the connection"
    );
}

#[test]
fn remote_calls_fail_once_the_agent_is_gone() {
    let (client_rx, server_tx) = std::io::pipe().unwrap();
    let (server_rx, client_tx) = std::io::pipe().unwrap();
    let server = std::thread::spawn(move || {
        // Say hello, then hang up without answering anything.
        let _ = serve(
            &LocalBackend::new(WatchConfig::default()),
            std::io::empty(),
            server_tx,
        );
        drop(server_rx);
    });
    let remote = RemoteBackend::connect(client_rx, client_tx).unwrap();
    server.join().unwrap();

    let err = remote.status(RepoId(1)).unwrap_err();
    assert_eq!(err.kind, ErrorKind::AgentDisconnected);
}

#[test]
fn debug_write_file_rejects_escaping_paths() {
    let dir = repo_with_one_commit();
    let backend = LocalBackend::new(WatchConfig::default());
    let info = backend.open_repo(dir.path().to_str().unwrap()).unwrap();
    for bad in ["../outside", "/etc/passwd", "a/../../b"] {
        assert!(
            backend.debug_write_file(info.id, bad, Some(b"x")).is_err(),
            "{bad}"
        );
    }
    backend
        .debug_write_file(info.id, "probe.txt", Some(b"x"))
        .unwrap();
    assert!(dir.path().join("probe.txt").exists());
    backend
        .debug_write_file(info.id, "probe.txt", None)
        .unwrap();
    assert!(!dir.path().join("probe.txt").exists());
}

/// Serves a fresh `LocalBackend` over in-memory pipes, standing in for `wsl.exe`.
#[derive(Debug, Default)]
struct PipeLauncher {
    launches: std::sync::atomic::AtomicUsize,
    /// When set, the agent hangs up right after saying hello.
    hang_up: bool,
}

impl tenon_backend::AgentLauncher for PipeLauncher {
    fn launch(&self, _distro: &str) -> tenon_model::Result<RemoteBackend> {
        self.launches
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let (client_rx, server_tx) = std::io::pipe().unwrap();
        let (server_rx, client_tx) = std::io::pipe().unwrap();
        let hang_up = self.hang_up;
        std::thread::spawn(move || {
            let backend = LocalBackend::new(WatchConfig::default());
            if hang_up {
                let _ = serve(&backend, std::io::empty(), server_tx);
            } else {
                let _ = serve(&backend, server_rx, server_tx);
            }
        });
        RemoteBackend::connect(client_rx, client_tx)
    }
}

// The fake agent serves the temp repository under a WSL path built from its Linux path.
#[cfg(unix)]
#[test]
fn router_sends_wsl_paths_to_the_agent() {
    use tenon_backend::Router;

    let dir = repo_with_one_commit();
    let linux_path = dir.path().to_str().unwrap();
    let unc_path = format!(r"\\wsl.localhost\Test{}", linux_path.replace('/', r"\"));
    let router = Router::new(
        LocalBackend::new(WatchConfig::default()),
        PipeLauncher::default(),
    );

    let local = router.resolve(linux_path).unwrap();
    assert_eq!(
        (local.distro.as_deref(), local.path.as_str()),
        (None, linux_path)
    );

    let remote = router.resolve(&unc_path).unwrap();
    assert_eq!(
        (remote.distro.as_deref(), remote.path.as_str()),
        (Some("Test"), linux_path)
    );
    scenario(remote.backend.as_ref());

    // The same agent serves later requests for that distribution.
    let again = router.resolve(&unc_path).unwrap();
    assert!(std::sync::Arc::ptr_eq(&remote.backend, &again.backend));
}

#[test]
fn router_restarts_an_agent_that_exited() {
    use std::sync::atomic::Ordering;
    use tenon_backend::Router;

    let launcher = std::sync::Arc::new(PipeLauncher {
        hang_up: true,
        ..Default::default()
    });
    #[derive(Debug)]
    struct Shared(std::sync::Arc<PipeLauncher>);
    impl tenon_backend::AgentLauncher for Shared {
        fn launch(&self, distro: &str) -> tenon_model::Result<RemoteBackend> {
            self.0.launch(distro)
        }
    }
    let router = Router::new(
        LocalBackend::new(WatchConfig::default()),
        Shared(launcher.clone()),
    );

    let first = router.resolve(r"\\wsl$\Test\tmp").unwrap();
    let events = first.backend.subscribe();
    assert!(
        events.recv_timeout(EVENT_TIMEOUT).is_err(),
        "stream ends when the agent exits"
    );
    router.resolve(r"\\wsl$\Test\tmp").unwrap();
    assert_eq!(launcher.launches.load(Ordering::SeqCst), 2);
}
