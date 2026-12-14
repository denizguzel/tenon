//! `Backend::commit_context` on real repositories, through a `LocalBackend` and through a
//! `RemoteBackend` talking to `serve` over in-memory pipes; both must give the same answer.

#![allow(clippy::unwrap_used)] // Test helpers may panic; that is how tests fail.

mod common;
use std::path::Path;

use tenon_backend::{Backend, LocalBackend};
use tenon_model::{
    CommitContext, CommitContextRequest, ContextChange, ContextFile, Convention, LeftOut,
    MaskedSecret, MaskedSource, SecretKind,
};
use tenon_test_support::{commit_all, git, init, write};
use tenon_watch::WatchConfig;

fn request() -> CommitContextRequest {
    CommitContextRequest {
        amend: false,
        budget_tokens: 12_000,
        read_repo_instructions: false,
        never_send: Vec::new(),
        recent_messages: 30,
    }
}

fn context_of(backend: &dyn Backend, dir: &Path, request: CommitContextRequest) -> CommitContext {
    let info = backend.open_repo(dir.to_str().unwrap()).unwrap();
    let context = backend.commit_context(info.id, request).unwrap();
    backend.close_repo(info.id).unwrap();
    context
}

/// The context of the repository at `dir`, the same through both backends.
fn gather(dir: &Path, request: CommitContextRequest) -> CommitContext {
    let local = context_of(
        &LocalBackend::new(WatchConfig::default()),
        dir,
        request.clone(),
    );
    let (remote, server) = common::remote_over_pipes();
    let over_pipes = context_of(&remote, dir, request);
    drop(remote);
    server.join().unwrap().unwrap();
    assert_eq!(local, over_pipes);
    local
}

fn file<'a>(context: &'a CommitContext, path: &str) -> &'a ContextFile {
    context
        .files
        .iter()
        .find(|f| f.path == path)
        .unwrap_or_else(|| panic!("{path} not in {:#?}", context.files))
}

fn commit(dir: &Path, message: &str) {
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "--allow-empty", "-m", message]);
}

/// A repository with one commit, so changes are modifications against `HEAD`.
fn repo() -> tempfile::TempDir {
    let dir = init();
    write(dir.path(), "README.md", "# Project\n");
    commit_all(dir.path(), "Initial commit");
    dir
}

#[test]
fn nothing_staged_is_an_empty_context() {
    let dir = repo();
    let p = dir.path();
    write(p, "README.md", "# Project\n\nUnstaged.\n");
    write(p, "untracked.txt", "new\n");
    let context = gather(p, request());
    assert!(context.files.is_empty());
    assert!(context.diff.is_empty());
    assert_eq!(context.branch.as_deref(), Some("master"));
    assert_eq!(context.recent_messages, ["Initial commit"]);
    assert_eq!(context.amended_message, None);
}

#[test]
fn only_staged_content_counts() {
    let dir = repo();
    let p = dir.path();
    write(p, "a.txt", "one\n");
    write(p, "b.txt", "two\n");
    commit_all(p, "Add files");
    write(p, "a.txt", "one\nstaged\n");
    git(p, &["add", "a.txt"]);
    write(p, "a.txt", "one\nstaged\nunstaged in a\n");
    write(p, "b.txt", "two\nunstaged in b\n");
    write(p, "untracked.txt", "untracked\n");
    write(p, "intent.txt", "intent to add\n");
    git(p, &["add", "-N", "intent.txt"]);
    let context = gather(p, request());
    let paths: Vec<&str> = context.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["a.txt"]);
    assert_eq!(file(&context, "a.txt").added_lines, 1);
    assert!(context.diff.contains("+staged"));
    assert!(!context.diff.contains("unstaged"));
    assert!(!context.diff.contains("intent"));
}

#[test]
fn unborn_branch() {
    let dir = init();
    let p = dir.path();
    write(p, "src/main.rs", "fn main() {}\n");
    git(p, &["add", "-A"]);
    let context = gather(p, request());
    assert_eq!(context.branch.as_deref(), Some("master"));
    assert_eq!(file(&context, "src/main.rs").change, ContextChange::Added);
    assert!(context.diff.contains("+fn main() {}"));
    assert!(context.recent_messages.is_empty());
    assert_eq!(context.convention, Convention::Free);
}

