//! The open repository's tab: its own commit identity, AI for it, and every other entry of
//! its `.git/config`. Each change is written when it is made (an input when it is left or
//! takes Enter), through the git CLI like every other write.

use gpui_kit::component::h_flex;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, SharedString,
    Styled as _, Subscription, Window, div,
};
use tenon_kit::controls::IconButton;
use tenon_kit::form::{TextInput, ValidationMessage};
use tenon_kit::foundations::text;
use tenon_kit::foundations::tokens::width;
use tenon_kit::list::KeyValueRow;
use tenon_kit::setting::{GroupRow, SettingRow, SettingsGroup, SettingsPage};
use tenon_model::{ConfigValue, Operation};

use super::{IDENTITY_KEYS, Preferences, Sub};
use crate::i18n::fl;
use crate::ui::icons::Ph;
use crate::ui::repo::RepoHandle;

/// One key of the repository's config.
struct Entry {
    key: String,
    /// Its values in `.git/config` as last written: none for a key added here or an unset
    /// identity key, several for a key such as `remote.origin.fetch`.
    values: Vec<String>,
    /// The editor of its value; `None` for a key with several values, which can only be
    /// removed here.
    input: Option<Entity<InputState>>,
    removed: bool,
}

impl Entry {
    /// The change to write, if any. An emptied value removes the key.
    fn change(&self, cx: &App) -> Option<Operation> {
        let unset = || Operation::SetConfig {
            key: self.key.clone(),
            value: None,
        };
        if self.removed {
            return (!self.values.is_empty()).then(unset);
        }
        let text = self.input.as_ref()?.read(cx).value().trim().to_owned();
        if text.is_empty() {
            return (!self.values.is_empty()).then(unset);
        }
        (self.values.as_slice() != [text.as_str()]).then(|| Operation::SetConfig {
            key: self.key.clone(),
            value: Some(text),
        })
    }
}

/// What the repository tab edits.
pub(super) struct RepoForm {
    handle: RepoHandle,
    /// `None` until the config has been read.
    entries: Option<Vec<Entry>>,
    new_key: Entity<InputState>,
    new_value: Entity<InputState>,
    error: Option<SharedString>,
}

impl RepoForm {
    /// Starts reading the repository's config; the tab fills in when it is back.
    pub(super) fn new(
        handle: RepoHandle,
        window: &mut Window,
        cx: &mut Context<Preferences>,
    ) -> Self {
        let keys: Vec<String> = IDENTITY_KEYS.iter().map(|key| (*key).to_owned()).collect();
        let identity = handle.call(cx, move |backend, id| backend.config(id, keys));
        let local = handle.call(cx, move |backend, id| backend.local_config(id));
        cx.spawn_in(window, async move |this, cx| {
            let (identity, local) = match (identity.await, local.await) {
                (Ok(identity), Ok(local)) => (identity, local),
                (Err(error), _) | (_, Err(error)) => {
                    tracing::warn!("reading the repository config failed: {error}");
                    return;
                }
            };
            let _ = this.update_in(cx, |this, window, cx| {
                let Some(form) = this.repo_form.as_mut() else {
                    return;
                };
                let subscriptions = form.fill(identity, local, window, cx);
                this._subscriptions.extend(subscriptions);
                cx.notify();
            });
        })
        .detach();
        Self {
            handle,
            entries: None,
            new_key: cx.new(|cx| InputState::new(window, cx).placeholder("section.key")),
            new_value: cx
                .new(|cx| InputState::new(window, cx).placeholder(fl!("repo-config-value"))),
            error: None,
        }
    }

    /// The identity keys first, then the rest in file order; returns the subscriptions of
    /// the inputs made.
    fn fill(
        &mut self,
        identity: Vec<ConfigValue>,
        local: Vec<(String, String)>,
        window: &mut Window,
        cx: &mut Context<Preferences>,
    ) -> Vec<Subscription> {
        // The placeholder of an identity key shows what applies when it is left empty: the
        // global value.
        let mut entries: Vec<Entry> = identity
            .into_iter()
            .map(|value| {
                let fallback = if value.local.is_some() {
                    String::new()
                } else {
                    value.effective.clone().unwrap_or_default()
                };
                let current = value.local.clone().unwrap_or_default();
                Entry {
                    input: Some(cx.new(|cx| {
                        InputState::new(window, cx)
                            .default_value(current)
                            .placeholder(fallback)
                    })),
                    key: value.key,
                    values: value.local.into_iter().collect(),
                    removed: false,
                }
            })
            .collect();
        let mut rest: Vec<Entry> = Vec::new();
        for (key, value) in local {
            if IDENTITY_KEYS.contains(&key.as_str()) {
                continue;
            }
            match rest.iter_mut().find(|entry| entry.key == key) {
                Some(entry) => {
                    entry.values.push(value);
                    entry.input = None;
                }
                None => rest.push(Entry {
                    input: Some(cx.new(|cx| InputState::new(window, cx).default_value(&value))),
                    key,
                    values: vec![value],
                    removed: false,
                }),
            }
        }
        entries.extend(rest);
        let subscriptions = entries
            .iter()
            .filter_map(|entry| entry.input.as_ref())
            .map(|input| Preferences::watch_text(input, window, cx))
            .collect();
        self.entries = Some(entries);
        subscriptions
    }

