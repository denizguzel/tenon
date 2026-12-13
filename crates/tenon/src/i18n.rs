//! Localization with Fluent.
//!
//! Translations live in `i18n/<locale>/tenon.ftl` and are embedded into the binary.
//! Use the [`fl!`] macro for every user-visible string: it checks message ids and
//! arguments against the fallback locale (en-US) at compile time.
//!
//! Only the UI layer localizes. Lower layers hand over structured data (see
//! `tenon_model::ErrorKind`), and [`crate::text`] turns it into sentences.

use std::sync::LazyLock;

use i18n_embed::fluent::{FluentLanguageLoader, fluent_language_loader};
use i18n_embed::unic_langid::LanguageIdentifier;
use i18n_embed::{DesktopLanguageRequester, LanguageLoader as _};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "i18n/"]
struct Localizations;

/// The process-wide loader. Starts out with only the fallback language; call [`init`].
pub(crate) static LOADER: LazyLock<FluentLanguageLoader> = LazyLock::new(|| {
    let loader = fluent_language_loader!();
    loader
        .load_fallback_language(&Localizations)
        .expect("the embedded fallback locale is valid; a test parses it");
    loader.set_use_isolating(false);
    loader
});

/// Looks up a localized message: `fl!("message-id")` or `fl!("message-id", name = value)`.
macro_rules! fl {
    ($id:literal) => {
        i18n_embed_fl::fl!($crate::i18n::LOADER, $id)
    };
    ($id:literal, $($args:tt)*) => {
        i18n_embed_fl::fl!($crate::i18n::LOADER, $id, $($args)*)
    };
}
pub(crate) use fl;

/// [`fl!`] with a second message for macOS, for text that names the platform (Windows,
/// File Explorer, ...): `fl_os!("message-id", "message-id-macos")`, arguments as in `fl!`.
/// A third message, `fl_os!("message-id", "message-id-macos", "message-id-linux")`, is
/// for Linux, which otherwise shares the first one (shortcuts are the same as on Windows).
macro_rules! fl_os {
    ($id:literal, $mac:literal, $linux:literal $(, $($args:tt)*)?) => {
        if cfg!(target_os = "macos") {
            $crate::i18n::fl!($mac $(, $($args)*)?)
        } else if cfg!(target_os = "linux") {
            $crate::i18n::fl!($linux $(, $($args)*)?)
        } else {
            $crate::i18n::fl!($id $(, $($args)*)?)
        }
    };
    ($id:literal, $mac:literal $(, $($args:tt)*)?) => {
        if cfg!(target_os = "macos") {
            $crate::i18n::fl!($mac $(, $($args)*)?)
        } else {
            $crate::i18n::fl!($id $(, $($args)*)?)
        }
    };
}
#[cfg_attr(not(gui), allow(unused_imports))]
pub(crate) use fl_os;

/// Picks the best available languages for the user: the `TENON_LANG` environment variable
/// (e.g. `TENON_LANG=tr-TR`) if set, else `preferred` (the language chosen in the
/// preferences), else the operating system's preference.
///
/// Returns the languages now in use, most preferred first.
pub(crate) fn init(preferred: Option<&str>) -> Vec<LanguageIdentifier> {
    select(&LOADER, &requested_languages(preferred))
}

/// The languages Tenon ships, as locale ids.
#[cfg_attr(not(gui), allow(dead_code))]
pub(crate) fn available() -> Vec<String> {
    let mut locales: Vec<String> = Localizations::iter()
        .filter_map(|file| file.split_once('/').map(|(locale, _)| locale.to_owned()))
        .collect();
    locales.sort();
    locales.dedup();
    locales
}

/// Loads the best match for `requested` into `loader`, falling back to en-US.
fn select(
    loader: &FluentLanguageLoader,
    requested: &[LanguageIdentifier],
) -> Vec<LanguageIdentifier> {
    let selected = i18n_embed::select(loader, &Localizations, requested)
        .unwrap_or_else(|_| vec![loader.fallback_language().clone()]);
    // Bidi isolation marks around variables render as stray glyphs in GPUI. Loading languages
    // resets this setting, so it must come after every selection. Revisit when a
    // right-to-left language is added.
    loader.set_use_isolating(false);
    selected
}

