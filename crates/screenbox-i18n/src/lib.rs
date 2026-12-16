//! Localisation tables for the Screenbox Linux port.
//!
//! The upstream project ships 36 locale directories, of which 29 are active. `build.rs` will parse the `.resw`
//! resources and generate typed accessors; until that pipeline lands (P0-B5) this crate exposes only the locale
//! metadata and the fallback behaviour.

#![forbid(unsafe_code)]

/// Locale used when a key or language is missing, matching upstream behaviour.
pub const FALLBACK_LOCALE: &str = "en-US";

/// Locales that upstream builds into the app, in the order used by the language picker.
///
/// Source: the 36 `Screenbox/Strings/*/Resources.resw` directories minus the seven pending locales removed in
/// `Screenbox/Screenbox.csproj` (`af-ZA`, `da-DK`, `fa-IR`, `no-NO`, `sr-SP`, `sv-SE`, `ta-IN`), giving 29 active
/// locales. Note upstream uses `zh-Hans`/`zh-Hant`, `sr-SP` (excluded) and a bare `vi`, not `zh-CN`/`sr-Latn-RS`.
pub const ACTIVE_LOCALES: &[&str] = &[
    "en-US", "ar-SA", "be-BY", "ca-ES", "cs-CZ", "de-DE", "el-GR", "es-ES", "fi-FI", "fr-FR", "he-IL",
    "hu-HU", "id-ID", "it-IT", "ja-JP", "ko-KR", "ms-MY", "nl-NL", "pl-PL", "pt-BR", "pt-PT", "ro-RO",
    "ru-RU", "si-LK", "tr-TR", "uk-UA", "vi", "zh-Hans", "zh-Hant",
];

/// Right-to-left locales among the active set. `fa-IR` is also RTL but its translation is pending (excluded
/// upstream), so it is not listed here; add it when the locale becomes active.
pub const RTL_LOCALES: &[&str] = &["ar-SA", "he-IL"];

/// Returns the fallback locale tag.
#[must_use]
pub fn fallback_locale() -> &'static str {
    FALLBACK_LOCALE
}

/// Whether `locale` is one the app ships translations for.
#[must_use]
pub fn is_active(locale: &str) -> bool {
    ACTIVE_LOCALES.contains(&locale)
}

/// Whether `locale` is written right-to-left.
#[must_use]
pub fn is_rtl(locale: &str) -> bool {
    RTL_LOCALES.contains(&locale)
}

/// Resolve a requested locale to one the app supports, falling back to [`FALLBACK_LOCALE`].
///
/// Matching is case-insensitive and accepts a bare language ("fr") by promoting it to the first active locale
/// with that language ("fr-FR").
#[must_use]
pub fn resolve_locale(requested: &str) -> &'static str {
    if let Some(exact) = ACTIVE_LOCALES.iter().find(|l| l.eq_ignore_ascii_case(requested)) {
        return exact;
    }
    let language = requested.split(['-', '_']).next().unwrap_or_default();
    ACTIVE_LOCALES
        .iter()
        .find(|l| {
            l.split('-')
                .next()
                .is_some_and(|candidate| candidate.eq_ignore_ascii_case(language))
        })
        .copied()
        .unwrap_or(FALLBACK_LOCALE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_locale_table_matches_upstream_counts() {
        // 29 active locales of 36 directories; verified in P0-B1 source audit.
        assert_eq!(ACTIVE_LOCALES.len(), 29);
        assert!(ACTIVE_LOCALES.contains(&FALLBACK_LOCALE));
        let unique: std::collections::BTreeSet<_> = ACTIVE_LOCALES.iter().collect();
        assert_eq!(unique.len(), ACTIVE_LOCALES.len(), "duplicate locale in table");
    }

    #[test]
    fn rtl_locales_are_active() {
        for locale in RTL_LOCALES {
            assert!(is_active(locale), "{locale} is RTL but not in ACTIVE_LOCALES");
        }
    }

    #[test]
    fn resolves_case_insensitively_and_by_language() {
        assert_eq!(resolve_locale("fr-fr"), "fr-FR");
        assert_eq!(resolve_locale("fr"), "fr-FR");
        assert_eq!(resolve_locale("pt"), "pt-BR");
        assert_eq!(resolve_locale("zh"), "zh-Hans");
        assert_eq!(resolve_locale("vi"), "vi");
        assert_eq!(resolve_locale("en_GB"), FALLBACK_LOCALE);
    }

    #[test]
    fn unknown_locale_falls_back() {
        assert_eq!(resolve_locale("xx-YY"), FALLBACK_LOCALE);
        assert_eq!(resolve_locale(""), FALLBACK_LOCALE);
    }

    #[test]
    fn rtl_detection() {
        assert!(is_rtl("ar-SA"));
        assert!(is_rtl("he-IL"));
        assert!(!is_rtl("en-US"));
        // fa-IR is RTL but excluded from the active set while its translation is pending.
        assert!(!is_active("fa-IR"));
    }

    #[test]
    fn pending_locales_are_excluded() {
        for pending in ["af-ZA", "da-DK", "fa-IR", "no-NO", "sr-SP", "sv-SE", "ta-IN"] {
            assert!(
                !is_active(pending),
                "{pending} should be excluded (pending translation)"
            );
        }
    }
}