#[test]
fn left_out_files() {
    let dir = repo();
    let p = dir.path();
    // Never sent: built-in rules, the exception, and a user rule.
    write(p, ".env", "API_URL=https://example.com\n");
    write(p, ".env.example", "API_URL=\n");
    write(p, "deploy/server.pem", "not really a key\n");
    write(p, "keys/id_ed25519.pub", "ssh-ed25519 AAAA\n");
    write(p, "home/.kube/config", "apiVersion: v1\n");
    write(p, "internal/notes.md", "private plans\n");
    // Binary, lockfile, generated (attribute, name, marker, long lines, attribute unset).
    std::fs::write(p.join("logo.bin"), [0u8, 1, 2, 3, 0, 255, 254]).unwrap();
    write(p, "Cargo.lock", "# lock\n[[package]]\nname = \"a\"\n");
    write(
        p,
        ".gitattributes",
        "schema/** linguist-generated\nvendor.min.js -linguist-generated\n",
    );
    write(p, "schema/api.rs", "pub struct Api;\n");
    write(p, "web/app.min.js", "var a=1;\n");
    write(p, "vendor.min.js", "var kept=1;\n");
    write(
        p,
        "src/parser.rs",
        "// @generated by a tool\npub fn parse() {}\n",
    );
    write(
        p,
        "data/blob.js",
        &format!("var d=\"{}\";\n", "ab".repeat(400)),
    );
    write(p, "src/lib.rs", "pub fn kept() {}\n");
    git(p, &["add", "-A"]);
    let mut req = request();
    req.never_send = vec!["internal/**".into()];
    let context = gather(p, req);

    let never = |pattern: &str, built_in: bool| {
        Some(LeftOut::NeverSend {
            pattern: pattern.into(),
            built_in,
        })
    };
    assert_eq!(file(&context, ".env").left_out, never(".env", true));
    assert_eq!(
        file(&context, "deploy/server.pem").left_out,
        never("*.pem", true)
    );
    assert_eq!(
        file(&context, "keys/id_ed25519.pub").left_out,
        never("id_ed25519*", true)
    );
    assert_eq!(
        file(&context, "home/.kube/config").left_out,
        never("**/.kube/config", true)
    );
    assert_eq!(
        file(&context, "internal/notes.md").left_out,
        never("internal/**", false)
    );
    assert_eq!(file(&context, ".env.example").left_out, None);
    assert_eq!(file(&context, "logo.bin").left_out, Some(LeftOut::Binary));
    assert_eq!(file(&context, "logo.bin").added_lines, 0);
    assert_eq!(
        file(&context, "Cargo.lock").left_out,
        Some(LeftOut::Lockfile)
    );
    assert_eq!(file(&context, "Cargo.lock").added_lines, 3);
    for generated in [
        "schema/api.rs",
        "web/app.min.js",
        "src/parser.rs",
        "data/blob.js",
    ] {
        assert_eq!(
            file(&context, generated).left_out,
            Some(LeftOut::Generated),
            "{generated}"
        );
    }
    assert_eq!(file(&context, "vendor.min.js").left_out, None);
    assert_eq!(file(&context, "src/lib.rs").left_out, None);

    // Only the files without a reason are in the diff.
    for sent in [
        ".env.example",
        "vendor.min.js",
        "src/lib.rs",
        ".gitattributes",
    ] {
        assert!(context.diff.contains(&format!("+++ b/{sent}\n")), "{sent}");
    }
    for absent in [
        "https://example.com",
        "not really a key",
        "AAAA",
        "apiVersion",
        "private plans",
        "[[package]]",
        "pub struct Api",
        "var a=1",
        "pub fn parse",
        "abab",
    ] {
        assert!(!context.diff.contains(absent), "{absent} was sent");
    }
}

