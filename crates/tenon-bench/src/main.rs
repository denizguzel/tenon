//! `graph-bench`: measures History's commit graph pipeline end to end and checks that
//! every engine's updated graph equals one built from scratch. See `README.md`.
//!
//! ```text
//! graph-bench [--engine baseline|baseline-agent|new|both|LIST] --repo PATH|tiny
//!             [--scenario NAME|all|LIST] [--runs N] [--cold-runs N] [--first-screen N]
//!             [--order date|topo] [--oracle first|all|none] [--git-check none|date|date,topo]
//!             [--work DIR] [--label NAME] [--no-commit-graph] [--json PATH|-]
//! ```
//!
//! Every run is a child process of its own (`graph-bench __run ...`), so its peak memory
//! is its own and nothing stays cached in the process between runs.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

use anyhow::{Context, Result, bail};
use serde::Serialize;
use tenon_bench::report::{Check, RunResult, Summary};
use tenon_bench::scenario::{self, Scenario};
use tenon_bench::{GraphEngine, LogOrder, LogQuery, engines, measure, oracle};

#[cfg(feature = "count-heap")]
#[global_allocator]
static GLOBAL: &stats_alloc::StatsAlloc<std::alloc::System> = &stats_alloc::INSTRUMENTED_SYSTEM;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("__run") => child_run(&Options::parse(&args[1..])?),
        Some("__cross") => child_cross(&Options::parse(&args[1..])?),
        Some("-h" | "--help") => {
            println!("{}", USAGE);
            Ok(())
        }
        _ => parent(&Options::parse(&args)?),
    }
}

const USAGE: &str = "usage: graph-bench [--engine baseline|baseline-agent|new|both|LIST] \
--repo PATH|tiny [--scenario NAME|all|LIST] [--runs N] [--cold-runs N] [--first-screen N] \
[--order date|topo] [--oracle first|all|none] [--git-check none|date|date,topo] \
[--work DIR] [--label NAME] [--no-commit-graph] [--json PATH|-]

scenarios: open, commit, old-branch, fetch, branch-deleted, force-push, old-tag, \
clock-skew, merge";

#[derive(Debug, Clone)]
struct Options {
    engines: Vec<String>,
    repo: Option<String>,
    scenarios: Vec<Scenario>,
    runs: usize,
    cold_runs: Option<usize>,
    first_screen: usize,
    order: LogOrder,
    oracle: String,
    git_check: Vec<LogOrder>,
    work: PathBuf,
    label: Option<String>,
    commit_graph: bool,
    json: Option<String>,
    // Child only.
    cache: String,
    run_oracle: bool,
}

