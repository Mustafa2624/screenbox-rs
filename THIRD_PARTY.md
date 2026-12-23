# Third-party assets and provenance

Everything in this file is copied or derived from the upstream Screenbox repository at commit `e267e222`
(`/home/zain/Projects/screenbox`). Paths below refer to that repository unless stated otherwise.

## Fonts

| File | Upstream path | Terms |
|---|---|---|
| `ScreenboxFluentIcons.ttf` | `Screenbox/Assets/Fonts/` | Generated icon font (Fluent System Icons). Fluent System Icons are MIT-licensed by Microsoft. |
| `ScreenboxMDL2Assets.ttf` | `Screenbox/Assets/Fonts/` | Generated subset of the Segoe MDL2 Assets glyph set used by WinUI. Microsoft's MDL2 icon glyphs are covered by the MIT-licensed Windows UI Library; the port uses the same glyph codepoints. |
| `Montserrat-Regular.otf` | `Screenbox/Assets/Visualizers/Music Tunnel/fonts/` | SIL Open Font License 1.1 — full text alongside the file as `SIL Open Font License.txt`. |

The `.ufo` sources under `assets/fonts/` are the generation inputs and are **not** copied into this port; only the
compiled `.ttf` outputs are needed at runtime.

### Fonts bundled in `assets/fonts/` (P6-B1)

| File | Origin | Licence | Notes |
|---|---|---|---|
| `ScreenboxFluentIcons.ttf` | `Screenbox/Assets/Fonts/` (upstream `e267e222`) | MIT — Fluent System Icons © Microsoft Corporation; the upstream generated font is © Screenbox Project Authors | Copied verbatim (16,060 B). Glyphs for the 55 icons covered by the upstream custom font. |
| `ScreenboxMDL2Assets.ttf` | `Screenbox/Assets/Fonts/` (upstream `e267e222`) | MIT — MDL2 glyphs from the Windows UI Library (© Microsoft Corporation); generated font © Screenbox Project Authors | Copied verbatim (11,156 B). Glyphs for the single MDL2-only icon (`F00AB`). |
| `InterVariable.ttf` | Inter 4.x variable release, `https://github.com/rsms/inter` (obtained from the local `/tmp/opencode/fonts` cache) | SIL Open Font License 1.1 — Copyright (c) 2016 The Inter Project Authors | Bundled UI face; full licence text alongside as `Inter-LICENSE.txt`. |
| `FluentSystemIcons-Regular.ttf` | Fluent System Icons, `https://github.com/microsoft/fluentui-system-icons` (local cache `/tmp/opencode/fsi`) | MIT — Copyright (c) 2020 Microsoft Corporation | Fallback icon face for the 61 codepoints the upstream fonts do not cover; licence text alongside as `FluentSystemIcons-LICENSE.txt`. |

All four files are embedded at compile time by `crates/screenbox-ui/src/fonts.rs` (`include_bytes!`) and are not
modified. SHA-256 of the copied files:

| File | SHA-256 |
|---|---|
| `ScreenboxFluentIcons.ttf` | `97cfd485ec5ebc195fd91fb667acfcb33f413a045f67d1b913427636d6aefad8` |
| `ScreenboxMDL2Assets.ttf` | `6abb8054d8456d77675a70e98046a85bad980c90992107b8ead0aea6df3abd28` |
| `InterVariable.ttf` | `4989b125924991b90d05b2d16e0e388c48f7d5bb8b30539bbf9c755278d0ccaf` |
| `FluentSystemIcons-Regular.ttf` | `8a8a6a93c3a41540ff88dfea6e070791f4513a0e26a72753cf55b5275fd7e1da` |

The two icon fonts are also MIT-licensed upstream; the port embeds them only to reproduce the upstream glyph
mapping. `ScreenboxFluentIcons.ttf` and `ScreenboxMDL2Assets.ttf` are distributed under the GPL-3.0 project's
MIT-compatible icon-font terms described in the table above; the upstream repository's font README states the
generated fonts are built from MIT-licensed Fluent System Icons and Windows UI Library glyphs.

## Fonts bundled by the UI toolkit

