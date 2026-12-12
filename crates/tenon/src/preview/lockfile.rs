//! Lockfiles summed up package by package: which packages a change added, removed,
//! upgraded or downgraded, instead of thousands of lines of resolved dependencies.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

/// The largest version that is read.
pub(crate) const MAX_READ_BYTES: usize = 32 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Cargo.lock, poetry.lock, uv.lock: `[[package]]` tables with a name and a version.
    TomlPackages,
    /// package-lock.json and npm-shrinkwrap.json.
    Npm,
    /// bun.lock (Bun 1.2 and later; the older bun.lockb is binary).
    Bun,
    /// pnpm-lock.yaml.
    Pnpm,
    /// yarn.lock, classic and Berry.
    Yarn,
    /// go.sum.
    GoSum,
    /// go.mod: the module versions picked, with `// indirect` on the ones not imported.
    GoMod,
    /// Gemfile.lock.
    Gemfile,
    /// composer.lock.
    Composer,
}

/// The kind of lockfile `path` is, by its file name.
pub(crate) fn kind(path: &str) -> Option<Kind> {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    match name {
        "Cargo.lock" | "poetry.lock" | "uv.lock" => Some(Kind::TomlPackages),
        "package-lock.json" | "npm-shrinkwrap.json" => Some(Kind::Npm),
        "bun.lock" => Some(Kind::Bun),
        "pnpm-lock.yaml" => Some(Kind::Pnpm),
        "yarn.lock" => Some(Kind::Yarn),
        "go.sum" => Some(Kind::GoSum),
        "go.mod" => Some(Kind::GoMod),
        "Gemfile.lock" | "gems.locked" => Some(Kind::Gemfile),
        "composer.lock" => Some(Kind::Composer),
        _ => None,
    }
}

/// Every package in a lockfile, with the versions it is locked at (a package can be there
/// more than once).
pub(crate) type Packages = BTreeMap<String, BTreeSet<String>>;

