//! Language tags: ISO 639-2 → ISO 639-1 conversion and track-language normalization (`LanguageHelper`).
//!
//! Upstream has two small helpers and one data table:
//!
//! | Upstream | Port |
//! |---|---|
//! | `LanguageHelper.TryConvertISO6392ToISO6391` | [`try_convert_iso6392_to_iso6391`] |
//! | `LanguageHelper.GetPreferredLanguage` | [`preferred_language`] |
//! | `LanguageCodes.resw` (183 entries) | [`ISO_639_2_TO_1`] |
//! | `Windows.Globalization.Language` (display name, tag) | [`track_language`] + [`LANGUAGE_NAMES`] |
//! | `MediaTrack.GetFullLabel` | P4-B2 (`screenbox-core::playback`) |
//!
//! # Why the table is here and not in `screenbox-i18n`
//!
//! `LanguageCodes.resw` is a *resource* file upstream, but it is not user-visible text: it is a lookup table that
//! turns the three-letter language codes VLC reports (`eng`, `fre`, `ger`) into the two-letter tags the rest of the
//! app compares against (`en`, `fr`, `de`). Nothing about it changes per locale — it has no `fr-FR` sibling — so it
//! belongs with the pure helpers in `screenbox-core`, where both `screenbox-vlc` (track construction, P4-B3) and
//! `screenbox-media` (subtitle preference, P2-B4) can reach it without a dependency edge.
//!
//! # The bibliographic codes
//!
//! ISO 639-2 has two three-letter codes for twenty languages: a terminology code (`fra`) and a bibliographic one
//! (`fre`). Upstream's table lists the **bibliographic** forms (`alb`, `arm`, `baq`, `bur`, `chi`, `cze`, `dut`,
//! `fre`, `geo`, `ger`, `gre`, `ice`, `mac`, `mao`, `may`, `per`, `rum`, `slo`, `tib`, `wel`) because that is what
//! media containers carry in practice, plus the terminology forms for the rest. The table is reproduced verbatim;
//! a tag that is only in the terminology set (`fra`) therefore does **not** convert, exactly as upstream.
//!
//! # Deviation: `Language.IsWellFormed` and `Language.DisplayName`
//!
//! WinRT validates and names tags with the CLDR data Windows ships. The port cannot, so [`track_language`]
//! approximates both: a tag is well formed when it is a `-`-separated sequence of 1–8 character ASCII alphanumeric
//! subtags with an alphabetic primary subtag of 2–8 characters, and a display name is the English name of the
//! primary subtag when [`LANGUAGE_NAMES`] knows it, otherwise the tag itself. A regional tag (`en-US`) therefore
//! reports `English` rather than Windows' `English (United States)`; nothing in the port displays the difference
//! today, and the subtitle preference match reads the tag, not the name.

