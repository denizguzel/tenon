//! The Merge dialog: what to merge into the current branch, how, and with which message.
//! It shows what the merge would do (from `Backend::merge_preview`) before anything runs,
//! and the git command the choices make.

use gpui_kit::TestSupportExt as _;
use gpui_kit::base::IndexPath;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, WindowExt as _,
    checkbox::Checkbox,
    form::{Field, Form},
    h_flex,
    input::{Textarea, TextareaState},
    select::{SearchableVec, Select, SelectEvent, SelectItem, SelectState},
    v_flex,
};
use gpui_kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, InteractiveElement as _,
    IntoElement, MouseButton, ParentElement as _, Render, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _,
};
use tenon_backend::git_commands::command_lines;
use tenon_model::{MergeMode, MergePreview, MergeRelation, Operation, RefsSnapshot};

use super::icons::Ph;
use super::repo::RepoHandle;
use crate::i18n::fl;

/// The modes in the order the switch shows them.
const MODES: [MergeMode; 4] = [
    MergeMode::FastForward,
    MergeMode::MergeCommit,
    MergeMode::FastForwardOnly,
    MergeMode::Squash,
];

// MARK: Logic without a window

/// Whether the merge writes a commit (and so a message) with `mode` on histories that
/// stand in `relation` (`None` while that is not known yet).
fn writes_commit(mode: MergeMode, relation: Option<MergeRelation>) -> bool {
    match mode {
        MergeMode::MergeCommit | MergeMode::Squash => true,
        MergeMode::FastForward => relation == Some(MergeRelation::Diverged),
        MergeMode::FastForwardOnly => false,
    }
}

/// Whether "Commit now" means anything: only where there is a commit to hold back.
fn offers_commit(mode: MergeMode, relation: Option<MergeRelation>) -> bool {
    writes_commit(mode, relation)
}

/// Whether `--log` means anything: it adds to a merge commit's message, which a squash
/// commit does not get.
fn offers_log(mode: MergeMode, relation: Option<MergeRelation>) -> bool {
    mode != MergeMode::Squash && writes_commit(mode, relation)
}

/// The message the field starts with: git's own for a merge commit, nothing for a squash
/// (git lists the squashed commits then).
fn default_message(mode: MergeMode, preview: Option<&MergePreview>) -> String {
    match (mode, preview) {
        (MergeMode::Squash, _) | (_, None) => String::new(),
        (_, Some(preview)) => preview.message.trim_end().to_owned(),
    }
}

/// What the user has chosen, to build the operation from.
struct Choices<'a> {
    rev: &'a str,
    mode: MergeMode,
    relation: Option<MergeRelation>,
    /// The text in the message field.
    message: &'a str,
    /// What the field would hold untouched; the same text is left to git.
    default_message: &'a str,
    commit: bool,
    log: bool,
}

impl Choices<'_> {
    /// The merge these choices make. Options that do not apply to the mode are left at git's
    /// defaults, so the command shown carries only what matters.
    fn operation(&self) -> Operation {
        let message = self.message.trim();
        let custom = writes_commit(self.mode, self.relation)
            && !message.is_empty()
            && message != self.default_message.trim();
        Operation::Merge {
            rev: self.rev.to_owned(),
            mode: self.mode,
            message: custom.then(|| message.to_owned()),
            log: offers_log(self.mode, self.relation) && self.log,
            commit: !offers_commit(self.mode, self.relation) || self.commit,
        }
    }
}

/// How the preview of the chosen target stands.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Preview {
    Loading,
    Ready(MergePreview),
    Failed,
}

/// Whether Merge can run: there is a target, and the preview does not say that nothing
/// would happen or that git would refuse. A preview still loading or failed does not stop
/// the user; git has the last word.
fn can_merge(rev: Option<&str>, preview: &Preview, mode: MergeMode) -> bool {
    if rev.is_none() {
        return false;
    }
    match preview {
        Preview::Loading | Preview::Failed => true,
        Preview::Ready(preview) => match preview.relation {
            MergeRelation::UpToDate | MergeRelation::Unrelated => false,
            MergeRelation::Diverged => mode != MergeMode::FastForwardOnly,
            MergeRelation::FastForward => true,
        },
    }
}