#[test]
fn renames_and_deletions() {
    let dir = repo();
    let p = dir.path();
    let body: String = (1..=20).map(|i| format!("line {i}\n")).collect();
    write(p, "old_name.rs", &body);
    write(p, "gone.txt", "bye\n");
    commit_all(p, "Add files");
    git(p, &["mv", "old_name.rs", "new_name.rs"]);
    write(p, "new_name.rs", &body.replace("line 10\n", "line ten\n"));
    git(p, &["rm", "-q", "gone.txt"]);
    git(p, &["add", "-A"]);
    let context = gather(p, request());
    let renamed = file(&context, "new_name.rs");
    assert_eq!(renamed.change, ContextChange::Renamed);
    assert_eq!(renamed.old_path.as_deref(), Some("old_name.rs"));
    assert_eq!((renamed.added_lines, renamed.removed_lines), (1, 1));
    assert_eq!(file(&context, "gone.txt").change, ContextChange::Deleted);
    assert!(
        context
            .diff
            .contains("rename from old_name.rs\nrename to new_name.rs\n")
    );
    assert!(context.diff.contains("+line ten\n"));
    assert!(context.diff.contains("-bye\n"));
    assert_eq!(context.files.len(), 2);
}

#[test]
fn odd_file_names() {
    let dir = repo();
    let p = dir.path();
    // Windows does not allow `"` in file names.
    let quoted = if cfg!(windows) {
        "quote'name.txt"
    } else {
        "quote\"name.txt"
    };
    write(p, "with space.txt", "a\n");
    write(p, quoted, "b\n");
    write(p, "ünïcode.txt", "c\n");
    git(p, &["add", "-A"]);
    let context = gather(p, request());
    for name in ["with space.txt", quoted, "ünïcode.txt"] {
        assert_eq!(file(&context, name).left_out, None, "{name}");
    }
    assert!(context.diff.contains("+a\n") && context.diff.contains("+b\n"));
    assert!(context.diff.contains("+c\n"));
}

const SECRETS: &str = r#"fn main() {}
const AWS: &str = "AKIAQWERTYUIOP123456";
let gh = "ghp_aBcDeFgHiJkLmNoPqRsTuVwXyZ0123456789";
let jwt = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U";
password = "hunter22"
url = "postgres://app:s3cr3tpw@db/app"
let signing = "Zx9Qv2Lm8Rt4Wn6Kp1Bs7Hd3Fg5Jc0YaEuTiOo";
-----BEGIN OPENSSH PRIVATE KEY-----
b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAAMwAAAAtzc2gtZW
-----END OPENSSH PRIVATE KEY-----
fn after() {}
"#;

/// Ordinary content that must not look like secrets.
const ORDINARY: &str = r#"// Commit 2fd4e1c67a2d28fced849ee1bb76e7391b93eb12 fixed this.
const CHECKSUM: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
const FIXTURE: &str = "VGhlIHF1aWNrIGJyb3duIGZveCBqdW1wcyBvdmVyIHRoZSBsYXp5IGRvZyAxMjM0NQ==";
const SHORT: &str = "aGVsbG8gd29ybGQ=";
const ID: &str = "123e4567-e89b-12d3-a456-426614174000";
"integrity": "sha512-Rf3NbHmgPwBBjaZ9W8vU1KhYqDdLxQmzYTcVnC3K5rbGWU7wtHQ8NpsRk2Jj0x6PZ4ShFqMvEaLiOyzCBXDuA==",
fn handles_a_password(password: &str, token: Token) -> Result<(), PasswordError> {}
let max_tokens = 4096;
"#;

