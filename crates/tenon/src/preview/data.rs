//! Data files (JSON, YAML, TOML) compared key by key: both versions are parsed into one
//! value tree and [`changes`] lists what was added, removed or changed under which path,
//! so a reordered or reformatted file shows only what its data changed.

use std::collections::HashMap;
use std::fmt::{self, Write as _};
use std::hash::Hash;

/// The largest version that is parsed.
pub(crate) const MAX_PARSED_BYTES: usize = 8 * 1024 * 1024;

/// The most changes listed; a file with more is cut there.
pub(crate) const MAX_CHANGES: usize = 5_000;
/// Changed values longer than this, in characters, may leave out what they begin with.
const LONG_VALUE: usize = 80;
/// How much of an equal beginning is shown before the first difference, in characters.
const SAME_BEFORE: usize = 24;

/// Arrays longer than this (both sides multiplied) are compared item by item at the same
/// index instead of being matched up.
const MAX_MATCHED_ITEMS: usize = 1_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    Json,
    Yaml,
    Toml,
}

/// The data format of `path`, by its extension.
pub(crate) fn format(path: &str) -> Option<Format> {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let (_, extension) = name.rsplit_once('.')?;
    match extension.to_ascii_lowercase().as_str() {
        "json" | "geojson" | "webmanifest" => Some(Format::Json),
        "yaml" | "yml" => Some(Format::Yaml),
        "toml" => Some(Format::Toml),
        _ => None,
    }
}

/// A parsed value. Numbers keep their text, so `1.0` and `1.00` stay apart only when the
/// format reads them differently.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Value {
    Null,
    Bool(bool),
    Number(String),
    String(String),
    /// A TOML date or time.
    Date(String),
    Array(Vec<Value>),
    /// Keys in the file's order.
    Object(Vec<(String, Value)>),
}

/// Why a version could not be read, in the parser's (English) words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ParseError(pub(crate) String);

/// `text` read as `format`.
pub(crate) fn parse(format: Format, text: &str) -> Result<Value, ParseError> {
    match format {
        Format::Json => serde_json::from_str::<serde_json::Value>(text)
            .map(from_json)
            .map_err(|error| ParseError(error.to_string())),
        Format::Toml => text
            .parse::<toml::Table>()
            .map(|table| from_toml(toml::Value::Table(table)))
            .map_err(|error| ParseError(error.to_string().trim().to_owned())),
        Format::Yaml => {
            let mut documents = yaml_rust2::YamlLoader::load_from_str(text)
                .map_err(|error| ParseError(error.to_string()))?;
            Ok(match documents.len() {
                0 => Value::Null,
                1 => from_yaml(documents.remove(0)),
                _ => Value::Array(documents.into_iter().map(from_yaml).collect()),
            })
        }
    }
}

fn from_json(value: serde_json::Value) -> Value {
    match value {
        serde_json::Value::Null => Value::Null,
        serde_json::Value::Bool(value) => Value::Bool(value),
        serde_json::Value::Number(number) => Value::Number(number.to_string()),
        serde_json::Value::String(text) => Value::String(text),
        serde_json::Value::Array(items) => Value::Array(items.into_iter().map(from_json).collect()),
        serde_json::Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(key, value)| (key, from_json(value)))
                .collect(),
        ),
    }
}

fn from_toml(value: toml::Value) -> Value {
    match value {
        toml::Value::String(text) => Value::String(text),
        toml::Value::Integer(number) => Value::Number(number.to_string()),
        toml::Value::Float(number) => Value::Number(number.to_string()),
        toml::Value::Boolean(value) => Value::Bool(value),
        toml::Value::Datetime(date) => Value::Date(date.to_string()),
        toml::Value::Array(items) => Value::Array(items.into_iter().map(from_toml).collect()),
        toml::Value::Table(table) => Value::Object(
            table
                .into_iter()
                .map(|(key, value)| (key, from_toml(value)))
                .collect(),
        ),
    }
}

