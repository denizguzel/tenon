//! The AI tab: on or off, then the provider with its state and what it needs, how messages
//! are written, and privacy and cost. While AI is off only the switch and Privacy show,
//! unless search led here.

use gpui_kit::component::{Sizable as _, input::Input, switch::Switch, v_flex};
use gpui_kit::{Context, ParentElement as _, Styled as _, div};
use tenon_backend::commit_context_rules as rules;
use tenon_kit::foundations::tokens::width;
use tenon_kit::setting::{SettingRow, SettingsGroup, SettingsPage};

use super::{AiDraft, AiForm};
use crate::i18n::{fl, fl_os};
use crate::ui::preferences::{AI_TAB, Preferences, Sub};

impl AiForm {
    /// A switch bound to one of the draft's flags.
    pub(super) fn switch(
        &self,
        id: &'static str,
        label: String,
        checked: bool,
        set: fn(&mut AiDraft, bool),
    ) -> Switch {
        let form = self.clone();
        Switch::new(id)
            .checked(checked)
            .accessibility_label(label)
            .on_click(move |checked, _, cx| form.edit(cx, |draft| set(draft, *checked)))
    }

    /// A row with a switch bound to one of the draft's flags; a click on the row flips it.
    pub(super) fn toggle_row(
        &self,
        row_id: &'static str,
        switch_id: &'static str,
        title: String,
        checked: bool,
        set: fn(&mut AiDraft, bool),
    ) -> SettingRow {
        let form = self.clone();
        SettingRow::new(row_id, title.clone())
            .control(self.switch(switch_id, title, checked, set))
            .on_toggle(move |_, _, cx| form.edit(cx, |draft| set(draft, !checked)))
    }
}

impl Preferences {
    pub(in crate::ui::preferences) fn ai_page(&mut self, cx: &mut Context<Self>) -> SettingsPage {
        let form = self.ai.clone();
        let draft = form.draft.read(cx);
        let (on, provider, show_button, assisted_by) = (
            draft.enabled,
            draft.provider,
            draft.show_button,
            draft.assisted_by,
        );

        let mut enabled = form.toggle_row(
            "pref-ai-enabled-row",
            "pref-ai-enabled",
            fl!("preferences-ai-enabled"),
            on,
            |d, on| d.enabled = on,
        );
        if !on {
            enabled = enabled.description(fl!("preferences-ai-enabled-description"));
        }
        let page = SettingsPage::new()
            .title(self.tab_title(AI_TAB))
            .child(SettingsGroup::new().row(enabled));

        let remotes = AiForm::line_count(&form.off_remotes, cx);
        let patterns = rules::NEVER_SEND.len() + AiForm::line_count(&form.never_send, cx);
        let mut privacy = SettingRow::new("pref-ai-privacy", fl!("preferences-ai-privacy"))
            .description(fl!("preferences-ai-privacy-summary", count = patterns))
            .on_click(Self::open_sub(Sub::AiPrivacy, cx));
        if remotes > 0 {
            privacy = privacy.value(fl!("preferences-ai-privacy-remotes", count = remotes));
        }
        if !on && !self.ai_reveal {
            return page.child(SettingsGroup::new().row(privacy));
        }

        let provider_group = match provider {
            Some(provider) => self.ai_provider_group(provider, cx),
            None => self.ai_setup_group().group(cx),
        };
        let instructions = AiForm::line_count(&form.instructions, cx);
        let messages = SettingsGroup::new()
            .title(fl!("preferences-ai-how"))
            .row(
                SettingRow::new("pref-ai-instructions", fl!("preferences-ai-instructions"))
                    .value(fl!("preferences-ai-lines-count", count = instructions))
                    .on_click(Self::open_sub(Sub::AiInstructions, cx)),
            )
            .row(
                form.toggle_row(
                    "pref-ai-assisted-row",
                    "pref-ai-assisted-by",
                    fl!("preferences-ai-assisted-by"),
                    assisted_by,
                    |d, on| d.assisted_by = on,
                )
                .description(fl!("preferences-ai-assisted-by-description")),
            )
            .row(
                form.toggle_row(
                    "pref-ai-button-row",
                    "pref-ai-button",
                    fl!("preferences-ai-show-button"),
                    show_button,
                    |d, on| d.show_button = on,
                )
                .description(fl_os!(
                    "preferences-ai-show-button-description",
                    "preferences-ai-show-button-description-macos"
                )),
            );

        let month = crate::ui::ai::settings(cx)
            .usage
            .month(tenon_ai::YearMonth::now());
        let spent = if month.requests == 0 {
            fl!("preferences-ai-usage-none")
        } else {
            fl!(
                "preferences-ai-usage",
                cost = crate::ai::cost_text(month.cost_usd),
                requests = month.requests,
                unpriced = month.unpriced_requests
            )
        };
        let limit = SettingRow::new("pref-ai-limit-row", fl!("preferences-ai-limit"))
            .rich_description(
                v_flex()
                    .child(spent)
                    .child(fl!("preferences-ai-limit-description")),
            )
            .control(
                div()
                    .w(width::FIELD_NARROW)
                    .child(Input::new(&self.ai.limit).small()),
            );

        page.child(provider_group).child(messages).child(
            SettingsGroup::new()
                .title(fl!("preferences-ai-privacy-cost"))
                .row(privacy)
                .row(limit)
                .footer(fl!(
                    "preferences-ai-prices",
                    date = tenon_ai::PRICES_CHECKED
                )),
        )
    }
}