impl Options {
    fn parse(args: &[String]) -> Result<Self> {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
        let mut options = Options {
            engines: vec!["baseline".into()],
            repo: None,
            scenarios: Scenario::ALL.to_vec(),
            runs: 3,
            cold_runs: None,
            first_screen: 100,
            order: LogOrder::Date,
            oracle: "first".into(),
            git_check: vec![LogOrder::Date],
            work: PathBuf::from(home).join(".cache/tenon/bench/work"),
            label: None,
            commit_graph: true,
            json: None,
            cache: "warm".into(),
            run_oracle: false,
        };
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let mut value = || {
                args.next()
                    .cloned()
                    .with_context(|| format!("{arg} needs a value"))
            };
            match arg.as_str() {
                "--engine" | "--engines" => {
                    options.engines = value()?
                        .split(',')
                        .flat_map(|name| match name {
                            "both" => vec!["baseline".to_owned(), "new".to_owned()],
                            other => vec![other.to_owned()],
                        })
                        .collect();
                    for name in &options.engines {
                        if !engines::NAMES.contains(&name.as_str()) {
                            bail!(
                                "unknown engine {name}; known: {}",
                                engines::NAMES.join(", ")
                            );
                        }
                    }
                }
                "--repo" => options.repo = Some(value()?),
                "--scenario" => {
                    let names = value()?;
                    options.scenarios = if names == "all" {
                        Scenario::ALL.to_vec()
                    } else {
                        names
                            .split(',')
                            .map(|name| {
                                Scenario::by_name(name)
                                    .with_context(|| format!("unknown scenario {name}"))
                            })
                            .collect::<Result<_>>()?
                    };
                }
                "--runs" => options.runs = value()?.parse()?,
                "--cold-runs" => options.cold_runs = Some(value()?.parse()?),
                "--first-screen" => options.first_screen = value()?.parse()?,
                "--order" => options.order = order(&value()?)?,
                "--oracle" => options.oracle = value()?,
                "--git-check" => {
                    let orders = value()?;
                    options.git_check = if orders == "none" {
                        Vec::new()
                    } else {
                        orders.split(',').map(order).collect::<Result<_>>()?
                    };
                }
                "--work" => options.work = PathBuf::from(value()?),
                "--label" => options.label = Some(value()?),
                "--no-commit-graph" => options.commit_graph = false,
                "--json" => options.json = Some(value()?),
                "--cache" => options.cache = value()?,
                "--run-oracle" => options.run_oracle = true,
                other => bail!("unknown argument {other}\n{USAGE}"),
            }
        }
        Ok(options)
    }

    fn query(&self, order: LogOrder) -> LogQuery {
        LogQuery {
            order,
            ..LogQuery::default()
        }
    }

    /// The arguments a child gets for `engine` on `repo`.
    fn child_args(&self, engines: &[String], repo: &Path, scenario: Scenario) -> Vec<String> {
        let mut args = vec![
            "--engine".to_owned(),
            engines.join(","),
            "--repo".to_owned(),
            repo.display().to_string(),
            "--scenario".to_owned(),
            scenario.name().to_owned(),
            "--first-screen".to_owned(),
            self.first_screen.to_string(),
            "--order".to_owned(),
            order_name(self.order).to_owned(),
            "--cache".to_owned(),
            self.cache.clone(),
            "--git-check".to_owned(),
        ];
        args.push(if self.git_check.is_empty() {
            "none".to_owned()
        } else {
            self.git_check
                .iter()
                .map(|order| order_name(*order))
                .collect::<Vec<_>>()
                .join(",")
        });
        if self.run_oracle {
            args.push("--run-oracle".to_owned());
        }
        args
    }
}

fn order(name: &str) -> Result<LogOrder> {
    match name {
        "date" => Ok(LogOrder::Date),
        "topo" => Ok(LogOrder::Topological),
        other => bail!("unknown order {other} (date or topo)"),
    }
}

fn order_name(order: LogOrder) -> &'static str {
    match order {
        LogOrder::Date => "date",
        LogOrder::Topological => "topo",
    }
}

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

fn mb(bytes: u64) -> f64 {
    bytes as f64 / 1_000_000.0
}

// ---- The parent: copies, scenarios, children, report. ----

#[derive(Debug, Serialize)]
struct Output<'a> {
    meta: Meta,
    summaries: &'a [Summary],
}

#[derive(Debug, Serialize)]
struct Meta {
    tool_version: &'static str,
    date: String,
    git_version: String,
    cpus: usize,
    mem_total_mb: u64,
    repo: String,
    repo_path: String,
    repo_commits: u64,
    repo_refs: u64,
    engines: Vec<String>,
    runs: usize,
    cold_runs: usize,
    first_screen: usize,
    order: &'static str,
    count_heap: bool,
    commit_graph: bool,
}