#[test]
fn secrets_are_masked() {
    let dir = repo();
    let p = dir.path();
    write(
        p,
        "settings.py",
        "import os\n\nAPI_TOKEN = \"q1w2e3r4t5y6\"\nDEBUG = False\n",
    );
    commit_all(p, "Add settings");
    write(
        p,
        "settings.py",
        "import os\n\nAPI_TOKEN = os.environ[\"API_TOKEN\"]\nDEBUG = False\n",
    );
    write(p, "src/config.rs", SECRETS);
    write(p, "tests/fixtures.rs", ORDINARY);
    git(p, &["add", "-A"]);
    let context = gather(p, request());

    let at = |line: u32, kind: SecretKind, removed: bool, path: &str| MaskedSecret {
        source: MaskedSource::Diff,
        path: path.into(),
        line,
        kind,
        removed,
    };
    let config = "src/config.rs";
    let mut masked = context.masked.clone();
    masked.sort_by(|a, b| (&a.path, a.line).cmp(&(&b.path, b.line)));
    assert_eq!(
        masked,
        [
            at(3, SecretKind::Assignment, true, "settings.py"),
            at(2, SecretKind::Token, false, config),
            at(3, SecretKind::Token, false, config),
            at(4, SecretKind::Token, false, config),
            at(5, SecretKind::Assignment, false, config),
            at(6, SecretKind::Assignment, false, config),
            at(7, SecretKind::HighEntropy, false, config),
            at(8, SecretKind::PrivateKey, false, config),
        ]
    );
    for secret in [
        "q1w2e3r4t5y6",
        "AKIAQWERTYUIOP123456",
        "ghp_aBcD",
        "eyJhbGci",
        "hunter22",
        "s3cr3tpw",
        "Zx9Qv2Lm8",
        "b3BlbnNzaC1rZXk",
        "END OPENSSH",
    ] {
        assert!(!context.diff.contains(secret), "{secret} was sent");
    }
    assert!(
        context
            .diff
            .contains("+const AWS: &str = \"[masked: token]\";\n")
    );
    assert!(
        context
            .diff
            .contains("+[masked: private key]\n+fn after() {}\n")
    );
    assert!(context.diff.contains("-API_TOKEN = \"[masked: secret]\"\n"));
    assert!(
        context
            .diff
            .contains("+API_TOKEN = os.environ[\"API_TOKEN\"]\n")
    );
    // The ordinary file goes out unchanged.
    for line in ORDINARY.lines() {
        assert!(context.diff.contains(&format!("+{line}\n")), "{line}");
    }
}

#[test]
fn big_diffs_fit_the_budget() {
    let dir = repo();
    let p = dir.path();
    let big: String = (1..=2000)
        .map(|i| format!("line {i} of a big file\n"))
        .collect();
    write(p, "big1.txt", &big);
    write(p, "big2.txt", &big);
    write(p, "small.txt", "a\nb\nc\n");
    git(p, &["add", "-A"]);
    let mut req = request();
    req.budget_tokens = 2000;
    let context = gather(p, req);
    assert!(context.diff.len() <= 8000, "{}", context.diff.len());
    assert_eq!(file(&context, "small.txt").left_out, None);
    assert!(context.diff.contains("+a\n+b\n+c\n"));
    for name in ["big1.txt", "big2.txt"] {
        let big = file(&context, name);
        assert_eq!(big.added_lines, 2000);
        let Some(LeftOut::Truncated { sent_lines }) = big.left_out else {
            panic!("{name}: {:?}", big.left_out);
        };
        assert!(sent_lines > 100 && sent_lines < 2000, "{sent_lines}");
        assert!(context.diff.contains(&format!("+++ b/{name}\n")));
    }
    assert!(context.diff.contains("more lines in this file left out]\n"));

    // Many files: some get a share, the rest are listed by name only.
    let dir = repo();
    let p = dir.path();
    let body: String = (1..=40).map(|i| format!("content line {i}\n")).collect();
    for i in 0..60 {
        write(p, &format!("files/f{i:02}.txt"), &body);
    }
    git(p, &["add", "-A"]);
    let mut req = request();
    req.budget_tokens = 1000;
    let context = gather(p, req);
    assert_eq!(context.files.len(), 60);
    assert!(context.diff.len() <= 4000, "{}", context.diff.len());
    let over = context
        .files
        .iter()
        .filter(|f| f.left_out == Some(LeftOut::OverBudget))
        .count();
    let truncated = context
        .files
        .iter()
        .filter(|f| matches!(f.left_out, Some(LeftOut::Truncated { .. })))
        .count();
    assert!(
        over >= 50 && truncated >= 1 && over + truncated == 60,
        "{over} {truncated}"
    );
    assert!(context.files.iter().all(|f| f.added_lines == 40));

    // No budget at all: names and counts only.
    let mut req = request();
    req.budget_tokens = 0;
    let context = gather(p, req);
    assert!(context.diff.is_empty());
    assert!(
        context
            .files
            .iter()
            .all(|f| f.left_out == Some(LeftOut::OverBudget))
    );
}

