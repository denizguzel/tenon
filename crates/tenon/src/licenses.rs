//! The licenses shown from Help > About: Tenon's own (`LICENSE`) and everything it ships
//! (`THIRD_PARTY_LICENSES.md`, written by `scripts/third-party-licenses.py`), read into
//! entries the About dialog lists.

const TENON: &str = include_str!("../../../LICENSE");
const THIRD_PARTY: &str = include_str!("../../../THIRD_PARTY_LICENSES.md");

/// One license as listed: who it covers and its text (empty when only its name is known).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    /// What it covers: "Tenon", a component, or the crates sharing the text.
    pub(crate) covers: String,
    /// A line under it: what the component is, or the license's name.
    pub(crate) note: String,
    pub(crate) text: String,
}

impl Entry {
    /// Whether `query` (lowercase) appears in what it covers or its note.
    pub(crate) fn matches(&self, query: &str) -> bool {
        query.is_empty()
            || self.covers.to_lowercase().contains(query)
            || self.note.to_lowercase().contains(query)
    }
}

/// Tenon's license first, then the other components, then the crates.
pub(crate) fn entries() -> Vec<Entry> {
    let mut entries = vec![Entry {
        covers: "Tenon".to_owned(),
        note: "Apache License 2.0".to_owned(),
        text: TENON.trim().to_owned(),
    }];
    entries.extend(parse(THIRD_PARTY));
    entries
}

/// Reads the generated markdown: `- **Name**: what. License: X.` bullets, `### Name`
/// sections with a fenced text, `Used by: …` lines with a fenced text, and the bullets of
/// crates without a license file.
fn parse(markdown: &str) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    let mut lines = markdown.lines();
    let mut pending: Option<(String, String)> = None;
    while let Some(line) = lines.next() {
        if let Some(rest) = line.strip_prefix("- **")
            && let Some((name, what)) = rest.split_once("**: ")
        {
            entries.push(Entry {
                covers: name.to_owned(),
                note: what.to_owned(),
                text: String::new(),
            });
        } else if let Some(name) = line.strip_prefix("### ") {
            pending = Some((name.to_owned(), String::new()));
        } else if let Some(crates) = line.strip_prefix("Used by: ") {
            pending = Some((crates.to_owned(), String::new()));
        } else if let Some(name) = line.strip_prefix("License: ")
            && let Some((_, note)) = pending.as_mut()
        {
            *note = name.to_owned();
        } else if line.starts_with("```") {
            let fence = line;
            let text: Vec<&str> = lines.by_ref().take_while(|l| *l != fence).collect();
            let text = text.join("\n");
            match pending.take() {
                // A component's text goes with its bullet.
                Some((name, _)) if entries.iter().any(|e| e.covers == name) => {
                    if let Some(entry) = entries.iter_mut().find(|e| e.covers == name) {
                        entry.text = text;
                    }
                }
                Some((covers, note)) => entries.push(Entry { covers, note, text }),
                None => {}
            }
        } else if let Some(rest) = line.strip_prefix("- ")
            && let Some((name, license)) = rest.rsplit_once(" (")
        {
            entries.push(Entry {
                covers: name.to_owned(),
                note: license.trim_end_matches(')').to_owned(),
                text: String::new(),
            });
        }
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_generated_file() {
        let entries = entries();
        assert_eq!(entries[0].covers, "Tenon");
        assert!(entries[0].text.contains("Apache License"));
        let phosphor = entries
            .iter()
            .find(|e| e.covers == "Phosphor Icons")
            .unwrap();
        assert!(phosphor.text.contains("MIT"));
        let serde = entries
            .iter()
            .find(|e| e.covers.contains("serde "))
            .unwrap();
        assert!(!serde.text.is_empty());
        assert!(entries.iter().any(|e| e.covers.starts_with("DiceBear")));
        assert!(entries.len() > 100);
        assert!(serde.matches("serde"));
        assert!(!serde.matches("no such crate"));
    }

    #[test]
    fn parses_each_kind_of_entry() {
        let markdown = "## Other components\n\n- **Icons**: the icons. License: MIT.\n\n\
                        ### Icons\n\n```\nMIT text\n```\n\n## Rust crates (2)\n\n---\n\n\
                        Used by: a 1.0, b 2.0\n\nLicense: MIT License\n\n````\nwith ``` inside\n````\n\n\
                        ## Crates without a license file in their source\n\n\
                        - c 0.1.0 (MIT OR Apache-2.0)\n";
        let entries = parse(markdown);
        assert_eq!(
            entries,
            vec![
                Entry {
                    covers: "Icons".into(),
                    note: "the icons. License: MIT.".into(),
                    text: "MIT text".into(),
                },
                Entry {
                    covers: "a 1.0, b 2.0".into(),
                    note: "MIT License".into(),
                    text: "with ``` inside".into(),
                },
                Entry {
                    covers: "c 0.1.0".into(),
                    note: "MIT OR Apache-2.0".into(),
                    text: String::new(),
                },
            ]
        );
    }
}
