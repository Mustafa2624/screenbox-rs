//! Alphabetical group labels for library pages (`Screenbox.Core/Helpers/MediaGroupingHelpers.cs`).
//!
//! The albums, artists and songs pages show a jump list: `0-9`, `A`…`Z`, and a catch-all bucket for everything
//! else. Each item is bucketed by the first character of its name, and the page then emits one group per label in
//! label order, filling the gaps with empty groups so the index has a constant set of entries.
//!
//! # Deviation: CLDR collation groups are approximated
//!
//! Upstream asks WinRT for `Windows.Globalization.Collation.CharacterGroupings`, which is a CLDR-backed collator:
//! it knows that `É` sorts with `E`, that `Ø` sorts with `O`, that `Æ` sorts with `A`, and it produces a label set
//! that depends on the UI language. `screenbox-core` has no ICU dependency (and adding one for a jump list would be
//! a large cost for a small feature), so the port hard-codes the English label set and folds a documented subset of
//! Latin letters to their ASCII base:
//!
//! - digits `0`–`9` → [`DIGIT_GROUP_LABEL`] (`"0-9"`);
//! - ASCII letters, case-folded → that uppercase letter;
//! - Latin-1 Supplement and Latin Extended-A letters with a common ASCII base → that base letter;
//! - anything else (symbols, CJK, Cyrillic, Greek, emoji, an empty name) → [`OTHER_GROUP_SYMBOL`] (`"…"`).
//!
//! The label set is therefore the en-US one regardless of the user's locale. When a later batch adds ICU-backed
//! collation, [`character_group_labels`] and [`character_group_label`] are the two functions to replace.

/// The label of the catch-all bucket (`MediaGroupingHelpers.OtherGroupSymbol`).
///
/// U+2026 HORIZONTAL ELLIPSIS, the same character Windows uses for the group whose CLDR label is empty.
pub const OTHER_GROUP_SYMBOL: &str = "\u{2026}";

/// The label of the digit bucket.
pub const DIGIT_GROUP_LABEL: &str = "0-9";

/// Every group label, in display order (`MediaGroupingHelpers.CharacterGroupLabels`).
///
/// `0-9`, then `A`–`Z`, then [`OTHER_GROUP_SYMBOL`]. A page builds one group per entry, in this order.
#[must_use]
pub fn character_group_labels() -> Vec<&'static str> {
    let mut labels = Vec::with_capacity(28);
    labels.push(DIGIT_GROUP_LABEL);
    labels.extend(ASCII_LETTERS);
    labels.push(OTHER_GROUP_SYMBOL);
    labels
}

/// The longest label's length (`MediaGroupingHelpers.MaxGroupLabelLength`).
///
/// The UI reserves header width from this so the sticky headers do not jitter as they scroll. It is `3` for
/// `"0-9"`.
#[must_use]
pub fn max_group_label_length() -> usize {
    character_group_labels()
        .into_iter()
        .map(str::len)
        .max()
        .unwrap_or(0)
}

/// The label a name belongs to (`MediaGroupingHelpers.GetCharacterGroupLabel`).
///
/// Returns [`OTHER_GROUP_SYMBOL`] for an empty name and for any first character the label set does not cover, so
/// the result is always one of [`character_group_labels`].
#[must_use]
pub fn character_group_label(name: &str) -> &'static str {
    let Some(first) = name.chars().next() else {
        return OTHER_GROUP_SYMBOL;
    };

    if first.is_ascii_digit() {
        return DIGIT_GROUP_LABEL;
    }

    if let Some(letter) = base_ascii_letter(first) {
        return ASCII_LETTERS[(letter - b'A') as usize];
    }

    OTHER_GROUP_SYMBOL
}

/// `A`–`Z` as `&'static str` labels.
const ASCII_LETTERS: [&str; 26] = [
    "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "U",
    "V", "W", "X", "Y", "Z",
];