    /// The bottom row's inputs: Enter adds the entry, typing clears the error.
    pub(super) fn subscribe(
        &self,
        window: &Window,
        cx: &mut Context<Preferences>,
    ) -> Vec<Subscription> {
        [&self.new_key, &self.new_value]
            .into_iter()
            .map(|input| {
                cx.subscribe_in(
                    input,
                    window,
                    |this, _, event: &InputEvent, window, cx| match event {
                        InputEvent::PressEnter { .. } => this.add_config_entry(window, cx),
                        InputEvent::Change => {
                            if let Some(form) = this.repo_form.as_mut()
                                && form.error.take().is_some()
                            {
                                cx.notify();
                            }
                        }
                        _ => {}
                    },
                )
            })
            .collect()
    }

    /// Writes what changed, one change after the other (git locks the config file while it
    /// writes it). What is written counts as written at once, so a failure (shown as a
    /// notification) is not tried again on the next change.
    pub(super) fn save(&mut self, window: &mut Window, cx: &mut App) {
        let Some(entries) = self.entries.as_mut() else {
            return;
        };
        // Removals first, so a key removed and added back is written after.
        let (removed, kept): (Vec<&Entry>, Vec<&Entry>) =
            entries.iter().partition(|entry| entry.removed);
        let changes: Vec<Operation> = removed
            .into_iter()
            .chain(kept)
            .filter_map(|entry| entry.change(cx))
            .collect();
        if changes.is_empty() {
            return;
        }
        entries.retain(|entry| !entry.removed);
        for entry in entries.iter_mut() {
            if let Some(input) = &entry.input {
                let text = input.read(cx).value().trim().to_owned();
                entry.values = if text.is_empty() {
                    Vec::new()
                } else {
                    vec![text]
                };
            }
        }
        let handle = self.handle.clone();
        window
            .spawn(cx, async move |cx| {
                for change in changes {
                    let Ok(task) = cx.update(|window, cx| handle.run(change, window, cx)) else {
                        return;
                    };
                    if !task.await {
                        return;
                    }
                }
            })
            .detach();
    }

    fn identity_input(&self, key: &str) -> Option<Entity<InputState>> {
        self.entries
            .as_ref()?
            .iter()
            .find(|entry| entry.key == key)
            .and_then(|entry| entry.input.clone())
    }

    /// The entries other than the identity, with their index.
    fn others(&self) -> impl Iterator<Item = (usize, &Entry)> {
        self.entries
            .iter()
            .flatten()
            .enumerate()
            .filter(|(_, entry)| !entry.removed && !IDENTITY_KEYS.contains(&entry.key.as_str()))
    }
}

