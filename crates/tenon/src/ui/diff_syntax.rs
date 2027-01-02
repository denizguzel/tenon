//! Syntax colors of the diffs. gpui-kit builds a highlighter for every diff it is given,
//! which compiles the language's queries (10 to 30 ms) before the first line has colors.
//! Here the highlighters are kept between diffs and shared by every view.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use gpui_kit::component::highlighter::{HighlightTheme, LanguageRegistry, SyntaxHighlighter};
use gpui_kit::component::{ActiveTheme as _, Rope, Theme, diff::DiffState};
use gpui_kit::{Context, HighlightStyle};

/// Highlighters kept per language: one each for two diffs prepared at the same time.
const KEPT: usize = 2;

/// A highlighter holds the text it read last and its syntax tree; after a larger text than
/// this it is dropped.
const KEPT_TEXT: usize = 1024 * 1024;

static IDLE: LazyLock<Mutex<HashMap<String, Vec<SyntaxHighlighter>>>> =
    LazyLock::new(Mutex::default);

/// Makes `state` color its files with the kept highlighters, following the theme.
pub(super) fn with_kept_highlighters(state: DiffState, cx: &mut Context<DiffState>) -> DiffState {
    let mut shown = Arc::clone(&cx.theme().highlight_theme);
    let first = Arc::clone(&shown);
    cx.observe_global::<Theme>(move |state, cx| {
        let theme = &cx.theme().highlight_theme;
        if Arc::ptr_eq(theme, &shown) {
            return;
        }
        shown = Arc::clone(theme);
        let theme = Arc::clone(theme);
        state.set_syntax_highlighter(move |language, text| highlight(language, text, &theme), cx);
    })
    .detach();
    state.with_syntax_highlighter(move |language, text| highlight(language, text, &first))
}

/// The styled ranges of `text`. Runs on a background thread.
fn highlight(
    language: &str,
    text: &str,
    theme: &HighlightTheme,
) -> Vec<(Range<usize>, HighlightStyle)> {
    let kept = lock().get_mut(language).and_then(Vec::pop);
    let Some(mut highlighter) = kept.or_else(|| build(language)) else {
        return Vec::new();
    };
    highlighter.update(None, &Rope::from_str(text), None);
    let mut styles = highlighter.styles(&(0..text.len()), theme);
    styles.retain(|(_, style)| *style != HighlightStyle::default());
    if text.len() <= KEPT_TEXT {
        let mut idle = lock();
        let idle = idle.entry(language.to_owned()).or_default();
        if idle.len() < KEPT {
            idle.push(highlighter);
        }
    }
    styles
}

/// A highlighter that leaves out languages inside others (a script in HTML): they compile
/// a query on every parse. gpui-kit's own diff highlighting leaves them out too.
fn build(language: &str) -> Option<SyntaxHighlighter> {
    let registry = LanguageRegistry::singleton();
    let name = format!("tenon-diff-{language}");
    if registry.language(&name).is_none() {
        let mut config = registry.language(language)?;
        config.injections = "".into();
        registry.register(&name, &config);
    }
    Some(SyntaxHighlighter::new(&name))
}

fn lock() -> std::sync::MutexGuard<'static, HashMap<String, Vec<SyntaxHighlighter>>> {
    IDLE.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kept_highlighter_colors_like_a_new_one() {
        let theme = HighlightTheme::default_dark();
        let long = "fn long() { let text = \"a\"; }\n".repeat(50);
        let texts = [
            long.as_str(),
            "struct A { b: u8 } // c\n",
            "",
            "/* open\nfn a() {}\n",
            "fn a() -> &'static str { \"b\" }\n",
            long.as_str(),
        ];
        for text in texts {
            let mut fresh = build("rust").unwrap();
            fresh.update(None, &Rope::from_str(text), None);
            let mut expected = fresh.styles(&(0..text.len()), &*theme);
            expected.retain(|(_, style)| *style != HighlightStyle::default());
            assert_eq!(highlight("rust", text, &theme), expected, "{text}");
            assert_eq!(expected.is_empty(), text.is_empty());
        }
        assert!(!lock()["rust"].is_empty());
    }

    #[test]
    fn a_language_without_a_grammar_has_no_colors() {
        let theme = HighlightTheme::default_dark();
        assert!(highlight("no-such-language", "a b", &theme).is_empty());
    }
}