fn from_yaml(value: yaml_rust2::Yaml) -> Value {
    use yaml_rust2::Yaml;
    match value {
        Yaml::Null | Yaml::BadValue | Yaml::Alias(_) => Value::Null,
        Yaml::Boolean(value) => Value::Bool(value),
        Yaml::Integer(number) => Value::Number(number.to_string()),
        Yaml::Real(number) => Value::Number(number),
        Yaml::String(text) => Value::String(text),
        Yaml::Array(items) => Value::Array(items.into_iter().map(from_yaml).collect()),
        Yaml::Hash(map) => Value::Object(
            map.into_iter()
                .map(|(key, value)| (yaml_key(key), from_yaml(value)))
                .collect(),
        ),
    }
}

/// A YAML mapping key as text (YAML allows any value as a key).
fn yaml_key(key: yaml_rust2::Yaml) -> String {
    match from_yaml(key) {
        Value::String(text) | Value::Number(text) | Value::Date(text) => text,
        Value::Bool(value) => value.to_string(),
        Value::Null => "~".to_owned(),
        other => other.summary(80),
    }
}

/// One step of a [`Path`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Segment {
    Key(String),
    Index(usize),
}

/// Where a value sits: `package.version`, `dependencies[2].name`, `"a.b".c`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Path(pub(crate) Vec<Segment>);

impl Path {
    fn with(&self, segment: Segment) -> Path {
        let mut segments = self.0.clone();
        segments.push(segment);
        Path(segments)
    }
}

impl fmt::Display for Path {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            return f.write_str("(root)");
        }
        for (position, segment) in self.0.iter().enumerate() {
            match segment {
                Segment::Index(index) => write!(f, "[{index}]")?,
                Segment::Key(key) => {
                    if position > 0 {
                        f.write_char('.')?;
                    }
                    let plain = !key.is_empty()
                        && key
                            .chars()
                            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '$' | '@'));
                    if plain {
                        f.write_str(key)?;
                    } else {
                        write!(f, "{key:?}")?;
                    }
                }
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Change {
    Added { path: Path, value: Value },
    Removed { path: Path, value: Value },
    Changed { path: Path, old: Value, new: Value },
}

impl Change {
    pub(crate) fn path(&self) -> &Path {
        match self {
            Change::Added { path, .. }
            | Change::Removed { path, .. }
            | Change::Changed { path, .. } => path,
        }
    }
}

/// What changed from `old` to `new`, in the order of the new version (removed keys where
/// they used to be). Objects are compared by key, so moving a key is no change; arrays are
/// matched up so that an inserted item does not change every item after it. At most
/// [`MAX_CHANGES`] are listed.
pub(crate) fn changes(old: &Value, new: &Value) -> Vec<Change> {
    let mut out = Vec::new();
    compare(&Path::default(), old, new, &mut out);
    out.truncate(MAX_CHANGES);
    out
}

fn compare(path: &Path, old: &Value, new: &Value, out: &mut Vec<Change>) {
    if out.len() >= MAX_CHANGES || old == new {
        return;
    }
    match (old, new) {
        (Value::Object(old), Value::Object(new)) => compare_objects(path, old, new, out),
        (Value::Array(old), Value::Array(new)) => compare_arrays(path, old, new, out),
        _ => out.push(Change::Changed {
            path: path.clone(),
            old: old.clone(),
            new: new.clone(),
        }),
    }
}

fn compare_objects(
    path: &Path,
    old: &[(String, Value)],
    new: &[(String, Value)],
    out: &mut Vec<Change>,
) {
    let old_index: std::collections::HashMap<&str, usize> = old
        .iter()
        .enumerate()
        .map(|(index, (key, _))| (key.as_str(), index))
        .collect();
    let in_new: std::collections::HashSet<&str> = new.iter().map(|(key, _)| key.as_str()).collect();
    // Removed keys come before the next key that both versions have, so they appear
    // where they were.
    let mut removed = old
        .iter()
        .enumerate()
        .filter(|(_, (key, _))| !in_new.contains(key.as_str()))
        .peekable();
    for (key, value) in new {
        match old_index.get(key.as_str()) {
            Some(&index) => {
                while let Some((_, (gone, gone_value))) =
                    removed.next_if(|(position, _)| *position < index)
                {
                    out.push(Change::Removed {
                        path: path.with(Segment::Key(gone.clone())),
                        value: gone_value.clone(),
                    });
                }
                compare(
                    &path.with(Segment::Key(key.clone())),
                    &old[index].1,
                    value,
                    out,
                );
            }
            None => out.push(Change::Added {
                path: path.with(Segment::Key(key.clone())),
                value: value.clone(),
            }),
        }
    }
    for (_, (gone, value)) in removed {
        out.push(Change::Removed {
            path: path.with(Segment::Key(gone.clone())),
            value: value.clone(),
        });
    }
}