/// The ISO 639-2 (three-letter) to ISO 639-1 (two-letter) table (`LanguageCodes.resw`).
///
/// Reproduced from `Screenbox.Core/Helpers/LanguageCodes.resw` in its file order, so a diff against the `.resw`
/// is a straight comparison. 183 entries; the resource file's other three `<data>` rows are the schema examples
/// from the XML comment block and are not part of the table.
pub const ISO_639_2_TO_1: &[(&str, &str)] = &[
    ("abk", "ab"),
    ("afr", "af"),
    ("aka", "ak"),
    ("alb", "sq"),
    ("amh", "am"),
    ("ara", "ar"),
    ("arg", "an"),
    ("arm", "hy"),
    ("asm", "as"),
    ("ava", "av"),
    ("ave", "ae"),
    ("aym", "ay"),
    ("aze", "az"),
    ("bak", "ba"),
    ("bam", "bm"),
    ("baq", "eu"),
    ("bel", "be"),
    ("ben", "bn"),
    ("bih", "bh"),
    ("bis", "bi"),
    ("bos", "bs"),
    ("bre", "br"),
    ("bul", "bg"),
    ("bur", "my"),
    ("cat", "ca"),
    ("cha", "ch"),
    ("che", "ce"),
    ("chi", "zh"),
    ("chu", "cu"),
    ("chv", "cv"),
    ("cor", "kw"),
    ("cos", "co"),
    ("cre", "cr"),
    ("cze", "cs"),
    ("dan", "da"),
    ("div", "dv"),
    ("dut", "nl"),
    ("dzo", "dz"),
    ("eng", "en"),
    ("epo", "eo"),
    ("est", "et"),
    ("ewe", "ee"),
    ("fao", "fo"),
    ("fij", "fj"),
    ("fin", "fi"),
    ("fre", "fr"),
    ("fry", "fy"),
    ("ful", "ff"),
    ("geo", "ka"),
    ("ger", "de"),
    ("gla", "gd"),
    ("gle", "ga"),
    ("glg", "gl"),
    ("glv", "gv"),
    ("gre", "el"),
    ("grn", "gn"),
    ("guj", "gu"),
    ("hat", "ht"),
    ("hau", "ha"),
    ("heb", "he"),
    ("her", "hz"),
    ("hin", "hi"),
    ("hmo", "ho"),
    ("hrv", "hr"),
    ("hun", "hu"),
    ("ibo", "ig"),
    ("ice", "is"),
    ("ido", "io"),
    ("iii", "ii"),
    ("iku", "iu"),
    ("ile", "ie"),
    ("ina", "ia"),
    ("ind", "id"),
    ("ipk", "ik"),
    ("ita", "it"),
    ("jav", "jv"),
    ("jpn", "ja"),
    ("kal", "kl"),
    ("kan", "kn"),
    ("kas", "ks"),
    ("kau", "kr"),
    ("kaz", "kk"),
    ("khm", "km"),
    ("kik", "ki"),
    ("kin", "rw"),
    ("kir", "ky"),
    ("kom", "kv"),
    ("kon", "kg"),
    ("kor", "ko"),
    ("kua", "kj"),
    ("kur", "ku"),
    ("lao", "lo"),
    ("lat", "la"),
    ("lav", "lv"),
    ("lim", "li"),
    ("lin", "ln"),
    ("lit", "lt"),
    ("ltz", "lb"),
    ("lub", "lu"),
    ("lug", "lg"),
    ("mac", "mk"),
    ("mah", "mh"),
    ("mal", "ml"),
    ("mao", "mi"),
    ("mar", "mr"),
    ("may", "ms"),
    ("mlg", "mg"),
    ("mlt", "mt"),
    ("mon", "mn"),
    ("nau", "na"),
    ("nav", "nv"),
    ("nbl", "nr"),
    ("nde", "nd"),
    ("ndo", "ng"),
    ("nep", "ne"),
    ("nno", "nn"),
    ("nob", "nb"),
    ("nor", "no"),
    ("nya", "ny"),
    ("oci", "oc"),
    ("oji", "oj"),
    ("ori", "or"),
    ("orm", "om"),
    ("oss", "os"),
    ("pan", "pa"),
    ("per", "fa"),
    ("pli", "pi"),
    ("pol", "pl"),
    ("por", "pt"),
    ("pus", "ps"),
    ("que", "qu"),
    ("roh", "rm"),
    ("rum", "ro"),
    ("run", "rn"),
    ("rus", "ru"),
    ("sag", "sg"),
    ("san", "sa"),
    ("sin", "si"),
    ("slo", "sk"),
    ("slv", "sl"),
    ("sme", "se"),
    ("smo", "sm"),
    ("sna", "sn"),
    ("snd", "sd"),
    ("som", "so"),
    ("sot", "st"),
    ("spa", "es"),
    ("srd", "sc"),
    ("srp", "sr"),
    ("ssw", "ss"),
    ("sun", "su"),
    ("swa", "sw"),
    ("swe", "sv"),
    ("tah", "ty"),
    ("tam", "ta"),
    ("tat", "tt"),
    ("tel", "te"),
    ("tgk", "tg"),
    ("tgl", "tl"),
    ("tha", "th"),
    ("tib", "bo"),
    ("tir", "ti"),
    ("ton", "to"),
    ("tsn", "tn"),
    ("tso", "ts"),
    ("tuk", "tk"),
    ("tur", "tr"),
    ("twi", "tw"),
    ("uig", "ug"),
    ("ukr", "uk"),
    ("urd", "ur"),
    ("uzb", "uz"),
    ("ven", "ve"),
    ("vie", "vi"),
    ("vol", "vo"),
    ("wel", "cy"),
    ("wln", "wa"),
    ("wol", "wo"),
    ("xho", "xh"),
    ("yid", "yi"),
    ("yor", "yo"),
    ("zha", "za"),
    ("zul", "zu"),
];

