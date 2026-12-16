//! Localisation tables for the Screenbox Linux port.
//!
//! English (`en-US`) is the only language this port ships. The pipeline is nevertheless locale-generic on purpose:
//! `build.rs` reads `resources/<locale>/*.resw` — verbatim copies of upstream's `Screenbox/Strings/<locale>/` — and
//! generates [`Key`], the per-locale override tables and the plural/variant families. Adding a language later means
//! dropping `resources/fr-FR/` in place and rebuilding; no Rust code changes.
//!
//! ```no_run
//! use screenbox_i18n::{Key, Plural};
//!
//! assert_eq!(screenbox_i18n::lookup(Key::Home), "Home");
//! let key = Plural::ItemsCount.select(3);
//! assert_eq!(screenbox_i18n::lookup(key), "{0} items");
//! assert_eq!(screenbox_i18n::format_count(Plural::ItemsCount, 3), "3 items");
//! ```
//!
//! Formatting is deliberately minimal: upstream values use .NET composite-format placeholders (`{0}`, `{1}`,
//! `{0:F0}`), and [`format()`] resolves them positionally while ignoring the .NET format suffix. There is no
//! locale-aware number formatting because only English ships; when a locale needs it, that is where it goes.

#![forbid(unsafe_code)]

#[rustfmt::skip]
#[allow(non_camel_case_types, clippy::all, rust_2018_idioms)]
mod generated;

pub use generated::{KEY_COUNT, Key, Plural, SUPPORTED_LOCALES, Variant};

/// Locale used when a key or language is missing. Always present in [`SUPPORTED_LOCALES`].
pub const FALLBACK_LOCALE: &str = "en-US";

/// Errors produced when formatting a message.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    /// The template references an argument index that was not supplied.
    #[error("message {key:?} references argument {index} but only {provided} were supplied")]
    MissingArgument {
        /// The key being formatted.
        key: &'static str,
        /// The 1-based placeholder index that was missing.
        index: usize,
        /// How many arguments the caller supplied.
        provided: usize,
    },
    /// The template contains a malformed placeholder.
    #[error("message {key:?} has a malformed placeholder: {detail}")]
    BadPlaceholder {
        /// The key being formatted.
        key: &'static str,
        /// What was wrong.
        detail: String,
    },
}

/// Returns the fallback locale tag.
#[must_use]
pub fn fallback_locale() -> &'static str {
    FALLBACK_LOCALE
}

/// Whether `locale` is one the app ships resources for.
#[must_use]
pub fn is_supported(locale: &str) -> bool {
    SUPPORTED_LOCALES
        .iter()
        .any(|candidate| candidate.eq_ignore_ascii_case(locale))
}

/// Resolve a requested locale to one the app supports, falling back to [`FALLBACK_LOCALE`].
///
/// Matching is case-insensitive and accepts a bare language (`"en"`) by promoting it to the first supported
/// locale with that language (`"en-US"`). Region variants that are not shipped (`"en-GB"`) fall back to the base
/// language before giving up, so an English user on a British system still sees English rather than nothing.
#[must_use]
pub fn resolve_locale(requested: &str) -> &'static str {
    if let Some(exact) = SUPPORTED_LOCALES
        .iter()
        .find(|locale| locale.eq_ignore_ascii_case(requested))
    {
        return exact;
    }
    let language = requested.split(['-', '_']).next().unwrap_or_default();
    if language.is_empty() {
        return FALLBACK_LOCALE;
    }
    SUPPORTED_LOCALES
        .iter()
        .find(|locale| {
            locale
                .split('-')
                .next()
                .is_some_and(|candidate| candidate.eq_ignore_ascii_case(language))
        })
        .copied()
        .unwrap_or(FALLBACK_LOCALE)
}

/// Resolve the locale to use from the environment (`LC_ALL`, `LC_MESSAGES`, `LANG`) or an explicit setting.
///
/// `setting` mirrors upstream's `General/Language`: an empty value means "follow the system". The POSIX locale
/// values `C` and `POSIX` carry no language, so they fall back to English.
#[must_use]
pub fn resolve_from_env(setting: &str) -> &'static str {
    if !setting.trim().is_empty() {
        return resolve_locale(setting.trim());
    }
    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(value) = std::env::var(var) {
            let tag = value.split('.').next().unwrap_or_default();
            if !tag.is_empty() && tag != "C" && tag != "POSIX" {
                return resolve_locale(tag);
            }
        }
    }
    FALLBACK_LOCALE
}

/// The canonical name of a key, e.g. `"VolumeChangeStatusMessage"`.
#[must_use]
pub fn key_name(key: Key) -> &'static str {
    generated::KEY_NAMES[key as usize]
}

