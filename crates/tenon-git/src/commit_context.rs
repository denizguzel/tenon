//! What a language model gets to write a commit message: [`GitRepo::commit_context`].
//!
//! Only staged content counts: untracked and unstaged changes are never read (an
//! intent-to-add entry, `git add -N`, has no staged content and is not part of the commit,
//! so it does not show up either). Diffs come from the git CLI like the rest of Tenon's
//! diffs (`LC_ALL=C`, no color, no external diff or textconv, rename detection, `a/` and
//! `b/` prefixes), so they match what `git commit` will record.
//!
//! The steps:
//!
//! 1. List the commit's files with their line counts (`--raw --numstat`).
//! 2. Leave out what must not or need not be sent, with the reason in
//!    [`ContextFile::left_out`]: the never-send rules (built in, then the request's), binary
//!    files, lockfiles, generated or minified files (see [`crate::context_rules`]).
//! 3. Read the remaining diffs and mask secrets in them (see [`crate::secrets`]), before
//!    measuring, so a placeholder is never cut in half.
//! 4. Fit them into `budget_tokens * 4` bytes: every file gets a fair share (smallest
//!    first, each at most what is left divided by the files left), so small files go in
//!    whole and big ones are cut at a line ([`LeftOut::Truncated`]). When there are so
//!    many files that a share would drop below `MIN_SHARE` bytes, the largest ones get
//!    nothing and are listed by name and line counts only ([`LeftOut::OverBudget`]).

use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

use tenon_model::{
    CommitContext, CommitContextRequest, ContextChange, ContextFile, Error, LeftOut, MaskedSecret,
    MaskedSource, RepoInstruction, Result,
};

use crate::GitRepo;
use crate::context_rules::{
    self, BYTES_PER_TOKEN, CONVENTION_SAMPLE, INSTRUCTION_FILES, MAX_INSTRUCTION_BYTES,
    MAX_MESSAGE_BYTES, MIN_SHARE,
};
use crate::ops::{CancelToken, Finished, exec, exec_quiet};
use crate::secrets::{self, KeyBlock, Masked};

/// A file of the commit as `git diff --raw --numstat` lists it.
#[derive(Debug)]
struct Staged {
    path: String,
    old_path: Option<String>,
    change: ContextChange,
    old_id: String,
    new_id: String,
    /// `None` for binary files.
    counts: Option<(u32, u32)>,
}

/// A file's diff after masking, split into its header and its hunks' lines.
#[derive(Debug, Default)]
struct Patch {
    header: Vec<String>,
    body: Vec<String>,
    /// Secrets found, with the index in `body` of the line they were on.
    secrets: Vec<(usize, MaskedSecret)>,
}

impl Patch {
    fn size(&self) -> usize {
        self.header
            .iter()
            .chain(&self.body)
            .map(|l| l.len() + 1)
            .sum()
    }
}

