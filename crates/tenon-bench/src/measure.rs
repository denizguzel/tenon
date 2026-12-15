//! What the benchmark reads about its own process: heap bytes, resident memory, CPU time;
//! and dropping files from the page cache for cold runs.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// Bytes on the heap right now, when the binary counts them (the `count-heap` feature,
/// which installs a counting global allocator in `graph-bench`).
pub fn heap_bytes() -> Option<u64> {
    #[cfg(feature = "count-heap")]
    {
        let stats = stats_alloc::INSTRUMENTED_SYSTEM.stats();
        if stats.allocations > 0 {
            return Some(
                stats
                    .bytes_allocated
                    .saturating_sub(stats.bytes_deallocated) as u64,
            );
        }
    }
    None
}

/// A field of `/proc/self/status` in kB, such as `VmHWM` (the peak resident set) or
/// `VmRSS`.
pub fn status_kb(field: &str) -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    status.lines().find_map(|line| {
        let rest = line.strip_prefix(field)?.strip_prefix(':')?;
        rest.split_whitespace().next()?.parse().ok()
    })
}

/// CPU time this process used so far, user and system, all threads (from
/// `/proc/self/stat`, in clock ticks of 10 ms).
pub fn cpu_time() -> Option<Duration> {
    let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
    // The command name may hold spaces; the fields after it are plain.
    let rest = &stat[stat.rfind(')')? + 2..];
    let fields: Vec<&str> = rest.split_whitespace().collect();
    // utime and stime are fields 14 and 15 of the whole line, 12 and 13 after the name.
    let ticks: u64 = fields.get(11)?.parse::<u64>().ok()? + fields.get(12)?.parse::<u64>().ok()?;
    Some(Duration::from_millis(ticks * 10))
}

/// The files a cold run drops from the page cache: the object directories of `repo` and
/// of its alternates (packs, indexes, commit-graphs), and its refs.
pub fn repo_files(repo: &Path) -> Vec<PathBuf> {
    let git = repo.join(".git");
    let git = if git.is_dir() {
        git
    } else {
        repo.to_path_buf()
    };
    let mut objects = vec![git.join("objects")];
    if let Ok(alternates) = std::fs::read_to_string(git.join("objects/info/alternates")) {
        objects.extend(
            alternates
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty() && !line.starts_with('#'))
                .map(PathBuf::from),
        );
    }
    let mut files = vec![git.join("packed-refs")];
    for dir in objects {
        for sub in ["pack", "info", "info/commit-graphs"] {
            if let Ok(entries) = std::fs::read_dir(dir.join(sub)) {
                files.extend(
                    entries
                        .flatten()
                        .map(|entry| entry.path())
                        .filter(|path| path.is_file()),
                );
            }
        }
    }
    files
}

/// Asks the kernel to drop `files` from the page cache (`dd iflag=nocache count=0`, no
/// root needed; only the reading side, nothing is written). Returns how many it dropped.
pub fn evict(files: &[PathBuf]) -> usize {
    files
        .iter()
        .filter(|file| {
            Command::new("dd")
                .arg(format!("if={}", file.display()))
                .args(["iflag=nocache", "count=0", "status=none"])
                .status()
                .is_ok_and(|status| status.success())
        })
        .count()
}

/// The median of `values` (the mean of the middle two for an even count).
pub fn median(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let mid = sorted.len() / 2;
    Some(if sorted.len().is_multiple_of(2) {
        (sorted[mid - 1] + sorted[mid]) / 2.0
    } else {
        sorted[mid]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_its_own_process() {
        // Both read `/proc`.
        if cfg!(target_os = "linux") {
            assert!(status_kb("VmHWM").is_some_and(|kb| kb > 0));
            assert!(cpu_time().is_some());
        }
        assert_eq!(median(&[3.0, 1.0, 2.0]), Some(2.0));
        assert_eq!(median(&[4.0, 1.0, 2.0, 3.0]), Some(2.5));
        assert_eq!(median(&[]), None);
    }
}
