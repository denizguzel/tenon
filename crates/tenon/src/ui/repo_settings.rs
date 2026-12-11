//! Repository settings: the repository's own git config (`.git/config`). The commit
//! identity (user name and email) comes first, with the global identity shown where it
//! applies; every other entry follows as a list to edit, remove or add to.

use gpui_kit::component::{
    ActiveTheme as _, Sizable as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    form::Form,
    h_flex,
    input::{Input, InputEvent, InputState},
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{
    App, AppContext as _, Axis, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    div, prelude::FluentBuilder as _, rems,
};
use tenon_model::{ConfigValue, Operation};

use super::icons::Ph;
use super::repo::RepoHandle;
use crate::i18n::fl;

const IDENTITY: [&str; 2] = ["user.name", "user.email"];

/// Loads the current values, then opens the dialog.
pub(super) fn open(repo: RepoHandle, window: &mut Window, cx: &mut App) {
    let keys: Vec<String> = IDENTITY.iter().map(|key| (*key).to_owned()).collect();
    let identity = repo.call(cx, move |backend, id| backend.config(id, keys));
    let local = repo.call(cx, move |backend, id| backend.local_config(id));
    window
        .spawn(cx, async move |cx| {
            let (identity, local) = match (identity.await, local.await) {
                (Ok(identity), Ok(local)) => (identity, local),
                (Err(error), _) | (_, Err(error)) => {
                    tracing::warn!("reading the repository config failed: {error}");
                    return;
                }
            };
            let _ = cx.update(|window, cx| show(repo, identity, local, window, cx));
        })
        .detach();
}

/// One key of the repository's config.
struct Entry {
    key: String,
    /// Its values in `.git/config`: none for a key added here or an unset identity key,
    /// several for a key such as `remote.origin.fetch`.
    values: Vec<String>,
    /// The editor of its value; `None` for a key with several values, which can only be
    /// removed here.
    input: Option<Entity<InputState>>,
    removed: bool,
}

impl Entry {
    /// The change to save, if any. An emptied value removes the key.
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

/// The dialog's content.
struct ConfigEditor {
    /// The identity keys first, then the rest in file order.
    entries: Vec<Entry>,
    new_key: Entity<InputState>,
    new_value: Entity<InputState>,
    error: Option<SharedString>,
}

impl ConfigEditor {
    fn new(
        identity: Vec<ConfigValue>,
        local: Vec<(String, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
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
            if IDENTITY.contains(&key.as_str()) {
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

        let new_key = cx.new(|cx| InputState::new(window, cx).placeholder("section.key"));
        let new_value =
            cx.new(|cx| InputState::new(window, cx).placeholder(fl!("repo-config-value")));
        for input in [&new_key, &new_value] {
            cx.subscribe_in(
                input,
                window,
                |this, _, event: &InputEvent, window, cx| match event {
                    InputEvent::PressEnter { .. } => this.add(window, cx),
                    InputEvent::Change if this.error.take().is_some() => cx.notify(),
                    _ => {}
                },
            )
            .detach();
        }
        Self {
            entries,
            new_key,
            new_value,
            error: None,
        }
    }

    /// Adds the key typed in the bottom row to the list.
    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let key = self.new_key.read(cx).value().trim().to_owned();
        let value = self.new_value.read(cx).value().trim().to_owned();
        if !valid_key(&key) {
            self.error = Some(fl!("repo-config-invalid-key").into());
            cx.notify();
            return;
        }
        let listed = self
            .entries
            .iter()
            .any(|entry| !entry.removed && same_key(&entry.key, &key));
        if listed {
            self.error = Some(fl!("repo-config-duplicate-key").into());
            cx.notify();
            return;
        }
        // A key removed in this dialog and added back keeps its old values, so saving
        // knows what to replace.
        let values = match self
            .entries
            .iter()
            .position(|entry| entry.removed && same_key(&entry.key, &key))
        {
            Some(ix) => self.entries.remove(ix).values,
            None => Vec::new(),
        };
        let input = cx.new(|cx| InputState::new(window, cx).default_value(&value));
        self.entries.push(Entry {
            key,
            values,
            input: Some(input),
            removed: false,
        });
        for input in [&self.new_key, &self.new_value] {
            input.update(cx, |input, cx| input.set_value("", window, cx));
        }
        gpui_kit::Focusable::focus_handle(&self.new_key, cx).focus(window, cx);
        self.error = None;
        cx.notify();
    }

    fn remove(&mut self, ix: usize, cx: &mut Context<Self>) {
        if let Some(entry) = self.entries.get_mut(ix) {
            if entry.values.is_empty() {
                self.entries.remove(ix);
            } else {
                entry.removed = true;
            }
            cx.notify();
        }
    }

    fn changes(&self, cx: &App) -> Vec<Operation> {
        // Removals first, so a key removed and added back is written after.
        let (removed, kept): (Vec<&Entry>, Vec<&Entry>) =
            self.entries.iter().partition(|entry| entry.removed);
        removed
            .into_iter()
            .chain(kept)
            .filter_map(|entry| entry.change(cx))
            .collect()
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

impl Render for ConfigEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let mono = theme.mono_font_family.clone();
        let border = theme.border;
        let danger = theme.danger;
        let identity_input = |key: &str| {
            self.entries
                .iter()
                .find(|entry| entry.key == key)
                .and_then(|entry| entry.input.clone())
        };
        let identity = Form::new()
            .label_layout(Axis::Vertical)
            .children(identity_input(IDENTITY[0]).map(|input| {
                super::dialogs::labeled(fl!("repo-settings-name")).child(Input::new(&input))
            }))
            .children(identity_input(IDENTITY[1]).map(|input| {
                super::dialogs::labeled(fl!("repo-settings-email"))
                    .child(Input::new(&input))
                    .description(fl!("repo-settings-identity-description"))
            }));

        let rows = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| !entry.removed && !IDENTITY.contains(&entry.key.as_str()))
            .map(|(ix, entry)| {
                let value = match &entry.input {
                    Some(input) => Input::new(input).small().into_any_element(),
                    None => div()
                        .px_2()
                        .text_sm()
                        .text_color(muted)
                        .truncate()
                        .child(entry.values.join(", "))
                        .into_any_element(),
                };
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .w(rems(13.))
                            .flex_none()
                            .text_sm()
                            .font_family(mono.clone())
                            .truncate()
                            .id(("repo-config-key", ix))
                            .tooltip({
                                let key = SharedString::from(entry.key.clone());
                                move |window, cx| Tooltip::new(key.clone()).build(window, cx)
                            })
                            .child(entry.key.clone()),
                    )
                    .child(div().flex_1().min_w_0().child(value))
                    .child(
                        Button::new(("repo-config-remove", ix))
                            .icon(Ph::Trash)
                            .ghost()
                            .small()
                            .accessibility_label(fl!("repo-config-remove"))
                            .tooltip(fl!("repo-config-remove"))
                            .on_click(cx.listener(move |this, _, _, cx| this.remove(ix, cx))),
                    )
            })
            .collect::<Vec<_>>();
        let empty = rows.is_empty();

        let add = h_flex()
            .gap_2()
            .items_center()
            .child(
                div()
                    .w(rems(13.))
                    .flex_none()
                    .child(Input::new(&self.new_key).small()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Input::new(&self.new_value).small()),
            )
            .child(
                Button::new("repo-config-add")
                    .icon(Ph::Plus)
                    .ghost()
                    .small()
                    .accessibility_label(fl!("repo-config-add"))
                    .tooltip(fl!("repo-config-add"))
                    .on_click(cx.listener(|this, _, window, cx| this.add(window, cx))),
            );

        v_flex().gap_4().child(identity).child(
            v_flex()
                .gap_2()
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .text_color(muted)
                        .child(fl!("repo-config-entries")),
                )
                .child(
                    div()
                        .id("repo-config-rows")
                        .max_h(rems(18.))
                        .overflow_y_scroll()
                        .border_1()
                        .border_color(border)
                        .rounded(theme.radius)
                        .p_2()
                        .child(v_flex().gap_1().children(rows).when(empty, |this| {
                            this.child(
                                div()
                                    .text_sm()
                                    .text_color(muted)
                                    .child(fl!("repo-config-empty")),
                            )
                        })),
                )
                .child(add)
                .children(
                    self.error
                        .clone()
                        .map(|error| div().text_xs().text_color(danger).child(error)),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child(fl!("repo-config-description")),
                ),
        )
    }
}

fn show(
    repo: RepoHandle,
    identity: Vec<ConfigValue>,
    local: Vec<(String, String)>,
    window: &mut Window,
    cx: &mut App,
) {
    let editor = cx.new(|cx| ConfigEditor::new(identity, local, window, cx));
    window.open_dialog(cx, move |dialog, _, cx| {
        let save = editor.clone();
        let repo = repo.clone();
        dialog
            .title(super::dialogs::heading_with(
                Ph::SlidersHorizontal,
                fl!("repo-settings-title"),
                None,
                cx,
            ))
            .w(super::theme::zoomed(680., cx))
            .child(editor.clone())
            .footer(super::dialogs::footer(fl!("preferences-save"), true, false))
            .on_ok(move |_, window, cx| {
                let changes = save.read(cx).changes(cx);
                let repo = repo.clone();
                // One after the other: git locks the config file while it writes it.
                window
                    .spawn(cx, async move |cx| {
                        for change in changes {
                            let Ok(task) = cx.update(|window, cx| repo.run(change, window, cx))
                            else {
                                return;
                            };
                            if !task.await {
                                return;
                            }
                        }
                    })
                    .detach();
                true
            })
    });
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