`eframe` is built with `default_fonts` (mandatory — without it egui has no glyph atlas and every character renders as
an empty box; see `context/batch-log.md` P0-B4). That pulls in `epaint_default_fonts` 0.38.1, which embeds:

| Font | Licence |
|---|---|
| Hack Regular | MIT OR Apache-2.0 |
| Noto Emoji Regular | SIL Open Font License 1.1 (`OFL.txt` in the crate) |
| Ubuntu Light | Ubuntu Font Licence 1.0 (`UFL.txt` in the crate) |
| egui icon font / emoji icon font | MIT (`emoji-icon-font-mit-license.txt` in the crate) |

Both font licences permit embedding the font data in a program and redistributing it with that program, which is all
the port does (the fonts are linked in as byte arrays and never modified). `deny.toml` allows `OFL-1.1` and
`Ubuntu-font-1.0` **only** for `epaint_default_fonts`, so no other dependency can use those licences by accident. The
full licence texts ship inside the crate and are reproduced in a source distribution of this port; a binary-only
release must include them (U12-B1/B2 packaging step).

## Visualizer — "Music Tunnel"

| File | Notes |
|---|---|
| `index.html`, `styles/style.css`, `js/script.js` | Music Tunnel by Rocksdanister — **MIT** (© 2023 Dani John), per the bundled `License.txt`. |
| `shaders/tunnel.frag` | Music Tunnel / **MIT**; shader after Inigo Quilez "Deform - square tunnel" (MIT). |
| `js/three.min.js` | three.js — MIT. |
| `js/jquery.min.js` | jQuery — MIT. |
| `js/dat.gui.min.js` | dat.GUI — Apache-2.0. |
| `js/color-thief.umd.js` | Color Thief — MIT. |
| `media/background.jpg`, `preview.gif`, `thumbnail.jpg` | Music Tunnel artwork — MIT. |
| `License.txt`, `LivelyInfo.json`, `LivelyProperties.json` | Lively Wallpaper packaging metadata and the MIT attribution text; retained for attribution. |

The whole visualizer directory is MIT, not GPL-3.0: the bundled `License.txt` is authoritative. (An earlier draft of
this table marked the project files GPL-3.0; corrected in P0-B5 from `License.txt`.) Lively wallpaper hosting is a
Windows-only extra and is not ported (`ui_plan/LINUX-SPECIFIC.md`); the Music Tunnel visualizer itself is
reimplemented natively.

Decision (ADR-R7): the visualizer is reimplemented as a native wgpu renderer in `screenbox-app::visualizer` rather
than hosting a WebKitGTK web view. The shader and colour-extraction logic are ported; the JavaScript libraries are
**not** vendored into the Rust build. If the port is abandoned in favour of a web view, the licences above apply.

## Icons and images

`assets/images/` and `Screenbox/Assets/` contain application artwork and documentation screenshots. These are part of
the GPL-3.0 project and are carried over as-is where the port needs them. The full per-file inventory (fonts, 50
association icons, app artwork variants, the playing-state Lottie animation, docs screenshots), sizes, licences and
the batch that copies each item is `context/assets.md`. No asset is copied into the Rust workspace in P0-B5.

## Localization

Only the English (`en-US`) `.resw` resources under `Screenbox/Strings/en-US/` are used, snapshotted verbatim into
`crates/screenbox-i18n/resources/en-US/` and extracted at build time by `screenbox-i18n` (P0-B5). **English is the only
language the port ships** (scope decision 2026-12-16); no other locale's text is extracted, modified or validated.
The generator is locale-generic, so upstream translations can be added later as resource directories. No string text
is modified by the port. `crates/screenbox-app/resources/Package.appxmanifest` is a verbatim snapshot of upstream
`Screenbox/Package.appxmanifest` (GPL-3.0) used to derive the file associations; it is not shipped in the binary.

## Runtime libraries (not bundled)

| Library | How it is used | Licence |
|---|---|---|
| libvlc (`libvlc.so.5` / `libvlc.so.12`) | Loaded dynamically at runtime from the user's system | LGPL-2.1-or-later; some VLC modules are GPL-2.0-or-later |
| SQLite (via `rusqlite` `bundled`) | Statically linked | Public domain |

The port never redistributes libvlc. `--check-runtime` reports which runtime it found.