/// English display names keyed by ISO 639-1 code, for [`track_language`].
///
/// Upstream asks `new Windows.Globalization.Language(tag).DisplayName`; these are the CLDR English names for the
/// 183 languages in [`ISO_639_2_TO_1`], taken from the system `iso-codes` database. One entry has no English name
/// in ISO 639-2 (`bih`, "Bihari languages", a collective code), so it maps to itself.
pub const LANGUAGE_NAMES: &[(&str, &str)] = &[
    ("ab", "Abkhazian"),
    ("ae", "Avestan"),
    ("af", "Afrikaans"),
    ("ak", "Akan"),
    ("am", "Amharic"),
    ("an", "Aragonese"),
    ("ar", "Arabic"),
    ("as", "Assamese"),
    ("av", "Avaric"),
    ("ay", "Aymara"),
    ("az", "Azerbaijani"),
    ("ba", "Bashkir"),
    ("be", "Belarusian"),
    ("bg", "Bulgarian"),
    ("bh", "bh"),
    ("bi", "Bislama"),
    ("bm", "Bambara"),
    ("bn", "Bengali"),
    ("bo", "Tibetan"),
    ("br", "Breton"),
    ("bs", "Bosnian"),
    ("ca", "Catalan; Valencian"),
    ("ce", "Chechen"),
    ("ch", "Chamorro"),
    ("co", "Corsican"),
    ("cr", "Cree"),
    ("cs", "Czech"),
    (
        "cu",
        "Church Slavic; Old Slavonic; Church Slavonic; Old Bulgarian; Old Church Slavonic",
    ),
    ("cv", "Chuvash"),
    ("cy", "Welsh"),
    ("da", "Danish"),
    ("de", "German"),
    ("dv", "Divehi; Dhivehi; Maldivian"),
    ("dz", "Dzongkha"),
    ("ee", "Ewe"),
    ("el", "Greek, Modern (1453-)"),
    ("en", "English"),
    ("eo", "Esperanto"),
    ("es", "Spanish; Castilian"),
    ("et", "Estonian"),
    ("eu", "Basque"),
    ("fa", "Persian"),
    ("ff", "Fulah"),
    ("fi", "Finnish"),
    ("fj", "Fijian"),
    ("fo", "Faroese"),
    ("fr", "French"),
    ("fy", "Western Frisian"),
    ("ga", "Irish"),
    ("gd", "Gaelic; Scottish Gaelic"),
    ("gl", "Galician"),
    ("gn", "Guarani"),
    ("gu", "Gujarati"),
    ("gv", "Manx"),
    ("ha", "Hausa"),
    ("he", "Hebrew"),
    ("hi", "Hindi"),
    ("ho", "Hiri Motu"),
    ("hr", "Croatian"),
    ("ht", "Haitian; Haitian Creole"),
    ("hu", "Hungarian"),
    ("hy", "Armenian"),
    ("hz", "Herero"),
    ("ia", "Interlingua (International Auxiliary Language Association)"),
    ("id", "Indonesian"),
    ("ie", "Interlingue; Occidental"),
    ("ig", "Igbo"),
    ("ii", "Sichuan Yi; Nuosu"),
    ("ik", "Inupiaq"),
    ("io", "Ido"),
    ("is", "Icelandic"),
    ("it", "Italian"),
    ("iu", "Inuktitut"),
    ("ja", "Japanese"),
    ("jv", "Javanese"),
    ("ka", "Georgian"),
    ("kg", "Kongo"),
    ("ki", "Kikuyu; Gikuyu"),
    ("kj", "Kuanyama; Kwanyama"),
    ("kk", "Kazakh"),
    ("kl", "Kalaallisut; Greenlandic"),
    ("km", "Central Khmer"),
    ("kn", "Kannada"),
    ("ko", "Korean"),
    ("kr", "Kanuri"),
    ("ks", "Kashmiri"),
    ("ku", "Kurdish"),
    ("kv", "Komi"),
    ("kw", "Cornish"),
    ("ky", "Kirghiz; Kyrgyz"),
    ("la", "Latin"),
    ("lb", "Luxembourgish; Letzeburgesch"),
    ("lg", "Ganda"),
    ("li", "Limburgan; Limburger; Limburgish"),
    ("ln", "Lingala"),
    ("lo", "Lao"),
    ("lt", "Lithuanian"),
    ("lu", "Luba-Katanga"),
    ("lv", "Latvian"),
    ("mg", "Malagasy"),
    ("mh", "Marshallese"),
    ("mi", "Maori"),
    ("mk", "Macedonian"),
    ("ml", "Malayalam"),
    ("mn", "Mongolian"),
    ("mr", "Marathi"),
    ("ms", "Malay"),
    ("mt", "Maltese"),
    ("my", "Burmese"),
    ("na", "Nauru"),
    ("nb", "Norwegian Bokmål"),
    ("nd", "North Ndebele"),
    ("ne", "Nepali"),
    ("ng", "Ndonga"),
    ("nl", "Dutch; Flemish"),
    ("nn", "Norwegian Nynorsk"),
    ("no", "Norwegian"),
    ("nr", "South Ndebele"),
    ("nv", "Navajo; Navaho"),
    ("ny", "Chichewa; Chewa; Nyanja"),
    ("oc", "Occitan (post 1500)"),
    ("oj", "Ojibwa"),
    ("om", "Oromo"),
    ("or", "Oriya"),
    ("os", "Ossetian; Ossetic"),
    ("pa", "Panjabi; Punjabi"),
    ("pi", "Pali"),
    ("pl", "Polish"),
    ("ps", "Pushto; Pashto"),
    ("pt", "Portuguese"),
    ("qu", "Quechua"),
    ("rm", "Romansh"),
    ("rn", "Rundi"),
    ("ro", "Romanian; Moldavian; Moldovan"),
    ("ru", "Russian"),
    ("rw", "Kinyarwanda"),
    ("sa", "Sanskrit"),
    ("sc", "Sardinian"),
    ("sd", "Sindhi"),
    ("se", "Northern Sami"),
    ("sg", "Sango"),
    ("si", "Sinhala; Sinhalese"),
    ("sk", "Slovak"),
    ("sl", "Slovenian"),
    ("sm", "Samoan"),
    ("sn", "Shona"),
    ("so", "Somali"),
    ("sq", "Albanian"),
    ("sr", "Serbian"),
    ("ss", "Swati"),
    ("st", "Sotho, Southern"),
    ("su", "Sundanese"),
    ("sv", "Swedish"),
    ("sw", "Swahili"),
    ("ta", "Tamil"),
    ("te", "Telugu"),
    ("tg", "Tajik"),
    ("th", "Thai"),
    ("ti", "Tigrinya"),
    ("tk", "Turkmen"),
    ("tl", "Tagalog"),
    ("tn", "Tswana"),
    ("to", "Tonga (Tonga Islands)"),
    ("tr", "Turkish"),
    ("ts", "Tsonga"),
    ("tt", "Tatar"),
    ("tw", "Twi"),
    ("ty", "Tahitian"),
    ("ug", "Uighur; Uyghur"),
    ("uk", "Ukrainian"),
    ("ur", "Urdu"),
    ("uz", "Uzbek"),
    ("ve", "Venda"),
    ("vi", "Vietnamese"),
    ("vo", "Volapük"),
    ("wa", "Walloon"),
    ("wo", "Wolof"),
    ("xh", "Xhosa"),
    ("yi", "Yiddish"),
    ("yo", "Yoruba"),
    ("za", "Zhuang; Chuang"),
    ("zh", "Chinese"),
    ("zu", "Zulu"),
];