/// What kind of ref a choice is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RevKind {
    Branch,
    Remote,
    Tag,
    Commit,
}

/// One entry of the picker.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RevChoice {
    /// What `git merge` gets.
    rev: String,
    kind: RevKind,
    /// What the list shows and searches in.
    title: SharedString,
}

impl SelectItem for RevChoice {
    type Value = String;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn render(&self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let icon = match self.kind {
            RevKind::Branch | RevKind::Remote => Ph::GitBranch,
            RevKind::Tag => Ph::Tag,
            RevKind::Commit => Ph::GitCommit,
        };
        h_flex()
            .gap_2()
            .items_center()
            .child(
                Icon::new(icon)
                    .small()
                    .text_color(cx.theme().muted_foreground),
            )
            .child(self.title.clone())
    }

    fn value(&self) -> &String {
        &self.rev
    }
}

/// What can be merged: the local branches but the current one, the remote-tracking
/// branches and the tags. `commit` (an id, and what it says) is added first when it is
/// not one of them.
fn rev_choices(
    refs: Option<&RefsSnapshot>,
    commit: Option<(&str, Option<&str>)>,
) -> Vec<RevChoice> {
    let mut choices = Vec::new();
    if let Some((rev, summary)) = commit
        && refs.is_none_or(|refs| !names(refs).any(|(name, _)| name == rev))
    {
        let short = rev.get(..7).unwrap_or(rev);
        let title = match summary.filter(|summary| !summary.is_empty()) {
            Some(summary) => format!("{short} {summary}"),
            None => short.to_owned(),
        };
        choices.push(RevChoice {
            rev: rev.to_owned(),
            kind: RevKind::Commit,
            title: title.into(),
        });
    }
    if let Some(refs) = refs {
        choices.extend(names(refs).map(|(name, kind)| RevChoice {
            rev: name.clone(),
            kind,
            title: name.into(),
        }));
    }
    choices
}

/// The refs that can be merged, by the name `git merge` takes. A tag named like a branch
/// is left out, since git would not know which is meant.
fn names(refs: &RefsSnapshot) -> impl Iterator<Item = (String, RevKind)> + '_ {
    let branches = refs
        .branches
        .iter()
        .filter(|branch| !branch.is_head)
        .map(|branch| (branch.name.clone(), RevKind::Branch));
    let remotes = refs.remote_branches.iter().map(|branch| {
        (
            format!("{}/{}", branch.remote, branch.name),
            RevKind::Remote,
        )
    });
    let tags = refs
        .tags
        .iter()
        .filter(|tag| !refs.branches.iter().any(|branch| branch.name == tag.name))
        .map(|tag| (tag.name.clone(), RevKind::Tag));
    branches.chain(remotes).chain(tags)
}

// MARK: The dialog

/// The state behind the dialog.
struct MergeForm {
    repo: RepoHandle,
    picker: Entity<SelectState<SearchableVec<RevChoice>>>,
    message: Entity<TextareaState>,
    rev: Option<String>,
    preview: Preview,
    /// Counts the previews asked for; an older one that arrives late is dropped.
    generation: u64,
    mode: MergeMode,
    commit: bool,
    log: bool,
    /// The text the message field was last given, to tell whether the user changed it.
    given: String,
}

impl MergeForm {
    fn relation(&self) -> Option<MergeRelation> {
        match &self.preview {
            Preview::Ready(preview) => Some(preview.relation),
            _ => None,
        }
    }

    fn ready(&self) -> Option<&MergePreview> {
        match &self.preview {
            Preview::Ready(preview) => Some(preview),
            _ => None,
        }
    }

    fn can_merge(&self) -> bool {
        can_merge(self.rev.as_deref(), &self.preview, self.mode)
    }

    /// The merge the choices make, `None` without a target.
    fn operation(&self, cx: &App) -> Option<Operation> {
        let message = self.message.read(cx).value();
        let default = default_message(self.mode, self.ready());
        let choices = Choices {
            rev: self.rev.as_deref()?,
            mode: self.mode,
            relation: self.relation(),
            message: &message,
            default_message: &default,
            commit: self.commit,
            log: self.log,
        };
        Some(choices.operation())
    }

