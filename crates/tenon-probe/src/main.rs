//! `tenon-probe`: starts `tenon-agent`, opens a repository and measures how long it takes
//! for a file change to come back as a status event.
//!
//! ```text
//! tenon-probe [--agent PATH] [--wsl DISTRO] [--iterations N] REPO_PATH
//! ```
//!
//! Without `--wsl` it runs the agent next to its own executable. With `--wsl` it runs the
//! agent inside that distribution, which is the real Windows-to-WSL path; `--agent` and
//! `REPO_PATH` are then Linux paths.
//!
//! Each iteration asks the agent to create or delete a probe file and waits for the matching
//! status event, so the measured time includes two pipe hops; the user-visible latency
//! (file saved in WSL, UI updated) contains only the second one.

use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use tenon_backend::{AgentCommand, Backend, RemoteBackend};
use tenon_model::{RefreshTiming, RepoEvent, RepoId};

const EVENT_TIMEOUT: Duration = Duration::from_secs(10);

struct Args {
    agent: Option<String>,
    wsl: Option<String>,
    iterations: usize,
    repo: String,
}

fn parse_args() -> Result<Args> {
    let mut args = std::env::args().skip(1);
    let (mut agent, mut wsl, mut iterations, mut repo) = (None, None, 20, None);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--agent" => agent = Some(args.next().context("--agent needs a path")?),
            "--wsl" => wsl = Some(args.next().context("--wsl needs a distribution name")?),
            "--iterations" => {
                iterations = args
                    .next()
                    .context("--iterations needs a number")?
                    .parse()?;
            }
            "-h" | "--help" => {
                println!(
                    "usage: tenon-probe [--agent PATH] [--wsl DISTRO] [--iterations N] REPO_PATH"
                );
                std::process::exit(0);
            }
            other if other.starts_with('-') => bail!("unknown option {other}"),
            other => repo = Some(other.to_owned()),
        }
    }
    let repo = repo.context("missing REPO_PATH (see --help)")?;
    Ok(Args {
        agent,
        wsl,
        iterations,
        repo,
    })
}

fn agent_command(args: &Args) -> Result<AgentCommand> {
    if let Some(distro) = &args.wsl {
        let agent = args
            .agent
            .as_deref()
            .context("--wsl needs --agent with a Linux path")?;
        return Ok(AgentCommand::wsl(distro, agent));
    }
    if let Some(agent) = &args.agent {
        return Ok(AgentCommand::local(agent));
    }
    let exe = std::env::current_exe()?;
    let agent = exe.with_file_name(format!("tenon-agent{}", std::env::consts::EXE_SUFFIX));
    anyhow::ensure!(
        agent.exists(),
        "{} not found; build it or pass --agent",
        agent.display()
    );
    Ok(AgentCommand::local(agent))
}

fn main() -> Result<()> {
    let args = parse_args()?;
    let command = agent_command(&args)?;

    let started = Instant::now();
    let backend = RemoteBackend::spawn(&command).map_err(|err| anyhow::anyhow!("{err}"))?;
    println!(
        "agent {} ready in {}",
        backend.agent_version(),
        ms(started.elapsed())
    );

    let started = Instant::now();
    let info = backend
        .open_repo(&args.repo)
        .map_err(|err| anyhow::anyhow!("{err}"))?;
    let status = backend
        .status(info.id)
        .map_err(|err| anyhow::anyhow!("{err}"))?;
    println!(
        "opened {} in {}: {:?}, {} changed paths",
        info.workdir,
        ms(started.elapsed()),
        status.head,
        status.entries.len()
    );
    time_reads(&backend, info.id)?;
    if let Some(err) = &info.watch_error {
        println!("not watched: {err}");
        return Ok(());
    }

    let events = backend.subscribe();
    let probe_file = format!(".tenon-probe-{}", std::process::id());
    let mut samples = Vec::with_capacity(args.iterations);
    let result = (|| -> Result<()> {
        for i in 0..args.iterations {
            let create = i % 2 == 0;
            let sent = Instant::now();
            backend
                .debug_write_file(info.id, &probe_file, create.then(|| b"probe\n".to_vec()))
                .map_err(|err| anyhow::anyhow!("{err}"))?;
            let timing = wait_for(&events, info.id, &probe_file, create)?;
            samples.push((sent.elapsed(), timing));
        }
        Ok(())
    })();
    // Leave the repository as we found it, even after a failure.
    if samples.len() % 2 == 1 || result.is_err() {
        let _ = backend.debug_write_file(info.id, &probe_file, None);
    }
    result?;

    report(&samples);
    Ok(())
}