/// Converts a three-letter ISO 639-2 code to its two-letter ISO 639-1 code
/// (`TryConvertISO6392ToISO6391`).
///
/// Returns `None` for a string that is not exactly three characters, for a code that is not in the table, and for a
/// code whose entry is empty. The comparison is exact: upstream indexes a resource dictionary, which is
/// case-sensitive, and VLC reports lower-case codes.
///
/// ```
/// assert_eq!(screenbox_core::helpers::language::try_convert_iso6392_to_iso6391("eng"), Some("en"));
/// assert_eq!(screenbox_core::helpers::language::try_convert_iso6392_to_iso6391("fre"), Some("fr"));
/// assert_eq!(screenbox_core::helpers::language::try_convert_iso6392_to_iso6391("fra"), None);
/// assert_eq!(screenbox_core::helpers::language::try_convert_iso6392_to_iso6391("en"), None);
/// ```
#[must_use]
pub fn try_convert_iso6392_to_iso6391(three_letter_tag: &str) -> Option<&'static str> {
    if three_letter_tag.len() != 3 {
        return None;
    }
    ISO_639_2_TO_1
        .iter()
        .find_map(|(code, short)| (*code == three_letter_tag && !short.is_empty()).then_some(*short))
}

/// The English display name of a language tag's primary subtag, when [`LANGUAGE_NAMES`] knows it.
///
/// `en`, `en-US` and `eng` all report `English`; an unknown tag reports `None` and the caller falls back to the tag
/// it was given.
#[must_use]
pub fn language_display_name(tag: &str) -> Option<&'static str> {
    let primary = tag.split('-').next()?;
    let primary = if primary.len() == 3 {
        try_convert_iso6392_to_iso6391(primary).unwrap_or(primary)
    } else {
        primary
    };
    LANGUAGE_NAMES
        .iter()
        .find_map(|(code, name)| (*code == primary).then_some(*name))
}

