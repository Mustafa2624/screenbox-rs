> **Authority note (2026-12-23):** this file is durable reference knowledge. Active rules, contracts and
> acceptance are in `ui_plan/`. Batch references below (P6–P10) are historical; each maps through
> `ui_plan/COVERAGE-MAP.md`. Status or process claims are not instructions. Where this file conflicts with
> `ui_plan/`, `ui_plan/` wins.

# Context — Localization & Manifest Extraction

> **Scope decision (2026-12-16): English only.** The port ships `en-US` and nothing else. Other-language `.resw` files
> are not extracted, validated or tested. The pipeline is nevertheless locale-generic — a new language is a resource
> directory, not a code change — because hardcoding English into widgets would make that impossible later.
>
> Everything below is verified against upstream `e267e222` and against the generated artefacts in this workspace.

## 1. Source files and the snapshot

Upstream: `Screenbox/Strings/<locale>/*.resw`, three files per locale (`Resources.resw`, `KeyboardResources.resw`,
`ManifestResources.resw`) plus a per-locale `STORE.md` store listing (marketing copy, no Linux equivalent, not used).

The port snapshots **only `en-US`**, verbatim, into `crates/screenbox-i18n/resources/en-US/`. `scripts/check-generated.py`
diffs all four snapshotted files (3 `.resw` + `Package.appxmanifest`) against the upstream checkout when one is present,
so drift cannot go unnoticed.

| File | Size | Raw `<data name=` | Real keys | Notes |
|---|---|---|---|---|
| `Resources.resw` | 44,125 B | 350 | **346** | 4 of the matches are inside schema comments |
| `KeyboardResources.resw` | 37,823 B | 113 | **109** | accelerator/tooltip labels (P6-B3 consumes these) |
| `ManifestResources.resw` | 14,871 B | 55 | **51** | app display name, description, file-association names |
| **Total** | 96,819 B | 518 | **506** | no duplicate keys across files, no empty values |

Format is standard ResX: `<data name="Key" xml:space="preserve"><value>…</value></data>` with an optional `<comment>`
after the value. Value facts (all verified):

- Only one entity in the whole en-US set: `&amp;` in `AudioAndCaption` = `"Audio & captions"`. It must be decoded —
  `build.rs` resolves it through `Event::GeneralRef` + `quick_xml::escape::resolve_predefined_entity`.
- No newlines, tabs or backslashes in values; no non-ASCII characters. Longest value is 150 characters.
- Placeholders are .NET composite format: `{0}`, `{1}`, `{0:F0}`. Stored verbatim.
- All 506 keys are valid Rust identifiers (ASCII letter first, then alphanumerics/underscore), none is a Rust keyword,
  none starts with an underscore. `build.rs` rejects a key that breaks this rule, so a future locale cannot silently
  break the build.

## 2. Generated API (`screenbox-i18n`)

`crates/screenbox-i18n/build.rs` reads every `resources/<locale>/` directory and writes
`crates/screenbox-i18n/src/generated.rs` (2,177 lines, 62 KB) — only when the content changes, so a normal build leaves
the tree clean. The generated file is `#[rustfmt::skip]`-ed (it is build output; formatting it would make `cargo fmt`
and the generator fight) and `scripts/check-generated.py` fails CI if it is stale.

Generated items:

