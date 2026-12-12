//! SSH keys (File > Configure SSH keys): the public keys in `~/.ssh` on Windows or inside
//! a WSL distribution, and making a new ed25519 key. Git in a WSL repository uses the
//! distribution's keys, so each place is listed on its own. GPUI-free.

use std::path::PathBuf;
use std::process::Command;

/// Where the keys live.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Place {
    Windows,
    Wsl(String),
}

/// A public key file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Key {
    /// The file name, such as `id_ed25519.pub`.
    pub(crate) file: String,
    /// The algorithm, such as `ssh-ed25519`.
    pub(crate) kind: String,
    /// The comment after the key, usually an email address.
    pub(crate) comment: String,
    /// The whole line, as it goes into a hosting service's settings.
    pub(crate) public: String,
}

/// The `.ssh` folder of the user on this machine (`Place::Windows`, which is macOS on a
/// Mac).
fn windows_dir() -> Option<PathBuf> {
    crate::os::home_dir().map(|home| home.join(".ssh"))
}

/// Reads one public key line; `None` for anything that is not one.
fn key(file: &str, line: &str) -> Option<Key> {
    let line = line.trim();
    let mut parts = line.splitn(3, char::is_whitespace);
    let kind = parts.next()?.to_owned();
    let _key = parts.next()?;
    let comment = parts.next().unwrap_or_default().trim().to_owned();
    Some(Key {
        file: file.to_owned(),
        kind,
        comment,
        public: line.to_owned(),
    })
}

/// The listing the WSL script prints: one `file\tkey` line per public key.
fn parse_listing(text: &str) -> Vec<Key> {
    let mut keys: Vec<Key> = text
        .lines()
        .filter_map(|line| {
            let (file, public) = line.split_once('\t')?;
            key(file, public)
        })
        .collect();
    keys.sort_by(|a, b| a.file.cmp(&b.file));
    keys
}

/// `wsl.exe` running `script` with `sh` in `distro`, the arguments after it as `$1`….
fn wsl(distro: &str, script: &str, args: &[&str]) -> Command {
    let mut command = Command::new("wsl.exe");
    command
        .args(["-d", distro, "--exec", "sh", "-c", script, "sh"])
        .args(args)
        .stdin(std::process::Stdio::null());
    hide_console(&mut command);
    command
}

fn hide_console(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}

/// The public keys in `place`, sorted by file name. Blocks; run it in the background.
pub(crate) fn list(place: &Place) -> std::io::Result<Vec<Key>> {
    match place {
        Place::Windows => {
            let Some(dir) = windows_dir() else {
                return Ok(Vec::new());
            };
            let entries = match std::fs::read_dir(&dir) {
                Ok(entries) => entries,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    return Ok(Vec::new());
                }
                Err(error) => return Err(error),
            };
            let mut keys = Vec::new();
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if !name.ends_with(".pub") {
                    continue;
                }
                let text = std::fs::read_to_string(entry.path()).unwrap_or_default();
                if let Some(key) = text.lines().next().and_then(|line| key(&name, line)) {
                    keys.push(key);
                }
            }
            keys.sort_by(|a, b| a.file.cmp(&b.file));
            Ok(keys)
        }
        Place::Wsl(distro) => {
            let script = r#"for f in "$HOME"/.ssh/*.pub; do [ -f "$f" ] && printf '%s\t%s\n' "${f##*/}" "$(head -n 1 "$f")"; done; true"#;
            let output = wsl(distro, script, &[]).output()?;
            if !output.status.success() {
                return Err(std::io::Error::other(
                    String::from_utf8_lossy(&output.stderr).trim().to_owned(),
                ));
            }
            Ok(parse_listing(&String::from_utf8_lossy(&output.stdout)))
        }
    }
}

/// The first of `id_ed25519`, `id_ed25519_2`, … that `taken` does not hold.
fn free_name(taken: impl Fn(&str) -> bool) -> String {
    let mut name = "id_ed25519".to_owned();
    let mut n = 2;
    while taken(&name) {
        name = format!("id_ed25519_{n}");
        n += 1;
    }
    name
}

/// Makes a new ed25519 key without a passphrase in `place`, never overwriting one, and
/// returns its file name. Blocks; run it in the background.
pub(crate) fn generate(place: &Place, comment: &str) -> std::io::Result<String> {
    let output = match place {
        Place::Windows => {
            let dir = windows_dir().ok_or_else(|| std::io::Error::other("no home folder"))?;
            std::fs::create_dir_all(&dir)?;
            let name = free_name(|name| dir.join(name).exists());
            let mut command = Command::new(if cfg!(windows) {
                "ssh-keygen.exe"
            } else {
                "ssh-keygen"
            });
            command
                .args(["-q", "-t", "ed25519", "-N", "", "-C", comment, "-f"])
                .arg(dir.join(&name))
                .stdin(std::process::Stdio::null());
            hide_console(&mut command);
            let output = command.output()?;
            if output.status.success() {
                return Ok(format!("{name}.pub"));
            }
            output
        }
        Place::Wsl(distro) => {
            let script = r#"mkdir -p "$HOME/.ssh" && chmod 700 "$HOME/.ssh" || exit 1
f=id_ed25519; n=2
while [ -e "$HOME/.ssh/$f" ]; do f=id_ed25519_$n; n=$((n + 1)); done
ssh-keygen -q -t ed25519 -N "" -C "$1" -f "$HOME/.ssh/$f" </dev/null && printf '%s.pub' "$f""#;
            let output = wsl(distro, script, &[comment]).output()?;
            if output.status.success() {
                return Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned());
            }
            output
        }
    };
    Err(std::io::Error::other(
        String::from_utf8_lossy(&output.stderr).trim().to_owned(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_public_keys() {
        let keys = parse_listing(
            "id_rsa.pub\tssh-rsa AAAAB3Nza work laptop\n\
             not a key line\n\
             id_ed25519.pub\tssh-ed25519 AAAAC3Nza user@example.com\n",
        );
        assert_eq!(keys.len(), 2);
        assert_eq!(keys[0].file, "id_ed25519.pub");
        assert_eq!(keys[0].kind, "ssh-ed25519");
        assert_eq!(keys[0].comment, "user@example.com");
        assert_eq!(keys[1].comment, "work laptop");
        assert_eq!(keys[1].public, "ssh-rsa AAAAB3Nza work laptop");
        assert_eq!(key("a.pub", "ssh-ed25519"), None);
    }

    #[test]
    fn never_reuses_a_key_name() {
        assert_eq!(free_name(|_| false), "id_ed25519");
        assert_eq!(
            free_name(|name| name == "id_ed25519" || name == "id_ed25519_2"),
            "id_ed25519_3"
        );
    }
}
