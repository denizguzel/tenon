//! What the command palette's query means: the prefix that picks a kind of thing, and the
//! fuzzy matching of the rest. GPUI-free, so it is tested here.

/// The kind of thing a query asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scope {
    /// No prefix: actions and places together.
    All,
    /// `>`: commands only.
    Commands,
    /// `b:`: local and remote branches.
    Branches,
    /// `t:`: tags.
    Tags,
    /// `#`: commits by id prefix or message.
    Commits,
    /// `@`: authors.
    Authors,
    /// `/`: files with changes.
    Files,
}

/// A query split into its scope and the text to match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Parsed<'a> {
    pub(crate) scope: Scope,
    pub(crate) text: &'a str,
}

/// Reads the prefix off the query. The text is trimmed; `b:` and `t:` are case-insensitive.
pub(crate) fn parse(query: &str) -> Parsed<'_> {
    let query = query.trim_start();
    let single = |scope, len: usize| Parsed {
        scope,
        text: query[len..].trim(),
    };
    let mut chars = query.chars();
    match chars.next() {
        Some('>') => return single(Scope::Commands, 1),
        Some('#') => return single(Scope::Commits, 1),
        Some('@') => return single(Scope::Authors, 1),
        Some('/') => return single(Scope::Files, 1),
        Some(first) if chars.next() == Some(':') => match first.to_ascii_lowercase() {
            'b' => return single(Scope::Branches, 2),
            't' => return single(Scope::Tags, 2),
            _ => {}
        },
        _ => {}
    }
    Parsed {
        scope: Scope::All,
        text: query.trim_end(),
    }
}

/// The folder a query names, when it is an absolute path rather than a search: a UNC path
/// (`\\wsl.localhost\...`), a drive path (`C:\src`), or a Unix path of at least two parts
/// (`/home/me`; a single one reads as the `/` prefix). Quotes around it, as file managers
/// copy them, are dropped.
pub(crate) fn typed_path(query: &str) -> Option<&str> {
    let path = query.trim().trim_matches('"').trim();
    let unix = path
        .strip_prefix('/')
        .is_some_and(|rest| rest.trim_end_matches('/').contains('/') && !rest.starts_with('/'));
    let unc = path
        .strip_prefix("\\\\")
        .is_some_and(|rest| rest.contains('\\'));
    let mut chars = path.chars();
    let drive = chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.next() == Some(':')
        && matches!(chars.next(), Some('\\' | '/'));
    (unix || unc || drive).then_some(path)
}

/// How well `query` matches `text`: `None` unless every character of the query appears in
/// the text, in order (ignoring case); higher is better. Runs of consecutive characters,
/// matches at the start of a word and early matches score more. An empty query matches
/// everything with 0.
pub(crate) fn fuzzy(text: &str, query: &str) -> Option<i32> {
    let mut wanted = query.chars().filter(|c| !c.is_whitespace()).peekable();
    if wanted.peek().is_none() {
        return Some(0);
    }
    let mut score = 0;
    let mut previous_matched = false;
    let mut previous: Option<char> = None;
    for (ix, c) in text.chars().enumerate() {
        let Some(&want) = wanted.peek() else {
            break;
        };
        if c.to_lowercase().eq(want.to_lowercase()) {
            wanted.next();
            score += 1;
            if previous_matched {
                score += 5;
            }
            if previous.is_none_or(|p| !p.is_alphanumeric()) {
                score += 8;
            }
            if ix == 0 {
                score += 4;
            }
            previous_matched = true;
        } else {
            previous_matched = false;
            // A little against letters skipped before the first match.
            if score == 0 {
                score -= 1;
            }
        }
        previous = Some(c);
    }
    wanted.peek().is_none().then_some(score)
}

/// The best [`fuzzy`] score of the query over several texts.
pub(crate) fn fuzzy_any<'a>(texts: impl IntoIterator<Item = &'a str>, query: &str) -> Option<i32> {
    texts.into_iter().filter_map(|t| fuzzy(t, query)).max()
}

/// Whether the text could be the start of an object id: at least one hex digit, nothing else.
pub(crate) fn is_id_prefix(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_ascii_hexdigit())
}

