//! Tenon, the desktop git client.
//!
//! The GPUI window does not exist yet. Until it does, this binary shows the localized status
//! of one repository in the terminal and keeps it up to date, exercising the same backend
//! and text layers the window will use.

mod i18n;
mod text;

use std::process::ExitCode;

use tenon_backend::{AgentCommand, Backend, LocalBackend, RemoteBackend};
use tenon_model::{RepoEvent, RepoStatus};
use tenon_watch::WatchConfig;

use crate::i18n::fl;

fn main() -> ExitCode {
    i18n::init();

    let args: Vec<String> = std::env::args().skip(1).collect();
    let (backend, repo_path): (Box<dyn Backend>, &str) = match args.as_slice() {
        [path] => (Box::new(LocalBackend::new(WatchConfig::default())), path),
        [flag, distro, agent_flag, agent, path] if flag == "--wsl" && agent_flag == "--agent" => {
            match RemoteBackend::spawn(&AgentCommand::wsl(distro, agent)) {
                Ok(remote) => (Box::new(remote), path),
                Err(err) => return fail(&err),
            }
        }
        _ => {
            eprintln!("{}", fl!("console-usage"));
            return ExitCode::from(2);
        }
    };

    let events = backend.events();
    let info = match backend.open_repo(repo_path) {
        Ok(info) => info,
        Err(err) => return fail(&err),
    };
    match backend.status(info.id) {
        Ok(status) => print_status(&status),
        Err(err) => return fail(&err),
    }
    println!(
        "\n{}",
        fl!("console-watching", path = info.workdir.as_str())
    );

    for event in events.iter() {
        match event {
            RepoEvent::StatusChanged { status, .. } => {
                println!("\n----------------------------------------");
                print_status(&status);
            }
            RepoEvent::Problem { error, .. } => {
                eprintln!("{}\n{}", text::error(&error), text::error_details(&error));
            }
        }
    }
    // The event stream only ends when the agent goes away.
    fail(&tenon_model::Error::new(
        tenon_model::ErrorKind::AgentDisconnected,
        "event stream ended",
    ))
}

fn print_status(status: &RepoStatus) {
    println!("{}", text::head(&status.head));
    println!("{}", text::status_summary(status.entries.len()));
    let sections = [
        (
            fl!("status-staged"),
            status
                .entries
                .iter()
                .filter_map(|e| Some((e, e.staged.as_ref()?)))
                .collect::<Vec<_>>(),
        ),
        (
            fl!("status-unstaged"),
            status
                .entries
                .iter()
                .filter_map(|e| Some((e, e.unstaged.as_ref()?)))
                .collect(),
        ),
    ];
    for (title, lines) in sections {
        if lines.is_empty() {
            continue;
        }
        println!("\n{title}");
        for (entry, change) in lines {
            let change = text::change(change);
            println!(
                "  {}",
                fl!("status-line", change = change, path = entry.path.as_str())
            );
        }
    }
}

fn fail(err: &tenon_model::Error) -> ExitCode {
    eprintln!("{}\n{}", text::error(err), text::error_details(err));
    ExitCode::FAILURE
}