    /// Takes `rev` as the target and asks what merging it would do.
    fn pick(&mut self, rev: String, window: &mut Window, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        self.rev = Some(rev.clone());
        self.preview = Preview::Loading;
        self.sync_message(true, window, cx);
        let task = self
            .repo
            .call(cx, move |backend, repo| backend.merge_preview(repo, rev));
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.generation != generation {
                    return;
                }
                this.preview = match result {
                    Ok(preview) => Preview::Ready(preview),
                    Err(error) => {
                        tracing::debug!("cannot preview the merge: {error}");
                        Preview::Failed
                    }
                };
                this.sync_message(false, window, cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn set_mode(&mut self, mode: MergeMode, window: &mut Window, cx: &mut Context<Self>) {
        self.mode = mode;
        self.sync_message(false, window, cx);
        cx.notify();
    }

    /// Puts the default message of the mode and preview into the field. Text the user
    /// changed is kept unless `force`.
    fn sync_message(&mut self, force: bool, window: &mut Window, cx: &mut Context<Self>) {
        let wanted = default_message(self.mode, self.ready());
        let placeholder = if self.mode == MergeMode::Squash {
            fl!("merge-message-squash")
        } else {
            String::new()
        };
        let untouched = self.message.read(cx).value() == self.given.as_str();
        let replace = (force || untouched) && self.message.read(cx).value() != wanted.as_str();
        self.given = wanted.clone();
        self.message.update(cx, |message, cx| {
            message.set_placeholder(placeholder, window, cx);
            if replace {
                message.set_value(wanted, window, cx);
            }
        });
    }

    /// The line that says what the merge would do.
    fn preview_line(&self, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let (icon, color, text) = match &self.preview {
            Preview::Loading => (
                Ph::SpinnerGap,
                theme.muted_foreground,
                fl!("merge-preview-loading"),
            ),
            Preview::Failed => (
                Ph::Warning,
                theme.muted_foreground,
                fl!("merge-preview-failed"),
            ),
            Preview::Ready(preview) => {
                let (commits, files) = (preview.commits, preview.files);
                match preview.relation {
                    MergeRelation::UpToDate => (
                        Ph::CheckCircle,
                        theme.muted_foreground,
                        fl!("merge-preview-up-to-date"),
                    ),
                    MergeRelation::Unrelated => {
                        (Ph::Warning, theme.warning, fl!("merge-preview-unrelated"))
                    }
                    MergeRelation::FastForward => (
                        Ph::CheckCircle,
                        theme.success,
                        fl!(
                            "merge-preview-fast-forward",
                            commits = commits,
                            files = files
                        ),
                    ),
                    MergeRelation::Diverged => match &preview.conflicts {
                        Some(conflicts) if conflicts.is_empty() => (
                            Ph::CheckCircle,
                            theme.success,
                            fl!("merge-preview-clean", commits = commits, files = files),
                        ),
                        Some(_) => (
                            Ph::Warning,
                            theme.warning,
                            fl!(
                                "merge-preview-conflicting",
                                commits = commits,
                                files = files
                            ),
                        ),
                        None => (
                            Ph::Info,
                            theme.muted_foreground,
                            fl!("merge-preview-counts", commits = commits, files = files),
                        ),
                    },
                }
            }
        };
        let mut column = v_flex().w_full().gap_2().child(
            h_flex()
                .gap_2()
                .items_center()
                .text_sm()
                .child(Icon::new(icon).small().text_color(color))
                .child(text),
        );
        if let Preview::Ready(MergePreview {
            conflicts: Some(conflicts),
            ..
        }) = &self.preview
            && !conflicts.is_empty()
        {
            column = column.child(super::dialogs::code_block(
                fl!("merge-preview-conflict-files", count = conflicts.len()),
                conflicts.clone(),
                None,
                cx,
            ));
        }
        column.into_any_element()
    }

    /// The segmented switch of the modes and what the chosen one does.
    fn mode_field(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut switch = super::style::segmented(cx);
        for (ix, mode) in MODES.into_iter().enumerate() {
            let label = mode_label(mode);
            let selected = mode == self.mode;
            switch = switch.child(
                h_flex()
                    .id(("merge-mode", ix))
                    .test_support()
                    .role(Role::Button)
                    .aria_label(label.clone())
                    .aria_selected(selected)
                    .map(|this| super::style::segment(this, selected, cx))
                    .child(label)
                    .on_click(cx.listener(move |form, _: &ClickEvent, window, cx| {
                        form.set_mode(mode, window, cx);
                    })),
            );
        }
        let impossible = self.mode == MergeMode::FastForwardOnly
            && self.relation() == Some(MergeRelation::Diverged);
        let (description, color) = if impossible {
            (fl!("merge-mode-ff-only-impossible"), cx.theme().warning)
        } else {
            (mode_description(self.mode), cx.theme().muted_foreground)
        };
        v_flex()
            .w_full()
            .gap_1p5()
            .child(switch)
            .child(div().text_xs().text_color(color).child(description))
            .into_any_element()
    }
}

fn mode_label(mode: MergeMode) -> String {
    match mode {
        MergeMode::FastForward => fl!("merge-mode-fast-forward"),
        MergeMode::MergeCommit => fl!("merge-mode-merge-commit"),
        MergeMode::FastForwardOnly => fl!("merge-mode-ff-only"),
        MergeMode::Squash => fl!("merge-mode-squash"),
    }
}

fn mode_description(mode: MergeMode) -> String {
    match mode {
        MergeMode::FastForward => fl!("merge-mode-fast-forward-description"),
        MergeMode::MergeCommit => fl!("merge-mode-merge-commit-description"),
        MergeMode::FastForwardOnly => fl!("merge-mode-ff-only-description"),
        MergeMode::Squash => fl!("merge-mode-squash-description"),
    }
}

impl Render for MergeForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let relation = self.relation();
        let command = self.operation(cx).as_ref().and_then(command_lines);
        let picker = Select::new(&self.picker)
            .id("merge-target")
            .w_full()
            .placeholder(fl!("merge-pick"))
            .search_placeholder(fl!("merge-search"))
            .accessibility_label(fl!("merge-what"));
        Form::new()
            .label_layout(gpui_kit::Axis::Vertical)
            .child(
                super::dialogs::labeled(fl!("merge-what")).child(
                    div()
                        .w_full()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(picker),
                ),
            )
            .when(self.rev.is_some(), |form| {
                form.child(Field::new().child(self.preview_line(cx)))
            })
            .child(super::dialogs::labeled(fl!("merge-mode")).child(self.mode_field(cx)))
            .when(writes_commit(self.mode, relation), |form| {
                form.child(
                    super::dialogs::labeled(fl!("merge-message"))
                        .child(Textarea::new(&self.message)),
                )
            })
            .when(offers_commit(self.mode, relation), |form| {
                form.child(
                    Field::new().child(
                        Checkbox::new("merge-commit")
                            .label(fl!("merge-commit-now"))
                            .checked(self.commit)
                            .on_click(cx.listener(|form, checked: &bool, _, cx| {
                                form.commit = *checked;
                                cx.notify();
                            })),
                    ),
                )
            })
            .when(offers_log(self.mode, relation), |form| {
                form.child(
                    Field::new().child(
                        Checkbox::new("merge-log")
                            .label(fl!("merge-log"))
                            .checked(self.log)
                            .on_click(cx.listener(|form, checked: &bool, _, cx| {
                                form.log = *checked;
                                cx.notify();
                            })),
                    ),
                )
            })
            .when_some(command, |form, lines| {
                form.child(Field::new().child(super::dialogs::will_run(lines, cx)))
            })
    }
}