impl GitRepo {
    /// Gathers what a language model needs to write the message of the commit the staged
    /// changes would make (or of `HEAD` amended with them).
    ///
    /// Nothing staged (and not amending) is not an error: the context then has no files
    /// and an empty diff, and the caller should not ask a model for a message.
    pub fn commit_context(&self, request: &CommitContextRequest) -> Result<CommitContext> {
        let head = self.inner.head_id().ok().map(|id| id.detach());
        let empty_tree = gix::ObjectId::empty_tree(self.inner.object_hash());
        let amending = request.amend && head.is_some();
        let base = match head {
            Some(head) if amending => self.first_parent(head)?.unwrap_or(empty_tree),
            Some(head) => head,
            None => empty_tree,
        };
        let base = base.to_string();

        let staged = self.staged_files(&base)?;
        let mut files: Vec<ContextFile> = staged
            .iter()
            .map(|s| ContextFile {
                path: s.path.clone(),
                old_path: s.old_path.clone(),
                change: s.change,
                added_lines: s.counts.map_or(0, |c| c.0),
                removed_lines: s.counts.map_or(0, |c| c.1),
                left_out: None,
            })
            .collect();
        self.leave_out(&staged, &mut files, &request.never_send)?;

        let mut patches = self.patches(&base, &staged, &files)?;
        for (index, patch) in patches.iter_mut() {
            if context_rules::mostly_long_lines(&patch.body.join("\n")) {
                files[*index].left_out = Some(LeftOut::Generated);
            }
        }
        patches.retain(|(index, _)| files[*index].left_out.is_none());
        let (diff, masked) = fit(&mut files, patches, budget_bytes(request.budget_tokens));

        let mut context = CommitContext {
            branch: self.branch(),
            files,
            diff,
            masked,
            ..CommitContext::default()
        };
        context.issue_key = context.branch.as_deref().and_then(context_rules::issue_key);
        if amending {
            let message = head
                .map(|head| self.message(&head.to_string()))
                .transpose()?;
            context.amended_message = message
                .map(|m| mask_message(&m, MaskedSource::AmendedMessage, &mut context.masked));
        }
        let history_tip = match head {
            Some(head) if amending => self.first_parent(head)?,
            other => other,
        };
        if let Some(tip) = history_tip {
            let wanted = request.recent_messages as usize;
            let messages = self.recent_messages(&tip.to_string(), wanted.max(CONVENTION_SAMPLE))?;
            let subjects: Vec<&str> = messages
                .iter()
                .take(CONVENTION_SAMPLE)
                .map(|m| m.lines().next().unwrap_or(""))
                .collect();
            context.convention = context_rules::detect_convention(&subjects);
            context.recent_messages = messages
                .into_iter()
                .take(wanted)
                .enumerate()
                .map(|(index, message)| {
                    let index = u32::try_from(index).unwrap_or(u32::MAX);
                    let source = MaskedSource::RecentMessage { index };
                    mask_message(&message, source, &mut context.masked)
                })
                .collect();
        }
        if request.read_repo_instructions {
            context.instructions = self.instructions()?;
            for instruction in &mut context.instructions {
                let (text, found) = secrets::mask_text(&instruction.text);
                instruction.text = text.trim_end().to_owned();
                context
                    .masked
                    .extend(found.into_iter().map(|(line, kind)| MaskedSecret {
                        source: MaskedSource::Instruction,
                        path: instruction.source.clone(),
                        line,
                        kind,
                        removed: false,
                    }));
            }
        }
        Ok(context)
    }

    fn first_parent(&self, id: gix::ObjectId) -> Result<Option<gix::ObjectId>> {
        let commit = self
            .inner
            .find_object(id)
            .map_err(Error::internal)?
            .try_into_commit()
            .map_err(Error::internal)?;
        Ok(commit.parent_ids().next().map(|p| p.detach()))
    }

    fn branch(&self) -> Option<String> {
        match self.head().ok()? {
            tenon_model::Head::Branch(name) | tenon_model::Head::Unborn(name) => Some(name),
            tenon_model::Head::Detached(_) => None,
        }
    }

    /// The files staged against `base`, in git's order, with their line counts.
    fn staged_files(&self, base: &str) -> Result<Vec<Staged>> {
        let mut args = diff_args(base);
        args.extend(["--raw", "--numstat", "-z", "--no-abbrev"].map(str::to_owned));
        let finished = run_ok(exec_quiet(self.workdir(), &args)?, "diff")?;
        let mut tokens = finished
            .stdout
            .split(|&b| b == 0)
            .map(|t| String::from_utf8_lossy(t).into_owned());
        let mut staged = Vec::new();
        let mut counts: HashMap<String, Option<(u32, u32)>> = HashMap::new();
        while let Some(token) = tokens.next() {
            let token = token.trim_start_matches('\n');
            if token.is_empty() {
                continue;
            }
            if let Some(raw) = token.strip_prefix(':') {
                // `:old_mode new_mode old_id new_id status`, then one or two paths.
                let fields: Vec<&str> = raw.split(' ').collect();
                let [_, _, old_id, new_id, status] = fields[..] else {
                    return Err(Error::internal(format!(
                        "unexpected diff --raw line {raw:?}"
                    )));
                };
                let letter = status.chars().next().unwrap_or('M');
                let (path, old_path) = if matches!(letter, 'R' | 'C') {
                    let old = tokens.next().unwrap_or_default();
                    (tokens.next().unwrap_or_default(), Some(old))
                } else {
                    (tokens.next().unwrap_or_default(), None)
                };
                staged.push(Staged {
                    path,
                    old_path,
                    change: match letter {
                        'A' => ContextChange::Added,
                        'D' => ContextChange::Deleted,
                        'R' => ContextChange::Renamed,
                        'C' => ContextChange::Copied,
                        'T' => ContextChange::TypeChanged,
                        _ => ContextChange::Modified,
                    },
                    old_id: old_id.to_owned(),
                    new_id: new_id.to_owned(),
                    counts: None,
                });
            } else {
                // `added\tremoved\tpath`, or `added\tremoved\t` and two paths for a rename.
                let mut parts = token.splitn(3, '\t');
                let added = parts.next().and_then(|n| n.parse().ok());
                let removed = parts.next().and_then(|n| n.parse().ok());
                let mut path = parts.next().unwrap_or("").to_owned();
                if path.is_empty() {
                    let _old = tokens.next();
                    path = tokens.next().unwrap_or_default();
                }
                counts.insert(path, added.zip(removed));
            }
        }
        for file in &mut staged {
            file.counts = counts.get(&file.path).copied().flatten();
        }
        Ok(staged)
    }

