//! Window tests of the tab strip: the real workspace in a headless window, clicked through
//! gpui-kit's test support.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::test::{TestAppContextExt as _, TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{
    AnyWindowHandle, AppContext as _, Bounds, Entity, Pixels, TestAppContext, WindowBounds,
    WindowOptions, point, px, size,
};
use tenon_backend::{LocalBackend, Router};
use tenon_watch::WatchConfig;

use super::{TabState, Workspace};
use crate::settings::{RepoLabel, Settings, TabGroup};

const WIDTH: f32 = 1000.;
const HEIGHT: f32 = 700.;

/// A window with the tabs `alpha-01`… and `beta-01`… in two collapsed groups and three
/// tabs in none, the last of them active. The folders do not exist, so the tabs show an
/// error; the strip is the same as with repositories, without watchers on other threads.
async fn open(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<Workspace>) {
    let folder = tempfile::tempdir().unwrap();
    let mut tabs = Vec::new();
    let mut repo_labels = BTreeMap::new();
    for (group, count) in [("alpha", 10), ("beta", 10), ("solo", 3)] {
        for ix in 1..=count {
            let path = folder.path().join(format!("{group}-{ix:02}"));
            let path = path.to_string_lossy().into_owned();
            if group != "solo" {
                let label = RepoLabel {
                    group: Some(group.to_owned()),
                    ..Default::default()
                };
                repo_labels.insert(path.clone(), label);
            }
            tabs.push(path);
        }
    }
    let collapsed = TabGroup {
        color: None,
        collapsed: true,
    };
    let settings = Settings {
        active_tab: tabs.len() - 1,
        open_tabs: tabs,
        repo_labels,
        tab_groups: ["alpha", "beta"]
            .map(|name| (name.to_owned(), collapsed.clone()))
            .into(),
        auto_fetch_minutes: 0,
        welcomed: true,
        ..Default::default()
    };
    let router = Arc::new(Router::with_boxed_launcher(
        LocalBackend::new(WatchConfig::default()),
        crate::agent::launcher(),
    ));
    let opening = cx.update(|cx| {
        crate::ui::init(&settings, cx);
        let bounds = Bounds::new(point(px(0.), px(0.)), size(px(WIDTH), px(HEIGHT)));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            ..Default::default()
        };
        gpui_kit::open_window(options, cx, move |window, cx| {
            cx.new(|cx| Workspace::new(router, settings, None, window, cx))
        })
    });
    let (window, workspace) = opening.await.unwrap();
    // Until no tab is opening anymore: what a tab shows changes its width.
    let settled = workspace.clone();
    cx.wait_for(window, Duration::from_secs(10), move |_, cx| {
        let tabs = &settled.read(cx).tabs;
        tabs.iter()
            .all(|tab| matches!(tab.state, TabState::Failed(_)))
    })
    .await;
    (window, workspace)
}

/// Draws until the strip has settled: it scrolls in the frame after the one that found out
/// that the tabs changed width.
fn draw(window: AnyWindowHandle, cx: &mut TestAppContext) {
    for _ in 0..4 {
        cx.run_until_parked();
        cx.update_window(window, |_, window, cx| window.render_frame(cx))
            .unwrap();
    }
}

fn click_group(name: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    let id = gpui_kit::SharedString::from(format!("tab-group-{name}"));
    cx.update_window(window, |_, window, cx| window.click(id, cx))
        .unwrap();
    draw(window, cx);
}

/// Where the tab or group chip `label` is drawn, `None` if it is not in the strip.
fn bounds(label: &str, window: AnyWindowHandle, cx: &mut TestAppContext) -> Option<Bounds<Pixels>> {
    cx.update_window(window, |_, window, _| {
        window.try_find_by_label(label).map(|found| found.bounds())
    })
    .unwrap()
}

/// Whether the whole tab `label` is inside a window `width` wide.
fn in_view(label: &str, width: f32, window: AnyWindowHandle, cx: &mut TestAppContext) -> bool {
    bounds(label, window, cx).is_some_and(|tab| tab.left() >= px(0.) && tab.right() <= px(width))
}

#[gpui_kit::test]
async fn expanding_a_group_leaves_the_strip_where_it_is(cx: &mut TestAppContext) {
    let (window, workspace) = open(cx).await;
    draw(window, cx);
    let chip = bounds("alpha", window, cx).unwrap();
    assert!(bounds("alpha-01", window, cx).is_none());
    assert!(in_view("solo-03", WIDTH, window, cx));

    click_group("alpha", window, cx);
    // The active tab is now past the right edge, and the strip did not go after it.
    assert!(!in_view("solo-03", WIDTH, window, cx));
    assert_eq!(bounds("alpha", window, cx).unwrap().left(), chip.left());
    assert!(in_view("alpha-01", WIDTH, window, cx));

    // Later changes of the tabs' widths do not bring it back either.
    workspace.update(cx, |workspace, cx| {
        workspace.tabs[0].title = "a longer title than before".into();
        cx.notify();
    });
    draw(window, cx);
    assert_eq!(bounds("alpha", window, cx).unwrap().left(), chip.left());

    click_group("alpha", window, cx);
    assert_eq!(bounds("alpha", window, cx).unwrap().left(), chip.left());
    assert!(bounds("alpha-02", window, cx).is_none());
    assert!(in_view("solo-03", WIDTH, window, cx));
}

#[gpui_kit::test]
async fn toggling_a_group_keeps_a_scrolled_strip_in_place(cx: &mut TestAppContext) {
    let (window, workspace) = open(cx).await;
    click_group("alpha", window, cx);
    // Scrolled by hand until the second group's chip is in view.
    let scroll = workspace.read_with(cx, |workspace, _| workspace.tab_scroll.clone());
    let chip = bounds("beta", window, cx).unwrap();
    let offset = scroll.offset();
    scroll.set_offset(point(offset.x - (chip.left() - px(300.)), offset.y));
    draw(window, cx);
    let chip = bounds("beta", window, cx).unwrap();
    assert!(in_view("beta", WIDTH, window, cx));

    click_group("beta", window, cx);
    assert_eq!(bounds("beta", window, cx).unwrap().left(), chip.left());
    assert!(in_view("beta-01", WIDTH, window, cx));
}

#[gpui_kit::test]
async fn a_newly_active_tab_is_kept_in_view_again(cx: &mut TestAppContext) {
    let (window, workspace) = open(cx).await;
    click_group("alpha", window, cx);
    assert!(!in_view("solo-02", WIDTH, window, cx));

    workspace.update(cx, |workspace, cx| {
        let ix = workspace.tabs.len() - 2;
        workspace.activate(ix, cx);
    });
    draw(window, cx);
    assert!(in_view("solo-02", WIDTH, window, cx));

    // Less room for the tabs: the active one is still followed.
    let narrow = 700.;
    cx.simulate_window_resize(window, size(px(narrow), px(HEIGHT)));
    draw(window, cx);
    assert!(in_view("solo-02", narrow, window, cx));
}
