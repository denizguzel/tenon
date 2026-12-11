//! Framing: a 4-byte little-endian body length followed by a postcard-encoded body.

use std::io::{self, BufReader, BufWriter, Read, Write};

use serde::{Serialize, de::DeserializeOwned};

/// Largest accepted frame body. Guards against corrupt input allocating huge buffers.
pub const MAX_FRAME_LEN: u32 = 64 * 1024 * 1024;

#[derive(Debug)]
pub struct FrameWriter<W: Write> {
    inner: BufWriter<W>,
    buf: Vec<u8>,
}

impl<W: Write> FrameWriter<W> {
    pub fn new(inner: W) -> Self {
        Self {
            inner: BufWriter::new(inner),
            buf: Vec::new(),
        }
    }

    /// Writes one message and flushes it.
    pub fn send<T: Serialize>(&mut self, msg: &T) -> io::Result<()> {
        self.buf.clear();
        self.buf.extend_from_slice(&[0; 4]);
        self.buf =
            postcard::to_extend(msg, std::mem::take(&mut self.buf)).map_err(io::Error::other)?;
        let len = u32::try_from(self.buf.len() - 4)
            .ok()
            .filter(|len| *len <= MAX_FRAME_LEN)
            .ok_or_else(|| io::Error::other("message exceeds MAX_FRAME_LEN"))?;
        self.buf[..4].copy_from_slice(&len.to_le_bytes());
        self.inner.write_all(&self.buf)?;
        self.inner.flush()
    }
}

#[derive(Debug)]
pub struct FrameReader<R: Read> {
    inner: BufReader<R>,
    buf: Vec<u8>,
}

impl<R: Read> FrameReader<R> {
    pub fn new(inner: R) -> Self {
        Self {
            inner: BufReader::new(inner),
            buf: Vec::new(),
        }
    }

    /// Reads one message. Returns `Ok(None)` if the stream ended cleanly between frames.
    pub fn recv<T: DeserializeOwned>(&mut self) -> io::Result<Option<T>> {
        let mut len = [0u8; 4];
        match self.inner.read_exact(&mut len) {
            Ok(()) => {}
            Err(err) if err.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
            Err(err) => return Err(err),
        }
        let len = u32::from_le_bytes(len);
        if len > MAX_FRAME_LEN {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("frame of {len} bytes exceeds MAX_FRAME_LEN"),
            ));
        }
        self.buf.resize(len as usize, 0);
        self.inner.read_exact(&mut self.buf)?;
        postcard::from_bytes(&self.buf)
            .map(Some)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Call, CallId, ClientMessage, Reply, ServerMessage};
    use tenon_model::{Error, ErrorKind, Head, RepoStatus};

    #[test]
    fn roundtrip() {
        let messages = vec![
            ServerMessage::Hello {
                protocol: 1,
                agent_version: "0.1.0".into(),
            },
            ServerMessage::Reply {
                id: CallId(3),
                result: Ok(Reply::Status(RepoStatus {
                    head: Head::Branch("master".into()),
                    entries: vec![],
                    bisecting: false,
                })),
            },
            ServerMessage::Reply {
                id: CallId(4),
                result: Err(Error::new(ErrorKind::UnknownRepo, "no such repo")),
            },
        ];
        let mut wire = Vec::new();
        let mut writer = FrameWriter::new(&mut wire);
        for msg in &messages {
            writer.send(msg).unwrap();
        }
        drop(writer);

        let mut reader = FrameReader::new(wire.as_slice());
        for expected in &messages {
            assert_eq!(&reader.recv::<ServerMessage>().unwrap().unwrap(), expected);
        }
        assert!(reader.recv::<ServerMessage>().unwrap().is_none());
    }

    #[test]
    fn truncated_frame_is_an_error() {
        let mut wire = Vec::new();
        let call = ClientMessage::Call {
            id: CallId(1),
            call: Call::OpenRepo { path: "/x".into() },
        };
        FrameWriter::new(&mut wire).send(&call).unwrap();
        wire.pop();
        assert!(
            FrameReader::new(wire.as_slice())
                .recv::<ClientMessage>()
                .is_err()
        );
    }

    #[test]
    fn oversized_length_is_rejected() {
        let wire = (MAX_FRAME_LEN + 1).to_le_bytes();
        let err = FrameReader::new(wire.as_slice())
            .recv::<ClientMessage>()
            .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }
}