fn parent(options: &Options) -> Result<()> {
    let repo = options
        .repo
        .clone()
        .context(format!("missing --repo\n{USAGE}"))?;
    std::fs::create_dir_all(&options.work)?;
    let source = if repo == "tiny" {
        scenario::make_tiny(&options.work.join("tiny-source"))?
    } else {
        PathBuf::from(&repo)
            .canonicalize()
            .with_context(|| format!("no repository at {repo}"))?
    };
    let label = options.label.clone().unwrap_or_else(|| {
        source
            .file_name()
            .map(|name| name.to_string_lossy().replace("-source", ""))
            .unwrap_or_else(|| "repo".into())
    });
    let copy = options.work.join(format!("{label}-run"));
    let cold_runs = options.cold_runs.unwrap_or(options.runs);
    let exe = std::env::current_exe()?;

    let mut results: Vec<RunResult> = Vec::new();
    for &scenario in &options.scenarios {
        let caches: Vec<(&str, usize)> = if scenario == Scenario::Open {
            vec![("cold", cold_runs), ("warm", options.runs)]
        } else {
            vec![("warm", options.runs)]
        };
        let mut first_batch = true;
        for (cache, count) in caches {
            for run in 0..count {
                for engine in &options.engines {
                    let mut child = options.clone();
                    child.cache = cache.to_owned();
                    child.run_oracle = match options.oracle.as_str() {
                        "all" => true,
                        "none" => false,
                        _ => first_batch && run == 0,
                    };
                    if !(child.run_oracle) {
                        child.git_check.clear();
                    }
                    prepare_copy(&source, &copy, scenario, options.commit_graph)?;
                    if cache == "cold" {
                        measure::evict(&measure::repo_files(&copy));
                    }
                    eprintln!(
                        "[{label}] {} {cache} run {}/{count}: {engine}",
                        scenario.name(),
                        run + 1
                    );
                    let args = child.child_args(std::slice::from_ref(engine), &copy, scenario);
                    let result = spawn_child(&exe, "__run", &args)?;
                    eprintln!("    {}", brief(&result));
                    results.push(result);
                }
            }
            first_batch = false;
        }
        if options.engines.len() > 1 && options.oracle != "none" {
            prepare_copy(&source, &copy, scenario, options.commit_graph)?;
            eprintln!("[{label}] {}: comparing engines", scenario.name());
            let args = options.child_args(&options.engines, &copy, scenario);
            results.push(spawn_child(&exe, "__cross", &args)?);
        }
    }
    if copy.exists() {
        std::fs::remove_dir_all(&copy)?;
    }

    let summaries = tenon_bench::report::summarize(&label, &results);
    let describe = |name: &str| Scenario::by_name(name).map_or("", Scenario::description);
    let table = tenon_bench::report::table(&summaries, &describe);
    match options.json.as_deref() {
        Some(path) => {
            let output = Output {
                meta: meta(options, &label, &source, cold_runs),
                summaries: &summaries,
            };
            let json = serde_json::to_string_pretty(&output)?;
            if path == "-" {
                println!("{json}");
            } else {
                std::fs::write(path, json + "\n")?;
                println!("{table}");
            }
        }
        None => println!("{table}"),
    }
    Ok(())
}

fn prepare_copy(source: &Path, copy: &Path, scenario: Scenario, commit_graph: bool) -> Result<()> {
    scenario::copy_repo(source, copy)?;
    if !commit_graph {
        let _ = std::fs::remove_file(copy.join(".git/objects/info/commit-graph"));
        let _ = std::fs::remove_dir_all(copy.join(".git/objects/info/commit-graphs"));
    }
    scenario.prepare(copy)
}

