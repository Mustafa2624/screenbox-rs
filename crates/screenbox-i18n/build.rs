//! Build script: turn the upstream `.resw` resources into `src/generated.rs`.
//!
//! `resources/<locale>/*.resw` are verbatim copies of `Screenbox/Strings/<locale>/*.resw` from the upstream
//! repository. Only `en-US` is present: English is the only language this port ships, and adding a language later
//! must not require touching Rust code. Dropping a `resources/fr-FR/` directory in place and rebuilding is enough —
//! the generated tables, the locale list and the fallback chain all derive from the directory listing.
//!
//! The output is written to `src/generated.rs` (not `OUT_DIR`) so the 506 keys are greppable, reviewable in a diff
//! and usable by tooling. The file is only rewritten when its content changes, so a normal build does not dirty the
//! tree; `scripts/ci.sh` fails if the committed copy is stale.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use quick_xml::XmlVersion;
use quick_xml::events::Event;

/// Resource file names upstream uses for the three string categories.
const RESW_FILES: [&str; 3] = [
    "Resources.resw",
    "KeyboardResources.resw",
    "ManifestResources.resw",
];

fn main() {
    if let Err(err) = run() {
        eprintln!("screenbox-i18n build error: {err}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let manifest_dir =
        PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").map_err(|_| "CARGO_MANIFEST_DIR is not set")?);
    let resources = manifest_dir.join("resources");
    println!("cargo:rerun-if-changed=resources");
    println!("cargo:rerun-if-changed=build.rs");

    let locales = locale_dirs(&resources)?;
    if locales.is_empty() {
        return Err(format!(
            "no locale directories under {}; expected at least resources/en-US",
            resources.display()
        ));
    }
    if !locales.iter().any(|l| l == "en-US") {
        return Err("resources/en-US is missing; it is the fallback locale".to_string());
    }

    // Parse every locale. `keys` accumulates the union of key names in en-US; other locales may omit keys and fall
    // back per key, which is what upstream's own build does (for example ca-ES has no KeyboardResources.resw).
    let mut en_values: BTreeMap<String, String> = BTreeMap::new();
    let mut per_locale: Vec<(String, BTreeMap<String, String>)> = Vec::new();

    for locale in &locales {
        let dir = resources.join(locale);
        let mut values = BTreeMap::new();
        for file in RESW_FILES {
            let path = dir.join(file);
            if !path.exists() {
                continue;
            }
            println!("cargo:rerun-if-changed={}", path.display());
            let parsed = parse_resw(&path)?;
            for (key, value) in parsed {
                if value.trim().is_empty() {
                    return Err(format!("{key} in {} has an empty value", path.display()));
                }
                match values.insert(key.clone(), value.clone()) {
                    Some(previous) if previous != value => {
                        return Err(format!(
                            "{locale}: key {key} appears twice with different values ({previous:?} vs {value:?})"
                        ));
                    }
                    _ => {}
                }
            }
        }
        if values.is_empty() {
            return Err(format!("{locale}: no keys found in any .resw file"));
        }
        if locale == "en-US" {
            en_values = values.clone();
        }
        per_locale.push((locale.clone(), values));
    }

    let keys: Vec<&str> = en_values.keys().map(String::as_str).collect();
    for key in &keys {
        validate_identifier(key)?;
    }

    let code = generate(&locales, &keys, &en_values, &per_locale)?;
    let out = manifest_dir.join("src/generated.rs");
    let changed = match std::fs::read_to_string(&out) {
        Ok(existing) => existing != code,
        Err(_) => true,
    };
    if changed {
        std::fs::write(&out, code).map_err(|err| format!("cannot write {}: {err}", out.display()))?;
    }
    Ok(())
}

/// Locale directory names under `resources/`, sorted for deterministic output.
fn locale_dirs(resources: &Path) -> Result<Vec<String>, String> {
    let entries =
        std::fs::read_dir(resources).map_err(|err| format!("cannot read {}: {err}", resources.display()))?;
    let mut locales = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|err| format!("cannot read directory entry: {err}"))?;
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        locales.push(name);
    }
    locales.sort();
    Ok(locales)
}

