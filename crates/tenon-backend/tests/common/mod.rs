#![allow(clippy::unwrap_used)] // Test helpers may panic; that is how tests fail.

use std::thread::JoinHandle;

use tenon_backend::{LocalBackend, RemoteBackend, serve};
use tenon_watch::WatchConfig;

/// A `RemoteBackend` talking to a `serve`d `LocalBackend` over in-memory pipes. Dropping the
/// client shuts the server down; join the handle to see how it ended.
pub(crate) fn remote_over_pipes() -> (RemoteBackend, JoinHandle<std::io::Result<()>>) {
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
    (remote, server)
}