/// Opens the Merge dialog for the repository `repo`, whose refs are `refs`. `rev` is what
/// is picked to start with (a branch, remote branch, tag or commit id); `summary` is what
/// a commit says, to show next to its id.
pub(super) fn open(
    repo: RepoHandle,
    refs: Option<RefsSnapshot>,
    rev: Option<String>,
    summary: Option<String>,
    window: &mut Window,
    cx: &mut App,
) {
    let head = super::repo_view::head_name(refs.as_ref());
    let choices = rev_choices(
        refs.as_ref(),
        rev.as_deref().map(|rev| (rev, summary.as_deref())),
    );
    let start = rev
        .as_ref()
        .and_then(|rev| choices.iter().position(|choice| &choice.rev == rev));
    let picker = cx.new(|cx| {
        SelectState::new(
            SearchableVec::new(choices),
            start.map(IndexPath::new),
            window,
            cx,
        )
        .searchable(true)
    });
    let message = cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 8));
    let form = cx.new(|_| MergeForm {
        repo,
        picker: picker.clone(),
        message,
        rev: None,
        preview: Preview::Loading,
        generation: 0,
        mode: MergeMode::FastForward,
        commit: true,
        log: false,
        given: String::new(),
    });
    window
        .subscribe(&picker, cx, {
            let form = form.clone();
            move |_, event: &SelectEvent<SearchableVec<RevChoice>>, window, cx| {
                let SelectEvent::Confirm(rev) = event;
                if let Some(rev) = rev.clone() {
                    form.update(cx, |form, cx| form.pick(rev, window, cx));
                }
            }
        })
        .detach();
    // The dialog's button follows the form.
    window
        .observe(&form, cx, |_, window, _| window.refresh())
        .detach();
    window
        .subscribe(
            &form.read(cx).message.clone(),
            cx,
            |_, _: &gpui_kit::component::input::InputEvent, window, _| window.refresh(),
        )
        .detach();
    if let Some(rev) = start.and(rev) {
        form.update(cx, |form, cx| form.pick(rev, window, cx));
    }
    window.open_dialog(cx, move |dialog, _, cx| {
        let enabled = form.read(cx).can_merge();
        let ok = form.clone();
        dialog
            .title(super::dialogs::heading_with(
                Ph::GitMerge,
                fl!("merge-title", head = head.as_str()),
                Some(fl!("merge-hint").into()),
                cx,
            ))
            .w(super::dialogs::width(cx))
            .child(form.clone())
            .footer(super::dialogs::footer(fl!("merge-ok"), enabled, false))
            .on_ok(move |_, window, cx| {
                let form = ok.read(cx);
                if !form.can_merge() {
                    return false;
                }
                let Some(operation) = form.operation(cx) else {
                    return false;
                };
                form.repo.run(operation, window, cx).detach();
                true
            })
    });
}

