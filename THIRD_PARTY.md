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

## Visualizer — "Music Tunnel"

| File | Notes |
|---|---|
| `index.html`, `styles/style.css`, `js/script.js` | Project code, GPL-3.0. |
| `js/three.min.js` | three.js — MIT. |
| `js/jquery.min.js` | jQuery — MIT. |
| `js/dat.gui.min.js` | dat.GUI — Apache-2.0. |
| `js/color-thief.umd.js` | Color Thief — MIT. |
| `shaders/tunnel.frag` | Project shader, GPL-3.0. |
| `media/background.jpg`, `preview.gif`, `thumbnail.jpg` | Project artwork, GPL-3.0. |
| `License.txt`, `LivelyInfo.json`, `LivelyProperties.json` | Lively Wallpaper packaging metadata; retained for attribution. |

Decision (ADR-R7): the visualizer is reimplemented as a native wgpu renderer in `screenbox-app::visualizer` rather
than hosting a WebKitGTK web view. The shader and colour-extraction logic are ported; the JavaScript libraries are
**not** vendored into the Rust build. If the port is abandoned in favour of a web view, the licences above apply.

## Icons and images

`assets/images/` and `Screenbox/Assets/` contain application artwork and documentation screenshots. These are part of
the GPL-3.0 project and are carried over as-is where the port needs them.

## Localization

`.resw` resource files under `Screenbox/Strings/` are extracted at build time by `screenbox-i18n` (P0-B5). Translations
are contributed upstream via Crowdin; the port keeps the same locale set (29 active locales of 36 directories) and the
same English fallback. No translation text is modified by the port.

## Runtime libraries (not bundled)

| Library | How it is used | Licence |
|---|---|---|
| libvlc (`libvlc.so.5` / `libvlc.so.12`) | Loaded dynamically at runtime from the user's system | LGPL-2.1-or-later; some VLC modules are GPL-2.0-or-later |
| SQLite (via `rusqlite` `bundled`) | Statically linked | Public domain |

The port never redistributes libvlc. `--check-runtime` reports which runtime it found.
