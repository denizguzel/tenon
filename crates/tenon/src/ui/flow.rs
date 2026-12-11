//! git-flow: set it up, start a feature, release or hotfix, and
//! finish the branch that is checked out.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::{
    WindowExt as _,
    checkbox::Checkbox,
    form::{Field, Form},
    input::{Input, InputState},
    menu::{PopupMenu, PopupMenuItem},
};
use gpui_kit::{
    App, AppContext as _, Axis, Entity, Focusable as _, ParentElement as _, Styled as _, Task,
    Window, div, prelude::FluentBuilder as _,
};
use tenon_model::{FlowConfig, FlowKind, Operation};

use super::icons::Ph;
use super::repo::RepoHandle;
use crate::i18n::fl;

/// Reads the repository's git-flow settings; `None` when not set up or unreadable.
pub(super) fn load(repo: &RepoHandle, cx: &App) -> Task<Option<FlowConfig>> {
    let keys: Vec<String> = FlowConfig::KEYS.iter().map(|k| (*k).to_owned()).collect();
    let task = repo.call(cx, move |backend, id| backend.config(id, keys));
    cx.background_executor().spawn(async move {
        match task.await {
            Ok(values) => FlowConfig::from_values(&values),
            Err(error) => {
                tracing::warn!("reading the git-flow settings failed: {error}");
                None
            }
        }
    })
}

/// What the menu and its dialogs need to know about the repository.
#[derive(Clone)]
pub(super) struct FlowContext {
    pub repo: RepoHandle,
    pub config: Option<FlowConfig>,
    /// The checked-out branch, if any.
    pub head: Option<String>,
    /// The branch to suggest as main when setting git-flow up.
    pub default_main: String,
    /// Called after an operation that changed the settings succeeded.
    pub on_changed: Rc<dyn Fn(&mut App)>,
}

/// The items of the Git Flow toolbar menu.
pub(super) fn menu(menu: PopupMenu, flow: &FlowContext) -> PopupMenu {
    let Some(config) = flow.config.clone() else {
        let flow = flow.clone();
        return menu.item(
            PopupMenuItem::new(fl!("flow-init")).on_click(move |_, window, cx| {
                open_init(flow.clone(), window, cx);
            }),
        );
    };
    let mut menu = FlowKind::ALL.into_iter().fold(menu, |menu, kind| {
        let (repo, config) = (flow.repo.clone(), config.clone());
        menu.item(
            PopupMenuItem::new(start_label(kind)).on_click(move |_, window, cx| {
                open_start(repo.clone(), config.clone(), kind, window, cx);
            }),
        )
    });
    if let Some((kind, name)) = flow.head.as_deref().and_then(|b| config.classify(b)) {
        let (repo, config, name) = (flow.repo.clone(), config.clone(), name.to_owned());
        let branch = config.branch(kind, &name);
        menu = menu.separator().item(
            PopupMenuItem::new(fl!("flow-finish", branch = branch.as_str())).on_click(
                move |_, window, cx| {
                    open_finish(repo.clone(), config.clone(), kind, name.clone(), window, cx);
                },
            ),
        );
    }
    let flow = flow.clone();
    menu.separator()
        .item(
            PopupMenuItem::new(fl!("flow-settings")).on_click(move |_, window, cx| {
                open_init(flow.clone(), window, cx);
            }),
        )
}

/// What the menu bar's Git Flow submenu asks for.
#[derive(Clone, Copy)]
pub(super) enum Request {
    Setup,
    Start(FlowKind),
    Finish,
}

/// Opens the dialog the menu bar asked for. Starting before git-flow is set up opens the
/// setup first; finishing says so when the checked-out branch is not a git-flow branch.
pub(super) fn request(flow: FlowContext, request: Request, window: &mut Window, cx: &mut App) {
    let Some(config) = flow.config.clone() else {
        open_init(flow, window, cx);
        return;
    };
    match request {
        Request::Setup => open_init(flow, window, cx),
        Request::Start(kind) => open_start(flow.repo.clone(), config, kind, window, cx),
        Request::Finish => match flow.head.as_deref().and_then(|b| config.classify(b)) {
            Some((kind, name)) => {
                let name = name.to_owned();
                open_finish(flow.repo.clone(), config, kind, name, window, cx);
            }
            None => window.push_notification(super::toast::warning(fl!("flow-finish-none")), cx),
        },
    }
}