/// The ASCII base letter for a Latin character, if it has one in the covered set.
///
/// Covers ASCII, Latin-1 Supplement and the Latin Extended-A letters whose base is unambiguous in a media library
/// (`Ł`→`L`, `Œ`→`O`, `Š`→`S`, ...). Letters whose CLDR base is a two-letter expansion (`Æ`, `ß`, `Þ`) are mapped
/// to their first letter, which is what the collator does for indexing purposes.
fn base_ascii_letter(character: char) -> Option<u8> {
    let base = match character {
        'a'..='z' => character.to_ascii_uppercase(),
        'A'..='Z' => character,
        // Latin-1 Supplement.
        'À'..='Å' | 'à'..='å' | 'Ā' | 'ā' | 'Ă' | 'ă' | 'Ą' | 'ą' => 'A',
        'Æ' | 'æ' => 'A',
        'Ç' | 'ç' | 'Ć' | 'ć' | 'Ĉ' | 'ĉ' | 'Ċ' | 'ċ' | 'Č' | 'č' => 'C',
        'Ď' | 'ď' | 'Đ' | 'đ' | 'Ð' | 'ð' => 'D',
        'È'..='Ë' | 'è'..='ë' | 'Ē' | 'ē' | 'Ĕ' | 'ĕ' | 'Ė' | 'ė' | 'Ę' | 'ę' | 'Ě' | 'ě' => {
            'E'
        }
        'Ĝ' | 'ĝ' | 'Ğ' | 'ğ' | 'Ġ' | 'ġ' | 'Ģ' | 'ģ' => 'G',
        'Ĥ' | 'ĥ' | 'Ħ' | 'ħ' => 'H',
        'Ì'..='Ï' | 'ì'..='ï' | 'Ĩ' | 'ĩ' | 'Ī' | 'ī' | 'Ĭ' | 'ĭ' | 'Į' | 'į' | 'İ' | 'ı' => {
            'I'
        }
        'Ĳ' | 'ĳ' => 'I',
        'Ĵ' | 'ĵ' => 'J',
        'Ķ' | 'ķ' => 'K',
        'Ĺ' | 'ĺ' | 'Ļ' | 'ļ' | 'Ľ' | 'ľ' | 'Ŀ' | 'ŀ' | 'Ł' | 'ł' => 'L',
        'Ñ' | 'ñ' | 'Ń' | 'ń' | 'Ņ' | 'ņ' | 'Ň' | 'ň' | 'ŉ' => 'N',
        'Ò'..='Ö' | 'ò'..='ö' | 'Ø' | 'ø' | 'Ō' | 'ō' | 'Ŏ' | 'ŏ' | 'Ő' | 'ő' => 'O',
        'Œ' | 'œ' => 'O',
        'Ŕ' | 'ŕ' | 'Ŗ' | 'ŗ' | 'Ř' | 'ř' => 'R',
        'Ś' | 'ś' | 'Ŝ' | 'ŝ' | 'Ş' | 'ş' | 'Š' | 'š' => 'S',
        'ß' => 'S',
        'Ţ' | 'ţ' | 'Ť' | 'ť' | 'Ŧ' | 'ŧ' => 'T',
        'Þ' | 'þ' => 'T',
        'Ù'..='Ü' | 'ù'..='ü' | 'Ũ' | 'ũ' | 'Ū' | 'ū' | 'Ŭ' | 'ŭ' | 'Ů' | 'ů' | 'Ű' | 'ű' | 'Ų' | 'ų' => {
            'U'
        }
        'Ŵ' | 'ŵ' => 'W',
        'Ý' | 'ý' | 'ÿ' | 'Ŷ' | 'ŷ' | 'Ÿ' => 'Y',
        'Ź' | 'ź' | 'Ż' | 'ż' | 'Ž' | 'ž' => 'Z',
        _ => return None,
    };
    Some(base as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_label_set_is_digits_then_letters_then_other() {
        let labels = character_group_labels();

        assert_eq!(labels.len(), 28);
        assert_eq!(labels[0], "0-9");
        assert_eq!(labels[1], "A");
        assert_eq!(labels[26], "Z");
        assert_eq!(labels[27], OTHER_GROUP_SYMBOL);
    }

    #[test]
    fn the_longest_label_is_three_characters() {
        assert_eq!(max_group_label_length(), 3);
    }

    #[test]
    fn digits_group_together() {
        for name in ["0", "7", "1999", "24K Magic"] {
            assert_eq!(character_group_label(name), "0-9", "{name}");
        }
    }

    #[test]
    fn letters_are_case_folded() {
        assert_eq!(character_group_label("Abbey Road"), "A");
        assert_eq!(character_group_label("abbey road"), "A");
        assert_eq!(character_group_label("Ziggy Stardust"), "Z");
    }

    #[test]
    fn accented_latin_letters_fold_to_their_base() {
        assert_eq!(character_group_label("Édith Piaf"), "E");
        assert_eq!(character_group_label("østen"), "O");
        assert_eq!(character_group_label("Łódź"), "L");
        assert_eq!(character_group_label("Škoda"), "S");
    }

    #[test]
    fn symbols_and_uncovered_scripts_fall_into_the_other_bucket() {
        assert_eq!(character_group_label(""), OTHER_GROUP_SYMBOL);
        assert_eq!(character_group_label("   "), OTHER_GROUP_SYMBOL);
        assert_eq!(character_group_label("東京"), OTHER_GROUP_SYMBOL);
        assert_eq!(character_group_label("Дом"), OTHER_GROUP_SYMBOL);
        assert_eq!(
            character_group_label("...And Justice for All"),
            OTHER_GROUP_SYMBOL
        );
    }

    #[test]
    fn every_label_a_name_can_produce_is_in_the_label_set() {
        let labels = character_group_labels();
        for name in ["0", "A", "z", "É", "!", "", "東京"] {
            let label = character_group_label(name);
            assert!(labels.contains(&label), "{name} produced {label}");
        }
    }
}