/// The packages locked in `text`, or why it could not be read (English, from the parser).
pub(crate) fn packages(kind: Kind, text: &str) -> Result<Packages, String> {
    let mut packages = Packages::new();
    let mut add = |name: &str, version: &str| {
        if !name.is_empty() && !version.is_empty() {
            packages
                .entry(name.to_owned())
                .or_default()
                .insert(version.to_owned());
        }
    };
    match kind {
        Kind::TomlPackages => {
            let table: toml::Table = text
                .parse()
                .map_err(|error: toml::de::Error| error.to_string().trim().to_owned())?;
            for package in table
                .get("package")
                .and_then(toml::Value::as_array)
                .into_iter()
                .flatten()
                .filter(|package| !is_local(package))
            {
                let field = |key| package.get(key).and_then(toml::Value::as_str);
                if let (Some(name), Some(version)) = (field("name"), field("version")) {
                    add(name, version);
                }
            }
        }
        Kind::Npm => {
            let json: serde_json::Value =
                serde_json::from_str(text).map_err(|error| error.to_string())?;
            if let Some(entries) = json.get("packages").and_then(|v| v.as_object()) {
                // Lockfile v2 and v3: keyed by install path, "" being the project itself.
                for (path, entry) in entries {
                    let Some(at) = path.rfind("node_modules/") else {
                        continue;
                    };
                    let name = entry
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&path[at + "node_modules/".len()..]);
                    if let Some(version) = entry.get("version").and_then(|v| v.as_str()) {
                        add(name, version);
                    }
                }
            } else if let Some(dependencies) = json.get("dependencies") {
                // Lockfile v1: nested dependencies.
                fn walk(dependencies: &serde_json::Value, add: &mut impl FnMut(&str, &str)) {
                    for (name, entry) in dependencies.as_object().into_iter().flatten() {
                        if let Some(version) = entry.get("version").and_then(|v| v.as_str()) {
                            add(name, version);
                        }
                        if let Some(nested) = entry.get("dependencies") {
                            walk(nested, add);
                        }
                    }
                }
                walk(dependencies, &mut add);
            }
        }
        Kind::Bun => {
            let json: serde_json::Value = serde_json::from_str(&without_trailing_commas(text))
                .map_err(|error| error.to_string())?;
            // `"key": ["name@version", registry, info, integrity]`, the key being the
            // install path (`parent/name` for a nested copy).
            for entry in json
                .get("packages")
                .and_then(|v| v.as_object())
                .into_iter()
                .flat_map(|packages| packages.values())
            {
                let Some(spec) = entry.get(0).and_then(|v| v.as_str()) else {
                    continue;
                };
                let (name, version) = package_and_range(spec);
                // Workspace and linked packages: `app@workspace:packages/app`.
                if !version.contains(':') {
                    add(name, version);
                }
            }
        }
        Kind::Composer => {
            let json: serde_json::Value =
                serde_json::from_str(text).map_err(|error| error.to_string())?;
            for list in ["packages", "packages-dev"] {
                for package in json
                    .get(list)
                    .and_then(|v| v.as_array())
                    .into_iter()
                    .flatten()
                {
                    let field = |key| package.get(key).and_then(|v| v.as_str());
                    if let (Some(name), Some(version)) = (field("name"), field("version")) {
                        add(name, version);
                    }
                }
            }
        }
        Kind::Pnpm => {
            let documents =
                yaml_rust2::YamlLoader::load_from_str(text).map_err(|error| error.to_string())?;
            let packages = documents.first().map(|document| &document["packages"]);
            for key in packages
                .and_then(|packages| packages.as_hash())
                .into_iter()
                .flat_map(|hash| hash.keys())
                .filter_map(|key| key.as_str())
            {
                if let Some((name, version)) = pnpm_key(key) {
                    add(name, version);
                }
            }
        }
        Kind::Yarn => {
            let mut name: Option<String> = None;
            for line in text.lines() {
                if line.starts_with('#') || line.trim().is_empty() {
                    continue;
                }
                if !line.starts_with(' ') {
                    // `"left-pad@^1.0.0", left-pad@~1.1:` or `"left-pad@npm:^1.0.0":`
                    let first = line.trim_end_matches(':').split(", ").next().unwrap_or("");
                    let first = first.trim_matches('"');
                    name = (first != "__metadata")
                        .then(|| package_and_range(first).0.to_owned())
                        .filter(|name| !name.is_empty());
                    continue;
                }
                let trimmed = line.trim_start();
                if line.len() - trimmed.len() != 2 {
                    continue;
                }
                let version = trimmed
                    .strip_prefix("version: ")
                    .or_else(|| trimmed.strip_prefix("version "));
                if let (Some(name), Some(version)) = (&name, version) {
                    add(name, version.trim().trim_matches('"'));
                }
            }
        }
        Kind::GoMod => {
            for (module, version, _) in go_requirements(text) {
                add(module, version);
            }
        }
        Kind::GoSum => {
            for line in text.lines() {
                let mut fields = line.split_whitespace();
                if let (Some(module), Some(version)) = (fields.next(), fields.next()) {
                    add(module, version.trim_end_matches("/go.mod"));
                }
            }
        }
        Kind::Gemfile => {
            let mut in_specs = false;
            for line in text.lines() {
                if !line.starts_with(' ') {
                    in_specs = false;
                } else if line.trim() == "specs:" {
                    in_specs = true;
                } else if in_specs && line.starts_with("    ") && !line.starts_with("     ") {
                    // `    rails (7.1.3)`, or `    nokogiri (1.16.2-x86_64-linux)`.
                    if let Some((name, version)) = line.trim().split_once(" (") {
                        add(name, version.trim_end_matches(')'));
                    }
                }
            }
        }
    }
    Ok(packages)
}

