> **Authority note (2026-12-23):** this file is durable reference knowledge. Active rules, contracts and
> acceptance are in `ui_plan/`. Batch references below (P6–P10) are historical; each maps through
> `ui_plan/COVERAGE-MAP.md`. Status or process claims are not instructions. Where this file conflicts with
> `ui_plan/`, `ui_plan/` wins.

# Asset inventory — upstream files the port needs

Everything listed here lives in the upstream repository at `/home/zain/Projects/screenbox` (commit `e267e222`,
GPL-3.0). **Nothing is copied into the Rust workspace in P0-B5**; this is the inventory and licensing record that
P6-B1 (design tokens, typography, icons) and P7-B13 (visualizer) execute against. Where a file is needed before then,
the consuming batch copies it and updates `THIRD_PARTY.md` in the same commit.

Sizes are on-disk sizes at the audited commit.

## 1. Icon fonts (copied by P6-B1)

| File | Size | Upstream path | Terms | Port plan |
|---|---|---|---|---|
| `ScreenboxFluentIcons.ttf` | 16,060 B | `Screenbox/Assets/Fonts/` | Generated icon font; Fluent System Icons are MIT (Microsoft) | **Copied** to `assets/fonts/`; embedded via `egui` font data; covers 55 of the 117 `Icon` variants |
| `ScreenboxMDL2Assets.ttf` | 11,156 B | `Screenbox/Assets/Fonts/` | Generated subset of Segoe MDL2 Assets glyphs; MIT (Windows UI Library) | **Copied** to `assets/fonts/`; second icon face for the one glyph Fluent Icons lacks (`F00AB`) |

P6-B1 also copies two open fonts that are **not** from the upstream repo (licences and hashes in `THIRD_PARTY.md`):
`InterVariable.ttf` (SIL OFL 1.1, the UI face) and `FluentSystemIcons-Regular.ttf` (MIT, Microsoft; fallback for the
61 upstream codepoints the two Screenbox fonts do not cover).

The `.ufo` sources (`assets/fonts/*.ufo`, 130 files, 324 KB) are the FontForge generation inputs and are **not**
copied: only the compiled `.ttf` outputs are needed at runtime. `assets/fonts/README.md` documents the regeneration
steps (FontForge, TrueType, TrueType Hints only) in case a glyph has to be added.

`Screenbox/Assets/Visualizers/Music Tunnel/fonts/Montserrat-Regular.otf` (236 KB with its OFL text) is used **only** by
the visualizer's HTML UI. The native Rust visualizer does not render HTML, so it is not needed; keep it out unless the
visualizer's overlay text is ported.

## 2. File-association icons (needed by P8-B2, optionally P2-B3)

`Screenbox/Assets/Icons/` — 50 PNGs, 114 KB. Five motifs, each rendered at 10 sizes
(16, 20, 24, 32, 40, 48, 64, 96, 128, 256):

| Motif | Used by |
|---|---|
| `AudioFileAssociation` | every audio association except audiobook |
| `AudiobookFileAssociation` | `.m4b` |
| `VideoFileAssociation` | every video association |
| `PlaylistFileAssociation` | `.m3u`, `.m3u8` |
| `MediaFileAssociation` | `.asf`, `.wm` (generic media) |

`resources/manifest.json` records which motif each association uses (`logo` field), so P8-B2 can install the right
hicolor sizes without re-deriving the mapping.

## 3. App artwork (needed by P8-B2)

`Screenbox/Assets/` top level — 53 files, 1.3 MB. Windows scale variants (`scale-100` … `scale-400`) plus
`targetsize-*` and `altform-lightunplated` variants. For Linux only one size per purpose is needed:

| Purpose | Source motif | Sizes available |
|---|---|---|
| Application icon | `Square44x44Logo`, `Square150x150Logo` | 16–256, plus light/unplated variants |
| Store listing | `StoreLogo` | 50, 63, 75, 100, 200 |
| Splash | `SplashScreen` | 100–400 % scale |
| Tile (Windows-only) | `SmallTile`, `LargeTile`, `Wide310x150Logo` | not needed on Linux |

`P8-B2` should pick 16/24/32/48/64/128/256 from the `Square44x44Logo.targetsize-*` family for
`hicolor/<size>x<size>/apps/screenbox.png`; the Windows tile assets are irrelevant to the port and should not be
copied.

## 4. Visualizer — "Music Tunnel" (needed by P7-B13)

