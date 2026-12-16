# Context — Localization & Manifest Strings

## 1. Resource files (verified 2026-12-16)

- Location: `Screenbox/Strings/<locale>/*.resw` (plus per-locale `STORE.md` store listing text, excluded from the
  knowledge-graph semantic extraction; still useful for locale metadata).
- Three resource names per locale: `Resources.resw`, `KeyboardResources.resw`, `ManifestResources.resw`.
  All 36 locale dirs contain all 3 except pending dirs `af-ZA`, `da-DK`, `no-NO` (2 files each — inspect before
  processing; they are excluded from the build anyway). Upstream line counts: Resources 1,204, Keyboard 555, Manifest
  320; **key counts (en-US, `<data name=` occurrences): Resources 350, Keyboard 113, Manifest 55** — total **518 keys**.
- Format: standard ResX XML `<root>` with `<data name="Key" xml:space="preserve"><value>…</value></data>` and optional
  `<comment>`; UTF-8 XML entities; `{}`/format placeholders in values; ReswPlus pluralization/variant keys (inspect
  code-behind usages/generated helpers in P0-B5 before writing generator, e.g. patterns like `ItemsSelected_One`,
  `ChapterPluralized_Other`, `_Variant0` — exact list TBD P0-B5).
- `en-US` is the fallback language. Language selection: `General/Language` setting (`""` = system default) overrides
  system locale; target detection order `LC_ALL` → `LC_MESSAGES` → `LANG`, normalized to supported BCP-47 tag.

## 2. Locales

- **36 locale dirs** (`Screenbox/Strings/`): `af-ZA ar-SA be-BY ca-ES cs-CZ da-DK de-DE el-GR en-US es-ES fa-IR fi-FI
  fr-FR he-IL hu-HU id-ID it-IT ja-JP ko-KR ms-MY nl-NL no-NO pl-PL pt-BR pt-PT ro-RO ru-RU si-LK sr-SP sv-SE ta-IN
  tr-TR uk-UA vi zh-Hans zh-Hant`.
- **Excluded (pending) by csproj** (`Screenbox/Screenbox.csproj:60–66`): `af-ZA`, `da-DK`, `fa-IR`, `no-NO`,
  `sr-SP`, `sv-SE`, `ta-IN` → **29 active locales** including `en-US`.
- Active locale list: `ar-SA be-BY ca-ES cs-CZ de-DE el-GR en-US es-ES fi-FI fr-FR he-IL hu-HU id-ID it-IT ja-JP
  ko-KR ms-MY nl-NL pl-PL pt-BR pt-PT ro-RO ru-RU si-LK tr-TR uk-UA vi zh-Hans zh-Hant`.
- **RTL languages:** active `ar-SA`, `he-IL` (pending `fa-IR` becomes relevant if upstream enables it).
- Locale switching in target: live (no restart unless upstream SettingsPage says otherwise — audit P3-B3/P7-B9);
  `zh-Hans`/`zh-Hant`/`pt-BR`/`pt-PT`/`sr-SP` need region/script-aware matching, fallback to base language then `en-US`.

## 3. Manifest strings & file associations (verified)

- `Screenbox/Package.appxmanifest` declares **49 `uap:FileTypeAssociation` entries** (extensions like 3gpp, 3gpp2, aac,
  ac3, …; each has Name, content type, display-name resource key). Full list extracted to JSON in P0-B5 and cross-checked
  against `FilesHelpers` extension→type mapping.
- `ManifestResources.resw` (55 en-US keys) holds app display name/description and association display names per locale.
- App activation kinds: file, URI/protocol (audit manifest for exact schemes), multi-instance behavior.
- Target `.desktop` MIME list is generated from this extraction in P8-B2; resource-key display names become localized
  `.desktop` `Name[locale]`/`Comment[locale]` where applicable.

## 4. Target implementation (`screenbox-i18n`)

- `build.rs` (or `xtask`) parses all active `.resw` files into sorted static tables (optionally `phf`); generated
  `lookup(locale, key) -> Option<&'static str>` + compiled key enum/macro (`tr!(locale, Key::…)`), no raw string keys in
  UI code (grep/clippy gate).
- Key-parity tests: en-US key set equals full active set; all active locales have same key list (or explicit fallback
  test for missing keys); XML entities/placeholders/plural variants tested; locale fallback chain tested; RTL flag API.
- Build-time budget: < 2 s extra (P0-B5 gate); generated file size recorded.
- Pseudo-localization mode for P9-B4 (wrap/expand strings +30% with brackets) to catch truncation; RTL golden pages.

## 5. Strings in tests/docs

- Upstream test names/expectations may depend on culture strings (`Humanizer`, chapter formatting). Port tests use
  en-US lookups via `screenbox-i18n`; do not hardcode English in UI widgets.
- `KeyboardResources.resw` (113 keys) provides localized accelerator/tooltip labels used in menus/tooltips; the P6-B3
  accelerator table references these keys.

## 6. Open items

- [ ] P0-B5: exact plural/variant key patterns, parsed key counts per file/locale, manifest JSON, asset license inventory.
- [ ] P3-B3: relaunch-required effect of `General/Language` (if any) from SettingsPage audit.
- [ ] P6-B3: map localized accelerator labels; document keys.
- [ ] P9-B4: pseudo-loc/RTL/contrast audit results, verify no hardcoded user-facing strings.
