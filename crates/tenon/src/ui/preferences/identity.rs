//! The global git identity of Windows and of each WSL distribution: read when the dialog
//! opens, written back when it was edited.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::input::InputState;
use gpui_kit::{App, AppContext as _, Entity, Window};
use tenon_backend::Router;

use crate::i18n::fl;
use crate::ui::toast::ToastExt as _;

pub(super) const IDENTITY_KEYS: [&str; 2] = ["user.name", "user.email"];

/// A place with its own global git config: Windows, or a WSL distribution.
pub(super) struct Environment {
    pub(super) distro: Option<String>,
    pub(super) name: Entity<InputState>,
    pub(super) email: Entity<InputState>,
    /// The values read when the dialog opened; `None` until they arrive (or if reading
    /// failed), in which case nothing is written back.
    loaded: Rc<RefCell<Option<[Option<String>; 2]>>>,
}

/// Windows first, then every WSL distribution with a repository open or listed, each with
/// its global git identity being read in the background.
pub(super) fn environments(
    distros: Vec<String>,
    router: &Arc<Router>,
    window: &mut Window,
    cx: &mut App,
) -> Vec<Environment> {
    let environments: Vec<Environment> = std::iter::once(None)
        .chain(distros.into_iter().map(Some))
        .map(|distro| Environment {
            distro,
            name: cx.new(|cx| InputState::new(window, cx)),
            email: cx.new(|cx| InputState::new(window, cx)),
            loaded: Rc::new(RefCell::new(None)),
        })
        .collect();
    for environment in &environments {
        load_identity(environment, router, window, cx);
    }
    environments
}

/// Reads an environment's global identity in the background and fills its inputs.
fn load_identity(
    environment: &Environment,
    router: &Arc<Router>,
    window: &mut Window,
    cx: &mut App,
) {
    let router = Arc::clone(router);
    let distro = environment.distro.clone();
    let (name, email, loaded) = (
        environment.name.clone(),
        environment.email.clone(),
        Rc::clone(&environment.loaded),
    );
    window
        .spawn(cx, async move |cx| {
            let keys = IDENTITY_KEYS.map(str::to_owned).to_vec();
            let result = cx
                .background_spawn(async move {
                    router.environment(distro.as_deref())?.global_config(keys)
                })
                .await;
            let values = match result {
                Ok(values) => values,
                Err(error) => {
                    tracing::warn!("cannot read the global git identity: {error}");
                    return;
                }
            };
            let value = |key: &str| {
                values
                    .iter()
                    .find(|value| value.key == key)
                    .and_then(|value| value.effective.clone())
            };
            let current = [value(IDENTITY_KEYS[0]), value(IDENTITY_KEYS[1])];
            let _ = cx.update(|window, cx| {
                for (input, value) in [(&name, &current[0]), (&email, &current[1])] {
                    let value = value.clone().unwrap_or_default();
                    input.update(cx, |input, cx| input.set_value(value, window, cx));
                }
            });
            *loaded.borrow_mut() = Some(current);
        })
        .detach();
}

/// The identity keys of `environment` edited in the dialog, with their new values (`None`
/// unsets one). Empty until the current values have been read.
fn identity_changes(environment: &Environment, cx: &App) -> Vec<(String, Option<String>)> {
    let Some(original) = environment.loaded.borrow().clone() else {
        return Vec::new();
    };
    let edited = [
        environment.name.read(cx).value().trim().to_owned(),
        environment.email.read(cx).value().trim().to_owned(),
    ];
    IDENTITY_KEYS
        .iter()
        .zip(edited)
        .zip(original)
        .filter(|((_, new), old)| *new != old.clone().unwrap_or_default())
        .map(|((key, new), _)| ((*key).to_owned(), (!new.is_empty()).then_some(new)))
        .collect()
}

/// Writes the identity keys of an environment that were changed in the dialog.
pub(super) fn save_identity(
    environment: &Environment,
    router: &Arc<Router>,
    window: &mut Window,
    cx: &mut App,
) {
    let changes = identity_changes(environment, cx);
    if changes.is_empty() {
        return;
    }
    // What is written now is what a later save compares against.
    if let Some(loaded) = environment.loaded.borrow_mut().as_mut() {
        for (key, value) in &changes {
            if let Some(ix) = IDENTITY_KEYS.iter().position(|k| k == key) {
                loaded[ix] = value.clone();
            }
        }
    }
    let router = Arc::clone(router);
    let distro = environment.distro.clone();
    window
        .spawn(cx, async move |cx| {
            let result = cx
                .background_spawn(async move {
                    let backend = router.environment(distro.as_deref())?;
                    for (key, value) in changes {
                        backend.set_global_config(key, value)?;
                    }
                    Ok::<_, tenon_model::Error>(())
                })
                .await;
            if let Err(error) = result {
                let _ = cx.update(|window, cx| {
                    window.push_toast(
                        crate::ui::toast::error(crate::text::error(&error))
                            .title(fl!("preferences-identity-failed")),
                        cx,
                    );
                });
            }
        })
        .detach();
}