    /// Marks the files whose diff is not sent, whatever the budget.
    fn leave_out(
        &self,
        staged: &[Staged],
        files: &mut [ContextFile],
        user_rules: &[String],
    ) -> Result<()> {
        for (file, staged) in files.iter_mut().zip(staged) {
            let rule = context_rules::never_send(&staged.path, user_rules).or_else(|| {
                staged
                    .old_path
                    .as_deref()
                    .and_then(|old| context_rules::never_send(old, user_rules))
            });
            file.left_out = if let Some((pattern, built_in)) = rule {
                Some(LeftOut::NeverSend { pattern, built_in })
            } else if staged.counts.is_none() {
                Some(LeftOut::Binary)
            } else if context_rules::is_lockfile(&staged.path) {
                Some(LeftOut::Lockfile)
            } else {
                None
            };
        }
        let candidates: Vec<usize> = (0..files.len())
            .filter(|&i| files[i].left_out.is_none())
            .collect();
        if candidates.is_empty() {
            return Ok(());
        }
        let paths: Vec<&str> = candidates.iter().map(|&i| files[i].path.as_str()).collect();
        let attributes = self.generated_attributes(&paths)?;
        for &i in &candidates {
            let generated = match attributes.get(files[i].path.as_str()) {
                Some(explicit) => *explicit,
                None => {
                    context_rules::generated_by_name(&files[i].path)
                        || self
                            .blob_head(&staged[i])
                            .is_some_and(|head| context_rules::generated_marker(&head))
                }
            };
            if generated {
                files[i].left_out = Some(LeftOut::Generated);
            }
        }
        Ok(())
    }

    /// The `linguist-generated` attribute of `paths` where it is set (`true`) or unset
    /// (`false`), as the index's `.gitattributes` say.
    fn generated_attributes(&self, paths: &[&str]) -> Result<HashMap<String, bool>> {
        let mut input = Vec::new();
        for path in paths {
            input.extend_from_slice(path.as_bytes());
            input.push(0);
        }
        let args = [
            "check-attr",
            "--cached",
            "-z",
            "--stdin",
            "linguist-generated",
        ]
        .map(str::to_owned);
        let finished = exec(
            self.workdir(),
            &args,
            Some(&input),
            &[],
            &CancelToken::default(),
            &mut |_, _| {},
        )?;
        let finished = run_ok(finished, "check-attr")?;
        let fields: Vec<String> = finished
            .stdout
            .split(|&b| b == 0)
            .map(|t| String::from_utf8_lossy(t).into_owned())
            .collect();
        let mut attributes = HashMap::new();
        for entry in fields.as_chunks::<3>().0 {
            let explicit = match entry[2].as_str() {
                "set" | "true" => Some(true),
                "unset" | "false" => Some(false),
                _ => None,
            };
            if let Some(explicit) = explicit {
                attributes.insert(entry[0].clone(), explicit);
            }
        }
        Ok(attributes)
    }

    /// The first bytes of the file's staged content (its old content when deleted).
    fn blob_head(&self, staged: &Staged) -> Option<Vec<u8>> {
        let id = if staged.change == ContextChange::Deleted {
            &staged.old_id
        } else {
            &staged.new_id
        };
        let id = gix::ObjectId::from_hex(id.as_bytes()).ok()?;
        if id.is_null() {
            return None;
        }
        let object = self.inner.find_object(id).ok()?;
        if object.kind != gix::object::Kind::Blob {
            return None;
        }
        let len = object.data.len().min(context_rules::GENERATED_HEAD_BYTES);
        Some(object.data[..len].to_vec())
    }