#[cfg(test)]
mod tests {
    use tenon_model::{BranchInfo, CommitId, Head, RemoteBranchInfo, RepoState, TagInfo};

    use super::*;

    fn preview(relation: MergeRelation) -> MergePreview {
        MergePreview {
            relation,
            commits: 2,
            files: 3,
            conflicts: Some(Vec::new()),
            message: "Merge branch 'feature'\n".into(),
        }
    }

    fn choices(mode: MergeMode, relation: Option<MergeRelation>, message: &str) -> Operation {
        Choices {
            rev: "feature",
            mode,
            relation,
            message,
            default_message: "Merge branch 'feature'",
            commit: false,
            log: true,
        }
        .operation()
    }

    #[test]
    fn options_apply_only_where_they_matter() {
        use MergeMode as M;
        use MergeRelation as R;
        assert!(writes_commit(M::MergeCommit, None));
        assert!(writes_commit(M::Squash, Some(R::FastForward)));
        assert!(writes_commit(M::FastForward, Some(R::Diverged)));
        assert!(!writes_commit(M::FastForward, Some(R::FastForward)));
        assert!(!writes_commit(M::FastForward, None));
        assert!(!writes_commit(M::FastForwardOnly, Some(R::Diverged)));
        assert!(offers_log(M::MergeCommit, None));
        assert!(!offers_log(M::Squash, None));
        assert!(!offers_log(M::FastForward, Some(R::FastForward)));
    }

