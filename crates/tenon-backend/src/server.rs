use std::io::{self, Read, Write};
use std::sync::{Arc, Mutex};

use tenon_model::Result;
use tenon_proto::{
    Call, ClientMessage, DebugCall, FrameReader, FrameWriter, PROTOCOL_VERSION, Reply,
    ServerMessage,
};

use crate::{Backend, LocalBackend};

/// Serves `backend` over a pair of byte streams until `input` ends.
///
/// Each call runs on its own thread, so a slow status in one repository does not hold up
/// calls for another. Returns once every call has been answered.
pub fn serve(
    backend: &LocalBackend,
    input: impl Read,
    output: impl Write + Send,
) -> io::Result<()> {
    let writer = Arc::new(Mutex::new(FrameWriter::new(output)));
    send(
        &writer,
        &ServerMessage::Hello {
            protocol: PROTOCOL_VERSION,
            agent_version: env!("CARGO_PKG_VERSION").into(),
        },
    )?;

    let (stop_tx, stop_rx) = flume::bounded::<()>(0);
    std::thread::scope(|scope| {
        let events = backend.subscribe();
        let event_writer = Arc::clone(&writer);
        scope.spawn(move || {
            loop {
                let event = flume::Selector::new()
                    .recv(&events, Result::ok)
                    .recv(&stop_rx, |_| None)
                    .wait();
                let Some(event) = event else { break };
                if send(&event_writer, &ServerMessage::Event(event)).is_err() {
                    break;
                }
            }
        });

        let mut reader = FrameReader::new(input);
        let result = loop {
            match reader.recv::<ClientMessage>() {
                Ok(Some(ClientMessage::Call { id, call })) => {
                    let writer = Arc::clone(&writer);
                    scope.spawn(move || {
                        let result = dispatch(backend, call);
                        if let Err(err) = send(&writer, &ServerMessage::Reply { id, result }) {
                            tracing::warn!("cannot send reply: {err}");
                        }
                    });
                }
                Ok(None) => break Ok(()),
                Err(err) => break Err(err),
            }
        };
        drop(stop_tx);
        result
    })
}

fn dispatch(backend: &LocalBackend, call: Call) -> Result<Reply> {
    match call {
        Call::OpenRepo { path } => backend.open_repo(&path).map(Reply::RepoOpened),
        Call::CloseRepo { repo } => backend.close_repo(repo).map(|()| Reply::Done),
        Call::Status { repo } => backend.status(repo).map(Reply::Status),
        Call::Debug(DebugCall::WriteFile {
            repo,
            rel_path,
            contents,
        }) => backend
            .debug_write_file(repo, &rel_path, contents.as_deref())
            .map(|()| Reply::Done),
    }
}

fn send<W: Write>(writer: &Mutex<FrameWriter<W>>, msg: &ServerMessage) -> io::Result<()> {
    writer
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .send(msg)
}