    /// The masked diffs of the files not left out, by index into `files`.
    fn patches(
        &self,
        base: &str,
        staged: &[Staged],
        files: &[ContextFile],
    ) -> Result<Vec<(usize, Patch)>> {
        let wanted: Vec<usize> = (0..files.len())
            .filter(|&i| files[i].left_out.is_none())
            .collect();
        if wanted.is_empty() {
            return Ok(Vec::new());
        }
        let mut args = diff_args(base);
        args.extend(["--src-prefix=a/", "--dst-prefix=b/", "-U3"].map(str::to_owned));
        let finished = run_ok(exec_quiet(self.workdir(), &args)?, "diff")?;
        let text = String::from_utf8_lossy(&finished.stdout);
        let mut chunks = split_chunks(&text);
        let mut patches = Vec::with_capacity(wanted.len());
        for i in wanted {
            let file = &staged[i];
            let old = file.old_path.as_deref().unwrap_or(&file.path);
            let header = format!(
                "diff --git {} {}",
                quote_name(&format!("a/{old}")),
                quote_name(&format!("b/{}", file.path))
            );
            let raw = match chunks.remove(&header) {
                Some(raw) => raw,
                None => {
                    // A name git writes differently (not UTF-8): diff this file alone.
                    tracing::debug!("no chunk for {header:?}, diffing it alone");
                    let mut args = diff_args(base);
                    args.extend(
                        ["--src-prefix=a/", "--dst-prefix=b/", "-U3", "--"].map(str::to_owned),
                    );
                    if let Some(old) = &file.old_path {
                        args.push(old.clone());
                    }
                    args.push(file.path.clone());
                    let finished = run_ok(exec_quiet(self.workdir(), &args)?, "diff")?;
                    String::from_utf8_lossy(&finished.stdout).into_owned()
                }
            };
            patches.push((i, mask_patch(&file.path, &raw)));
        }
        Ok(patches)
    }

    /// The full message of commit `rev`, without trailing whitespace.
    fn message(&self, rev: &str) -> Result<String> {
        let args = ["log", "-1", "--format=%B", rev, "--"].map(str::to_owned);
        let finished = run_ok(exec_quiet(self.workdir(), &args)?, "log")?;
        Ok(String::from_utf8_lossy(&finished.stdout)
            .trim_end()
            .to_owned())
    }

    /// Up to `count` messages of `tip`'s first-parent history, merges skipped, newest first.
    fn recent_messages(&self, tip: &str, count: usize) -> Result<Vec<String>> {
        if count == 0 {
            return Ok(Vec::new());
        }
        let args = [
            "log".to_owned(),
            "--first-parent".to_owned(),
            "--no-merges".to_owned(),
            format!("--max-count={count}"),
            "--format=%B%x00".to_owned(),
            tip.to_owned(),
            "--".to_owned(),
        ];
        let finished = run_ok(exec_quiet(self.workdir(), &args)?, "log")?;
        Ok(String::from_utf8_lossy(&finished.stdout)
            .split('\0')
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .map(|m| cut_at_line(m, MAX_MESSAGE_BYTES))
            .collect())
    }

    /// The repository's instruction files, each cut to [`MAX_INSTRUCTION_BYTES`].
    fn instructions(&self) -> Result<Vec<RepoInstruction>> {
        let root = self.workdir();
        let mut found = Vec::new();
        let mut add = |source: String, text: Option<String>| {
            if let Some(text) = text.filter(|t| !t.trim().is_empty()) {
                found.push(RepoInstruction {
                    source,
                    text: cut_at_line(text.trim_end(), MAX_INSTRUCTION_BYTES),
                });
            }
        };
        for (index, name) in INSTRUCTION_FILES.iter().enumerate() {
            add((*name).to_owned(), read_capped(&root.join(name)));
            if index == 0
                && let Some(template) = self.commit_template()?
            {
                add("commit.template".to_owned(), read_capped(&template));
            }
        }
        let pyproject = read_capped_at(&root.join("pyproject.toml"), 256 * 1024);
        add(
            "pyproject.toml".to_owned(),
            pyproject.as_deref().and_then(commitizen_section),
        );
        Ok(found)
    }