fn start_label(kind: FlowKind) -> String {
    match kind {
        FlowKind::Feature => fl!("flow-start-feature"),
        FlowKind::Release => fl!("flow-start-release"),
        FlowKind::Hotfix => fl!("flow-start-hotfix"),
    }
}

/// Sets git-flow up, or changes its settings.
fn open_init(flow: FlowContext, window: &mut Window, cx: &mut App) {
    let config = flow
        .config
        .clone()
        .unwrap_or_else(|| FlowConfig::defaults(&flow.default_main));
    let labels = [
        fl!("flow-main-branch"),
        fl!("flow-develop-branch"),
        fl!("flow-feature-prefix"),
        fl!("flow-release-prefix"),
        fl!("flow-hotfix-prefix"),
        fl!("flow-tag-prefix"),
    ];
    let inputs: Vec<Entity<InputState>> = config
        .values()
        .into_iter()
        .map(|value| cx.new(|cx| InputState::new(window, cx).default_value(value.to_owned())))
        .collect();
    let initial_focus = Cell::new(true);
    let title = if flow.config.is_some() {
        fl!("flow-settings-title")
    } else {
        fl!("flow-init-title")
    };
    window.open_dialog(cx, move |dialog, window, cx| {
        if initial_focus.replace(false) {
            inputs[0].focus_handle(cx).focus(window, cx);
        }
        let submit = inputs.clone();
        let flow = flow.clone();
        dialog
            .title(super::dialogs::heading_with(
                Ph::GitMerge,
                title.clone(),
                None,
                cx,
            ))
            .w(super::dialogs::width(cx))
            .child(Form::new().label_layout(Axis::Vertical).children(
                labels.iter().zip(&inputs).map(|(label, input)| {
                    super::dialogs::labeled(label.clone()).child(Input::new(input))
                }),
            ))
            .footer(super::dialogs::footer(fl!("flow-init-ok"), true, false))
            .on_ok(move |_, window, cx| {
                let values: Vec<String> = submit
                    .iter()
                    .map(|input| input.read(cx).value().trim().to_owned())
                    .collect();
                // Branch names are required; prefixes may be empty (the tag prefix usually is).
                if values[..2].iter().any(String::is_empty)
                    || values
                        .iter()
                        .any(|v| v.starts_with('-') || v.contains(char::is_whitespace))
                {
                    return false;
                }
                let config = FlowConfig {
                    main: values[0].clone(),
                    develop: values[1].clone(),
                    feature_prefix: values[2].clone(),
                    release_prefix: values[3].clone(),
                    hotfix_prefix: values[4].clone(),
                    tag_prefix: values[5].clone(),
                };
                let done = flow.repo.run(Operation::FlowInit { config }, window, cx);
                let on_changed = Rc::clone(&flow.on_changed);
                window
                    .spawn(cx, async move |cx| {
                        if done.await {
                            let _ = cx.update(|_, cx| on_changed(cx));
                        }
                    })
                    .detach();
                true
            })
    });
}