- `pub enum Key` — 506 variants, **sorted by name**, so the discriminant is the index into the value tables and lookup
  is O(1). `ALL_KEYS`, `KEY_NAMES` (sorted for `from_key_name`'s binary search), `EN_US` (`[&str; 506]`).
- `pub const SUPPORTED_LOCALES: &[&str] = &["en-US"]` and `pub const KEY_COUNT: usize = 506`.
- `pub enum Plural` (9 families) and `pub enum Variant` (5 families) with `ALL`, `select(count)` / `get(index)`.
- `pub(crate) const LOCALES: &[LocaleTable]` — per-locale overrides. `en-US` is the base table (`entries: &[]`).

Runtime (`src/lib.rs`, `#![forbid(unsafe_code)]`, depends on no workspace crate):

| Function | Behaviour |
|---|---|
| `lookup(Key) -> &'static str` | English text; cannot fail |
| `lookup_in(locale, Key)` | Per-key fallback to English for a locale that is unshipped or omits the key |
| `from_key_name(&str) -> Option<Key>` / `key_name(Key)` | For data files that name keys as strings (`manifest.json` does) |
| `format(Key, &[&dyn Display])` | Resolves `{}` (left-to-right) and `{n}`; `.NET` format suffix (`{0:F0}`) ignored; typed errors for missing/malformed placeholders |
| `format_count(Plural, u64)` | Selects the plural form and substitutes the count |
| `resolve_locale(&str)` | Case-insensitive; `en`/`en_US`/`EN-us` → `en-US`; unknown → `en-US` |
| `resolve_from_env(setting)` | Non-empty `General/Language` wins, else `LC_ALL` → `LC_MESSAGES` → `LANG`; `C`/`POSIX`/empty → `en-US` |

English plural rules: `_None` for zero when the family has one (`ItemsCount` → `"Empty"`), `_One` for one, `_Other`
otherwise. 9 plural families / 18 keys; 3 of them have a `_None` form. 5 variant families / 11 keys:

| Kind | Families |
|---|---|
| Plural | `AlbumsCount`, `ChapterPluralized`, `ItemsCount`, `ItemsSelected`, `LocationSpecified`, `PlaylistItemsAddedNotificationTitle`, `PlaylistsSelected`, `SecondsCount`, `SongsCount` |
| Variant | `CompactOverlayToggle`, `FullscreenToggle`, `MuteToggle`, `RepeatMode` (Variant0/1/2), `ShuffleMode` |

**No RTL flag.** English is LTR and the only shipped language; an `is_rtl(locale)` helper would be dead code. Add it
together with the first RTL locale.

### Adding a language later (the extension recipe)

1. Copy `Screenbox/Strings/<locale>/*.resw` to `crates/screenbox-i18n/resources/<locale>/`.
2. Rebuild. `SUPPORTED_LOCALES`, the override table and the fallback chain are derived from the directory listing.
3. Add the locale to the language picker (`General/Language`) if the setting is exposed. Nothing else.

Missing keys fall back per key, so a partially translated locale is valid. Plural/variant selection would need the
locale's CLDR categories at that point — the `Plural::select` match is where that goes.

## 3. Manifest extraction (`screenbox-app`)

`crates/screenbox-app/resources/Package.appxmanifest` is a verbatim 30,035 B snapshot of upstream
`Screenbox/Package.appxmanifest`. `crates/screenbox-app/build.rs` parses it into:

- `crates/screenbox-app/resources/manifest.json` (21.5 KB, committed, `schema_version: 1`) — for packaging scripts and
  review. Sections: `identity`, `properties`, `application` (+ `tile`, `splash_screen`), `capabilities`,
  `associations[]` (each with `name`, `display_name_key`, `logo`, `media_kind`, `file_types[]` of
  `{extension, content_type, mime}`), a flat sorted `extensions[]`, and `mime_types[]`.
- `$OUT_DIR/manifest_generated.rs` — typed tables for the binary (`ASSOCIATIONS`, `EXTENSIONS`, `APP_INFO`), wrapped by
  `crates/screenbox-app/src/manifest.rs` (`Association`, `AppInfo`, `MediaKind`, `mime_for_extension`,
  `kind_for_extension`, `is_supported`, `mime_types`). No JSON parser in the binary.

### Counts (authoritative)

| Fact | Value |
|---|---|
| `uap:FileTypeAssociation` in the source by raw `grep` | 49 |
| **Active associations (parser)** | **47** — `.dvr-ms` and `.wpl` are inside XML comments |
| **File types / unique extensions** | **59 / 59** (no extension is claimed twice) |
| Associations by kind | 22 audio, 24 video, 1 playlist |
| Extensions by kind | 26 audio, 31 video, 2 playlist |
| Distinct MIME types | **42** |
| Associations with >1 extension | 12 (`3gpp`, `3gpp2`, `aac`, `aiff`, `midi`, `mpeg`, `m3u8`, `mpeg-ts`, `mpeg2-ts`, `mp4`, `ogg`, `quicktime`) |
| File types without `ContentType` upstream | **4**: `.ape`, `.nist`, `.vob`, `.wtv` |
| Association icons (motifs) | `AudioFileAssociation`, `AudiobookFileAssociation`, `MediaFileAssociation`, `PlaylistFileAssociation`, `VideoFileAssociation` |

The four missing content types get **port-supplied** fallbacks, clearly marked as not-upstream in
`build.rs::mime_type`: `.ape` → `audio/x-ape`, `.nist` → `audio/x-nist`, `.vob` → `video/mpeg`,
`.wtv` → `video/x-ms-wtv`. Windows resolves those from the registry; a Linux `.desktop` file must name one. For the
same reason `media_kind` falls back to the association's icon when `ContentType` is absent — upstream's own signal for
how the type is presented.

Identity/display facts in the JSON: identity `Screenbox`, publisher `CN=ABCDF790-DBE4-48F7-8204-32FCB69ADF9C`,
version `1.0.0.0`; the raw `DisplayName` values still carry the `[Debug] ` prefix that
`scripts/Update-AppxManifest.ps1` rewrites at packaging time, so the **canonical** names come from `ManifestResources`:
`FriendlyAppDisplayName` = "Screenbox Media Player", `AppShortName` = "Screenbox", `AppDescription`. Capabilities:
`internetClient`, `backgroundMediaPlayback`, `videosLibrary`, `musicLibrary`, `privateNetworkClientServer`,
`picturesLibrary`, `removableStorage` (informational; the Linux port has no capability model).

`screenbox --print-manifest` prints the table plus the `MimeType=` line; E2E case `print-manifest` asserts the counts,
a localized display name and the MIME prefix.

### Cross-check against `FilesHelpers` (upstream code, not the manifest)

`Screenbox.Core/Helpers/FilesHelpers.cs` lists 25 audio + 27 video + 2 playlist = **54** extensions. Compared with the
manifest's 59:

| Difference | Extensions | Meaning |
|---|---|---|
| Manifest only (6) | `.3gp2` `.3gpp` `.adts` `.mka` `.mpg4` `.qt` | Alias extensions Windows registers but the library scanner does not index. Opening them works; they are not offered as library content |
| Code only (1) | `.mpa` | Scanned/indexed but not registered for double-click opening upstream |

No media-kind disagreement on the 53 shared extensions. **The manifest is authoritative for file opening / the
`.desktop` `MimeType=` list (P8-B2); `FilesHelpers` is authoritative for what the library scan indexes (P2-B2).** Both
lists are preserved rather than merged, because merging would change upstream behaviour in one direction or the other.

Subtitles are a separate list in `FilesHelpers` (`.srt .vtt .ass .idx .sub`) and are deliberately not file
associations; they are opened alongside media, not on their own.

## 4. What consumes this

| Consumer | Uses |
|---|---|
| P2-B2 (file support / scan) | `manifest::kind_for_extension` + the `FilesHelpers` list |
| P6-B3 (accelerators) | `KeyboardResources.resw` keys via `Key::…` |
| P7-B1/P7-B9 (shell, settings) | `lookup`, `resolve_from_env`, `Plural`/`Variant` |
| P8-B2 (`.desktop`, MIME) | `manifest::mime_types()`, `APP.short_name_key`/`display_name_key`, association icons |
| P9-B4 (i18n audit) | grep gate for raw user-facing strings; no RTL/pseudo-locale work (English only) |

Asset inventory and licences live in `context/assets.md`; nothing is copied into the workspace before P6-B1/P7-B13/P8-B2.

## 5. Open items

- [ ] P3-B3: whether `General/Language` needs a relaunch (only matters once a second language exists; the setting can
      stay hidden for now).
- [ ] P6-B3: map accelerator labels from `KeyboardResources.resw`.
- [ ] P8-B2: generate `MimeType=` from `manifest.json`; install association icons.
- [ ] P9-B4: grep gate for hardcoded user-facing strings in `screenbox-ui`/`screenbox-app`.