#[test]
fn amend() {
    let dir = repo();
    let p = dir.path();
    write(p, "a.txt", "one\n");
    commit_all(p, "Add a");
    write(p, "b.txt", "two\n");
    commit(p, "Add b\n\nWith a body.");
    write(p, "a.txt", "one\nmore\n");
    git(p, &["add", "a.txt"]);
    let mut req = request();
    req.amend = true;
    let context = gather(p, req);
    assert_eq!(
        context.amended_message.as_deref(),
        Some("Add b\n\nWith a body.")
    );
    let paths: Vec<&str> = context.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["a.txt", "b.txt"]);
    assert_eq!(file(&context, "b.txt").change, ContextChange::Added);
    assert!(context.diff.contains("+more\n") && context.diff.contains("+two\n"));
    // The commit being amended is not one of the recent messages.
    assert_eq!(context.recent_messages, ["Add a", "Initial commit"]);

    // Amending the first commit compares with the empty tree.
    let dir = repo();
    let mut req = request();
    req.amend = true;
    let context = gather(dir.path(), req);
    assert_eq!(file(&context, "README.md").change, ContextChange::Added);
    assert_eq!(context.amended_message.as_deref(), Some("Initial commit"));
    assert!(context.recent_messages.is_empty());

    // Without amend, the same repository has nothing staged.
    assert!(gather(dir.path(), request()).files.is_empty());
}

#[test]
fn branch_issue_keys() {
    let dir = repo();
    let p = dir.path();
    for (branch, key) in [
        ("feature/PROJ-142-retry-backoff", Some("PROJ-142")),
        ("fix/#42-crash", Some("#42")),
        ("GH-7", Some("GH-7")),
        ("user/eng-9-search", Some("ENG-9")),
        ("12-fix-the-crash", Some("#12")),
        ("release-2024", None),
        ("feature/retry", None),
    ] {
        git(p, &["checkout", "-q", "-b", branch]);
        let context = gather(p, request());
        assert_eq!(context.branch.as_deref(), Some(branch));
        assert_eq!(context.issue_key.as_deref(), key, "{branch}");
        git(p, &["checkout", "-q", "master"]);
    }
    git(p, &["checkout", "-q", "--detach"]);
    let context = gather(p, request());
    assert_eq!((context.branch, context.issue_key), (None, None));
}

#[test]
fn recent_messages_and_conventions() {
    let dir = repo();
    let p = dir.path();
    for (i, message) in [
        "feat(ui): add the commit box",
        "fix(git): read renames",
        "feat(ui): sparkle button",
        "docs: explain the budget",
        "chore(deps): bump serde",
    ]
    .iter()
    .enumerate()
    {
        write(p, &format!("f{i}.txt"), message);
        commit(p, message);
    }
    // A merge on the first-parent line is skipped.
    git(p, &["checkout", "-q", "-b", "side"]);
    write(p, "side.txt", "side\n");
    commit(p, "side work");
    git(p, &["checkout", "-q", "master"]);
    git(
        p,
        &[
            "merge",
            "-q",
            "--no-ff",
            "-m",
            "Merge branch 'side'",
            "side",
        ],
    );

    let mut req = request();
    req.recent_messages = 3;
    let context = gather(p, req);
    assert_eq!(
        context.recent_messages,
        [
            "chore(deps): bump serde",
            "docs: explain the budget",
            "feat(ui): sparkle button"
        ]
    );
    // Detected from more subjects than were asked for (side work is not first-parent).
    assert_eq!(
        context.convention,
        Convention::Conventional {
            types: vec!["feat".into(), "chore".into(), "docs".into(), "fix".into()],
            scopes: vec!["ui".into(), "deps".into(), "git".into()],
        }
    );

    let dir = repo();
    let p = dir.path();
    for message in ["✨ Add search", "🐛 Fix the crash", ":memo: Document it"] {
        commit(p, message);
    }
    assert_eq!(context_of_default(p).convention, Convention::Gitmoji);

    let dir = repo();
    let p = dir.path();
    for message in ["Add search", "Fix the crash", "Document it"] {
        commit(p, message);
    }
    let mut req = request();
    req.recent_messages = 0;
    let context = gather(p, req);
    assert_eq!(context.convention, Convention::Free);
    assert!(context.recent_messages.is_empty());
}

fn context_of_default(dir: &Path) -> CommitContext {
    gather(dir, request())
}