`Screenbox/Assets/Visualizers/Music Tunnel/` — 16 files, 3.0 MB.

| File | Size | Terms | Port plan |
|---|---|---|---|
| `shaders/tunnel.frag` | 8 KB | MIT (Music Tunnel by Rocksdanister, © 2023 Dani John; shader after Inigo Quilez "Deform - square tunnel", MIT) | **Ported** to WGSL for the native renderer |
| `js/script.js`, `styles/style.css`, `index.html` | 12 KB | MIT (same) | Logic (beat detection, tunnel parameters) is ported; the DOM/CSS is not |
| `js/three.min.js` | 600 KB | MIT | Not vendored (native wgpu) |
| `js/jquery.min.js` | 88 KB | MIT | Not vendored |
| `js/dat.gui.min.js` | 44 KB | Apache-2.0 | Not vendored |
| `js/color-thief.umd.js` | 32 KB | MIT | Colour extraction reimplemented in Rust |
| `media/background.jpg` | 292 KB | MIT | Optional texture; needs a decision in P7-B13 |
| `preview.gif`, `thumbnail.jpg` | 1.8 MB | MIT | Store listing only; not needed |
| `License.txt`, `LivelyInfo.json`, `LivelyProperties.json` | 12 KB | MIT metadata | Retained for attribution text |

Note the licence correction: the visualizer is **MIT**, not GPL-3.0 as `THIRD_PARTY.md` currently states. `License.txt`
inside the directory is the authority (Music Tunnel, MIT, © 2023 Dani John). Fix that line in P7-B13 when the shader
is ported.

## 5. Playing-state animation (needed by P6-B2 or P7-B10)

`assets/animations/AnimatedPlayingVisualSource.json` (6.6 KB) is a Lottie document: 66x66, 60 fps, 41 frames, 5
keyframe animators, used for the "now playing" equaliser in list rows. `Screenbox/Assets/Animations/` holds the
LottieGen-generated C# (`AnimatedPlayingVisualSource.cs`, 39 KB) which is **not** portable — it is WinUI composition
code. The port reimplements the 5 bar animators directly against the Lottie JSON, or draws the equaliser
procedurally in `screenbox-ui`. Either way the JSON is the reference, not the `.cs`.

`Screenbox/Assets/DefaultAudioVisual.png` (836 KB) is the large artwork shown when a track has no embedded cover.

## 6. Documentation screenshots (visual reference only)

`assets/images/docs/` — 3 PNGs, 8.4 MB:

| File | Size | Use |
|---|---|---|
| `PC-HeroHomePage-Dark.png` | 2.5 MB | Home page layout reference (dark) |
| `PC-HeroHomePage-Light.png` | 2.5 MB | Home page layout reference (light) |
| `PC-HeroPlayerPageVideo_Dark.png` | 3.4 MB | Player page layout reference |

These are **reference material for the port's visual parity work, not shipped assets**. They are too large to vendor
(8.4 MB); P9-B3/P9-B4 read them from the upstream path when comparing screenshots, and the port's own golden
screenshots live under `tests/e2e/out/`.

## 7. Store listing text (not an asset)

`Screenbox/Strings/<locale>/STORE.md` holds the localized store description. It is marketing copy for the Microsoft
Store and has no Linux equivalent. The `.desktop` `Comment=` comes from `ManifestResources.resw`
(`AppDescription`), which is already extracted by `screenbox-i18n`.

## 8. Copy plan summary

| Batch | Copies | From |
|---|---|---|
| P6-B1 (done) | `ScreenboxFluentIcons.ttf`, `ScreenboxMDL2Assets.ttf` → `assets/fonts/` (+ `InterVariable.ttf`, `FluentSystemIcons-Regular.ttf` from their upstream releases) | `Screenbox/Assets/Fonts/`, Inter and Fluent System Icons releases |
| P6-B2 | `AnimatedPlayingVisualSource.json` (or a procedural reimplementation) | `assets/animations/` |
| P7-B13 | `shaders/tunnel.frag` (as a porting reference, not a copy) | `Screenbox/Assets/Visualizers/Music Tunnel/` |
| P8-B2 | `Square44x44Logo.targetsize-*` PNGs → hicolor tree; `DefaultAudioVisual.png` | `Screenbox/Assets/`, `Screenbox/Assets/Icons/` |

Each copy updates `THIRD_PARTY.md` in the same commit. No asset is copied twice.
