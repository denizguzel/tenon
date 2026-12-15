//! The baseline's copies of the window's graph code must stay what the app runs.

use std::path::Path;

/// The app's file as the copy holds it: without its tests and with the import of
/// `graph` from its sibling module.
fn expected(app: &str) -> String {
    let body = match app.find("\n#[cfg(test)]\nmod tests {") {
        Some(cut) => &app[..cut],
        None => app,
    };
    format!("{}\n", body.trim_end()).replace("use crate::graph::", "use super::graph::")
}

/// The copy without the benchmark's addition below its marker line.
fn copied(copy: &str) -> &str {
    const MARKER: &str = "// ---- Added for the benchmark";
    match copy.find(MARKER) {
        Some(cut) => &copy[..cut],
        None => copy,
    }
}

fn check(name: &str) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let app = std::fs::read_to_string(root.join("../tenon/src").join(name)).expect("app file");
    let copy = std::fs::read_to_string(root.join("src/baseline").join(name)).expect("copy");
    assert!(
        expected(&app) == format!("{}\n", copied(&copy).trim_end()),
        "crates/tenon-bench/src/baseline/{name} differs from crates/tenon/src/{name}; copy it \
         again (see crates/tenon-bench/src/baseline/mod.rs)"
    );
}

#[test]
fn graph_is_the_apps() {
    check("graph.rs");
}

#[test]
fn log_rows_is_the_apps() {
    check("log_rows.rs");
}
