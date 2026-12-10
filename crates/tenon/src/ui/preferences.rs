//! The preferences dialog: theme, language, source folders, automatic fetch and custom
//! commands.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::{
    Sizable as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    dialog::{DialogAction, DialogClose, DialogFooter},
    form::{Field, Form},
    h_flex,
    input::{Input, InputState, Textarea, TextareaState},
    radio::RadioGroup,
};
use gpui_kit::{
    App, AppContext as _, Axis, Entity, ParentElement as _, Styled as _, WeakEntity, Window,
};

use super::workspace::Workspace;
use crate::i18n::{self, fl};
use crate::settings::{Settings, ThemePreference};
use crate::ui::icons::Ph;

const THEMES: [ThemePreference; 3] = [
    ThemePreference::System,
    ThemePreference::Light,
    ThemePreference::Dark,
];
const FETCH_MINUTES: [u32; 4] = [0, 5, 10, 30];
const CODE_FONT_SIZES: [u32; 5] = [11, 12, 13, 14, 16];

/// The choices being edited; applied when the dialog is confirmed (the theme applies at
/// once so it can be previewed).
struct Draft {
    theme: usize,
    language: usize,
    fetch: usize,
    syntax_highlight: bool,
    topological: bool,
    font_size: usize,
    languages: Vec<Option<String>>,
}