/// Look a key up by its `.resw` name. Useful for data files that reference resource keys by string.
#[must_use]
pub fn from_key_name(name: &str) -> Option<Key> {
    generated::KEY_NAMES
        .binary_search(&name)
        .ok()
        .map(|index| generated::ALL_KEYS[index])
}

/// The English text for `key`. This is the only shipped language, so it cannot fail.
#[must_use]
pub fn lookup(key: Key) -> &'static str {
    generated::EN_US[key as usize]
}

/// The text for `key` in `locale`, falling back to English per key.
///
/// A locale that is not shipped, or that omits a key, yields the English string rather than an empty one.
#[must_use]
pub fn lookup_in(locale: &str, key: Key) -> &'static str {
    let locale = resolve_locale(locale);
    if locale == FALLBACK_LOCALE {
        return lookup(key);
    }
    let name = key_name(key);
    for table in generated::LOCALES {
        if table.code == locale {
            if let Ok(index) = table
                .entries
                .binary_search_by_key(&name, |(candidate, _)| candidate)
            {
                return table.entries[index].1;
            }
            break;
        }
    }
    lookup(key)
}

/// Format `key` with positional arguments, e.g. `format(Key::VolumeChangeStatusMessage, &[&80])`.
///
/// Placeholders may be bare (`{}`, consumed left to right) or indexed (`{0}`, `{1}`); the `.NET` format suffix
/// used by upstream (`{0:F0}`) is accepted and ignored, because formatting a number for display is the caller's
/// job once a second language exists.
///
/// # Errors
/// Returns [`Error::MissingArgument`] when the template asks for an argument that was not supplied, and
/// [`Error::BadPlaceholder`] for an unbalanced or non-numeric placeholder.
pub fn format(key: Key, args: &[&dyn std::fmt::Display]) -> Result<String, Error> {
    format_template(key_name(key), lookup(key), args)
}

/// Format the plural form of `family` for `count`, substituting `count` for `{0}`.
#[must_use]
pub fn format_count(family: Plural, count: u64) -> String {
    let key = family.select(count);
    let template = lookup(key);
    // `{0}` is always the count in upstream's plural families; if a future template omits it, returning the
    // template unchanged is still correct output.
    format_template(key_name(key), template, &[&count]).unwrap_or_else(|_| template.to_string())
}

