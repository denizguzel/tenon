//! `tenon-kit-gallery`: every component of `tenon-kit` in its states, in a window of its
//! own ("Tenon Kit"). A dev tool, so its text is English and not localized.
//!
//! ```text
//! tenon-kit-gallery [--list] [--story ID] [--theme light|dark] [--size WxH]
//! ```
//!
//! Like every window in development it runs on Windows (`scripts/dev/run-kit.sh`, or the
//! Windows toolchain through `scripts/dev/wincargo.sh`); only `--list`, which opens no
//! window, is run in WSL. `--list` prints `id<TAB>section<TAB>title` per story and exits; `--story ID` opens on
//! that story; `--theme` picks Light or Dark instead of following the system; `--size` is the
//! window's size in logical pixels (default 1280x820). With the
//! `driver` feature (and debug assertions) gpui-kit's driver can drive the window, as it
//! drives Tenon's.

mod app;
mod stories;

use std::process::ExitCode;

use gpui_kit::{
    AppContext as _, Bounds, TaskExt as _, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};
use tenon_kit::theme::{self, ThemePreference};

const USAGE: &str =
    "usage: tenon-kit-gallery [--list] [--story ID] [--theme light|dark] [--size WxH]";

/// What the command line asked for.
#[derive(Debug)]
struct Args {
    list: bool,
    story: Option<String>,
    theme: ThemePreference,
    /// The window's size in logical pixels.
    size: (f32, f32),
}

impl Default for Args {
    fn default() -> Self {
        Self {
            list: false,
            story: None,
            theme: ThemePreference::default(),
            size: (1280., 820.),
        }
    }
}

/// `1280x820`.
fn parse_size(text: &str) -> Option<(f32, f32)> {
    let (width, height) = text.split_once(['x', 'X'])?;
    let (width, height) = (width.parse::<f32>().ok()?, height.parse::<f32>().ok()?);
    (width >= 200. && height >= 120.).then_some((width, height))
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args::default();
    let mut iter = std::env::args().skip(1);
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--list" => args.list = true,
            "--story" => {
                args.story = Some(iter.next().ok_or("--story needs a story id")?);
            }
            "--theme" => {
                args.theme = match iter.next().as_deref() {
                    Some("light") => ThemePreference::Light,
                    Some("dark") => ThemePreference::Dark,
                    Some("system") => ThemePreference::System,
                    _ => return Err("--theme takes light, dark or system".into()),
                };
            }
            "--size" => {
                args.size = iter
                    .next()
                    .as_deref()
                    .and_then(parse_size)
                    .ok_or("--size takes WIDTHxHEIGHT in logical pixels, e.g. 1280x820")?;
            }
            "-h" | "--help" => return Err(String::new()),
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(args)
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(args) => args,
        Err(message) => {
            if !message.is_empty() {
                eprintln!("{message}");
            }
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let stories = stories::all();
    if args.list {
        for story in &stories {
            println!("{}\t{}\t{}", story.id, story.section, story.title);
        }
        return ExitCode::SUCCESS;
    }
    let selected = match &args.story {
        Some(id) => match stories.iter().position(|story| story.id == id) {
            Some(index) => index,
            None => {
                eprintln!("no story with the id {id}; see --list");
                return ExitCode::from(2);
            }
        },
        None => 0,
    };

    let preference = args.theme;
    let (width, height) = args.size;
    gpui_kit::application()
        .with_assets(tenon_kit::icons::TenonAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            theme::init(preference, cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(width), px(height)),
                    cx,
                ))),
                window_min_size: Some(size(px(320.), px(120.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Tenon Kit".into()),
                    ..Default::default()
                }),
                app_id: Some("tenon-kit-gallery".into()),
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| app::Gallery::new(stories, selected, window, cx))
            })
            .detach_and_log_err(cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            cx.activate(true);
        });
    ExitCode::SUCCESS
}