#[test]
fn repository_instructions() {
    let dir = repo();
    let p = dir.path();
    write(
        p,
        ".github/commit-instructions.md",
        "Write subjects in English.\nNever mention the client.\n",
    );
    write(p, ".gitmessage", "# Subject: what and why\n");
    git(p, &["config", "commit.template", ".gitmessage"]);
    write(
        p,
        "commitlint.config.js",
        "module.exports = { extends: ['@commitlint/config-conventional'] };\n",
    );
    write(
        p,
        ".cz.toml",
        "[tool.commitizen]\nname = \"cz_conventional_commits\"\n",
    );
    write(
        p,
        "pyproject.toml",
        "[project]\nname = \"x\"\n\n[tool.commitizen]\nversion = \"1.0\"\napi_key = \"a1b2c3d4e5f6\"\n\n[tool.black]\nline-length = 88\n",
    );
    let long: String = (0..1000).map(|i| format!("rule number {i}\n")).collect();
    write(p, ".commitlintrc.yml", &long);

    let context = gather(p, request());
    assert!(context.instructions.is_empty());

    let mut req = request();
    req.read_repo_instructions = true;
    let context = gather(p, req);
    let sources: Vec<&str> = context
        .instructions
        .iter()
        .map(|i| i.source.as_str())
        .collect();
    assert_eq!(
        sources,
        [
            ".github/commit-instructions.md",
            "commit.template",
            "commitlint.config.js",
            ".commitlintrc.yml",
            ".cz.toml",
            "pyproject.toml"
        ]
    );
    assert_eq!(
        context.instructions[0].text,
        "Write subjects in English.\nNever mention the client."
    );
    assert_eq!(context.instructions[1].text, "# Subject: what and why");
    let cut = &context.instructions[3].text;
    assert!(
        cut.len() <= 4096 && cut.ends_with(char::is_numeric),
        "{}",
        cut.len()
    );
    assert_eq!(
        context.instructions[5].text,
        "[tool.commitizen]\nversion = \"1.0\"\napi_key = \"[masked: secret]\""
    );
    assert_eq!(
        context.masked,
        [MaskedSecret {
            source: MaskedSource::Instruction,
            path: "pyproject.toml".into(),
            line: 3,
            kind: SecretKind::Assignment,
            removed: false,
        }]
    );
}

/// A file that becomes a symlink comes from git as two patches with the same header.
#[cfg(unix)]
#[test]
fn type_change() {
    let dir = repo();
    let p = dir.path();
    write(p, "link", "was a file\n");
    commit_all(p, "Add link");
    std::fs::remove_file(p.join("link")).unwrap();
    std::os::unix::fs::symlink("README.md", p.join("link")).unwrap();
    git(p, &["add", "-A"]);
    let context = gather(p, request());
    assert_eq!(file(&context, "link").change, ContextChange::TypeChanged);
    assert!(context.diff.contains("-was a file\n"));
    assert!(context.diff.contains("+README.md\n"));
}

#[test]
fn secrets_in_messages_are_masked() {
    let dir = repo();
    let p = dir.path();
    write(p, "a.txt", "a\n");
    git(p, &["add", "-A"]);
    git(
        p,
        &[
            "commit",
            "-q",
            "-m",
            "Rotate the key\n\nOld: ghp_aBcDeFgHiJkLmNoPqRsTuVwXyZ0123456789",
        ],
    );
    write(p, "a.txt", "b\n");
    git(p, &["add", "-A"]);

    let context = gather(p, request());
    let message = context
        .recent_messages
        .iter()
        .position(|m| m.starts_with("Rotate the key"))
        .expect("the message is among the recent ones");
    assert!(context.recent_messages[message].contains("[masked: token]"));
    assert!(!context.recent_messages[message].contains("ghp_"));
    let index = u32::try_from(message).unwrap();
    assert!(context.masked.contains(&MaskedSecret {
        source: MaskedSource::RecentMessage { index },
        path: String::new(),
        line: 3,
        kind: SecretKind::Token,
        removed: false,
    }));

    let mut amend = request();
    amend.amend = true;
    let context = gather(p, amend);
    let amended = context.amended_message.expect("amending HEAD");
    assert!(amended.contains("[masked: token]") && !amended.contains("ghp_"));
    assert!(
        context
            .masked
            .iter()
            .any(|m| m.source == MaskedSource::AmendedMessage && m.line == 3)
    );
}
