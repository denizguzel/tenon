//! Window tests of the diff pane: a real repository behind the real view, in a headless
//! window.

use std::sync::Arc;

use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext, WindowOptions};
use tenon_backend::{Backend as _, LocalBackend};
use tenon_test_support::{commit_all, init, write};
use tenon_watch::WatchConfig;

use super::{DiffPane, LocalChangesView};
use crate::changes::Section;
use crate::settings::Settings;
use crate::ui::repo::RepoHandle;

/// The view of a repository with changes in `a.rs` and `b.rs`; `a.rs` is selected and its
/// diff is being read.
async fn open(
    cx: &mut TestAppContext,
) -> (tempfile::TempDir, AnyWindowHandle, Entity<LocalChangesView>) {
    let repo = init();
    for name in ["a.rs", "b.rs"] {
        write(repo.path(), name, "fn old() {}\n");
    }
    commit_all(repo.path(), "one");
    for name in ["a.rs", "b.rs"] {
        write(repo.path(), name, "fn new() {}\n");
    }
    let backend = Arc::new(LocalBackend::new(WatchConfig::default()));
    let path = repo.path().to_string_lossy().into_owned();
    let info = backend.open_repo(&path).unwrap();
    let status = backend.status(info.id).unwrap();
    let handle = RepoHandle {
        backend,
        id: info.id,
        path: path.into(),
        distro: None,
    };
    let opening = cx.update(|cx| {
        crate::ui::init(&Settings::default(), cx);
        gpui_kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            cx.new(|cx| LocalChangesView::new(handle, window, cx))
        })
    });
    let (window, view) = opening.await.unwrap();
    view.update(cx, |view, cx| view.set_status(&status, cx));
    (repo, window, view)
}

fn shown(view: &Entity<LocalChangesView>, cx: &TestAppContext) -> Option<(String, String)> {
    view.read_with(cx, |view, _| match &view.diff {
        DiffPane::Text(loaded) => Some((loaded.path.clone(), loaded.text.to_string())),
        _ => None,
    })
}

#[gpui_kit::test]
async fn a_diff_arrives_while_files_keep_changing(cx: &mut TestAppContext) {
    let (_repo, _window, view) = open(cx).await;
    // A change before every step the app makes: the diff never has a quiet moment.
    for _ in 0..200 {
        if shown(&view, cx).is_some() {
            break;
        }
        view.update(cx, |view, cx| view.files_changed(cx));
        cx.executor().tick();
    }
    assert_eq!(shown(&view, cx).expect("a diff").0, "a.rs");
}

#[gpui_kit::test]
async fn a_change_while_the_diff_is_read_shows_up(cx: &mut TestAppContext) {
    let (repo, _window, view) = open(cx).await;
    view.update(cx, |view, cx| view.files_changed(cx));
    cx.executor().tick();
    write(repo.path(), "a.rs", "fn newer() {}\n");
    view.update(cx, |view, cx| view.files_changed(cx));
    cx.run_until_parked();
    let (_, text) = shown(&view, cx).expect("a diff");
    assert!(text.contains("+fn newer()"), "{text}");
}

#[gpui_kit::test]
async fn the_file_selected_last_is_shown(cx: &mut TestAppContext) {
    let (_repo, _window, view) = open(cx).await;
    for path in ["b.rs", "a.rs", "b.rs"] {
        view.update(cx, |view, cx| {
            view.select_only(Section::Unstaged, path);
            view.load_diff(cx);
        });
    }
    cx.run_until_parked();
    assert_eq!(shown(&view, cx).expect("a diff").0, "b.rs");
}