fn spawn_child(exe: &Path, mode: &str, args: &[String]) -> Result<RunResult> {
    let output = Command::new(exe)
        .arg(mode)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()
        .context("starting a run")?;
    if !output.status.success() {
        bail!("run {args:?} failed ({})", output.status);
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let line = stdout.lines().last().context("a run printed nothing")?;
    serde_json::from_str(line).context("reading a run's result")
}

fn brief(result: &RunResult) -> String {
    let mut parts: Vec<String> = ["open.first_screen_ms", "open.full_ms", "update.full_ms"]
        .iter()
        .filter_map(|name| result.metrics.get(*name).map(|v| format!("{name} {v:.0}")))
        .collect();
    parts.extend(
        result
            .checks
            .iter()
            .map(|c| format!("{} {}", c.name, if c.passed { "ok" } else { "FAILED" })),
    );
    parts.join(", ")
}

fn meta(options: &Options, label: &str, source: &Path, cold_runs: usize) -> Meta {
    let text = |program: &str, args: &[&str]| {
        Command::new(program)
            .args(args)
            .current_dir(source)
            .output()
            .ok()
            .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
            .unwrap_or_default()
    };
    Meta {
        tool_version: env!("CARGO_PKG_VERSION"),
        date: text("date", &["-u", "+%Y-%m-%dT%H:%M:%SZ"]),
        git_version: text("git", &["--version"]),
        cpus: std::thread::available_parallelism().map_or(1, |n| n.get()),
        mem_total_mb: std::fs::read_to_string("/proc/meminfo")
            .ok()
            .and_then(|info| {
                info.lines()
                    .find_map(|line| line.strip_prefix("MemTotal:"))
                    .and_then(|rest| rest.split_whitespace().next()?.parse::<u64>().ok())
            })
            .map_or(0, |kb| kb / 1000),
        repo: label.to_owned(),
        // Under the home directory as `~/...`, so saved results name no user.
        repo_path: match (std::env::var("HOME"), source.display().to_string()) {
            (Ok(home), path) if !home.is_empty() && path.starts_with(&home) => {
                format!("~{}", &path[home.len()..])
            }
            (_, path) => path,
        },
        repo_commits: text(
            "git",
            &[
                "rev-list",
                "--count",
                "--branches",
                "--tags",
                "--remotes",
                "HEAD",
                "--",
            ],
        )
        .parse()
        .unwrap_or(0),
        repo_refs: text("git", &["for-each-ref", "--format=x"]).lines().count() as u64,
        engines: options.engines.clone(),
        runs: options.runs,
        cold_runs,
        first_screen: options.first_screen,
        order: order_name(options.order),
        count_heap: cfg!(feature = "count-heap"),
        commit_graph: options.commit_graph,
    }
}

// ---- The children: one engine, one run; or several engines compared. ----

fn child_run(options: &Options) -> Result<()> {
    let repo = PathBuf::from(options.repo.as_deref().context("--repo")?);
    let engine_name = options.engines.first().context("--engine")?.clone();
    let scenario = *options.scenarios.first().context("--scenario")?;
    let query = options.query(options.order);
    let mut result = RunResult {
        engine: engine_name.clone(),
        scenario: scenario.name().to_owned(),
        cache: options.cache.clone(),
        ..RunResult::default()
    };
    let heap_start = measure::heap_bytes().unwrap_or(0);

    // Opening.
    let cpu = measure::cpu_time();
    let started = Instant::now();
    let mut engine = engines::open(&engine_name, &repo, &query)?;
    engine.first_screen(options.first_screen)?;
    result.set("open.first_screen_ms", ms(started));
    let rows = engine.full()?;
    result.set("open.full_ms", ms(started));
    if let (Some(before), Some(after)) = (cpu, measure::cpu_time()) {
        result.set("open.cpu_ms", (after - before).as_secs_f64() * 1000.0);
    }
    result.set("rows", rows as f64);
    for (name, at) in [
        ("open.show_middle_ms", rows / 2),
        ("open.show_end_ms", rows.saturating_sub(60)),
    ] {
        let started = Instant::now();
        engine.show(at..at + 60)?;
        result.set(name, ms(started));
    }
    memory_metrics(&mut result, "open", engine.as_ref(), heap_start);
    let transfer = engine.transfer();
    transfer_metrics(&mut result, "open", &transfer, &Default::default());

    // The change, then the update.
    if scenario.changes() {
        scenario.change(&repo)?;
        let cpu = measure::cpu_time();
        let started = Instant::now();
        engine.update()?;
        engine.first_screen(options.first_screen)?;
        result.set("update.first_screen_ms", ms(started));
        let rows = engine.full()?;
        result.set("update.full_ms", ms(started));
        if let (Some(before), Some(after)) = (cpu, measure::cpu_time()) {
            result.set("update.cpu_ms", (after - before).as_secs_f64() * 1000.0);
        }
        result.set("update.rows", rows as f64);
        memory_metrics(&mut result, "update", engine.as_ref(), heap_start);
        transfer_metrics(&mut result, "update", &engine.transfer(), &transfer);
    }

    // Correctness, after everything above was measured.
    if options.run_oracle {
        if scenario.changes() {
            let started = Instant::now();
            let mut fresh = engines::open(&engine_name, &repo, &query)?;
            fresh.full()?;
            let comparison = oracle::compare(fresh.as_mut(), engine.as_mut())?;
            result.checks.push(Check {
                name: "updated-equals-fresh".into(),
                passed: comparison.identical(),
                detail: format!(
                    "{} [{:.1} s]",
                    comparison.summary(),
                    started.elapsed().as_secs_f64()
                ),
            });
        }
        for &order in &options.git_check {
            let mut other;
            let checked: &mut dyn GraphEngine = if order == options.order {
                engine.as_mut()
            } else {
                other = engines::open(&engine_name, &repo, &options.query(order))?;
                other.full()?;
                other.as_mut()
            };
            let check = oracle::check_against_git(&repo, order, checked)?;
            result.checks.push(Check {
                name: format!("git-{}-order", order_name(order)),
                passed: check.valid(),
                detail: check.summary(),
            });
        }
    }
    println!("{}", serde_json::to_string(&result)?);
    Ok(())
}

fn memory_metrics(result: &mut RunResult, phase: &str, engine: &dyn GraphEngine, heap_start: u64) {
    if let Some(heap) = measure::heap_bytes() {
        result.set(
            &format!("{phase}.heap_mb"),
            mb(heap.saturating_sub(heap_start)),
        );
    }
    let memory = engine.memory();
    result.set(&format!("{phase}.engine_ui_mb"), mb(memory.ui_bytes));
    if memory.agent_bytes > 0 {
        result.set(&format!("{phase}.engine_agent_mb"), mb(memory.agent_bytes));
    }
    // Resident memory: all of it, and the part that is not mapped files (packs, indexes
    // and commit-graphs are mapped and count as resident once read).
    if let Some(kb) = measure::status_kb("VmRSS") {
        result.set(&format!("{phase}.rss_mb"), kb as f64 / 1000.0);
    }
    if let Some(kb) = measure::status_kb("RssAnon") {
        result.set(&format!("{phase}.rss_anon_mb"), kb as f64 / 1000.0);
    }
    if let Some(kb) = measure::status_kb("VmHWM") {
        result.set(&format!("{phase}.peak_rss_mb"), kb as f64 / 1000.0);
    }
}

fn transfer_metrics(
    result: &mut RunResult,
    phase: &str,
    now: &tenon_bench::Transfer,
    before: &tenon_bench::Transfer,
) {
    let delta = now.since(before);
    if delta.bytes == 0 && delta.frames == 0 {
        return;
    }
    result.set(&format!("{phase}.pipe_mb"), mb(delta.bytes));
    result.set(&format!("{phase}.pipe_frames"), delta.frames as f64);
    result.set(
        &format!("{phase}.pipe_sent_kb"),
        delta.bytes_sent as f64 / 1000.0,
    );
    if !delta.encode.is_zero() {
        result.set(
            &format!("{phase}.encode_ms"),
            delta.encode.as_secs_f64() * 1000.0,
        );
    }
    if !delta.decode.is_zero() {
        result.set(
            &format!("{phase}.decode_ms"),
            delta.decode.as_secs_f64() * 1000.0,
        );
    }
}

/// Builds every engine on the scenario's final state and compares each with the first.
fn child_cross(options: &Options) -> Result<()> {
    let repo = PathBuf::from(options.repo.as_deref().context("--repo")?);
    let scenario = *options.scenarios.first().context("--scenario")?;
    scenario.change(&repo)?;
    let query = options.query(options.order);
    let mut result = RunResult {
        engine: options.engines.join("-vs-"),
        scenario: scenario.name().to_owned(),
        cache: "warm".into(),
        ..RunResult::default()
    };
    let (first, others) = options.engines.split_first().context("--engine")?;
    let mut reference = engines::open(first, &repo, &query)?;
    reference.full()?;
    for name in others {
        let mut engine = engines::open(name, &repo, &query)?;
        engine.full()?;
        let comparison = oracle::compare(reference.as_mut(), engine.as_mut())?;
        result.checks.push(Check {
            name: format!("{name}-matches-{first}"),
            passed: comparison.same_shape(),
            detail: comparison.summary(),
        });
    }
    println!("{}", serde_json::to_string(&result)?);
    Ok(())
}
