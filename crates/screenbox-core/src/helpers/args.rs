//! libvlc command-line argument handling (`Screenbox.Core/Helpers/VlcArgumentHelper.cs`).
//!
//! Two settings are free-text: the global arguments passed to the libvlc instance, and the per-media options
//! applied to an item. Both are typed by a human as one string, and libvlc wants a `char**` of individual
//! arguments, so the app has to tokenize and re-format them.
//!
//! # The grammar
//!
//! It is not a shell grammar and it is not libvlc's either; it is exactly what upstream implements:
//!
//! - a `"` toggles quote mode and **counts as the start of a token**, so `--opt=""` keeps the empty pair;
//! - whitespace outside quote mode ends the current token; whitespace inside quote mode is literal;
//! - with `keep_quotes`, the quote characters stay in the token (so a sanitized string can be parsed again later);
//!   without, they are dropped (so libvlc receives `--opt=value with spaces`);
//! - an unterminated quote simply runs to the end of the input — no error.
//!
//! There is no escape character: a literal `"` cannot be expressed. [`format_arguments`] therefore cannot round-trip
//! an argument that itself contains a `"`, which is the same limitation upstream has and is why the settings UI
//! keeps the raw string and only sanitizes it.
//!
//! # Sanitizing
//!
//! [`sanitize_arguments`] keeps only tokens that begin with `-` (and are not the bare `--` end-of-options marker),
//! which is how the settings field turns "I pasted a whole command line" into "just the options". A lone `-` is
//! kept: upstream's filter is `StartsWith('-') && s != "--"`, even though its doc comment claims lone dashes are
//! removed. The port follows the code, not the comment.

/// Splits a raw argument string into arguments, keeping quote characters (`Tokenize(raw, keepQuotes: true)`).
///
/// Used by [`sanitize_arguments`], which must not lose the grouping that a later [`parse_arguments`] needs.
#[must_use]
pub fn tokenize_keep_quotes(raw: &str) -> Vec<String> {
    tokenize(raw, true)
}

/// Splits a raw argument string into arguments (`VlcArgumentHelper.ParseArguments`).
///
/// Quote characters group whitespace into one token and are removed from the result.
#[must_use]
pub fn parse_arguments(raw: &str) -> Vec<String> {
    tokenize(raw, false)
}

/// Filters a raw argument string down to its options (`VlcArgumentHelper.SanitizeArguments`).
///
/// Keeps the quote characters so the result can be parsed back into the same arguments, joins with one space, and
/// returns `""` for empty or whitespace-only input.
#[must_use]
pub fn sanitize_arguments(raw: &str) -> String {
    if raw.trim().is_empty() {
        return String::new();
    }

    tokenize(raw, true)
        .into_iter()
        .filter(|token| token.starts_with('-') && token != "--")
        .collect::<Vec<_>>()
        .join(" ")
}

/// Joins arguments into a string [`parse_arguments`] parses back (`VlcArgumentHelper.FormatArguments`).
///
/// An argument containing whitespace is wrapped in `"`. An argument that already contains a `"` cannot be
/// represented; it is wrapped anyway, which is what upstream does.
#[must_use]
pub fn format_arguments<I, S>(args: I) -> String
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    args.into_iter()
        .map(|arg| {
            let arg = arg.as_ref();
            if arg.chars().any(char::is_whitespace) {
                format!("\"{arg}\"")
            } else {
                arg.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn tokenize(raw: &str, keep_quotes: bool) -> Vec<String> {
    let mut tokens = Vec::new();
    if raw.trim().is_empty() {
        return tokens;
    }

    let mut current = String::new();
    let mut in_quotes = false;
    let mut has_token = false;

    for character in raw.chars() {
        if character == '"' {
            in_quotes = !in_quotes;
            has_token = true;
            if keep_quotes {
                current.push(character);
            }
        } else if character.is_whitespace() && !in_quotes {
            if has_token {
                tokens.push(std::mem::take(&mut current));
                has_token = false;
            }
        } else {
            current.push(character);
            has_token = true;
        }
    }

    if has_token {
        tokens.push(current);
    }
    tokens
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_filters_non_option_tokens_and_the_end_of_options_marker() {
        let raw = "invalid -v --network-caching=1000 -- trailing";

        assert_eq!(sanitize_arguments(raw), "-v --network-caching=1000");
    }

    #[test]
    fn sanitize_of_empty_or_whitespace_is_empty() {
        assert_eq!(sanitize_arguments(""), "");
        assert_eq!(sanitize_arguments("   "), "");
    }

    #[test]
    fn sanitize_collapses_whitespace_between_options() {
        assert_eq!(
            sanitize_arguments("   --avcodec-hw=any     --fullscreen    "),
            "--avcodec-hw=any --fullscreen"
        );
    }

    #[test]
    fn sanitize_preserves_quotes_and_parse_removes_them() {
        let raw = "--freetype-font=\"Arial Rounded MT Bold\" --freetype-color=16753920";

        assert_eq!(sanitize_arguments(raw), raw);

        let parsed = parse_arguments(raw);
        assert_eq!(
            parsed,
            [
                "--freetype-font=Arial Rounded MT Bold",
                "--freetype-color=16753920"
            ]
        );
    }

    #[test]
    fn format_then_parse_preserves_a_space_containing_option() {
        let args = [
            "--freetype-font=Arial Rounded MT Bold",
            "--freetype-color=16753920",
        ];

        let formatted = format_arguments(args);
        assert_eq!(parse_arguments(&formatted), args);
    }

    #[test]
    fn an_empty_quoted_pair_is_a_token() {
        assert_eq!(parse_arguments("--opt=\"\""), ["--opt="]);
        assert_eq!(tokenize_keep_quotes("--opt=\"\""), ["--opt=\"\""]);
    }

    #[test]
    fn an_unterminated_quote_runs_to_the_end_of_the_input() {
        assert_eq!(
            parse_arguments("--opt=\"unfinished value"),
            ["--opt=unfinished value"]
        );
    }

    #[test]
    fn a_lone_dash_is_kept_because_upstream_only_drops_the_double_dash() {
        assert_eq!(sanitize_arguments("- -- --a"), "- --a");
    }

    #[test]
    fn sanitize_round_trips_through_parse_for_option_only_input() {
        let raw = "  --audio-filter=normvol  --volume-step=\"1 2\" ";
        let parsed = parse_arguments(&sanitize_arguments(raw));

        assert_eq!(parsed, ["--audio-filter=normvol", "--volume-step=1 2"]);
    }

    #[test]
    fn format_parse_round_trip_holds_for_generated_arguments() {
        // Deterministic pseudo-random corpus: no quotes (which the grammar cannot express) but plenty of
        // whitespace, dashes and empty strings.
        let alphabet: [char; 6] = ['a', '-', '=', ' ', '\t', ':'];
        let mut seed = 0x2545_F491_4F6C_DD1Du64;
        for _ in 0..500 {
            let mut arg = String::new();
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let length = (seed % 7) as usize;
            for _ in 0..length {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                arg.push(alphabet[(seed % alphabet.len() as u64) as usize]);
            }

            let formatted = format_arguments([arg.as_str()]);
            if arg.is_empty() {
                // An empty argument cannot be expressed: it formats to nothing and disappears on parse. Upstream has
                // the same gap, so the corpus accepts it as a known loss rather than a round-trip.
                assert_eq!(parse_arguments(&formatted), Vec::<String>::new());
                continue;
            }
            assert_eq!(
                parse_arguments(&formatted),
                [arg.clone()],
                "round trip failed for {arg:?}"
            );
        }
    }
}