fn compare_arrays(path: &Path, old: &[Value], new: &[Value], out: &mut Vec<Change>) {
    let mut emit = |step: Step| match step {
        Step::Same(..) => {}
        Step::Paired(o, n) => compare(&path.with(Segment::Index(n)), &old[o], &new[n], out),
        Step::Removed(o) => out.push(Change::Removed {
            path: path.with(Segment::Index(o)),
            value: old[o].clone(),
        }),
        Step::Added(n) => out.push(Change::Added {
            path: path.with(Segment::Index(n)),
            value: new[n].clone(),
        }),
    };
    for step in align(old, new) {
        emit(step);
    }
}

/// One step of an alignment between two sequences: indices into old and new.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Same(usize, usize),
    /// Differs, but sits where the other one sat: compared as a change.
    Paired(usize, usize),
    Removed(usize),
    Added(usize),
}

/// Lines `old` up with `new`: equal items are matched along their longest common
/// subsequence, and the items left between two matches are paired up in order, the rest
/// added or removed. Long sequences are first split at items that occur once on each side
/// (patience diff), so an item inserted into a long table does not change every row after
/// it.
pub(crate) fn align<T: Eq + Hash>(old: &[T], new: &[T]) -> Vec<Step> {
    let mut steps = Vec::with_capacity(old.len().max(new.len()));
    align_into(old, new, 0, 0, &mut steps);
    steps
}