/// The packages the project itself depends on (not only through other packages), where
/// the lockfile says so: npm and pnpm list them for the project, Cargo for the workspace
/// members, go.mod marks the others `// indirect`. Empty when the file cannot tell.
pub(crate) fn direct(kind: Kind, text: &str) -> BTreeSet<String> {
    let mut direct = BTreeSet::new();
    let keys = |value: Option<&serde_json::Value>, direct: &mut BTreeSet<String>| {
        direct.extend(
            value
                .and_then(|v| v.as_object())
                .into_iter()
                .flatten()
                .map(|(k, _)| k.clone()),
        );
    };
    match kind {
        Kind::Npm => {
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(text) {
                let root = json.get("packages").and_then(|packages| packages.get(""));
                for list in [
                    "dependencies",
                    "devDependencies",
                    "optionalDependencies",
                    "peerDependencies",
                ] {
                    keys(root.and_then(|root| root.get(list)), &mut direct);
                }
            }
        }
        Kind::Bun => {
            if let Ok(json) =
                serde_json::from_str::<serde_json::Value>(&without_trailing_commas(text))
            {
                for workspace in json
                    .get("workspaces")
                    .and_then(|v| v.as_object())
                    .into_iter()
                    .flat_map(|workspaces| workspaces.values())
                {
                    for list in [
                        "dependencies",
                        "devDependencies",
                        "optionalDependencies",
                        "peerDependencies",
                    ] {
                        keys(workspace.get(list), &mut direct);
                    }
                }
            }
        }
        Kind::Pnpm => {
            let Ok(documents) = yaml_rust2::YamlLoader::load_from_str(text) else {
                return direct;
            };
            let Some(document) = documents.first() else {
                return direct;
            };
            let lists = ["dependencies", "devDependencies", "optionalDependencies"];
            let mut add = |section: &yaml_rust2::Yaml| {
                for list in lists {
                    direct.extend(
                        section[list]
                            .as_hash()
                            .into_iter()
                            .flat_map(|hash| hash.keys())
                            .filter_map(|key| key.as_str().map(str::to_owned)),
                    );
                }
            };
            match document["importers"].as_hash() {
                Some(importers) => importers.values().for_each(&mut add),
                None => add(document),
            }
        }
        Kind::TomlPackages => {
            let Ok(table) = text.parse::<toml::Table>() else {
                return direct;
            };
            // Packages without a source are the workspace's own.
            for package in table
                .get("package")
                .and_then(toml::Value::as_array)
                .into_iter()
                .flatten()
                .filter(|package| package.get("source").is_none())
            {
                direct.extend(
                    package
                        .get("dependencies")
                        .and_then(toml::Value::as_array)
                        .into_iter()
                        .flatten()
                        .filter_map(toml::Value::as_str)
                        .filter_map(|dependency| dependency.split(' ').next())
                        .map(str::to_owned),
                );
            }
        }
        Kind::GoMod => {
            direct.extend(
                go_requirements(text)
                    .into_iter()
                    .filter(|(_, _, indirect)| !indirect)
                    .map(|(module, _, _)| module.to_owned()),
            );
        }
        Kind::Yarn | Kind::GoSum | Kind::Gemfile | Kind::Composer => {}
    }
    direct
}

/// Whether a `[[package]]` of a TOML lockfile is part of the project rather than a
/// dependency: in Cargo.lock one without a source (a workspace member or a path
/// dependency), in uv.lock an editable or virtual one. poetry.lock lists only
/// dependencies.
fn is_local(package: &toml::Value) -> bool {
    match package.get("source") {
        // Cargo gives every registry and git package a source; poetry gives none, but
        // describes each package and lists its files.
        None => package.get("files").is_none() && package.get("description").is_none(),
        Some(toml::Value::Table(source)) => {
            source.contains_key("editable") || source.contains_key("virtual")
        }
        Some(_) => false,
    }
}

/// `text` (JSON with trailing commas, as bun.lock is written) without the commas before
/// a closing bracket, so a JSON parser takes it.
fn without_trailing_commas(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_string = false;
    let mut escaped = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => {
                in_string = true;
                out.push(c);
            }
            ',' => {
                let rest = chars.clone().find(|c| !c.is_whitespace());
                if !matches!(rest, Some('}' | ']')) {
                    out.push(c);
                }
            }
            c => out.push(c),
        }
    }
    out
}

