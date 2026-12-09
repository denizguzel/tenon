//! Credential prompts travel from git through the askpass helper to the backend's client,
//! both in-process and through a real agent process.

#![allow(clippy::unwrap_used)] // Test helpers may panic; that is how tests fail.
use std::io::{BufRead as _, BufReader, Write as _};
use std::net::{Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tenon_backend::{AgentCommand, Backend, LocalBackend, RemoteBackend};
use tenon_model::{ErrorKind, OpId, Operation, RepoEvent};
use tenon_watch::WatchConfig;

fn agent() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_tenon-agent"))
}

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git must be installed to run these tests");
    assert!(out.status.success(), "git {args:?}");
}

/// An HTTP server that answers every request with "401, use Basic auth" and records the
/// `Authorization` headers it was sent.
fn unauthorized_server() -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let record = Arc::clone(&seen);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            while reader.read_line(&mut line).is_ok_and(|n| n > 0) {
                if line == "\r\n" {
                    break;
                }
                if let Some(value) = line.strip_prefix("Authorization: ") {
                    record.lock().unwrap().push(value.trim().to_owned());
                }
                line.clear();
            }
            let _ = stream.write_all(
                b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"t\"\r\n\
                  Content-Length: 0\r\nConnection: close\r\n\r\n",
            );
        }
    });
    (port, seen)
}

fn scenario(backend: Arc<dyn Backend>) {
    let dir = tempfile::tempdir().unwrap();
    let (port, seen) = unauthorized_server();
    git(dir.path(), &["init", "-q"]);
    // No credential helper may answer instead of the user.
    git(dir.path(), &["config", "credential.helper", ""]);
    git(
        dir.path(),
        &[
            "remote",
            "add",
            "origin",
            &format!("http://127.0.0.1:{port}/repo.git"),
        ],
    );

    let events = backend.subscribe();
    let repo = backend.open_repo(dir.path().to_str().unwrap()).unwrap().id;
    let runner = {
        let backend = Arc::clone(&backend);
        std::thread::spawn(move || {
            backend.run(
                repo,
                OpId(1),
                Operation::Fetch {
                    remote: None,
                    prune: false,
                },
            )
        })
    };

    let mut prompts = Vec::new();
    while prompts.len() < 2 {
        match events.recv_timeout(Duration::from_secs(20)).unwrap() {
            RepoEvent::CredentialRequested(request) => {
                assert_eq!(request.repo, repo);
                assert_eq!(request.op, OpId(1));
                let answer = if request.secret { "hunter2" } else { "user" };
                prompts.push((request.prompt.clone(), request.secret));
                backend
                    .answer_credential(request.id, Some(answer.into()))
                    .unwrap();
            }
            _ => continue,
        }
    }
    assert!(prompts[0].0.starts_with("Username for"), "{prompts:?}");
    assert!(!prompts[0].1);
    assert!(prompts[1].0.starts_with("Password for"), "{prompts:?}");
    assert!(prompts[1].1);

    // The server rejects everything, so the fetch fails, but it was sent the answers.
    let err = runner.join().unwrap().unwrap_err();
    assert!(matches!(err.kind, ErrorKind::GitFailed { .. }), "{err:?}");
    // base64("user:hunter2")
    assert!(
        seen.lock()
            .unwrap()
            .iter()
            .any(|value| value == "Basic dXNlcjpodW50ZXIy"),
        "{seen:?}"
    );
}

#[test]
fn local_backend_relays_prompts() {
    scenario(Arc::new(LocalBackend::with_askpass(
        WatchConfig::default(),
        agent(),
    )));
}

#[test]
fn agent_process_relays_prompts() {
    scenario(Arc::new(
        RemoteBackend::spawn(&AgentCommand::local(agent())).unwrap(),
    ));
}