    #[test]
    fn operation_leaves_out_options_that_do_not_apply() {
        // A fast-forward writes nothing: no message, no --log, committed as usual.
        let op = choices(
            MergeMode::FastForward,
            Some(MergeRelation::FastForward),
            "Something else",
        );
        assert_eq!(
            op,
            Operation::Merge {
                rev: "feature".into(),
                mode: MergeMode::FastForward,
                message: None,
                log: false,
                commit: true,
            }
        );
        // A merge commit takes all of them.
        let op = choices(MergeMode::MergeCommit, None, "Join the feature");
        assert_eq!(
            op,
            Operation::Merge {
                rev: "feature".into(),
                mode: MergeMode::MergeCommit,
                message: Some("Join the feature".into()),
                log: true,
                commit: false,
            }
        );
        // A squash has no --log.
        let Operation::Merge { log, commit, .. } = choices(MergeMode::Squash, None, "") else {
            unreachable!()
        };
        assert!(!log && !commit);
    }

    #[test]
    fn the_default_message_is_left_to_git() {
        for text in [
            "",
            "  ",
            "Merge branch 'feature'",
            "Merge branch 'feature'\n\n",
        ] {
            let Operation::Merge { message, .. } = choices(MergeMode::MergeCommit, None, text)
            else {
                unreachable!()
            };
            assert_eq!(message, None, "{text:?}");
        }
        assert_eq!(
            default_message(
                MergeMode::MergeCommit,
                Some(&preview(MergeRelation::Diverged))
            ),
            "Merge branch 'feature'"
        );
        assert_eq!(
            default_message(MergeMode::Squash, Some(&preview(MergeRelation::Diverged))),
            ""
        );
    }

    #[test]
    fn merge_waits_for_something_to_merge() {
        let ready = |relation| Preview::Ready(preview(relation));
        let mode = MergeMode::FastForward;
        assert!(!can_merge(None, &Preview::Loading, mode));
        assert!(can_merge(Some("x"), &Preview::Loading, mode));
        assert!(can_merge(Some("x"), &Preview::Failed, mode));
        assert!(!can_merge(Some("x"), &ready(MergeRelation::UpToDate), mode));
        assert!(!can_merge(
            Some("x"),
            &ready(MergeRelation::Unrelated),
            mode
        ));
        assert!(can_merge(Some("x"), &ready(MergeRelation::Diverged), mode));
        assert!(!can_merge(
            Some("x"),
            &ready(MergeRelation::Diverged),
            MergeMode::FastForwardOnly
        ));
        assert!(can_merge(
            Some("x"),
            &ready(MergeRelation::FastForward),
            MergeMode::FastForwardOnly
        ));
    }

    fn refs() -> RefsSnapshot {
        let id = CommitId("0".repeat(40));
        let branch = |name: &str, is_head| BranchInfo {
            name: name.into(),
            target: id.clone(),
            is_head,
            upstream: None,
        };
        RefsSnapshot {
            head: Head::Branch("main".into()),
            head_commit: Some(id.clone()),
            branches: vec![branch("feature", false), branch("main", true)],
            remote_branches: vec![RemoteBranchInfo {
                remote: "origin".into(),
                name: "main".into(),
                target: id.clone(),
            }],
            remotes: Vec::new(),
            tags: vec![
                TagInfo {
                    name: "v1".into(),
                    target: id.clone(),
                    message: None,
                    on_remote: None,
                },
                TagInfo {
                    name: "feature".into(),
                    target: id,
                    message: None,
                    on_remote: None,
                },
            ],
            stashes: Vec::new(),
            submodules: Vec::new(),
            worktrees: Vec::new(),
            state: RepoState::default(),
            last_fetch: None,
        }
    }

    #[test]
    fn choices_skip_the_current_branch_and_ambiguous_tags() {
        let refs = refs();
        let titles = |choices: Vec<RevChoice>| {
            choices
                .into_iter()
                .map(|choice| choice.rev)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            titles(rev_choices(Some(&refs), None)),
            ["feature", "origin/main", "v1"]
        );
        // A commit that is not a ref comes first, with what it says.
        let commit = "a".repeat(40);
        let choices = rev_choices(Some(&refs), Some((&commit, Some("Fix it"))));
        assert_eq!(choices[0].title, "aaaaaaa Fix it");
        assert_eq!(choices[0].kind, RevKind::Commit);
        // A ref is not added twice.
        let choices = rev_choices(Some(&refs), Some(("feature", None)));
        assert_eq!(choices.len(), 3);
    }
}