/// True when `tag` looks like a well-formed BCP-47 tag (`Windows.Globalization.Language.IsWellFormed`).
///
/// The approximation documented on the module: ASCII alphanumeric subtags of 1–8 characters joined by `-`, with an
/// alphabetic primary subtag of 2–8 characters. That accepts `en`, `en-US`, `zh-Hans-CN` and `eng`, and rejects
/// the empty string, `English (United States)`, `e` and `en--US`.
#[must_use]
pub fn is_well_formed_tag(tag: &str) -> bool {
    if tag.is_empty() {
        return false;
    }
    let mut parts = tag.split('-');
    let Some(primary) = parts.next() else {
        return false;
    };
    if !(2..=8).contains(&primary.len()) || !primary.bytes().all(|byte| byte.is_ascii_alphabetic()) {
        return false;
    }
    parts.all(|part| (1..=8).contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_alphanumeric()))
}

/// The two language fields a track exposes (`MediaTrack.Language` and `MediaTrack.LanguageTag`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrackLanguage {
    /// The BCP-47 tag, empty when the raw value was not well formed (`LanguageTag`).
    pub tag: String,
    /// The display name (`Language`).
    pub display_name: String,
}

/// Normalizes a raw language string into the tag/display-name pair a track shows (`MediaTrack`'s constructor).
///
/// The rules, in upstream order:
///
/// 1. A well-formed tag keeps its shape, but a three-letter primary subtag is first converted to its two-letter
///    form when the table knows it (`eng` → `en`).
/// 2. The tag is that normalized string and the display name is its English name.
/// 3. A raw value that is not well formed — VLC sometimes reports `"English"` or a free-form label — keeps the raw
///    string as the display name and reports an empty tag, so preference matching falls through to the name.
///
/// ```
/// use screenbox_core::helpers::language::track_language;
///
/// let english = track_language("eng");
/// assert_eq!(english.tag, "en");
/// assert_eq!(english.display_name, "English");
///
/// let free_form = track_language("Director commentary");
/// assert_eq!(free_form.tag, "");
/// assert_eq!(free_form.display_name, "Director commentary");
/// ```
#[must_use]
pub fn track_language(raw: &str) -> TrackLanguage {
    if !is_well_formed_tag(raw) {
        return TrackLanguage {
            tag: String::new(),
            display_name: raw.to_string(),
        };
    }
    // Only an exactly three-letter value converts; a regional tag (`eng-US`) keeps its shape, as upstream's
    // `Length != 3` check does.
    let tag = try_convert_iso6392_to_iso6391(raw).map_or_else(|| raw.to_string(), str::to_string);
    let display_name = language_display_name(&tag).map_or_else(|| tag.clone(), str::to_string);
    TrackLanguage { tag, display_name }
}

