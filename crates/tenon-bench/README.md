# tenon-bench

A developer tool, never shipped: `graph-bench` measures History's commit graph pipeline
end to end (from the repository on disk to rows whose lanes are laid out) and checks that
every engine's graph stays correct after changes.

## Engines

An engine implements `GraphEngine` (`src/lib.rs`): `open`, `first_screen(n)`, `full()`,
`update()` after the repository changed, `rows(range)` for the oracle, `show(range)` for
timing a jump, `memory()` and `transfer()`. The trait's documentation says what each call
must guarantee.

- `baseline`: today's pipeline in one process (repositories on the Windows disk): a
  `LocalBackend` log session (the gix walk of `tenon_git::GitRepo::log_walk`) read in
  chunks of 300, then 5,000 and 20,000 commits, each chunk turned into rows by `Ingest`
  while the next is read, `log_count` beside it. An update restarts the whole walk, as the
  app does on any refs change. `src/baseline/graph.rs` and `log_rows.rs` are copies of the
  window's files (it is a binary crate); `tests/baseline_copies.rs` fails when they drift.
- `baseline-agent`: the same through the agent's protocol (a WSL repository): `serve` on
  one end of an OS pipe and a `RemoteBackend` on the other, both in this process, so every
  chunk is postcard-encoded, sent and decoded. Counts the frames and bytes from the agent.
- `new`: the new engine, once it is wired into `src/engines.rs`.

## Running

Build with `--release` and a target directory of your own:

```sh
cargo build --release -p tenon-bench
target/release/graph-bench --repo tiny                          # synthetic repo, every scenario
target/release/graph-bench --engine both --repo ~/src/linux --scenario open,commit --runs 3
target/release/graph-bench --repo ~/src/git --scenario all --json results/git.json
```

Options:

- `--engine baseline|baseline-agent|new|both|LIST` (`both` is `baseline,new`).
- `--repo PATH|tiny`: the source repository, never written to. `tiny` generates a small
  synthetic one under the work directory.
- `--scenario NAME|all|LIST` (see below), `--runs N` (default 3; the median is reported),
  `--cold-runs N` (cold page cache runs of `open`, default the same as `--runs`).
- `--first-screen N` rows (default 100), `--order date|topo` (default date).
- `--oracle first|all|none`: run the correctness checks on the first run of each scenario
  (default), on every run, or never. `--git-check none|date|date,topo`: which `git log`
  orders the oracle compares with (default `date`).
- `--work DIR` (default `~/.cache/tenon/bench/work`), `--label NAME`.
- `--no-commit-graph`: copies without a commit-graph file (the app then starts writing one
  in the background, as it does for any repository without one).
- `--json PATH|-`: also write the summaries as JSON (`-`: JSON on stdout instead of the
  table).
- Build with `--no-default-features` to leave out the counting allocator (`*.heap_mb`
  disappears; timings lose a few atomic adds per allocation).

Every run is a child process of its own (`graph-bench __run ...`) on a fresh copy of the
source: `git clone --shared --no-checkout` (objects through alternates), the source's refs
copied exactly, and its commit-graph file copied (gix reads commit-graphs only from the
repository's own `objects/info`, not from alternates). Scenario commits have fixed dates,
so every run builds the same commits.

A cold run drops the source's and the copy's packs, indexes, commit-graph and refs from the
page cache first (`dd iflag=nocache count=0`, no root needed). Under WSL the host may still
cache the virtual disk, so "cold" is the Linux page cache only. Dropping the cache also
slows down anything else reading that repository at the time.

## Scenarios

| name | before the engine opens | the change |
|---|---|---|
| `open` | | none: first screen and full graph, cold and warm cache |
| `commit` | | one commit on `HEAD` |
| `old-branch` | | 50 commits on a new branch from a commit 70% down the first parents, old dates |
| `fetch` | | ~2,000 commits of an unrelated history (with merges) under `refs/remotes/import/`, dated over the last 3 years of the repository |
| `branch-deleted` | a branch with 20 commits of its own | the branch is deleted |
| `force-push` | | the last 10 first-parent commits rewritten; the branch and the remote branches that pointed at the old tip move |
| `old-tag` | | an annotated tag on a commit 80% down |
| `clock-skew` | | a commit on `HEAD` dated 2001-01-01 |
| `merge` | a topic branch of 3 commits from `HEAD~50` | a merge commit on `HEAD` bringing it in |

## Metrics

Per phase (`open.*`, then `update.*` after the change), medians over the runs:

- `first_screen_ms`: from the start of `open` (or `update`) until the first rows can be
  drawn; `full_ms`: until every row's layout is known. `cpu_ms`: CPU time of the process
  (all threads) in that phase.
- `show_middle_ms`, `show_end_ms`: laying out 60 rows in the middle and at the end, as
  the list draws them, once the graph is complete.
- `heap_mb`: bytes on the heap after the phase, minus those before `open` (counting
  allocator); `engine_ui_mb`: the engine's own count; `rss_mb` and `peak_rss_mb`: `VmRSS`
  and `VmHWM` of the run's process, which include the mapped packs, indexes and
  commit-graph pages that were read; `rss_anon_mb`: `RssAnon`, resident memory that is
  not a mapped file.
- `pipe_mb`, `pipe_frames`, `pipe_sent_kb`: what went from the agent to the window (and
  back) in the phase, for engines that go through the agent's protocol.
- `rows`, `update.rows`: rows in the graph.

## Checks (the oracle)

- `updated-equals-fresh`: after the change, the engine's updated graph equals a graph the
  same engine builds from scratch, row by row: ids, parents, summary, author, and the
  layout (dot column, color, merge dot, every line, not only those a list draws).
- `git-date-order`, `git-topo-order`: the engine's rows against `git log --date-order` /
  `--topo-order --branches --tags --remotes HEAD`. The check passes when the commits and
  their parents are the same and every commit comes before its parents; where the order
  differs from git's, the detail says where, with both commits.
- With several engines, `<engine>-matches-<first>` compares fresh builds of each engine on
  the scenario's final state; it passes when only lane colors differ.

## Results

`results/baseline.json` holds the measured baseline: one entry per repository under
`repos`, each the `--json` output of one `graph-bench` invocation (`meta` names the
machine, the repository and the options; `summaries` hold the median, minimum, maximum
and every sample of each metric, and the checks).