fn open_start(
    repo: RepoHandle,
    config: FlowConfig,
    kind: FlowKind,
    window: &mut Window,
    cx: &mut App,
) {
    let input = cx.new(|cx| InputState::new(window, cx));
    super::dialogs::follow_input(&input, window, cx);
    let initial_focus = Cell::new(true);
    let (title, label) = match kind {
        FlowKind::Feature => (fl!("flow-start-feature-title"), fl!("flow-feature-name")),
        FlowKind::Release => (fl!("flow-start-release-title"), fl!("flow-version")),
        FlowKind::Hotfix => (fl!("flow-start-hotfix-title"), fl!("flow-version")),
    };
    window.open_dialog(cx, move |dialog, window, cx| {
        if initial_focus.replace(false) {
            input.focus_handle(cx).focus(window, cx);
        }
        let name = input
            .read(cx)
            .value()
            .trim()
            .replace(char::is_whitespace, "-");
        let valid =
            !name.is_empty() && crate::ref_tree::valid_ref_name(&config.branch(kind, &name));
        let branch = config.branch(kind, if name.is_empty() { "…" } else { &name });
        let description = fl!(
            "flow-start-description",
            branch = branch.as_str(),
            base = config.base(kind)
        );
        let submit = input.clone();
        let repo = repo.clone();
        dialog
            .title(super::dialogs::heading_with(
                Ph::GitMerge,
                title.clone(),
                None,
                cx,
            ))
            .w(super::dialogs::width(cx))
            .child(
                Form::new().label_layout(Axis::Vertical).child(
                    super::dialogs::labeled(label.clone())
                        .description(description)
                        .child(Input::new(&input)),
                ),
            )
            .footer(super::dialogs::footer(fl!("flow-start-ok"), valid, false))
            .on_ok(move |_, window, cx| {
                let name = submit
                    .read(cx)
                    .value()
                    .trim()
                    .replace(char::is_whitespace, "-");
                if name.is_empty() || name.starts_with('-') {
                    return false;
                }
                repo.run(Operation::FlowStart { kind, name }, window, cx)
                    .detach();
                true
            })
    });
}

fn open_finish(
    repo: RepoHandle,
    config: FlowConfig,
    kind: FlowKind,
    name: String,
    window: &mut Window,
    cx: &mut App,
) {
    let branch = config.branch(kind, &name);
    let tag = format!("{}{name}", config.tag_prefix);
    let message = cx.new(|cx| InputState::new(window, cx).default_value(name.clone()));
    let keep = Rc::new(Cell::new(false));
    let description = if kind.is_tagged() {
        fl!(
            "flow-finish-tagged-description",
            branch = branch.as_str(),
            main = config.main.as_str(),
            develop = config.develop.as_str(),
            tag = tag.as_str()
        )
    } else {
        fl!(
            "flow-finish-description",
            branch = branch.as_str(),
            develop = config.develop.as_str()
        )
    };
    window.open_dialog(cx, move |dialog, _, cx| {
        let toggle = Rc::clone(&keep);
        let ok = (
            message.clone(),
            Rc::clone(&keep),
            repo.clone(),
            name.clone(),
        );
        dialog
            .title(super::dialogs::heading_with(
                Ph::GitMerge,
                fl!("flow-finish-title", branch = branch.as_str()),
                None,
                cx,
            ))
            .w(super::dialogs::width(cx))
            .child(
                Form::new()
                    .label_layout(Axis::Vertical)
                    .child(Field::new().child(div().text_sm().child(description.clone())))
                    .when(kind.is_tagged(), |form| {
                        form.child(
                            super::dialogs::labeled(fl!("flow-tag-message"))
                                .child(Input::new(&message)),
                        )
                    })
                    .child(
                        Field::new().child(
                            Checkbox::new("flow-keep")
                                .label(fl!("flow-keep-branch"))
                                .checked(toggle.get())
                                .on_click(move |checked, window, _| {
                                    toggle.set(*checked);
                                    window.refresh();
                                }),
                        ),
                    ),
            )
            .footer(super::dialogs::footer(fl!("flow-finish-ok"), true, false))
            .on_ok(move |_, window, cx| {
                let (message, keep, repo, name) = &ok;
                let message = message.read(cx).value().trim().to_owned();
                let operation = Operation::FlowFinish {
                    kind,
                    name: name.clone(),
                    tag_message: (kind.is_tagged() && !message.is_empty()).then_some(message),
                    keep_branch: keep.get(),
                };
                repo.run(operation, window, cx).detach();
                true
            })
    });
}