/// Format a template, resolving `{}` and `{n}` placeholders against `args`.
fn format_template(
    key: &'static str,
    template: &'static str,
    args: &[&dyn std::fmt::Display],
) -> Result<String, Error> {
    let mut out = String::with_capacity(template.len() + 16);
    let mut next_bare = 0usize;
    let mut rest = template;

    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            return Err(Error::BadPlaceholder {
                key,
                detail: format!("unclosed placeholder in {template:?}"),
            });
        };
        let body = &after[..close];
        let index = match body.split_once(':').map_or(body, |(head, _)| head) {
            "" => {
                let index = next_bare;
                next_bare += 1;
                index
            }
            digits => digits.parse::<usize>().map_err(|_| Error::BadPlaceholder {
                key,
                detail: format!("placeholder {{{body}}} is not numeric"),
            })?,
        };
        let argument = args.get(index).ok_or(Error::MissingArgument {
            key,
            index,
            provided: args.len(),
        })?;
        use std::fmt::Write as _;
        write!(out, "{argument}").expect("writing to a String cannot fail");
        rest = &after[close + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_is_the_only_shipped_locale() {
        assert_eq!(SUPPORTED_LOCALES, &[FALLBACK_LOCALE]);
        assert!(is_supported("en-US"));
        assert!(is_supported("EN-us"));
        assert!(!is_supported("fr-FR"));
    }

    #[test]
    fn every_key_has_a_non_empty_english_string() {
        assert_eq!(generated::ALL_KEYS.len(), KEY_COUNT);
        for (index, key) in generated::ALL_KEYS.iter().enumerate() {
            let value = lookup(*key);
            assert!(!value.trim().is_empty(), "{} has an empty value", key_name(*key));
            assert_eq!(key_name(*key), generated::KEY_NAMES[index]);
        }
    }

    #[test]
    fn key_names_are_sorted_and_unique_for_binary_search() {
        let mut names = generated::KEY_NAMES.to_vec();
        let count = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), count, "duplicate or unsorted key names");
        assert!(generated::KEY_NAMES.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn lookup_by_name_round_trips() {
        for key in generated::ALL_KEYS {
            assert_eq!(from_key_name(key_name(key)), Some(key));
        }
        assert_eq!(from_key_name("NoSuchKey"), None);
    }

    #[test]
    fn sampled_values_match_upstream() {
        // Values taken from `Screenbox/Strings/en-US/*.resw` at commit e267e222.
        assert_eq!(lookup(Key::Home), "Home");
        assert_eq!(lookup(Key::AudioAndCaption), "Audio & captions");
        assert_eq!(lookup(Key::VolumeChangeStatusMessage), "Volume {0:F0}%");
        assert_eq!(lookup(Key::VirtualKeyModifiersControl), "Ctrl");
        assert_eq!(lookup(Key::FriendlyAppDisplayName), "Screenbox Media Player");
        assert!(lookup(Key::AppDescription).starts_with("A modern video player"));
    }

    #[test]
    fn xml_entities_are_decoded() {
        // `&amp;` in the source must not survive into the string table.
        assert_eq!(lookup(Key::AudioAndCaption), "Audio & captions");
    }

    #[test]
    fn formatting_handles_bare_and_indexed_placeholders() {
        assert_eq!(
            format(Key::SearchResultHeader, &[&"beethoven"]).unwrap(),
            "Search results for \"beethoven\""
        );
        assert_eq!(
            format(Key::PlaylistItemsAddedNotificationTitle_Other, &[&3, &"Mix"]).unwrap(),
            "Added 3 items to playlist \"Mix\""
        );
        // `{0:F0}` keeps working: the format suffix is ignored.
        assert_eq!(
            format(Key::VolumeChangeStatusMessage, &[&80]).unwrap(),
            "Volume 80%"
        );
    }

    #[test]
    fn formatting_reports_missing_arguments() {
        let err = format(Key::SearchResultHeader, &[]).unwrap_err();
        assert!(matches!(
            err,
            Error::MissingArgument {
                index: 0,
                provided: 0,
                ..
            }
        ));
    }

    #[test]
    fn plurals_select_none_one_and_other() {
        assert_eq!(lookup(Plural::ItemsCount.select(0)), "Empty");
        assert_eq!(lookup(Plural::ItemsCount.select(1)), "{0} item");
        assert_eq!(lookup(Plural::ItemsCount.select(2)), "{0} items");
        // Families without a `_None` form use `_Other` for zero.
        assert_eq!(lookup(Plural::ItemsSelected.select(0)), "{0} items selected");
        assert_eq!(format_count(Plural::SongsCount, 1), "1 song");
        assert_eq!(format_count(Plural::SongsCount, 7), "7 songs");
        assert_eq!(format_count(Plural::SongsCount, 0), "Empty");
    }

    #[test]
    fn plural_families_are_complete() {
        for family in Plural::ALL {
            for count in [0u64, 1, 2, 11] {
                let key = family.select(count);
                assert!(!lookup(key).is_empty());
            }
        }
        assert_eq!(Plural::ALL.len(), 9);
    }

    #[test]
    fn variants_resolve_by_index_and_reject_out_of_range() {
        assert_eq!(lookup(Variant::MuteToggle.get(0).unwrap()), "Mute");
        assert_eq!(lookup(Variant::MuteToggle.get(1).unwrap()), "Unmute");
        assert_eq!(Variant::MuteToggle.get(2), None);
        assert_eq!(lookup(Variant::RepeatMode.get(2).unwrap()), "Repeat: All");
        // 5 families (11 `_Variant<n>` keys in total): CompactOverlayToggle, FullscreenToggle, MuteToggle,
        // RepeatMode, ShuffleMode.
        assert_eq!(Variant::ALL.len(), 5);
        for family in Variant::ALL {
            assert!(family.get(0).is_some(), "{family:?} has no variant 0");
        }
    }

    #[test]
    fn locale_resolution_falls_back_predictably() {
        assert_eq!(resolve_locale("en-US"), "en-US");
        assert_eq!(resolve_locale("en-us"), "en-US");
        assert_eq!(resolve_locale("en"), "en-US");
        assert_eq!(resolve_locale("en_GB"), "en-US");
        assert_eq!(resolve_locale("fr-FR"), FALLBACK_LOCALE);
        assert_eq!(resolve_locale(""), FALLBACK_LOCALE);
        assert_eq!(resolve_from_env("en-US"), "en-US");
    }

    #[test]
    fn unknown_locale_still_returns_english_text() {
        assert_eq!(lookup_in("fr-FR", Key::Home), "Home");
        assert_eq!(lookup_in("en-US", Key::Home), "Home");
    }

    #[test]
    fn every_manifest_display_name_key_exists() {
        // The file associations reference these keys; a missing one would render as a blank file type name.
        for name in [
            "FileDisplayName3GPP",
            "FileDisplayNameMP3",
            "FileDisplayNameMatroskaVideo",
            "FileDisplayNameWavPack",
            "FileDisplayNameWindowsRecordedTV",
        ] {
            let key = from_key_name(name).unwrap_or_else(|| panic!("{name} is not a generated key"));
            assert!(!lookup(key).is_empty());
        }
    }
}
