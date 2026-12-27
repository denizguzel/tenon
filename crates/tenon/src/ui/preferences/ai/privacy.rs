//! The subpages of Preferences > AI (what is never sent, the instructions) and AI on the
//! open repository's own tab.

use gpui_kit::component::{Sizable as _, h_flex, input::Textarea, v_flex};
use gpui_kit::{Context, IntoElement, ParentElement as _, Styled as _, div};
use tenon_backend::commit_context_rules as rules;
use tenon_kit::controls::Link;
use tenon_kit::foundations::Chip;
use tenon_kit::list::{FoldEdge, FoldSection};
use tenon_kit::setting::{GroupRow, LockedValue, SettingRow, SettingsGroup, SettingsPage, WideRow};

use super::AiForm;
use crate::i18n::fl;
use crate::ui::icons::Ph;
use crate::ui::preferences::{AI_TAB, Preferences, REPO_TAB, Sub};

/// Patterns as chips that wrap.
fn chips<'a>(id: &'static str, items: impl IntoIterator<Item = &'a str>) -> impl IntoElement {
    h_flex().flex_wrap().gap_1().children(
        items
            .into_iter()
            .enumerate()
            .map(|(ix, item)| Chip::new((id, ix), item.to_owned())),
    )
}

/// A text area as the only content of a group's row.
fn text_area_row(state: &gpui_kit::Entity<gpui_kit::component::input::TextareaState>) -> GroupRow {
    GroupRow::custom(
        div()
            .flex_1()
            .min_w_0()
            .py_1()
            .child(Textarea::new(state).small()),
    )
}