impl Preferences {
    /// Adds the key typed in the bottom row of the config list.
    fn add_config_entry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.repo_form.as_mut() else {
            return;
        };
        let key = form.new_key.read(cx).value().trim().to_owned();
        let value = form.new_value.read(cx).value().trim().to_owned();
        let Some(entries) = form.entries.as_mut() else {
            return;
        };
        if !valid_key(&key) {
            form.error = Some(fl!("repo-config-invalid-key").into());
            cx.notify();
            return;
        }
        let listed = entries
            .iter()
            .any(|entry| !entry.removed && same_key(&entry.key, &key));
        if listed {
            form.error = Some(fl!("repo-config-duplicate-key").into());
            cx.notify();
            return;
        }
        // A key removed here and added back keeps its old values, so saving knows what to
        // replace.
        let values = match entries
            .iter()
            .position(|entry| entry.removed && same_key(&entry.key, &key))
        {
            Some(ix) => entries.remove(ix).values,
            None => Vec::new(),
        };
        let input = cx.new(|cx| InputState::new(window, cx).default_value(&value));
        let subscription = Self::watch_text(&input, window, cx);
        entries.push(Entry {
            key,
            values,
            input: Some(input),
            removed: false,
        });
        for input in [&form.new_key, &form.new_value] {
            input.update(cx, |input, cx| input.set_value("", window, cx));
        }
        gpui_kit::Focusable::focus_handle(&form.new_key, cx).focus(window, cx);
        form.error = None;
        self._subscriptions.push(subscription);
        self.changed(window, cx);
    }

    fn remove_config_entry(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entries) = self
            .repo_form
            .as_mut()
            .and_then(|form| form.entries.as_mut())
        else {
            return;
        };
        if let Some(entry) = entries.get_mut(ix) {
            if entry.values.is_empty() {
                entries.remove(ix);
            } else {
                entry.removed = true;
            }
            self.changed(window, cx);
        }
    }

    /// The repository tab: what applies to this repository only.
    pub(super) fn repo_page(&mut self, cx: &mut Context<Self>) -> SettingsPage {
        let path = self.repo.clone().unwrap_or_default();
        let mut page = SettingsPage::new()
            .title(self.repo_name())
            .hint(fl!("preferences-repo-hint"))
            .child(text::mono(path, cx));

        let mut identity = SettingsGroup::new()
            .title(fl!("preferences-repo-identity"))
            .footer(fl!("repo-settings-identity-description"));
        if let Some(form) = &self.repo_form {
            for (key, title) in [
                (IDENTITY_KEYS[0], fl!("repo-settings-name")),
                (IDENTITY_KEYS[1], fl!("repo-settings-email")),
            ] {
                if let Some(input) = form.identity_input(key) {
                    identity = identity.row(
                        SettingRow::new(SharedString::from(format!("pref-repo-{key}")), title)
                            .control(super::pages::input(&input)),
                    );
                }
            }
        }
        page = page.child(identity).child(self.repo_ai_group(cx));

        if let Some(form) = &self.repo_form {
            let count = form.others().count();
            page = page.child(
                SettingsGroup::new()
                    .title(fl!("preferences-repo-git-config"))
                    .row(
                        SettingRow::new("pref-repo-config", fl!("repo-config-entries"))
                            .value(fl!("preferences-repo-config-count", count = count))
                            .on_click(Self::open_sub(Sub::RepoConfig, cx)),
                    ),
            );
        }
        page
    }

    /// Every entry of `.git/config` other than the identity, to edit, remove or add to.
    pub(super) fn repo_config_page(&mut self, cx: &mut Context<Self>) -> SettingsPage {
        let mut group = SettingsGroup::new().footer(fl!("repo-config-description"));
        if let Some(form) = &self.repo_form {
            let mut empty = true;
            for (ix, entry) in form.others() {
                empty = false;
                let value = match &entry.input {
                    Some(input) => {
                        TextInput::new(("pref-config-value", ix), input, entry.key.clone())
                            .small()
                            .into_any_element()
                    }
                    None => text::muted(entry.values.join(", "), cx)
                        .truncate()
                        .into_any_element(),
                };
                group = group.row(GroupRow::custom(
                    KeyValueRow::new(("pref-config", ix), entry.key.clone())
                        .value(value)
                        .on_remove(
                            fl!("repo-config-remove"),
                            cx.listener(move |this, _, window, cx| {
                                this.remove_config_entry(ix, window, cx)
                            }),
                        ),
                ));
            }
            if empty && form.entries.is_some() {
                group = group.row(GroupRow::custom(text::muted(fl!("repo-config-empty"), cx)));
            }
            let add = h_flex()
                .w_full()
                .gap_2()
                .items_center()
                .child(
                    div().w(width::KEY_COLUMN).flex_none().child(
                        TextInput::new("pref-config-new-key", &form.new_key, "section.key")
                            .small()
                            .mono(true),
                    ),
                )
                .child(
                    div().flex_1().min_w_0().child(
                        TextInput::new(
                            "pref-config-new-value",
                            &form.new_value,
                            fl!("repo-config-value"),
                        )
                        .small(),
                    ),
                )
                .child(
                    IconButton::new("pref-config-add", Ph::Plus, fl!("repo-config-add"))
                        .small()
                        .on_click(
                            cx.listener(|this, _, window, cx| this.add_config_entry(window, cx)),
                        ),
                );
            group = group.row(GroupRow::custom(add));
            if let Some(error) = form.error.clone() {
                group = group.row(GroupRow::custom(ValidationMessage::error(error)));
            }
        }
        SettingsPage::new()
            .child(self.subpage_header(Sub::RepoConfig, None, cx))
            .child(group)
    }
}

/// Section and name compare without case in git; a subsection keeps its case.
fn same_key(a: &str, b: &str) -> bool {
    let split = |key: &str| {
        let (section, rest) = key.split_once('.').unwrap_or((key, ""));
        let (middle, name) = rest.rsplit_once('.').unwrap_or(("", rest));
        (
            section.to_ascii_lowercase(),
            middle.to_owned(),
            name.to_ascii_lowercase(),
        )
    };
    split(a) == split(b)
}

/// `section.name` or `section.subsection.name`, as git accepts it.
fn valid_key(key: &str) -> bool {
    let Some((section, rest)) = key.split_once('.') else {
        return false;
    };
    let name = rest.rsplit_once('.').map_or(rest, |(_, name)| name);
    let word = |s: &str, dot: bool| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || (dot && c == '.'))
    };
    word(section, false) && word(name, false) && name.starts_with(|c: char| c.is_ascii_alphabetic())
}

#[cfg(test)]
mod tests {
    use super::{same_key, valid_key};

    #[test]
    fn keys_are_checked_like_git_does() {
        assert!(valid_key("core.autocrlf"));
        assert!(valid_key("branch.feature/x.remote"));
        assert!(valid_key("remote.origin.push-url"));
        assert!(!valid_key("core"));
        assert!(!valid_key(".name"));
        assert!(!valid_key("core."));
        assert!(!valid_key("core.1abc"));
        assert!(!valid_key("co re.name"));
    }

    #[test]
    fn section_and_name_ignore_case() {
        assert!(same_key("core.hooksPath", "core.hookspath"));
        assert!(same_key("Branch.Main.Remote", "branch.Main.remote"));
        assert!(!same_key("branch.Main.remote", "branch.main.remote"));
    }
}