/// Keeps the items that match, best first (ties keep their order). With an empty query
/// every item stays in its place.
pub(crate) fn rank<T>(
    items: Vec<T>,
    query: &str,
    score: impl Fn(&T, &str) -> Option<i32>,
) -> Vec<T> {
    let mut scored: Vec<(i32, T)> = items
        .into_iter()
        .filter_map(|item| score(&item, query).map(|s| (s, item)))
        .collect();
    // Stable, so equal scores keep the order they came in.
    scored.sort_by_key(|(s, _)| std::cmp::Reverse(*s));
    scored.into_iter().map(|(_, item)| item).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_told_from_searches() {
        for path in [
            "\\\\wsl.localhost\\Ubuntu\\home\\me\\repo",
            "C:\\src\\repo",
            "b:/src",
            "/home/me/repo",
        ] {
            assert_eq!(typed_path(path), Some(path));
        }
        assert_eq!(typed_path(" \"C:\\my repo\" "), Some("C:\\my repo"));
        for search in [
            "",
            "fetch",
            "b:main",
            "/main.rs",
            "/src/",
            "//",
            "\\\\server",
            "c:",
        ] {
            assert_eq!(typed_path(search), None, "{search}");
        }
    }

    #[test]
    fn stash_beats_a_repository_that_only_shares_its_letters() {
        assert!(fuzzy("Stash changes", "stash") > fuzzy("scratch", "stash"));
        assert!(fuzzy("scratch", "scratch") > fuzzy("Stash changes", "scratch"));
    }

    #[test]
    fn prefixes_pick_the_scope() {
        let cases = [
            ("", Scope::All, ""),
            ("fetch", Scope::All, "fetch"),
            (">fetch", Scope::Commands, "fetch"),
            ("  > fetch ", Scope::Commands, "fetch"),
            ("b:main", Scope::Branches, "main"),
            ("B: main", Scope::Branches, "main"),
            ("t:v1", Scope::Tags, "v1"),
            ("#abc123", Scope::Commits, "abc123"),
            ("# fix bug", Scope::Commits, "fix bug"),
            ("@ann", Scope::Authors, "ann"),
            ("/src/main", Scope::Files, "src/main"),
            ("/", Scope::Files, ""),
        ];
        for (query, scope, text) in cases {
            assert_eq!(parse(query), Parsed { scope, text }, "{query:?}");
        }
    }

    #[test]
    fn a_colon_after_other_letters_is_plain_text() {
        assert_eq!(parse("x:y").scope, Scope::All);
        assert_eq!(parse("bb:y").scope, Scope::All);
        assert_eq!(parse("b").scope, Scope::All);
    }

    #[test]
    fn fuzzy_needs_the_letters_in_order() {
        assert!(fuzzy("Fetch all remotes", "fr").is_some());
        assert!(fuzzy("Fetch", "tf").is_none());
        assert!(fuzzy("Fetch", "fetchx").is_none());
        assert_eq!(fuzzy("anything", ""), Some(0));
        assert_eq!(fuzzy("anything", "  "), Some(0));
    }

    #[test]
    fn fuzzy_prefers_runs_and_word_starts() {
        let run = fuzzy("feature/login", "log").unwrap();
        let scattered = fuzzy("flag-of-gold", "log").unwrap();
        assert!(run > scattered);
        let start = fuzzy("open-repo", "or").unwrap();
        let middle = fuzzy("storage", "or").unwrap();
        assert!(start > middle);
    }

    #[test]
    fn fuzzy_ignores_case() {
        assert!(fuzzy("README.md", "readme").is_some());
        assert!(fuzzy("readme", "README").is_some());
    }

    #[test]
    fn id_prefixes_are_hex() {
        assert!(is_id_prefix("3ba2e99"));
        assert!(is_id_prefix("ABC"));
        assert!(!is_id_prefix(""));
        assert!(!is_id_prefix("fix"));
    }

    #[test]
    fn rank_sorts_best_first_and_keeps_ties_in_order() {
        let items = vec!["xlogx", "log", "other", "log2"];
        let ranked = rank(items, "log", |item, q| fuzzy(item, q));
        assert_eq!(ranked.first(), Some(&"log"));
        assert!(!ranked.contains(&"other"));
        let all = rank(vec![3, 1, 2], "", |_, _| Some(0));
        assert_eq!(all, vec![3, 1, 2]);
    }
}