/// The user's most preferred language as a BCP-47 tag (`GetPreferredLanguage`).
///
/// Upstream reads `GlobalizationPreferences.Languages.FirstOrDefault()`, which on Windows is the ordered list from
/// Settings. Linux has no such list; the closest equivalent is the POSIX locale in `LC_ALL`, `LC_MESSAGES` or
/// `LANG` (in that precedence order, which is how `setlocale` resolves them). The value is normalized from POSIX
/// form to BCP-47: `en_US.UTF-8` → `en-US`, `de_DE@euro` → `de-DE`, `C`/`POSIX` → `en-US`.
///
/// `lookup` is injected so the function stays pure and testable; production passes
/// `&|name| std::env::var(name).ok()`.
///
/// An empty result means "no preference", which is what `CompositeTrackPickerViewModel` would store as a broken
/// `Substring(0, 2)` upstream — the port returns the fallback instead.
#[must_use]
pub fn preferred_language(lookup: &dyn Fn(&str) -> Option<String>) -> String {
    let raw = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|name| lookup(name))
        .find(|value| !value.trim().is_empty());
    let Some(raw) = raw else {
        return "en-US".to_string();
    };
    let normalized = posix_locale_to_bcp47(&raw);
    if normalized.is_empty() {
        "en-US".to_string()
    } else {
        normalized
    }
}