/// Times the calls the window makes when a repository opens and a commit is selected.
fn time_reads(backend: &RemoteBackend, repo: RepoId) -> Result<()> {
    fn timed<T>(label: &str, f: impl Fn() -> tenon_model::Result<T>) -> Result<T> {
        // Twice: the first run pays for cold caches, the second is what browsing feels like.
        let started = Instant::now();
        let _ = f();
        let cold = started.elapsed();
        let started = Instant::now();
        let value = f().map_err(|err| anyhow::anyhow!("{label}: {err}"))?;
        println!(
            "{label:<16} cold {:>9}  warm {:>9}",
            ms(cold),
            ms(started.elapsed())
        );
        Ok(value)
    }
    let refs = timed("refs", || backend.refs(repo))?;
    let page = timed("log (200)", || {
        backend.log(
            repo,
            tenon_model::LogQuery {
                offset: 0,
                limit: 200,
                path: None,
                search: None,
                ..Default::default()
            },
        )
    })?;
    println!(
        "{:<16} {} branches, {} tags, {} commits on the first page",
        "",
        refs.branches.len(),
        refs.tags.len(),
        page.commits.len()
    );
    if let Some(commit) = page.commits.first() {
        let details = timed("commit details", || {
            backend.commit_details(repo, commit.id.clone())
        })?;
        if let Some(file) = details.files.first() {
            timed("commit diff", || {
                backend.diff(
                    repo,
                    None,
                    tenon_model::DiffTarget::Commit {
                        id: commit.id.clone(),
                        path: file.path.clone(),
                    },
                    tenon_model::DiffOptions::default(),
                )
            })?;
        }
    }
    timed("search", || {
        backend.log(
            repo,
            tenon_model::LogQuery {
                offset: 0,
                limit: 200,
                path: None,
                search: Some("fix".into()),
                ..Default::default()
            },
        )
    })?;
    Ok(())
}

/// Waits until the probe file appears in (or disappears from) the status.
fn wait_for(
    events: &flume::Receiver<RepoEvent>,
    repo: RepoId,
    probe_file: &str,
    present: bool,
) -> Result<RefreshTiming> {
    let deadline = Instant::now() + EVENT_TIMEOUT;
    loop {
        match events.recv_deadline(deadline) {
            Ok(RepoEvent::StatusChanged {
                repo: r,
                status,
                timing,
            }) if r == repo => {
                if status.entries.iter().any(|e| e.path == probe_file) == present {
                    return Ok(timing);
                }
            }
            Ok(RepoEvent::Problem { error, .. }) => eprintln!("agent reported: {error}"),
            Ok(_) => {}
            Err(flume::RecvTimeoutError::Timeout) => {
                bail!("no status event within {EVENT_TIMEOUT:?}")
            }
            Err(flume::RecvTimeoutError::Disconnected) => bail!("agent disconnected"),
        }
    }
}

fn report(samples: &[(Duration, RefreshTiming)]) {
    if samples.is_empty() {
        return;
    }
    let round_trip: Vec<Duration> = samples.iter().map(|(d, _)| *d).collect();
    let in_agent: Vec<Duration> = samples
        .iter()
        .map(|(_, t)| Duration::from_micros(t.since_first_event_us))
        .collect();
    let compute: Vec<Duration> = samples
        .iter()
        .map(|(_, t)| Duration::from_micros(t.compute_us))
        .collect();
    println!(
        "\n{} samples          min     p50     p95     max",
        samples.len()
    );
    print_row("round trip     ", round_trip);
    print_row("  event→ready  ", in_agent);
    print_row("    of which status", compute);
}

fn print_row(label: &str, mut values: Vec<Duration>) {
    values.sort();
    let at = |q: f64| values[((values.len() - 1) as f64 * q).round() as usize];
    println!(
        "{label} {:>7} {:>7} {:>7} {:>7}",
        ms(at(0.0)),
        ms(at(0.5)),
        ms(at(0.95)),
        ms(at(1.0))
    );
}

fn ms(duration: Duration) -> String {
    format!("{:.1}ms", duration.as_secs_f64() * 1000.0)
}