/// [`align`] of `old` and `new`, which start at `o` and `n` of the whole sequences.
fn align_into<T: Eq + Hash>(old: &[T], new: &[T], o: usize, n: usize, steps: &mut Vec<Step>) {
    let prefix = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let suffix = old[prefix..]
        .iter()
        .rev()
        .zip(new[prefix..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    steps.extend((0..prefix).map(|i| Step::Same(o + i, n + i)));
    let (old_mid, new_mid) = (
        &old[prefix..old.len() - suffix],
        &new[prefix..new.len() - suffix],
    );
    let (o_mid, n_mid) = (o + prefix, n + prefix);
    if old_mid.len().saturating_mul(new_mid.len()) <= MAX_MATCHED_ITEMS {
        let matches = common(old_mid, new_mid);
        fill(&matches, old_mid.len(), new_mid.len(), o_mid, n_mid, steps);
    } else {
        let anchors = unique_anchors(old_mid, new_mid);
        if anchors.is_empty() {
            fill(&[], old_mid.len(), new_mid.len(), o_mid, n_mid, steps);
        } else {
            let (mut from_o, mut from_n) = (0, 0);
            for (ao, an) in anchors {
                align_into(
                    &old_mid[from_o..ao],
                    &new_mid[from_n..an],
                    o_mid + from_o,
                    n_mid + from_n,
                    steps,
                );
                steps.push(Step::Same(o_mid + ao, n_mid + an));
                (from_o, from_n) = (ao + 1, an + 1);
            }
            align_into(
                &old_mid[from_o..],
                &new_mid[from_n..],
                o_mid + from_o,
                n_mid + from_n,
                steps,
            );
        }
    }
    let (o_end, n_end) = (o + old.len() - suffix, n + new.len() - suffix);
    steps.extend((0..suffix).map(|i| Step::Same(o_end + i, n_end + i)));
}

/// Steps for `old_len` and `new_len` items (from `o` and `n`) matched at `matches`: the
/// items between two matches are paired up in order, the rest removed or added.
fn fill(
    matches: &[(usize, usize)],
    old_len: usize,
    new_len: usize,
    o: usize,
    n: usize,
    steps: &mut Vec<Step>,
) {
    let (mut i, mut j) = (0, 0);
    let gap = |steps: &mut Vec<Step>, i_end: usize, j_end: usize, i: &mut usize, j: &mut usize| {
        while *i < i_end && *j < j_end {
            steps.push(Step::Paired(o + *i, n + *j));
            *i += 1;
            *j += 1;
        }
        steps.extend((*i..i_end).map(|i| Step::Removed(o + i)));
        steps.extend((*j..j_end).map(|j| Step::Added(n + j)));
        (*i, *j) = (i_end, j_end);
    };
    for &(mi, mj) in matches {
        gap(steps, mi, mj, &mut i, &mut j);
        steps.push(Step::Same(o + mi, n + mj));
        (i, j) = (mi + 1, mj + 1);
    }
    gap(steps, old_len, new_len, &mut i, &mut j);
}

/// The items found exactly once in `old` and once in `new`, as index pairs, keeping the
/// longest run that is in the same order on both sides.
fn unique_anchors<T: Eq + Hash>(old: &[T], new: &[T]) -> Vec<(usize, usize)> {
    // For each item: how often it occurs in old and new, and where.
    let mut seen: HashMap<&T, (u32, usize, u32, usize)> = HashMap::new();
    for (index, item) in old.iter().enumerate() {
        let entry = seen.entry(item).or_insert((0, index, 0, 0));
        entry.0 += 1;
    }
    for (index, item) in new.iter().enumerate() {
        if let Some(entry) = seen.get_mut(item) {
            entry.2 += 1;
            entry.3 = index;
        }
    }
    let mut pairs: Vec<(usize, usize)> = seen
        .into_values()
        .filter(|&(in_old, _, in_new, _)| in_old == 1 && in_new == 1)
        .map(|(_, o, _, n)| (o, n))
        .collect();
    pairs.sort_unstable();
    // The longest increasing run of new indices (patience sorting).
    let mut tails: Vec<usize> = Vec::new(); // indices into pairs
    let mut previous = vec![usize::MAX; pairs.len()];
    for (index, &(_, n)) in pairs.iter().enumerate() {
        let place = tails.partition_point(|&tail| pairs[tail].1 < n);
        if place > 0 {
            previous[index] = tails[place - 1];
        }
        if place == tails.len() {
            tails.push(index);
        } else {
            tails[place] = index;
        }
    }
    let mut run = Vec::with_capacity(tails.len());
    let mut at = tails.last().copied().unwrap_or(usize::MAX);
    while at != usize::MAX {
        run.push(pairs[at]);
        at = previous[at];
    }
    run.reverse();
    run
}

/// The longest common subsequence of `old` and `new`, as matched index pairs.
fn common<T: Eq>(old: &[T], new: &[T]) -> Vec<(usize, usize)> {
    let width = new.len() + 1;
    let mut lengths = vec![0u32; (old.len() + 1) * width];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            lengths[i * width + j] = if old[i] == new[j] {
                lengths[(i + 1) * width + j + 1] + 1
            } else {
                lengths[(i + 1) * width + j].max(lengths[i * width + j + 1])
            };
        }
    }
    let (mut i, mut j, mut pairs) = (0, 0, Vec::new());
    while i < old.len() && j < new.len() {
        if old[i] == new[j] {
            pairs.push((i, j));
            i += 1;
            j += 1;
        } else if lengths[(i + 1) * width + j] >= lengths[i * width + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    pairs
}

/// Both values of a change as [`Value::summary`] shows them. Long ones that begin alike start
/// with `…` shortly before the first difference, which a cut at the end would hide.
pub(crate) fn changed_summaries(old: &Value, new: &Value, limit: usize) -> (String, String) {
    let mut texts = [String::new(), String::new()];
    old.write_summary(&mut texts[0], limit);
    new.write_summary(&mut texts[1], limit);
    let same = texts[0]
        .chars()
        .zip(texts[1].chars())
        .take_while(|(old, new)| old == new)
        .count();
    let long = texts.iter().any(|text| text.chars().count() > LONG_VALUE);
    if long && same > 2 * SAME_BEFORE {
        // An escape such as `\n` stays whole.
        let mut start = same - SAME_BEFORE;
        if texts[0].chars().nth(start - 1) == Some('\\') {
            start -= 1;
        }
        for text in &mut texts {
            *text = std::iter::once('…')
                .chain(text.chars().skip(start))
                .collect();
        }
    }
    let [old, new] = texts;
    (cut(old, limit), cut(new, limit))
}

/// `text` with at most `limit` characters, the last one `…` when it was longer.
fn cut(text: String, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text;
    }
    let mut out: String = text.chars().take(limit.saturating_sub(1)).collect();
    out.push('…');
    out
}

impl Value {
    /// The value on one line, at most `limit` characters: strings quoted, so `1` and
    /// `"1"` look different; long values end in `…`.
    pub(crate) fn summary(&self, limit: usize) -> String {
        let mut out = String::new();
        self.write_summary(&mut out, limit);
        cut(out, limit)
    }

    fn write_summary(&self, out: &mut String, limit: usize) {
        if out.len() > limit * 4 {
            return;
        }
        match self {
            Value::Null => out.push_str("null"),
            Value::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
            Value::Number(text) | Value::Date(text) => out.push_str(text),
            Value::String(text) => {
                let _ = write!(out, "{text:?}");
            }
            Value::Array(items) => {
                out.push('[');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push_str(", ");
                    }
                    item.write_summary(out, limit);
                    if out.len() > limit * 4 {
                        break;
                    }
                }
                out.push(']');
            }
            Value::Object(entries) => {
                out.push('{');
                for (index, (key, value)) in entries.iter().enumerate() {
                    out.push_str(if index > 0 { ", " } else { " " });
                    let _ = write!(out, "{}: ", Path(vec![Segment::Key(key.clone())]));
                    value.write_summary(out, limit);
                    if out.len() > limit * 4 {
                        break;
                    }
                }
                out.push_str(if entries.is_empty() { "}" } else { " }" });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(old: &str, new: &str, format: Format) -> Vec<String> {
        let old = parse(format, old).unwrap();
        let new = parse(format, new).unwrap();
        changes(&old, &new)
            .iter()
            .map(|change| match change {
                Change::Added { path, value } => format!("+ {path} = {}", value.summary(60)),
                Change::Removed { path, value } => format!("- {path} = {}", value.summary(60)),
                Change::Changed { path, old, new } => {
                    format!("~ {path}: {} -> {}", old.summary(60), new.summary(60))
                }
            })
            .collect()
    }

    #[test]
    fn formats_by_extension() {
        assert_eq!(format("a/package.json"), Some(Format::Json));
        assert_eq!(format(".github/ci.YML"), Some(Format::Yaml));
        assert_eq!(format("Cargo.toml"), Some(Format::Toml));
        assert_eq!(format("Cargo.lock"), None);
        assert_eq!(format("json"), None);
    }

    #[test]
    fn json_keys_are_compared_not_lines() {
        let old =
            r#"{"name": "app", "version": "1.0.0", "private": true, "scripts": {"build": "tsc"}}"#;
        let new = r#"{
            "version": "1.1.0",
            "name": "app",
            "scripts": {"build": "tsc -b", "test": "vitest"}
        }"#;
        assert_eq!(
            listed(old, new, Format::Json),
            [
                r#"~ version: "1.0.0" -> "1.1.0""#,
                r#"- private = true"#,
                r#"~ scripts.build: "tsc" -> "tsc -b""#,
                r#"+ scripts.test = "vitest""#,
            ]
        );
    }

    #[test]
    fn an_inserted_item_does_not_shift_the_rest() {
        let old = r#"[{"id": 1}, {"id": 2}, {"id": 3, "on": false}]"#;
        let new = r#"[{"id": 0}, {"id": 1}, {"id": 2}, {"id": 3, "on": true}]"#;
        assert_eq!(
            listed(old, new, Format::Json),
            [r#"+ [0] = { id: 0 }"#, r#"~ [3].on: false -> true"#]
        );
    }

    #[test]
    fn toml_and_yaml() {
        let old = "[package]\nname = \"x\"\nversion = \"0.1.0\"\n\n[dependencies]\nserde = \"1\"\n";
        let new = "[package]\nname = \"x\"\nversion = \"0.2.0\"\nedition = 2024\n\n[dependencies]\nserde = { version = \"1\", features = [\"derive\"] }\n";
        assert_eq!(
            listed(old, new, Format::Toml),
            [
                r#"~ package.version: "0.1.0" -> "0.2.0""#,
                "+ package.edition = 2024",
                r#"~ dependencies.serde: "1" -> { version: "1", features: ["derive"] }"#,
            ]
        );
        let old =
            "on: push\njobs:\n  test:\n    runs-on: ubuntu-latest\n    steps:\n      - run: make\n";
        let new = "on: [push, pull_request]\njobs:\n  test:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v4\n      - run: make\n";
        assert_eq!(
            listed(old, new, Format::Yaml),
            [
                r#"~ on: "push" -> ["push", "pull_request"]"#,
                r#"+ jobs.test.steps[0] = { uses: "actions/checkout@v4" }"#,
            ]
        );
    }

    #[test]
    fn reformatting_is_no_change() {
        let old = r#"{"a":1,"b":[1,2]}"#;
        let new = "{\n  \"b\": [\n    1,\n    2\n  ],\n  \"a\": 1\n}\n";
        assert!(listed(old, new, Format::Json).is_empty());
    }

    #[test]
    fn broken_files_report_why() {
        let error = parse(Format::Json, "{\"a\": }").unwrap_err();
        assert!(error.0.contains("line 1"), "{}", error.0);
        assert!(parse(Format::Toml, "a = ").is_err());
    }

    #[test]
    fn paths_quote_odd_keys() {
        let path = Path(vec![
            Segment::Key("a.b".into()),
            Segment::Index(2),
            Segment::Key("c".into()),
            Segment::Key("with space".into()),
        ]);
        assert_eq!(path.to_string(), r#""a.b"[2].c."with space""#);
        assert_eq!(Path::default().to_string(), "(root)");
    }

    #[test]
    fn alignment_pairs_the_gaps() {
        assert_eq!(
            align(&["a", "b", "x", "d"], &["a", "y", "z", "d", "e"]),
            [
                Step::Same(0, 0),
                Step::Paired(1, 1),
                Step::Paired(2, 2),
                Step::Same(3, 3),
                Step::Added(4),
            ]
        );
        assert_eq!(
            align(&["a", "b"], &["b"]),
            [Step::Removed(0), Step::Same(1, 0)]
        );
    }

    #[test]
    fn long_sequences_are_split_at_unique_items() {
        // Too long for the full match: an insert and an edit far apart.
        let old: Vec<String> = (0..3000).map(|i| format!("row {i}")).collect();
        let mut new = old.clone();
        new[2500] = "row 2500 edited".into();
        new.insert(10, "inserted".into());
        let steps = align(&old, &new);
        let changed: Vec<_> = steps
            .iter()
            .filter(|step| !matches!(step, Step::Same(..)))
            .collect();
        assert_eq!(changed, [&Step::Added(10), &Step::Paired(2500, 2501)]);
    }

    #[test]
    fn summaries_are_cut() {
        let long = Value::String("x".repeat(100));
        let summary = long.summary(10);
        assert_eq!(summary.chars().count(), 10);
        assert!(summary.ends_with('…'));
    }

    #[test]
    fn long_changed_values_start_near_the_difference() {
        let text = |end: &str| Value::String(format!("{}{end}", "same words ".repeat(20)));
        let (old, new) = changed_summaries(&text("tools/build.sh"), &text("tools/ci.sh"), 160);
        assert_eq!(old, "… words same words tools/build.sh\"");
        assert_eq!(new, "… words same words tools/ci.sh\"");

        // Short values, and long ones that differ early, start at their beginning.
        let short = |text: &str| Value::String(text.into());
        assert_eq!(
            changed_summaries(&short("0.14.1"), &short("0.14.2"), 160),
            ("\"0.14.1\"".into(), "\"0.14.2\"".into())
        );
        let (old, new) = changed_summaries(&short("make"), &text("end"), 20);
        assert_eq!(old, "\"make\"");
        assert_eq!(new, "\"same words same wo…");
    }

    #[test]
    fn a_shortened_value_keeps_escapes_whole() {
        let text =
            |end: &str| Value::String(format!("{}\n{}{end}", "a".repeat(80), "b".repeat(23)));
        let (old, _) = changed_summaries(&text("1"), &text("2"), 160);
        assert_eq!(old, format!("…\\n{}1\"", "b".repeat(23)));
    }
}
