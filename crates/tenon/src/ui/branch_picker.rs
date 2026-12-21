//! The toolbar's branch picker: a search field over the branches, the recent ones on top.
//! Enter switches to the selected one, or creates the typed name when nothing matches. What
//! is listed comes from `crate::branch_choices`.

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::{
    AppContext as _, Context, Entity, Focusable as _, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, Point, Render, ScrollHandle, Subscription, WeakEntity,
    Window, div,
};
use tenon_kit::foundations::tokens::width;
use tenon_kit::git::SyncChip;
use tenon_kit::menu::{PaletteFrame, PaletteRow, PaletteSection, subsequence_ranges};
use tenon_model::{Head, Operation, RefsSnapshot};

use super::app_menu;
use super::icons::Ph;
use super::repo::RepoHandle;
use super::repo_view::RepoView;
use crate::branch_choices::{Choice, Choices, Group, choices, left_branches};
use crate::i18n::fl;

pub(super) struct BranchPicker {
    input: Entity<InputState>,
    repo_view: WeakEntity<RepoView>,
    refs: RefsSnapshot,
    /// The branches HEAD left, newest first; empty until the reflog is read.
    recent: Vec<String>,
    /// What each row does, as of the last draw.
    rows: Vec<Choice>,
    selected: usize,
    scroll: ScrollHandle,
    /// Whether the next draw has to bring the selected row into view.
    reveal: bool,
    _subscription: Subscription,
}

impl BranchPicker {
    pub(super) fn new(
        repo: &RepoHandle,
        repo_view: WeakEntity<RepoView>,
        refs: RefsSnapshot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input =
            cx.new(|cx| InputState::new(window, cx).placeholder(fl!("branch-picker-placeholder")));
        let _subscription = cx.subscribe_in(
            &input,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.selected = 0;
                    this.scroll.set_offset(Point::default());
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => this.confirm(this.selected, window, cx),
                _ => {}
            },
        );
        // The popover takes the focus as it opens; the field gets it after that.
        let focus = input.focus_handle(cx);
        window.defer(cx, move |window, cx| focus.focus(window, cx));

        let args = ["reflog", "show", "-n", "300", "--format=%gs", "HEAD"]
            .map(str::to_owned)
            .to_vec();
        let op = super::repo::next_op_id();
        let reflog = repo.call(cx, move |backend, repo| backend.run_git(repo, op, args));
        cx.spawn(async move |this, cx| {
            // A repository without a reflog only has no recent branches.
            let Ok(reflog) = reflog.await else { return };
            let _ = this.update(cx, |this, cx| {
                this.recent = left_branches(&reflog);
                cx.notify();
            });
        })
        .detach();