/// The `require` lines of a go.mod: module, version, and whether it is `// indirect`.
fn go_requirements(text: &str) -> Vec<(&str, &str, bool)> {
    let mut out = Vec::new();
    let mut in_block = false;
    for line in text.lines() {
        let line = line.trim();
        let entry = if in_block {
            if line == ")" {
                in_block = false;
                continue;
            }
            line
        } else if line == "require (" {
            in_block = true;
            continue;
        } else if let Some(rest) = line.strip_prefix("require ") {
            rest
        } else {
            continue;
        };
        let (requirement, comment) = entry.split_once("//").unwrap_or((entry, ""));
        let mut fields = requirement.split_whitespace();
        if let (Some(module), Some(version)) = (fields.next(), fields.next()) {
            out.push((module, version, comment.trim() == "indirect"));
        }
    }
    out
}

/// A yarn or npm spec split into the package and the rest: `@types/node@^20` gives
/// `@types/node` and `^20`.
fn package_and_range(spec: &str) -> (&str, &str) {
    match spec[1.min(spec.len())..].find('@') {
        Some(at) => (&spec[..at + 1], &spec[at + 2..]),
        None => (spec, ""),
    }
}

/// A pnpm package key as name and version: `/lodash@4.17.21`, `lodash@4.17.21(peer@1)`,
/// `@babel/core@7.24.0` (lockfile 6 and 9), or `/lodash/4.17.21` (lockfile 5).
fn pnpm_key(key: &str) -> Option<(&str, &str)> {
    let key = key.strip_prefix('/').unwrap_or(key);
    let key = key.split('(').next().unwrap_or(key);
    let (name, version) = package_and_range(key);
    if !version.is_empty() {
        return Some((name, version));
    }
    // Lockfile 5: the version is the last path part.
    let (name, version) = key.rsplit_once('/')?;
    version
        .starts_with(|c: char| c.is_ascii_digit())
        .then_some((name, version))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PackageChange {
    Added {
        name: String,
        version: String,
    },
    Removed {
        name: String,
        version: String,
    },
    Upgraded {
        name: String,
        old: String,
        new: String,
    },
    Downgraded {
        name: String,
        old: String,
        new: String,
    },
}

impl PackageChange {
    pub(crate) fn name(&self) -> &str {
        match self {
            PackageChange::Added { name, .. }
            | PackageChange::Removed { name, .. }
            | PackageChange::Upgraded { name, .. }
            | PackageChange::Downgraded { name, .. } => name,
        }
    }
}

/// What changed from the packages in `old` to those in `new`, by name. A package locked
/// at one version on each side was upgraded or downgraded; with more versions, the ones
/// that are left are paired up in order and the rest added or removed.
pub(crate) fn changes(old: &Packages, new: &Packages) -> Vec<PackageChange> {
    let empty = BTreeSet::new();
    let names: BTreeSet<&String> = old.keys().chain(new.keys()).collect();
    let mut out = Vec::new();
    for name in names {
        let before = old.get(name).unwrap_or(&empty);
        let after = new.get(name).unwrap_or(&empty);
        let mut gone: Vec<&String> = before.difference(after).collect();
        let mut came: Vec<&String> = after.difference(before).collect();
        gone.sort_by(|a, b| compare_versions(a, b));
        came.sort_by(|a, b| compare_versions(a, b));
        let paired = gone.len().min(came.len());
        for (old, new) in gone.iter().zip(&came) {
            let (old, new) = ((*old).clone(), (*new).clone());
            out.push(if compare_versions(&new, &old) == Ordering::Less {
                PackageChange::Downgraded {
                    name: name.clone(),
                    old,
                    new,
                }
            } else {
                PackageChange::Upgraded {
                    name: name.clone(),
                    old,
                    new,
                }
            });
        }
        out.extend(gone[paired..].iter().map(|version| PackageChange::Removed {
            name: name.clone(),
            version: (*version).clone(),
        }));
        out.extend(came[paired..].iter().map(|version| PackageChange::Added {
            name: name.clone(),
            version: (*version).clone(),
        }));
    }
    out
}

/// Orders versions the way people read them: numbers as numbers (`1.10` after `1.9`), a
/// pre-release (`1.0.0-beta`) before its release.
pub(crate) fn compare_versions(a: &str, b: &str) -> Ordering {
    let a = a.trim_start_matches('v');
    let b = b.trim_start_matches('v');
    let (a_main, a_pre) = a.split_once(['-', '+']).unwrap_or((a, ""));
    let (b_main, b_pre) = b.split_once(['-', '+']).unwrap_or((b, ""));
    let parts = |text: &str| -> Vec<u64> {
        text.split(|c: char| !c.is_ascii_digit())
            .filter(|part| !part.is_empty())
            .map(|part| part.parse().unwrap_or(u64::MAX))
            .collect()
    };
    parts(a_main)
        .cmp(&parts(b_main))
        .then_with(|| match (a_pre.is_empty(), b_pre.is_empty()) {
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            _ => a_pre.cmp(b_pre),
        })
}

/// Whether going from `old` to `new` changes the first number that matters for
/// compatibility (`1.x` to `2.x`, or `0.4` to `0.5`): a breaking upgrade by semver.
pub(crate) fn is_major(old: &str, new: &str) -> bool {
    let numbers = |text: &str| -> Vec<u64> {
        text.trim_start_matches('v')
            .split(['-', '+'])
            .next()
            .unwrap_or("")
            .split('.')
            .map(|part| part.parse().unwrap_or(0))
            .collect()
    };
    let (old, new) = (numbers(old), numbers(new));
    let significant = |numbers: &[u64]| -> (u64, u64) {
        match numbers {
            [0, minor, ..] => (0, *minor + 1),
            [major, ..] => (*major, 0),
            [] => (0, 0),
        }
    };
    significant(&old) != significant(&new)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(kind: Kind, old: &str, new: &str) -> Vec<String> {
        let old = packages(kind, old).unwrap();
        let new = packages(kind, new).unwrap();
        changes(&old, &new)
            .into_iter()
            .map(|change| match change {
                PackageChange::Added { name, version } => format!("+ {name} {version}"),
                PackageChange::Removed { name, version } => format!("- {name} {version}"),
                PackageChange::Upgraded { name, old, new } => format!("↑ {name} {old} {new}"),
                PackageChange::Downgraded { name, old, new } => format!("↓ {name} {old} {new}"),
            })
            .collect()
    }

    #[test]
    fn kinds_by_name() {
        assert_eq!(kind("Cargo.lock"), Some(Kind::TomlPackages));
        assert_eq!(kind("web/package-lock.json"), Some(Kind::Npm));
        assert_eq!(kind("package.json"), None);
        assert_eq!(kind("go.sum"), Some(Kind::GoSum));
    }

    #[test]
    fn cargo_lock() {
        let old = r#"
version = 4

[[package]]
name = "app"
version = "0.1.0"

[[package]]
name = "serde"
version = "1.0.200"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "syn"
version = "1.0.109"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "syn"
version = "2.0.60"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "old-crate"
version = "0.3.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
"#;
        let new = r#"
version = 4

[[package]]
name = "app"
version = "0.1.0"

[[package]]
name = "serde"
version = "1.0.210"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "syn"
version = "2.0.77"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "toml"
version = "0.8.19"
source = "registry+https://github.com/rust-lang/crates.io-index"
"#;
        assert_eq!(
            listed(Kind::TomlPackages, old, new),
            [
                "- old-crate 0.3.0",
                "↑ serde 1.0.200 1.0.210",
                "↑ syn 1.0.109 2.0.77",
                "- syn 2.0.60",
                "+ toml 0.8.19",
            ]
        );
    }

    #[test]
    fn npm_lockfiles() {
        let old = r#"{"lockfileVersion": 3, "packages": {
            "": {"name": "app"},
            "node_modules/react": {"version": "18.3.1"},
            "node_modules/@types/node": {"version": "20.11.0"},
            "node_modules/a/node_modules/ms": {"version": "2.0.0"}
        }}"#;
        let new = r#"{"lockfileVersion": 3, "packages": {
            "": {"name": "app"},
            "node_modules/react": {"version": "19.0.0"},
            "node_modules/@types/node": {"version": "20.10.0"},
            "node_modules/a/node_modules/ms": {"version": "2.0.0"},
            "node_modules/ms": {"version": "2.1.3"}
        }}"#;
        assert_eq!(
            listed(Kind::Npm, old, new),
            [
                "↓ @types/node 20.11.0 20.10.0",
                "+ ms 2.1.3",
                "↑ react 18.3.1 19.0.0"
            ]
        );
        let v1 = r#"{"lockfileVersion": 1, "dependencies": {
            "a": {"version": "1.0.0", "dependencies": {"b": {"version": "2.0.0"}}}
        }}"#;
        let packages = packages(Kind::Npm, v1).unwrap();
        assert_eq!(packages.len(), 2);
    }

    #[test]
    fn bun_lock() {
        let old = r#"{
  "lockfileVersion": 1,
  "workspaces": {
    "": {
      "name": "app",
      "dependencies": { "react": "^18.3.1", },
    },
  },
  "packages": {
    "react": ["react@18.3.1", "", { "dependencies": { "loose-envify": "^1.1.0" } }, "sha512-a"],
    "loose-envify": ["loose-envify@1.4.0", "", {}, "sha512-b"],
    "app": ["app@workspace:.", {}],
  }
}"#;
        let new = r#"{
  "lockfileVersion": 1,
  "workspaces": {
    "": {
      "name": "app",
      "dependencies": { "react": "^19.0.0", },
      "devDependencies": { "@types/react": "^19", },
    },
  },
  "packages": {
    "react": ["react@19.0.0", "", {}, "sha512-c"],
    "@types/react": ["@types/react@19.0.1", "", {}, "sha512-d"],
    "a/csstype": ["csstype@3.1.3", "", {}, "sha512-e, with a comma,]"],
  }
}"#;
        assert_eq!(
            listed(Kind::Bun, old, new),
            [
                "+ @types/react 19.0.1",
                "+ csstype 3.1.3",
                "- loose-envify 1.4.0",
                "↑ react 18.3.1 19.0.0",
            ]
        );
        assert_eq!(
            direct(Kind::Bun, new).into_iter().collect::<Vec<_>>(),
            ["@types/react", "react"]
        );
    }

    #[test]
    fn pnpm_keys() {
        assert_eq!(pnpm_key("/lodash@4.17.21"), Some(("lodash", "4.17.21")));
        assert_eq!(
            pnpm_key("@babel/core@7.24.0(supports-color@8.1.1)"),
            Some(("@babel/core", "7.24.0"))
        );
        assert_eq!(pnpm_key("/lodash/4.17.21"), Some(("lodash", "4.17.21")));
        assert_eq!(pnpm_key("/@scope/pkg/1.0.0"), Some(("@scope/pkg", "1.0.0")));
        let text = "lockfileVersion: '9.0'\npackages:\n  react@19.0.0:\n    resolution: {integrity: x}\n  '@types/node@20.10.0':\n    resolution: {integrity: y}\n";
        let found = packages(Kind::Pnpm, text).unwrap();
        assert_eq!(found.keys().collect::<Vec<_>>(), ["@types/node", "react"]);
    }

    #[test]
    fn yarn_lockfiles() {
        let classic = "# yarn lockfile v1\n\n\"@babel/code-frame@^7.0.0\", \"@babel/code-frame@^7.10.4\":\n  version \"7.24.2\"\n  resolved \"https://x\"\n  dependencies:\n    version \"9.9.9\"\n\nleft-pad@^1.3.0:\n  version \"1.3.0\"\n";
        let found = packages(Kind::Yarn, classic).unwrap();
        assert_eq!(
            found["@babel/code-frame"].iter().collect::<Vec<_>>(),
            ["7.24.2"]
        );
        assert_eq!(found["left-pad"].iter().collect::<Vec<_>>(), ["1.3.0"]);
        let berry = "__metadata:\n  version: 8\n\n\"react@npm:^19.0.0\":\n  version: 19.0.0\n  resolution: \"react@npm:19.0.0\"\n";
        let found = packages(Kind::Yarn, berry).unwrap();
        assert_eq!(found.keys().collect::<Vec<_>>(), ["react"]);
    }

    #[test]
    fn go_sum_and_gemfile() {
        let sum = "github.com/pkg/errors v0.9.1 h1:x=\ngithub.com/pkg/errors v0.9.1/go.mod h1:y=\n";
        let found = packages(Kind::GoSum, sum).unwrap();
        assert_eq!(found["github.com/pkg/errors"].len(), 1);
        let gems = "GEM\n  remote: https://rubygems.org/\n  specs:\n    rails (7.1.3)\n      actionpack (= 7.1.3)\n    rack (3.0.9)\n\nPLATFORMS\n  ruby\n";
        let found = packages(Kind::Gemfile, gems).unwrap();
        assert_eq!(found.keys().collect::<Vec<_>>(), ["rack", "rails"]);
    }

    #[test]
    fn direct_dependencies() {
        let npm = r#"{"lockfileVersion": 3, "packages": {
            "": {"name": "app", "dependencies": {"react": "^19"}, "devDependencies": {"vite": "^6"}},
            "node_modules/react": {"version": "19.0.0"},
            "node_modules/esbuild": {"version": "0.24.0"}
        }}"#;
        assert_eq!(
            direct(Kind::Npm, npm).into_iter().collect::<Vec<_>>(),
            ["react", "vite"]
        );
        let cargo = "[[package]]\nname = \"app\"\nversion = \"0.1.0\"\ndependencies = [\"serde\", \"syn 2.0.77\"]\n\n[[package]]\nname = \"serde\"\nversion = \"1.0.0\"\nsource = \"registry+https://x\"\ndependencies = [\"serde_derive\"]\n";
        assert_eq!(
            direct(Kind::TomlPackages, cargo)
                .into_iter()
                .collect::<Vec<_>>(),
            ["serde", "syn"]
        );
        let pnpm = "lockfileVersion: '9.0'\nimporters:\n  .:\n    dependencies:\n      react:\n        specifier: ^19\n        version: 19.0.0\n";
        assert_eq!(
            direct(Kind::Pnpm, pnpm).into_iter().collect::<Vec<_>>(),
            ["react"]
        );
        let gomod = "module x\n\ngo 1.22\n\nrequire github.com/a/b v1.0.0\n\nrequire (\n\tgithub.com/google/uuid v1.6.0 // indirect\n\tgolang.org/x/text v0.21.0\n)\n";
        assert_eq!(
            listed(
                Kind::GoMod,
                "require github.com/google/uuid v1.5.0 // indirect\n",
                gomod
            ),
            [
                "+ github.com/a/b v1.0.0",
                "↑ github.com/google/uuid v1.5.0 v1.6.0",
                "+ golang.org/x/text v0.21.0"
            ]
        );
        assert_eq!(
            direct(Kind::GoMod, gomod).into_iter().collect::<Vec<_>>(),
            ["github.com/a/b", "golang.org/x/text"]
        );
    }

    #[test]
    fn versions_compare_by_number() {
        assert_eq!(compare_versions("1.10.0", "1.9.0"), Ordering::Greater);
        assert_eq!(compare_versions("v1.2.0", "1.2.0"), Ordering::Equal);
        assert_eq!(compare_versions("1.0.0-beta.2", "1.0.0"), Ordering::Less);
        assert!(is_major("1.9.0", "2.0.0"));
        assert!(is_major("0.4.3", "0.5.0"));
        assert!(!is_major("0.4.3", "0.4.9"));
        assert!(!is_major("18.3.0", "18.3.1"));
    }
}