/// Converts a POSIX locale (`en_US.UTF-8`, `de_DE@euro`, `C`) to a BCP-47 tag (`en-US`, `de-DE`, `en-US`).
#[must_use]
pub fn posix_locale_to_bcp47(locale: &str) -> String {
    let locale = locale.trim();
    // Drop the charset (`.UTF-8`) and the modifier (`@euro`), in either order.
    let without_charset = locale.split('.').next().unwrap_or("");
    let without_modifier = without_charset.split('@').next().unwrap_or("");
    if without_modifier.is_empty()
        || without_modifier.eq_ignore_ascii_case("C")
        || without_modifier == "POSIX"
    {
        return "en-US".to_string();
    }
    let mut parts = without_modifier.split('_');
    let language = parts.next().unwrap_or("").to_ascii_lowercase();
    if language.is_empty() {
        return "en-US".to_string();
    }
    let mut tag = language;
    if let Some(region) = parts.next().filter(|region| !region.is_empty()) {
        tag.push('-');
        tag.push_str(&region.to_ascii_uppercase());
    }
    tag
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_matches_the_upstream_resource_file() {
        assert_eq!(ISO_639_2_TO_1.len(), 183);
        assert_eq!(LANGUAGE_NAMES.len(), 183);
        // The twenty bibliographic codes upstream lists instead of the terminology forms.
        for (code, short) in [
            ("alb", "sq"),
            ("arm", "hy"),
            ("baq", "eu"),
            ("bur", "my"),
            ("chi", "zh"),
            ("cze", "cs"),
            ("dut", "nl"),
            ("fre", "fr"),
            ("geo", "ka"),
            ("ger", "de"),
            ("gre", "el"),
            ("ice", "is"),
            ("mac", "mk"),
            ("mao", "mi"),
            ("may", "ms"),
            ("per", "fa"),
            ("rum", "ro"),
            ("slo", "sk"),
            ("tib", "bo"),
            ("wel", "cy"),
        ] {
            assert_eq!(try_convert_iso6392_to_iso6391(code), Some(short), "{code}");
        }
        // Every three-letter entry has a two-letter value and a display name for it.
        for (code, short) in ISO_639_2_TO_1 {
            assert_eq!(code.len(), 3, "{code}");
            assert_eq!(short.len(), 2, "{code} -> {short}");
            assert!(
                LANGUAGE_NAMES.iter().any(|(name, _)| name == short),
                "{code} -> {short} has no display name"
            );
        }
        // No duplicate keys: the table is a lookup, and a duplicate would make the first entry win silently.
        let mut codes = ISO_639_2_TO_1.iter().map(|(code, _)| *code).collect::<Vec<_>>();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), ISO_639_2_TO_1.len());
    }

    #[test]
    fn conversion_requires_an_exact_three_letter_key() {
        assert_eq!(try_convert_iso6392_to_iso6391("eng"), Some("en"));
        assert_eq!(try_convert_iso6392_to_iso6391("jpn"), Some("ja"));
        assert_eq!(try_convert_iso6392_to_iso6391("chi"), Some("zh"));
        assert_eq!(try_convert_iso6392_to_iso6391("en"), None);
        assert_eq!(try_convert_iso6392_to_iso6391("english"), None);
        assert_eq!(try_convert_iso6392_to_iso6391("ENG"), None);
        assert_eq!(try_convert_iso6392_to_iso6391("xyz"), None);
        assert_eq!(try_convert_iso6392_to_iso6391(""), None);
        // Only the bibliographic form is in the table.
        assert_eq!(try_convert_iso6392_to_iso6391("fra"), None);
        assert_eq!(try_convert_iso6392_to_iso6391("deu"), None);
    }

    #[test]
    fn well_formed_tags_follow_the_bcp47_shape() {
        for tag in ["en", "en-US", "zh-Hans-CN", "eng", "pt-BR", "sr-Latn-RS"] {
            assert!(is_well_formed_tag(tag), "{tag}");
        }
        for tag in [
            "",
            "e",
            "English (United States)",
            "en--US",
            "en-",
            "-en",
            "en_US",
            "t",
        ] {
            assert!(!is_well_formed_tag(tag), "{tag}");
        }
    }

    #[test]
    fn track_language_converts_three_letter_tags_and_names_them() {
        let english = track_language("eng");
        assert_eq!(english.tag, "en");
        assert_eq!(english.display_name, "English");

        let japanese = track_language("jpn");
        assert_eq!(japanese.tag, "ja");
        assert_eq!(japanese.display_name, "Japanese");

        // A regional tag keeps its region and names the primary subtag.
        let brazilian = track_language("pt-BR");
        assert_eq!(brazilian.tag, "pt-BR");
        assert_eq!(brazilian.display_name, "Portuguese");

        // A three-letter tag with no table entry stays as written and is its own name.
        let unknown = track_language("xyz");
        assert_eq!(unknown.tag, "xyz");
        assert_eq!(unknown.display_name, "xyz");
    }

    #[test]
    fn free_form_language_values_have_no_tag() {
        let raw = track_language("Director commentary");
        assert_eq!(raw.tag, "");
        assert_eq!(raw.display_name, "Director commentary");

        assert_eq!(track_language("").tag, "");
        assert_eq!(track_language("").display_name, "");
    }

    #[test]
    fn posix_locales_normalize_to_bcp47() {
        assert_eq!(posix_locale_to_bcp47("en_US.UTF-8"), "en-US");
        assert_eq!(posix_locale_to_bcp47("de_DE@euro"), "de-DE");
        assert_eq!(posix_locale_to_bcp47("fr_FR.UTF-8@euro"), "fr-FR");
        assert_eq!(posix_locale_to_bcp47("ja_JP"), "ja-JP");
        assert_eq!(posix_locale_to_bcp47("pt"), "pt");
        assert_eq!(posix_locale_to_bcp47("C"), "en-US");
        assert_eq!(posix_locale_to_bcp47("POSIX"), "en-US");
        assert_eq!(posix_locale_to_bcp47(""), "en-US");
        assert_eq!(posix_locale_to_bcp47("  en_GB.UTF-8 "), "en-GB");
    }

    #[test]
    fn preferred_language_reads_the_locale_in_setlocale_order() {
        let lookup = |values: &'static [(&'static str, &'static str)]| {
            move |name: &str| {
                values
                    .iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| (*value).to_string())
            }
        };

        assert_eq!(preferred_language(&lookup(&[])), "en-US");
        assert_eq!(preferred_language(&lookup(&[("LANG", "fr_FR.UTF-8")])), "fr-FR");
        // `LC_ALL` wins over `LANG`.
        assert_eq!(
            preferred_language(&lookup(&[("LC_ALL", "de_DE.UTF-8"), ("LANG", "fr_FR.UTF-8")])),
            "de-DE"
        );
        // An empty `LC_ALL` falls through to the next variable.
        assert_eq!(
            preferred_language(&lookup(&[("LC_ALL", ""), ("LANG", "ja_JP.UTF-8")])),
            "ja-JP"
        );
        // `C` means "no locale", which the port resolves to the English default.
        assert_eq!(preferred_language(&lookup(&[("LANG", "C")])), "en-US");
    }
}