pub(super) fn open(
    workspace: WeakEntity<Workspace>,
    settings: &Settings,
    window: &mut Window,
    cx: &mut App,
) {
    let mut languages: Vec<Option<String>> = vec![None];
    languages.extend(i18n::available().into_iter().map(Some));
    let draft = cx.new(|_| Draft {
        theme: THEMES
            .iter()
            .position(|t| *t == settings.theme)
            .unwrap_or(0),
        language: languages
            .iter()
            .position(|l| *l == settings.language)
            .unwrap_or(0),
        fetch: FETCH_MINUTES
            .iter()
            .position(|m| *m == settings.auto_fetch_minutes)
            .unwrap_or(2),
        syntax_highlight: settings.diff.syntax_highlight,
        topological: settings.diff.topological,
        font_size: CODE_FONT_SIZES
            .iter()
            .position(|s| *s == settings.diff.code_font_size)
            .unwrap_or(2),
        languages,
    });
    let folders = cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(fl!("preferences-folders-placeholder"))
            .default_value(settings.source_folders.join("; "))
    });
    let commands = cx.new(|cx| {
        TextareaState::new(window, cx)
            .auto_grow(3, 8)
            .placeholder(fl!("preferences-commands-placeholder"))
            .default_value(crate::custom::to_lines(&settings.custom_commands))
    });
    let original_theme = settings.theme;
    let confirmed = Rc::new(Cell::new(false));
    window.open_dialog(cx, move |dialog, _, cx| {
        let draft_view = draft.read(cx);
        let theme_ix = draft_view.theme;
        let language_ix = draft_view.language;
        let fetch_ix = draft_view.fetch;
        let syntax_highlight = draft_view.syntax_highlight;
        let topological = draft_view.topological;
        let font_size_ix = draft_view.font_size;
        let on_font_size = {
            let draft = draft.clone();
            move |ix: &usize, _: &mut Window, cx: &mut App| {
                draft.update(cx, |draft, cx| {
                    draft.font_size = *ix;
                    cx.notify();
                });
            }
        };
        let language_labels: Vec<String> = draft_view
            .languages
            .iter()
            .map(|language| match language.as_deref() {
                None => fl!("preferences-language-system"),
                Some(locale) => language_name(locale),
            })
            .collect();

        let on_theme = {
            let draft = draft.clone();
            move |ix: &usize, window: &mut Window, cx: &mut App| {
                draft.update(cx, |draft, cx| {
                    draft.theme = *ix;
                    cx.notify();
                });
                super::theme::set_preference(THEMES[*ix], Some(window), cx);
            }
        };
        let on_language = {
            let draft = draft.clone();
            move |ix: &usize, _: &mut Window, cx: &mut App| {
                draft.update(cx, |draft, cx| {
                    draft.language = *ix;
                    cx.notify();
                });
            }
        };
        let on_fetch = {
            let draft = draft.clone();
            move |ix: &usize, _: &mut Window, cx: &mut App| {
                draft.update(cx, |draft, cx| {
                    draft.fetch = *ix;
                    cx.notify();
                });
            }
        };
        let fetch_labels: Vec<String> = FETCH_MINUTES
            .iter()
            .map(|minutes| match minutes {
                0 => fl!("preferences-fetch-off"),
                &minutes => fl!("preferences-fetch-minutes", minutes = u64::from(minutes)),
            })
            .collect();

        let ok_draft = draft.clone();
        let ok_folders = folders.clone();
        let ok_commands = commands.clone();
        let ok_workspace = workspace.clone();
        let ok_confirmed = Rc::clone(&confirmed);
        let cancel_workspace = workspace.clone();
        let cancel_confirmed = Rc::clone(&confirmed);
        dialog
            .title(fl!("preferences-title"))
            .w_128()
            .child(
                Form::new()
                    .label_layout(Axis::Horizontal)
                    .child(
                        Field::new().label(fl!("preferences-theme")).child(
                            RadioGroup::horizontal("pref-theme")
                                .children([
                                    fl!("theme-system"),
                                    fl!("theme-light"),
                                    fl!("theme-dark"),
                                ])
                                .selected_index(Some(theme_ix))
                                .on_change(on_theme),
                        ),
                    )
                    .child(
                        Field::new()
                            .label(fl!("preferences-language"))
                            .child(
                                RadioGroup::horizontal("pref-language")
                                    .children(language_labels)
                                    .selected_index(Some(language_ix))
                                    .on_change(on_language),
                            )
                            .description(fl!("preferences-language-restart")),
                    )
                    .child(
                        Field::new()
                            .label(fl!("preferences-folders"))
                            .child(
                                h_flex().gap_2().child(Input::new(&folders).flex_1()).child(
                                    Button::new("pref-folders-add")
                                        .icon(Ph::FolderOpen)
                                        .outline()
                                        .tooltip(fl!("preferences-folders-add"))
                                        .on_click({
                                            let folders = folders.clone();
                                            move |_, window, cx| add_folder(&folders, window, cx)
                                        }),
                                ),
                            )
                            .description(fl!("preferences-folders-description")),
                    )
                    .child(
                        Field::new().label(fl!("preferences-fetch")).child(
                            RadioGroup::horizontal("pref-fetch")
                                .children(fetch_labels)
                                .selected_index(Some(fetch_ix))
                                .on_change(on_fetch),
                        ),
                    )
                    .child(Field::new().label(fl!("preferences-diff")).child({
                        let draft = draft.clone();
                        Checkbox::new("pref-syntax")
                            .label(fl!("preferences-syntax-highlight"))
                            .checked(syntax_highlight)
                            .on_click(move |checked, _, cx| {
                                draft.update(cx, |draft, cx| {
                                    draft.syntax_highlight = *checked;
                                    cx.notify();
                                });
                            })
                    }))
                    .child(
                        Field::new().label(fl!("preferences-code-font-size")).child(
                            RadioGroup::horizontal("pref-font-size")
                                .children(CODE_FONT_SIZES.map(|size| size.to_string()))
                                .selected_index(Some(font_size_ix))
                                .on_change(on_font_size),
                        ),
                    )
                    .child(Field::new().label(fl!("preferences-history")).child({
                        let draft = draft.clone();
                        Checkbox::new("pref-topological")
                            .label(fl!("preferences-topological"))
                            .checked(topological)
                            .on_click(move |checked, _, cx| {
                                draft.update(cx, |draft, cx| {
                                    draft.topological = *checked;
                                    cx.notify();
                                });
                            })
                    }))
                    .child(
                        Field::new()
                            .label(fl!("preferences-commands"))
                            .child(Textarea::new(&commands).small())
                            .description(fl!("preferences-commands-description")),
                    ),
            )
            .footer(
                DialogFooter::new()
                    .child(super::dialogs::slot(DialogClose::new().child(
                        Button::new("cancel").label(fl!("dialog-cancel")).outline(),
                    )))
                    .child(super::dialogs::slot(DialogAction::new().child(
                        Button::new("ok").label(fl!("preferences-save")).primary(),
                    ))),
            )
            .on_ok(move |_, _, cx| {
                ok_confirmed.set(true);
                let draft = ok_draft.read(cx);
                let theme = THEMES[draft.theme];
                let language = draft.languages[draft.language].clone();
                let fetch = FETCH_MINUTES[draft.fetch];
                let syntax_highlight = draft.syntax_highlight;
                let topological = draft.topological;
                let code_font_size = CODE_FONT_SIZES[draft.font_size];
                let folders: Vec<String> = ok_folders
                    .read(cx)
                    .value()
                    .split(';')
                    .map(str::trim)
                    .filter(|folder| !folder.is_empty())
                    .map(str::to_owned)
                    .collect();
                let commands = crate::custom::parse_lines(&ok_commands.read(cx).value());
                super::diff_settings::update(cx, |p| {
                    p.syntax_highlight = syntax_highlight;
                    p.topological = topological;
                    p.code_font_size = code_font_size;
                });
                let _ = ok_workspace.update(cx, |workspace, cx| {
                    workspace.apply_preferences(theme, language, folders, fetch, commands, cx);
                });
                true
            })
            .on_close(move |_, window, cx| {
                // Cancelling restores the theme that was previewed.
                if !cancel_confirmed.get() {
                    super::theme::set_preference(original_theme, Some(window), cx);
                    let _ = cancel_workspace.update(cx, |_, cx| cx.notify());
                }
            })
    });
}

/// A language's own name, so users can find theirs whatever the current language.
fn language_name(locale: &str) -> String {
    match locale {
        "en-US" => "English".into(),
        "tr-TR" => "Türkçe".into(),
        other => other.into(),
    }
}

/// Picks a folder with the system's dialog and adds it to the source folders field.
fn add_folder(folders: &Entity<InputState>, window: &mut Window, cx: &mut App) {
    let folders = folders.clone();
    super::dialogs::pick_folder(
        fl!("preferences-folders-add"),
        window,
        cx,
        move |path, window, cx| {
            folders.update(cx, |input, cx| {
                let current = input.value().trim().trim_end_matches(';').trim().to_owned();
                let value = if current.is_empty() {
                    path
                } else {
                    format!("{current}; {path}")
                };
                input.set_value(value, window, cx);
            });
        },
    );
}