    /// Where `commit.template` points, relative paths taken from the worktree's root.
    fn commit_template(&self) -> Result<Option<std::path::PathBuf>> {
        let args = ["config", "--type=path", "--get", "commit.template"].map(str::to_owned);
        let finished = exec_quiet(self.workdir(), &args)?;
        match finished.code {
            Some(0) => {
                let value = String::from_utf8_lossy(&finished.stdout).trim().to_owned();
                if value.is_empty() {
                    return Ok(None);
                }
                Ok(Some(self.workdir().join(value)))
            }
            Some(1) => Ok(None),
            _ => Err(finished.into_error("config")),
        }
    }
}

/// The diff budget in bytes.
fn budget_bytes(tokens: u32) -> usize {
    (tokens as usize).saturating_mul(BYTES_PER_TOKEN)
}

/// `git diff --cached <base>` with settings that make its output predictable.
fn diff_args(base: &str) -> Vec<String> {
    [
        "--literal-pathspecs",
        "-c",
        "diff.noprefix=false",
        "-c",
        "diff.mnemonicPrefix=false",
        "-c",
        "diff.relative=false",
        "diff",
        "--cached",
        "--no-color",
        "--no-ext-diff",
        "--no-textconv",
        "--submodule=short",
        "-M",
        base,
    ]
    .map(str::to_owned)
    .into()
}

fn run_ok(finished: Finished, subcommand: &str) -> Result<Finished> {
    if finished.success() {
        Ok(finished)
    } else {
        Err(finished.into_error(subcommand))
    }
}

/// The patch text of each file, by its `diff --git` line. A type change comes as two
/// patches with the same line; they are joined.
fn split_chunks(text: &str) -> HashMap<String, String> {
    let mut chunks: HashMap<String, String> = HashMap::new();
    let mut current: Option<String> = None;
    for line in text.split_inclusive('\n') {
        if line.starts_with("diff --git ") {
            current = Some(line.trim_end_matches(['\n', '\r']).to_owned());
        }
        if let Some(header) = &current {
            chunks.entry(header.clone()).or_default().push_str(line);
        }
    }
    chunks
}