fn requested_languages(preferred: Option<&str>) -> Vec<LanguageIdentifier> {
    let from_env = std::env::var("TENON_LANG").ok();
    if let Some(lang) = from_env
        .as_deref()
        .or(preferred)
        .and_then(|v| v.parse().ok())
    {
        return vec![lang];
    }
    DesktopLanguageRequester::requested_languages()
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use fluent_syntax::ast::{Entry, Expression, InlineExpression, Pattern, PatternElement};

    use super::*;

    /// Message id -> the variables it uses.
    type Messages = BTreeMap<String, BTreeSet<String>>;

    fn locales() -> BTreeMap<String, Messages> {
        let mut locales = BTreeMap::new();
        for file in Localizations::iter() {
            let (locale, name) = file.split_once('/').expect("files live in <locale>/");
            assert_eq!(name, "tenon.ftl", "unexpected file {file}");
            let bytes = Localizations::get(&file).unwrap().data;
            let source = std::str::from_utf8(&bytes).unwrap();
            let resource = fluent_syntax::parser::parse(source)
                .unwrap_or_else(|(_, errors)| panic!("{file} does not parse: {errors:?}"));
            let mut messages = Messages::new();
            for entry in resource.body {
                let (id, patterns) = match &entry {
                    Entry::Message(m) => (
                        m.id.name.to_owned(),
                        m.value
                            .iter()
                            .chain(m.attributes.iter().map(|a| &a.value))
                            .collect(),
                    ),
                    Entry::Term(t) => (
                        format!("-{}", t.id.name),
                        std::iter::once(&t.value)
                            .chain(t.attributes.iter().map(|a| &a.value))
                            .collect::<Vec<_>>(),
                    ),
                    _ => continue,
                };
                let mut vars = BTreeSet::new();
                for pattern in patterns {
                    pattern_vars(pattern, &mut vars);
                }
                assert!(
                    messages.insert(id.clone(), vars).is_none(),
                    "{file}: {id} defined twice"
                );
            }
            locales.insert(locale.to_owned(), messages);
        }
        locales
    }

    fn pattern_vars(pattern: &Pattern<&str>, out: &mut BTreeSet<String>) {
        for element in &pattern.elements {
            if let PatternElement::Placeable { expression } = element {
                expression_vars(expression, out);
            }
        }
    }

    fn expression_vars(expression: &Expression<&str>, out: &mut BTreeSet<String>) {
        match expression {
            Expression::Select { selector, variants } => {
                inline_vars(selector, out);
                for variant in variants {
                    pattern_vars(&variant.value, out);
                }
            }
            Expression::Inline(inline) => inline_vars(inline, out),
        }
    }

    fn inline_vars(inline: &InlineExpression<&str>, out: &mut BTreeSet<String>) {
        match inline {
            InlineExpression::VariableReference { id } => {
                out.insert(id.name.to_owned());
            }
            InlineExpression::FunctionReference { arguments, .. } => {
                for arg in &arguments.positional {
                    inline_vars(arg, out);
                }
                for arg in &arguments.named {
                    inline_vars(&arg.value, out);
                }
            }
            InlineExpression::Placeable { expression } => expression_vars(expression, out),
            _ => {}
        }
    }

    #[test]
    fn every_locale_defines_the_fallback_messages() {
        let mut locales = locales();
        let fallback = locales
            .remove("en-US")
            .expect("en-US is the fallback locale");
        assert!(!locales.is_empty(), "expected at least one translation");
        for (locale, messages) in &locales {
            let missing: Vec<_> = fallback
                .keys()
                .filter(|id| !messages.contains_key(*id))
                .collect();
            let extra: Vec<_> = messages
                .keys()
                .filter(|id| !fallback.contains_key(*id))
                .collect();
            assert!(missing.is_empty(), "{locale} is missing {missing:?}");
            assert!(
                extra.is_empty(),
                "{locale} has messages en-US lacks: {extra:?}"
            );
            for (id, vars) in messages {
                assert_eq!(
                    vars, &fallback[id],
                    "{locale}: {id} uses different variables"
                );
            }
        }
    }

    #[test]
    fn turkish_is_selected_and_formats_plurals() {
        let loader = fluent_language_loader!();
        let tr: LanguageIdentifier = "tr-TR".parse().unwrap();
        assert_eq!(select(&loader, std::slice::from_ref(&tr))[0], tr);
        let count = |n: usize| i18n_embed_fl::fl!(loader, "status-summary", count = n);
        assert_eq!(count(1), "1 dosya değişti");
        assert_eq!(count(3), "3 dosya değişti");
    }

    #[test]
    fn unknown_languages_fall_back_to_english() {
        let loader = fluent_language_loader!();
        let xx: LanguageIdentifier = "xx".parse().unwrap();
        assert_eq!(
            select(&loader, &[xx]),
            vec![loader.fallback_language().clone()]
        );
        assert_eq!(i18n_embed_fl::fl!(loader, "status-staged"), "Staged");
    }
}