        Self {
            input,
            repo_view,
            refs,
            recent: Vec::new(),
            rows: Vec::new(),
            selected: 0,
            scroll: ScrollHandle::new(),
            reveal: false,
            _subscription,
        }
    }

    pub(super) fn set_refs(&mut self, refs: RefsSnapshot, cx: &mut Context<Self>) {
        self.refs = refs;
        cx.notify();
    }

    /// Moves the selection by `delta` rows, around the ends.
    fn step(&mut self, delta: isize, cx: &mut Context<Self>) {
        let count = self.rows.len();
        if count == 0 {
            return;
        }
        self.selected = (self.selected as isize + delta).rem_euclid(count as isize) as usize;
        self.reveal = true;
        cx.notify();
    }

    fn confirm(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(choice) = self.rows.get(index).cloned() else {
            return;
        };
        let operation = match choice {
            Choice::Local(name) if self.current() == Some(name.as_str()) => None,
            Choice::Local(target) | Choice::Remote(target) => Some(Operation::Checkout { target }),
            Choice::Create(name) => Some(Operation::CreateBranch {
                name,
                start: None,
                checkout: true,
            }),
        };
        self.close(window, cx, move |view, window, cx| {
            if let Some(operation) = operation {
                view.run(operation, window, cx);
            }
        });
    }

    /// Closes the picker, then does `then` in the repository view.
    fn close(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut RepoView, &mut Window, &mut Context<RepoView>) + 'static,
    ) {
        let repo_view = self.repo_view.clone();
        window.defer(cx, move |window, cx| {
            let _ = repo_view.update(cx, |view, cx| {
                view.close_branch_picker(cx);
                then(view, window, cx);
            });
        });
    }

    fn current(&self) -> Option<&str> {
        match &self.refs.head {
            Head::Branch(name) => Some(name),
            _ => None,
        }
    }

    /// What a new branch starts at, for the row that creates one.
    fn start_label(&self) -> String {
        match &self.refs.head {
            Head::Branch(name) | Head::Unborn(name) => name.clone(),
            Head::Detached(id) => id.get(..7).unwrap_or(id).to_owned(),
        }
    }

    fn row(&self, index: usize, choice: &Choice, query: &str, cx: &Context<Self>) -> PaletteRow {
        let row = match choice {
            Choice::Local(name) => {
                let current = self.current() == Some(name.as_str());
                let mut row = PaletteRow::new(("branch-row", index), name.clone())
                    .icon(if current { Ph::Check } else { Ph::GitBranch })
                    .highlights(subsequence_ranges(name, query))
                    .long_title(true);
                let upstream = self
                    .refs
                    .branches
                    .iter()
                    .find(|branch| branch.name == *name)
                    .and_then(|branch| branch.upstream.as_ref());
                if let Some(upstream) = upstream {
                    let (ahead, behind) =
                        (upstream.ahead.unwrap_or(0), upstream.behind.unwrap_or(0));
                    if ahead > 0 {
                        row = row.trailing(SyncChip::ahead(ahead));
                    }
                    if behind > 0 {
                        row = row.trailing(SyncChip::behind(behind));
                    }
                }
                row
            }
            Choice::Remote(name) => PaletteRow::new(("branch-row", index), name.clone())
                .icon(Ph::Cloud)
                .highlights(subsequence_ranges(name, query))
                .long_title(true),
            Choice::Create(name) => PaletteRow::new(
                ("branch-row", index),
                fl!("branch-picker-create", name = name.as_str()),
            )
            .icon(Ph::Plus)
            .detail(fl!("branch-picker-from", start = self.start_label()))
            .long_title(true),
        };
        row.selected(index == self.selected)
            .on_click(cx.listener(move |this, _, window, cx| this.confirm(index, window, cx)))
    }
}

impl Render for BranchPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.input.read(cx).value().trim().to_owned();
        let Choices { groups, hidden } = choices(&self.refs, &self.recent, &query);
        self.rows = groups
            .iter()
            .flat_map(|(_, choices)| choices.iter().cloned())
            .collect();
        self.selected = self.selected.min(self.rows.len().saturating_sub(1));

        let mut frame = PaletteFrame::new(
            Input::new(&self.input)
                .id("branch-picker-input")
                .appearance(false)
                .cleanable(false),
        )
        .width(width::POPOVER_WIDE)
        .scroll(&self.scroll)
        .empty(fl!("branch-picker-empty"));
        if std::mem::take(&mut self.reveal) {
            frame = frame.reveal(self.selected);
        }
        let mut index = 0;
        for (group, choices) in &groups {
            let label = match group {
                Group::Recent => fl!("branch-picker-recent"),
                Group::Local if query.is_empty() => fl!("branch-picker-all"),
                Group::Local => fl!("branch-picker-local"),
                Group::Remote => fl!("branch-picker-remote"),
                Group::Create => fl!("branch-picker-new"),
            };
            let mut section = PaletteSection::new(label);
            for choice in choices {
                section = section.row(self.row(index, choice, &query, cx));
                index += 1;
            }
            frame = frame.section(section);
        }
        if hidden > 0 {
            frame = frame.hint_line(fl!("branch-picker-hidden", count = hidden));
        }
        // Always there, for a branch that starts elsewhere or is not checked out.
        let mut new_branch = PaletteRow::new("branch-picker-dialog", fl!("menu-bar-new-branch"))
            .icon(Ph::Plus)
            .on_click(cx.listener(|this, _, window, cx| {
                this.close(window, cx, |view, window, cx| {
                    view.new_branch(None, window, cx)
                });
            }));
        if let Some(keys) = super::palette::shortcut_text(&app_menu::NewBranch, window) {
            new_branch = new_branch.shortcut(keys);
        }

        div()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                let modifiers = event.keystroke.modifiers;
                if modifiers.control || modifiers.alt || modifiers.platform {
                    return;
                }
                match event.keystroke.key.as_str() {
                    "up" => this.step(-1, cx),
                    "down" => this.step(1, cx),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .child(frame.footer(new_branch))
    }
}