/// A path as git writes it in a `diff --git` line with `core.quotepath=false`: quoted,
/// with C escapes, when it has a quote, a backslash or a control character.
fn quote_name(name: &str) -> String {
    if !name
        .bytes()
        .any(|b| b == b'"' || b == b'\\' || b < 0x20 || b == 0x7f)
    {
        return name.to_owned();
    }
    let mut out = String::from("\"");
    for c in name.chars() {
        match c {
            '\u{7}' => out.push_str("\\a"),
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{b}' => out.push_str("\\v"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\{:03o}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Splits a file's patch into header and hunk lines and masks secrets in the hunks,
/// numbering lines from the hunk headers.
/// `message` with its secrets masked; each one found is added to `masked`.
fn mask_message(message: &str, source: MaskedSource, masked: &mut Vec<MaskedSecret>) -> String {
    let (text, found) = secrets::mask_text(message);
    masked.extend(found.into_iter().map(|(line, kind)| MaskedSecret {
        source,
        path: String::new(),
        line,
        kind,
        removed: false,
    }));
    text.trim_end().to_owned()
}

fn mask_patch(path: &str, raw: &str) -> Patch {
    let mut patch = Patch::default();
    let (mut old_line, mut new_line) = (0u32, 0u32);
    let (mut old_block, mut new_block) = (KeyBlock::Outside, KeyBlock::Outside);
    let mut in_hunks = false;
    for line in raw.lines() {
        if line.starts_with("diff --git ") {
            // The second half of a type change starts a new header.
            in_hunks = false;
        }
        if line.starts_with("@@") {
            in_hunks = true;
            if let Some((old, new)) = hunk_starts(line) {
                (old_line, new_line) = (old, new);
            }
            (old_block, new_block) = (KeyBlock::Outside, KeyBlock::Outside);
            let masked = match secrets::mask_line(line, &mut KeyBlock::Outside) {
                Masked::Line(text, _) => text,
                Masked::Dropped => line.to_owned(),
            };
            patch.body.push(masked);
            continue;
        }
        if !in_hunks {
            patch.header.push(line.to_owned());
            continue;
        }
        let (prefix, content) = line.split_at(line.len().min(1));
        let (number, removed, result) = match prefix {
            "+" => {
                let result = secrets::mask_line(content, &mut new_block);
                new_line += 1;
                (new_line - 1, false, result)
            }
            "-" => {
                let result = secrets::mask_line(content, &mut old_block);
                old_line += 1;
                (old_line - 1, true, result)
            }
            " " => {
                let mut block = if old_block == KeyBlock::Inside || new_block == KeyBlock::Inside {
                    KeyBlock::Inside
                } else {
                    KeyBlock::Outside
                };
                let result = secrets::mask_line(content, &mut block);
                (old_block, new_block) = (block, block);
                old_line += 1;
                new_line += 1;
                (new_line - 1, false, result)
            }
            _ => {
                // `\ No newline at end of file`.
                patch.body.push(line.to_owned());
                continue;
            }
        };
        match result {
            Masked::Line(text, kinds) => {
                let index = patch.body.len();
                patch.body.push(format!("{prefix}{text}"));
                patch.secrets.extend(kinds.into_iter().map(|kind| {
                    (
                        index,
                        MaskedSecret {
                            source: MaskedSource::Diff,
                            path: path.to_owned(),
                            line: number,
                            kind,
                            removed,
                        },
                    )
                }));
            }
            Masked::Dropped => {}
        }
    }
    patch
}

/// The old and new start lines of a hunk header `@@ -a,b +c,d @@`.
fn hunk_starts(line: &str) -> Option<(u32, u32)> {
    let mut parts = line.split(' ');
    parts.next()?;
    let old = parts.next()?.strip_prefix('-')?;
    let new = parts.next()?.strip_prefix('+')?;
    let start = |range: &str| range.split(',').next()?.parse::<u32>().ok();
    Some((start(old)?, start(new)?))
}

/// How many bytes each item of `sizes` may use out of `total`; 0 means none.
///
/// The fewest items get nothing: smallest first, as many as can each have their whole
/// size or [`MIN_SHARE`], whichever is less. Those share the total by water-filling:
/// smallest first, each gets its size or an even share of what is left, whichever is less.
fn allocate(sizes: &[usize], total: usize) -> Vec<usize> {
    let mut order: Vec<usize> = (0..sizes.len()).collect();
    order.sort_by_key(|&i| (sizes[i], i));
    let mut cost = 0usize;
    let mut chosen = 0;
    for &i in &order {
        let least = sizes[i].min(MIN_SHARE);
        if cost + least > total {
            break;
        }
        cost += least;
        chosen += 1;
    }
    let mut allowed = vec![0; sizes.len()];
    let mut remaining = total;
    for (k, &i) in order[..chosen].iter().enumerate() {
        let give = sizes[i].min(remaining / (chosen - k));
        allowed[i] = give;
        remaining -= give;
    }
    allowed
}

/// Builds the diff text within `total` bytes, marking truncated and dropped files, and
/// returns it with the secrets masked in what is sent.
fn fit(
    files: &mut [ContextFile],
    patches: Vec<(usize, Patch)>,
    total: usize,
) -> (String, Vec<MaskedSecret>) {
    let sizes: Vec<usize> = patches.iter().map(|(_, p)| p.size()).collect();
    let allowed = allocate(&sizes, total);
    let mut diff = String::new();
    let mut masked = Vec::new();
    for ((index, patch), (size, allowed)) in patches.into_iter().zip(sizes.into_iter().zip(allowed))
    {
        let file = &mut files[index];
        if allowed >= size {
            for line in patch.header.iter().chain(&patch.body) {
                diff.push_str(line);
                diff.push('\n');
            }
            masked.extend(patch.secrets.into_iter().map(|(_, s)| s));
            continue;
        }
        match truncate(&patch, allowed) {
            Some((text, kept)) => {
                diff.push_str(&text);
                masked.extend(
                    patch
                        .secrets
                        .into_iter()
                        .filter(|(line, _)| *line < kept)
                        .map(|(_, s)| s),
                );
                file.left_out = Some(LeftOut::Truncated {
                    sent_lines: u32::try_from(kept).unwrap_or(u32::MAX),
                });
            }
            None => file.left_out = Some(LeftOut::OverBudget),
        }
    }
    (diff, masked)
}

/// The start of `patch` within `allowed` bytes, ending with a line that says how much is
/// missing, and how many of its hunk lines it keeps. `None` when not even two hunk lines
/// fit.
fn truncate(patch: &Patch, allowed: usize) -> Option<(String, usize)> {
    const MARKER_ROOM: usize = 64;
    let budget = allowed.checked_sub(MARKER_ROOM)?;
    let mut text = String::new();
    for line in &patch.header {
        text.push_str(line);
        text.push('\n');
    }
    let mut kept = 0;
    for line in &patch.body {
        if text.len() + line.len() + 1 > budget {
            break;
        }
        text.push_str(line);
        text.push('\n');
        kept += 1;
    }
    if kept < 2 {
        return None;
    }
    let left = patch.body.len() - kept;
    let hunks = patch.body[kept..]
        .iter()
        .filter(|l| l.starts_with("@@"))
        .count();
    let marker = if hunks > 0 {
        format!("[... {left} more lines in this file, {hunks} more hunks, left out]\n")
    } else {
        format!("[... {left} more lines in this file left out]\n")
    };
    text.push_str(&marker);
    debug_assert!(text.len() <= allowed);
    Some((text, kept))
}

/// `text` cut to at most `max` bytes at a line end (or a character boundary when its
/// first line is longer).
fn cut_at_line(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_owned();
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    match text[..end].rfind('\n') {
        Some(newline) if newline > 0 => text[..newline].trim_end().to_owned(),
        _ => text[..end].to_owned(),
    }
}

fn read_capped(path: &Path) -> Option<String> {
    read_capped_at(path, MAX_INSTRUCTION_BYTES + 1)
}

/// The first `max` bytes of a regular file, as text.
fn read_capped_at(path: &Path, max: usize) -> Option<String> {
    let file = std::fs::File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(max as u64).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The `[tool.commitizen]` table of a `pyproject.toml` (with its sub-tables).
fn commitizen_section(pyproject: &str) -> Option<String> {
    let mut section = String::new();
    let mut inside = false;
    for line in pyproject.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            let name = trimmed.trim_start_matches('[').trim_end_matches(']').trim();
            inside = name == "tool.commitizen" || name.starts_with("tool.commitizen.");
        }
        if inside {
            section.push_str(line);
            section.push('\n');
        }
    }
    (!section.is_empty()).then_some(section)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allocation() {
        // Everything fits.
        assert_eq!(allocate(&[100, 200], 1000), [100, 200]);
        // The small one whole, the big ones share the rest evenly.
        assert_eq!(allocate(&[100, 5000, 5000], 2100), [100, 1000, 1000]);
        // Too many files for a meaningful share: the largest get nothing.
        assert_eq!(allocate(&[2000, 2000, 2000], 1100), [550, 550, 0]);
        assert_eq!(allocate(&[2000], 100), [0]);
        assert_eq!(allocate(&[], 100), Vec::<usize>::new());
    }

    #[test]
    fn quoting() {
        assert_eq!(quote_name("a/plain name.txt"), "a/plain name.txt");
        assert_eq!(quote_name("a/tab\there"), "\"a/tab\\there\"");
        assert_eq!(quote_name("a/q\"x"), "\"a/q\\\"x\"");
        assert_eq!(quote_name("a/ünï"), "a/ünï");
    }

    #[test]
    fn masking_lines_of_a_patch() {
        let raw = "diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -10,3 +10,3 @@ fn f\n ctx\n-password = \"old-secret1\"\n+password = \"new-secret2\"\n ok\n";
        let patch = mask_patch("x", raw);
        assert_eq!(patch.header.len(), 3);
        assert_eq!(patch.body[2], "-password = \"[masked: secret]\"");
        let lines: Vec<(u32, bool)> = patch
            .secrets
            .iter()
            .map(|(_, s)| (s.line, s.removed))
            .collect();
        assert_eq!(lines, [(11, true), (11, false)]);
    }

    #[test]
    fn cutting() {
        assert_eq!(cut_at_line("one\ntwo\nthree", 9), "one\ntwo");
        assert_eq!(cut_at_line("abcdef", 3), "abc");
        assert_eq!(cut_at_line("short", 100), "short");
    }

    #[test]
    fn commitizen() {
        let text = "[project]\nname = \"x\"\n\n[tool.commitizen]\nname = \"cz_conventional_commits\"\n[tool.commitizen.customize]\nx = 1\n[tool.black]\nline = 1\n";
        assert_eq!(
            commitizen_section(text).unwrap(),
            "[tool.commitizen]\nname = \"cz_conventional_commits\"\n[tool.commitizen.customize]\nx = 1\n"
        );
        assert_eq!(commitizen_section("[project]\n"), None);
    }
}