/// Parse one `.resw` (ResX XML) file into `(key, value)` pairs in document order.
///
/// ResX stores each string as `<data name="Key" xml:space="preserve"><value>…</value></data>` with an optional
/// `<comment>` sibling. Only `data`/`value` are read; comments and the schema preamble are ignored. Entity
/// references arrive as separate `GeneralRef` events in quick-xml, so they are resolved here rather than by
/// re-escaping the text (the upstream files use `&amp;` in `AudioAndCaption`).
fn parse_resw(path: &Path) -> Result<Vec<(String, String)>, String> {
    let text =
        std::fs::read_to_string(path).map_err(|err| format!("cannot read {}: {err}", path.display()))?;
    let mut reader = quick_xml::Reader::from_str(&text);
    reader.config_mut().trim_text(false);

    let mut out = Vec::new();
    let mut key: Option<String> = None;
    let mut value = String::new();
    let mut in_value = false;

    loop {
        let event = reader
            .read_event()
            .map_err(|err| format!("{}: malformed XML: {err}", path.display()))?;
        match event {
            Event::Start(start) => match start.local_name().as_ref() {
                b"data" => {
                    key = Some(attribute(&start, b"name")?);
                    value.clear();
                }
                b"value" => in_value = true,
                _ => {}
            },
            Event::Empty(start) => {
                if start.local_name().as_ref() == b"data" {
                    // `<data name="x"/>` is a key with no value; upstream has none, but be explicit.
                    let name = attribute(&start, b"name")?;
                    out.push((name, String::new()));
                }
            }
            Event::End(end) => match end.local_name().as_ref() {
                b"value" => in_value = false,
                b"data" => {
                    if let Some(name) = key.take() {
                        out.push((name, std::mem::take(&mut value)));
                    }
                }
                _ => {}
            },
            Event::Text(text) => {
                if in_value {
                    let decoded = text
                        .decode()
                        .map_err(|err| format!("{}: invalid UTF-8 in <value>: {err}", path.display()))?;
                    value.push_str(&decoded);
                }
            }
            Event::CData(text) => {
                if in_value {
                    let decoded = text
                        .decode()
                        .map_err(|err| format!("{}: invalid UTF-8 in CDATA: {err}", path.display()))?;
                    value.push_str(&decoded);
                }
            }
            Event::GeneralRef(reference) => {
                if in_value {
                    if let Some(ch) = reference
                        .resolve_char_ref()
                        .map_err(|err| format!("{}: bad character reference: {err}", path.display()))?
                    {
                        value.push(ch);
                    } else {
                        let name = reference
                            .decode()
                            .map_err(|err| format!("{}: bad entity name: {err}", path.display()))?;
                        match quick_xml::escape::resolve_predefined_entity(&name) {
                            Some(resolved) => value.push_str(resolved),
                            None => {
                                return Err(format!(
                                    "{}: unsupported entity &{name}; (only the five predefined XML entities are allowed)",
                                    path.display()
                                ));
                            }
                        }
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }

    Ok(out)
}

/// Read one attribute of a start tag as a string.
fn attribute(start: &quick_xml::events::BytesStart<'_>, name: &[u8]) -> Result<String, String> {
    for attribute in start.attributes() {
        let attribute = attribute.map_err(|err| format!("malformed attribute: {err}"))?;
        if attribute.key.local_name().as_ref() == name {
            let value = attribute
                .normalized_value(XmlVersion::Implicit1_0)
                .map_err(|err| format!("malformed attribute value: {err}"))?;
            return Ok(value.into_owned());
        }
    }
    Err(format!(
        "<{}> is missing the {} attribute",
        String::from_utf8_lossy(start.local_name().as_ref()),
        String::from_utf8_lossy(name)
    ))
}

/// Reject keys that cannot become Rust enum variants, so a future locale cannot silently break the build.
fn validate_identifier(key: &str) -> Result<(), String> {
    let mut chars = key.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() => {}
        _ => {
            return Err(format!(
                "resource key {key:?} does not start with an ASCII letter"
            ));
        }
    }
    if let Some(bad) = chars.find(|c| !(c.is_ascii_alphanumeric() || *c == '_')) {
        return Err(format!("resource key {key:?} contains {bad:?}"));
    }
    Ok(())
}

/// Render `src/generated.rs`.
fn generate(
    locales: &[String],
    keys: &[&str],
    en_values: &BTreeMap<String, String>,
    per_locale: &[(String, BTreeMap<String, String>)],
) -> Result<String, String> {
    let mut out = String::with_capacity(keys.len() * 96 + 8192);
    out.push_str(
        "// @generated by crates/screenbox-i18n/build.rs from resources/<locale>/*.resw — do not edit.\n\
         // Rebuild with `cargo build -p screenbox-i18n`; `scripts/ci.sh` fails if this file is stale.\n\
         \n",
    );

    let _ = writeln!(
        out,
        "/// Number of message keys extracted from the upstream `.resw` resources.\npub const KEY_COUNT: usize = {};\n",
        keys.len()
    );

    let _ = writeln!(
        out,
        "/// Locales with a `resources/<locale>/` directory, in the order the language picker uses.\n\
         pub const SUPPORTED_LOCALES: &[&str] = &[{}];\n",
        locales
            .iter()
            .map(|locale| format!("{locale:?}"))
            .collect::<Vec<_>>()
            .join(", ")
    );

    out.push_str(
        "/// Every user-visible message key, sorted by name so `as_str` is stable across builds.\n\
         ///\n\
         /// The discriminant equals the index into the generated value tables, which keeps lookup O(1).\n\
         #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]\n\
         #[repr(u16)]\n\
         pub enum Key {\n",
    );
    for (index, key) in keys.iter().enumerate() {
        let _ = writeln!(out, "    {key} = {index},");
    }
    out.push_str("}\n\n");

    let _ = writeln!(
        out,
        "/// All keys in discriminant order, for iteration and `from_key_name`.\n\
         pub(crate) const ALL_KEYS: [Key; KEY_COUNT] = [\n{}\n];\n",
        keys.iter()
            .map(|key| format!("    Key::{key},"))
            .collect::<Vec<_>>()
            .join("\n")
    );

    let _ = writeln!(
        out,
        "/// Key names in discriminant order; sorted, so `from_key_name` can binary-search.\n\
         pub(crate) const KEY_NAMES: [&str; KEY_COUNT] = [\n{}\n];\n",
        keys.iter()
            .map(|key| format!("    {key:?},"))
            .collect::<Vec<_>>()
            .join("\n")
    );

    let _ = writeln!(
        out,
        "/// `en-US` values in discriminant order. Complete by construction: a missing key fails the build.\n\
         pub(crate) const EN_US: [&str; KEY_COUNT] = [\n{}\n];\n",
        keys.iter()
            .map(|key| {
                let value = en_values
                    .get(*key)
                    .ok_or_else(|| format!("en-US is missing key {key}"))?;
                Ok(format!("    {value:?},"))
            })
            .collect::<Result<Vec<_>, String>>()?
            .join("\n")
    );

    out.push_str(
        "/// One locale's overrides. `en-US` is the base table, so its entry list is empty.\n\
         pub(crate) struct LocaleTable {\n\
         \x20   pub code: &'static str,\n\
         \x20   /// Sorted by key name; only the keys this locale translates.\n\
         \x20   pub entries: &'static [(&'static str, &'static str)],\n\
         }\n\n",
    );

    let mut locale_entries = Vec::new();
    for (locale, values) in per_locale {
        if locale == "en-US" {
            locale_entries.push("    LocaleTable { code: \"en-US\", entries: &[] },".to_string());
            continue;
        }
        let ident = locale.replace(['-', '_'], "_").to_uppercase();
        let mut table = format!("const {ident}: &[(&str, &str)] = &[\n");
        for (key, value) in values {
            // Sorted by BTreeMap iteration; only keys that exist in en-US are kept, so lookups cannot dangle.
            if en_values.contains_key(key) {
                let _ = writeln!(table, "    ({key:?}, {value:?}),");
            }
        }
        table.push_str("];\n\n");
        out.push_str(&table);
        let _ = writeln!(out, "    LocaleTable {{ code: {locale:?}, entries: {ident} }},");
    }
    let _ = writeln!(
        out,
        "/// Locale tables other than the `en-US` base table.\npub(crate) const LOCALES: &[LocaleTable] = &[\n{}\n];\n",
        locale_entries.join("\n")
    );

    // Plural families: a base key with `_One`/`_Other` and an optional `_None`, matching English plural rules.
    let mut plural_bases: Vec<&str> = Vec::new();
    for key in keys {
        if let Some(base) = key.strip_suffix("_Other")
            && keys.contains(&format!("{base}_One").as_str())
        {
            plural_bases.push(base);
        }
    }
    plural_bases.sort_unstable();
    plural_bases.dedup();

    out.push_str(
        "/// Plural families extracted from the `_One`/`_Other`/`_None` key suffixes.\n\
         ///\n\
         /// English selects `_None` for zero when the family defines one (\"No album\"), otherwise `_Other`\n\
         /// (\"0 items selected\"), `_One` for one and `_Other` otherwise. Other languages need more categories;\n\
         /// this enum is where those get added when a locale is introduced.\n\
         #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]\n\
         pub enum Plural {\n",
    );
    for base in &plural_bases {
        let _ = writeln!(out, "    {base},");
    }
    out.push_str("}\n\nimpl Plural {\n");

    let _ = writeln!(
        out,
        "    /// Every plural family, in declaration order.\n    pub const ALL: &'static [Plural] = &[\n{}\n    ];\n",
        plural_bases
            .iter()
            .map(|base| format!("        Plural::{base},"))
            .collect::<Vec<_>>()
            .join("\n")
    );

    out.push_str(
        "    /// The key selected for `count` under English plural rules.\n\
         \x20   pub fn select(self, count: u64) -> Key {\n\
         \x20       match (self, count) {\n",
    );
    for base in &plural_bases {
        if keys.contains(&format!("{base}_None").as_str()) {
            let _ = writeln!(out, "            (Plural::{base}, 0) => Key::{base}_None,");
        }
        let _ = writeln!(out, "            (Plural::{base}, 1) => Key::{base}_One,");
        let _ = writeln!(out, "            (Plural::{base}, _) => Key::{base}_Other,");
    }
    out.push_str("        }\n    }\n}\n\n");

    // Variant families: `_Variant0..n`, used for toggles whose label depends on state.
    let mut variant_bases: Vec<&str> = Vec::new();
    for key in keys {
        if let Some(prefix) = key.split_once("_Variant")
            && prefix.1.chars().all(|c| c.is_ascii_digit())
        {
            variant_bases.push(prefix.0);
        }
    }
    variant_bases.sort_unstable();
    variant_bases.dedup();

    out.push_str(
        "/// Variant families extracted from the `_Variant<n>` key suffix (state-dependent labels).\n\
         #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]\n\
         pub enum Variant {\n",
    );
    for base in &variant_bases {
        let _ = writeln!(out, "    {base},");
    }
    out.push_str("}\n\nimpl Variant {\n");

    let _ = writeln!(
        out,
        "    /// Every variant family, in declaration order.\n    pub const ALL: &'static [Variant] = &[\n{}\n    ];\n",
        variant_bases
            .iter()
            .map(|base| format!("        Variant::{base},"))
            .collect::<Vec<_>>()
            .join("\n")
    );

    out.push_str(
        "    /// The label for variant `index`, or `None` when the family has no such variant.\n\
         \x20   pub fn get(self, index: usize) -> Option<Key> {\n\
         \x20       match self {\n",
    );
    for base in &variant_bases {
        let _ = writeln!(out, "            Variant::{base} => match index {{");
        let mut index = 0;
        while keys.contains(&format!("{base}_Variant{index}").as_str()) {
            let _ = writeln!(
                out,
                "                {index} => Some(Key::{base}_Variant{index}),"
            );
            index += 1;
        }
        out.push_str("                _ => None,\n            },");
        out.push('\n');
    }
    out.push_str("        }\n    }\n}\n");

    Ok(out)
}
