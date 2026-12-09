//! Starting `tenon-agent` inside WSL distributions, installing it there when needed.

use std::io::Write as _;
use std::process::Stdio;

use tenon_model::{Error, ErrorKind, Result};

use crate::router::AgentLauncher;
use crate::{AgentCommand, RemoteBackend};

/// A Linux `tenon-agent` binary embedded in the UI.
#[derive(Clone, Copy)]
pub struct BundledAgent {
    bytes: &'static [u8],
    file_name: &'static str,
}

impl BundledAgent {
    /// `file_name` must change whenever the binary does (e.g. include a content hash), so
    /// that a stale agent left in a distribution is never reused. It may only contain ASCII
    /// letters, digits, `.`, `_` and `-`, and must start with `tenon-agent-`.
    pub fn new(bytes: &'static [u8], file_name: &'static str) -> Self {
        let valid = file_name.starts_with("tenon-agent-")
            && file_name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
        assert!(valid, "invalid agent file name {file_name:?}");
        Self { bytes, file_name }
    }
}

impl std::fmt::Debug for BundledAgent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BundledAgent")
            .field("file_name", &self.file_name)
            .field("len", &self.bytes.len())
            .finish()
    }
}

/// Starts the agent of a WSL distribution through `wsl.exe`.
#[derive(Debug, Clone)]
pub enum WslLauncher {
    /// Run the agent at this Linux path, which must exist in every distribution used.
    /// Meant for development.
    Path(String),
    /// Run the bundled agent, installing it into the distribution first if needed.
    Bundled(BundledAgent),
}

impl AgentLauncher for WslLauncher {
    fn launch(&self, distro: &str) -> Result<RemoteBackend> {
        let result = match self {
            Self::Path(path) => RemoteBackend::spawn(&AgentCommand::wsl(distro, path)),
            Self::Bundled(agent) => launch_bundled(distro, *agent),
        };
        result.map_err(|err| match err.kind {
            ErrorKind::ProtocolMismatch { .. } => err,
            _ => Error::new(
                ErrorKind::AgentStartFailed {
                    distro: distro.into(),
                },
                err.detail,
            ),
        })
    }
}

/// Where agents live inside a distribution, as a shell expression.
const AGENT_DIR: &str = r#""${XDG_DATA_HOME:-$HOME/.local/share}/tenon""#;

fn launch_bundled(distro: &str, agent: BundledAgent) -> Result<RemoteBackend> {
    // Exits before saying hello if the agent is missing; that is the cue to install it.
    let run = format!(
        r#"p={AGENT_DIR}/{name}; [ -x "$p" ] || exit 127; exec "$p""#,
        name = agent.file_name
    );
    let command = AgentCommand::wsl_shell(distro, &run);
    match RemoteBackend::spawn(&command) {
        Ok(backend) => return Ok(backend),
        Err(err) => tracing::info!("no usable agent in {distro} ({}); installing", err.detail),
    }
    install(distro, agent)?;
    RemoteBackend::spawn(&command)
}

/// Copies the agent into the distribution through stdin, replacing it atomically and
/// removing other versions.
fn install(distro: &str, agent: BundledAgent) -> Result<()> {
    let script = format!(
        r#"set -e
d={AGENT_DIR}
mkdir -p "$d"
t="$d/.{name}.$$"
cat > "$t"
chmod 755 "$t"
mv -f "$t" "$d/{name}"
for f in "$d"/tenon-agent-*; do [ "$f" = "$d/{name}" ] || rm -f "$f"; done"#,
        name = agent.file_name
    );
    let mut child = AgentCommand::wsl_shell(distro, &script)
        .to_command()
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| Error::internal(format!("cannot run wsl.exe: {err}")))?;
    let written = match child.stdin.take() {
        Some(mut stdin) => stdin.write_all(agent.bytes),
        None => Err(std::io::Error::other("stdin was not piped")),
    };
    let output = child.wait_with_output().map_err(Error::internal)?;
    if !output.status.success() || written.is_err() {
        return Err(Error::internal(format!(
            "installing {} into {distro} failed ({}): {}",
            agent.file_name,
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    tracing::info!("installed {} into {distro}", agent.file_name);
    Ok(())
}