impl Preferences {
    /// Every privacy rule: what always holds, what the user adds, then the built-in lists,
    /// folded.
    pub(in crate::ui::preferences) fn ai_privacy_page(
        &mut self,
        cx: &mut Context<Self>,
    ) -> SettingsPage {
        let always = |id: &'static str| {
            LockedValue::new(id, fl!("preferences-ai-always")).icon(Ph::LockSimple)
        };
        let exceptions = rules::NEVER_SEND_EXCEPTIONS.join(", ");
        let folds = v_flex()
            .w_full()
            .child(
                self.fold(
                    0,
                    "pref-ai-never-built-in",
                    fl!("preferences-ai-never-send-built-in"),
                    rules::NEVER_SEND.len(),
                    FoldEdge::First,
                    cx,
                )
                .child(
                    v_flex()
                        .gap_2()
                        .child(tenon_kit::foundations::text::caption(
                            fl!(
                                "preferences-ai-never-send-built-in-description",
                                exceptions = exceptions
                            ),
                            cx,
                        ))
                        .child(chips(
                            "pref-ai-never-chip",
                            rules::NEVER_SEND.iter().copied(),
                        )),
                ),
            )
            .child(
                self.fold(
                    1,
                    "pref-ai-names-only",
                    fl!("preferences-ai-names-only"),
                    rules::LOCKFILES.len() + rules::GENERATED_NAMES.len(),
                    FoldEdge::Middle,
                    cx,
                )
                .child(
                    v_flex()
                        .gap_2()
                        .child(tenon_kit::foundations::text::caption(
                            fl!("preferences-ai-names-only-description"),
                            cx,
                        ))
                        .child(chips(
                            "pref-ai-names-chip",
                            rules::LOCKFILES
                                .iter()
                                .chain(rules::GENERATED_NAMES)
                                .copied(),
                        )),
                ),
            )
            .child(
                self.fold(
                    2,
                    "pref-ai-instruction-files",
                    fl!("preferences-ai-instruction-files"),
                    rules::INSTRUCTION_FILES.len(),
                    FoldEdge::Last,
                    cx,
                )
                .child(chips(
                    "pref-ai-instruction-chip",
                    rules::INSTRUCTION_FILES.iter().copied(),
                )),
            );
        SettingsPage::new()
            .child(self.subpage_header(Sub::AiPrivacy, None, cx))
            .child(
                SettingsGroup::new()
                    .row(
                        SettingRow::new("pref-ai-staged-only", fl!("preferences-ai-staged-only"))
                            .description(fl!("preferences-ai-staged-only-description"))
                            .control(always("pref-ai-staged-always")),
                    )
                    .row(
                        SettingRow::new("pref-ai-masking", fl!("preferences-ai-masking"))
                            .description(fl!("preferences-ai-masking-description"))
                            .control(always("pref-ai-masking-always")),
                    ),
            )
            .child(
                SettingsGroup::new()
                    .row(
                        WideRow::new("pref-ai-never-send", fl!("preferences-ai-never-send"))
                            .description(fl!("preferences-ai-never-send-description"))
                            .control(Textarea::new(&self.ai.never_send).small()),
                    )
                    .row(
                        WideRow::new("pref-ai-remotes", fl!("preferences-ai-off-remotes"))
                            .description(fl!("preferences-ai-off-remotes-description"))
                            .control(Textarea::new(&self.ai.off_remotes).small()),
                    ),
            )
            .child(div().px_2().child(folds))
    }

    /// One of the built-in lists of Privacy, folded until asked for.
    fn fold(
        &self,
        ix: usize,
        id: &'static str,
        title: String,
        count: usize,
        edge: FoldEdge,
        cx: &Context<Self>,
    ) -> FoldSection {
        FoldSection::new(id, title)
            .count(count)
            .edge(edge)
            .open(self.ai_folds[ix])
            .on_toggle(Self::handler(cx, move |this, open: bool, _, cx| {
                this.ai_folds[ix] = open;
                cx.notify();
            }))
    }

    /// The instructions for every repository, the repository's own files, and the way to
    /// the open repository's instructions.
    pub(in crate::ui::preferences) fn ai_instructions_page(
        &mut self,
        cx: &mut Context<Self>,
    ) -> SettingsPage {
        let form = self.ai.clone();
        let read_files = form.draft.read(cx).read_repo_instructions;
        let mut page = SettingsPage::new()
            .child(self.subpage_header(Sub::AiInstructions, None, cx))
            .child(
                SettingsGroup::new()
                    .title(fl!("preferences-ai-instructions-global"))
                    .row(text_area_row(&form.instructions))
                    .footer(fl!("preferences-ai-instructions-global-description")),
            )
            .child(
                SettingsGroup::new().row(
                    SettingRow::new("pref-ai-repo-files-row", fl!("preferences-ai-repo-files"))
                        .description(fl!("preferences-ai-repo-files-description"))
                        .control(form.switch(
                            "pref-ai-repo-files",
                            fl!("preferences-ai-repo-files"),
                            read_files,
                            |d, on| d.read_repo_instructions = on,
                        ))
                        .on_toggle({
                            let toggle = form.clone();
                            move |_, _, cx| {
                                toggle.edit(cx, |d| d.read_repo_instructions = !read_files)
                            }
                        }),
                ),
            );
        if self.repo.is_some() {
            let count = AiForm::line_count(&form.repo_instructions, cx);
            page = page.child(
                SettingsGroup::new().row(
                    SettingRow::new(
                        "pref-ai-repo-instructions",
                        fl!("preferences-ai-instructions-repo"),
                    )
                    .description(fl!("preferences-ai-this-repo", name = self.repo_name()))
                    .value(fl!("preferences-ai-lines-count", count = count))
                    .on_click(Self::go_to(
                        REPO_TAB,
                        vec![Sub::RepoInstructions],
                        cx,
                    )),
                ),
            );
        }
        page
    }

    /// AI in the open repository: on or off, and its own instructions.
    pub(in crate::ui::preferences) fn repo_ai_group(
        &self,
        cx: &mut Context<Self>,
    ) -> SettingsGroup {
        let form = &self.ai;
        let repo_off = form.draft.read(cx).repo_off;
        let count = AiForm::line_count(&form.repo_instructions, cx);
        let toggle = form.clone();
        let enabled = form.draft.read(cx).enabled;
        let mut group = SettingsGroup::new().title(fl!("preferences-tab-ai")).row(
            SettingRow::new("pref-ai-repo-on-row", fl!("preferences-ai-repo-on"))
                .control(form.switch(
                    "pref-ai-repo-on",
                    fl!("preferences-ai-repo-on"),
                    !repo_off,
                    |d, on| d.repo_off = !on,
                ))
                .on_toggle(move |_, _, cx| toggle.edit(cx, |d| d.repo_off = !repo_off)),
        );
        if !repo_off {
            group = group.row(
                SettingRow::new(
                    "pref-repo-instructions",
                    fl!("preferences-ai-instructions-repo"),
                )
                .description(fl!("preferences-ai-instructions-repo-description"))
                .value(fl!("preferences-ai-lines-count", count = count))
                .on_click(Self::open_sub(Sub::RepoInstructions, cx)),
            );
        }
        if !enabled {
            group = group.footer(
                Link::new("pref-ai-repo-off", fl!("preferences-ai-repo-disabled"))
                    .chevron()
                    .on_click(Self::go_to(AI_TAB, Vec::new(), cx)),
            );
        }
        group
    }

    pub(in crate::ui::preferences) fn repo_instructions_page(
        &mut self,
        cx: &mut Context<Self>,
    ) -> SettingsPage {
        SettingsPage::new()
            .child(self.subpage_header(Sub::RepoInstructions, None, cx))
            .child(
                SettingsGroup::new()
                    .row(text_area_row(&self.ai.repo_instructions))
                    .footer(fl!("preferences-ai-instructions-repo-description")),
            )
    }
}
