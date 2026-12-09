//! The console view: prints the localized status of one repository and keeps it up to date.
//! Used where the window is not available yet, and with `--console`.

use std::process::ExitCode;

use tenon_backend::Router;
use tenon_model::{RepoEvent, RepoStatus};

use crate::changes::{self, Row};
use crate::i18n::fl;
use crate::text;

pub(crate) fn run(router: &Router, args: &[String]) -> ExitCode {
    let [repo_path] = args else {
        eprintln!("{}", fl!("console-usage"));
        return ExitCode::from(2);
    };

    let resolved = match router.resolve(repo_path) {
        Ok(resolved) => resolved,
        Err(err) => return fail(&err),
    };
    let backend = resolved.backend;
    let events = backend.subscribe();
    let info = match backend.open_repo(&resolved.path) {
        Ok(info) => info,
        Err(err) => return fail(&err),
    };
    match backend.status(info.id) {
        Ok(status) => print_status(&status),
        Err(err) => return fail(&err),
    }
    if let Some(err) = &info.watch_error {
        eprintln!("\n{}\n{}", text::error(err), text::error_details(err));
    } else {
        println!("\n{}", fl!("console-watching", path = repo_path.as_str()));
    }

    for event in events.iter() {
        match event {
            RepoEvent::StatusChanged { repo, status, .. } if repo == info.id => {
                println!("\n----------------------------------------");
                print_status(&status);
            }
            RepoEvent::Problem { repo, error } if repo == info.id => {
                eprintln!("{}\n{}", text::error(&error), text::error_details(&error));
            }
            _ => {}
        }
    }
    // The event stream only ends when the agent goes away.
    let err = tenon_model::Error::new(
        tenon_model::ErrorKind::AgentDisconnected,
        "event stream ended",
    );
    fail(&err)
}

fn print_status(status: &RepoStatus) {
    println!("{}", text::head(&status.head));
    println!("{}", text::status_summary(status.entries.len()));
    for row in changes::rows(status) {
        match row {
            Row::Header { title, .. } => println!("\n{title}"),
            Row::Change(change) => {
                let line = fl!("status-line", change = change.label, path = change.path);
                println!("  {} {line}", change.code);
            }
        }
    }
}

fn fail(err: &tenon_model::Error) -> ExitCode {
    eprintln!("{}\n{}", text::error(err), text::error_details(err));
    ExitCode::FAILURE
}
