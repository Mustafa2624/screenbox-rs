# NOTICE — Screenbox for Linux

Screenbox for Linux is a Rust port of [Screenbox](https://github.com/huynhsontung/Screenbox) by Son Tung Huynh and
contributors, which is licensed under the GNU General Public License v3.0.

    Screenbox — a modern media player for Windows
    Copyright (C) 2022-2026 Son Tung Huynh and Screenbox contributors

    This program is free software: you can redistribute it and/or modify it under the terms of the
    GNU General Public License as published by the Free Software Foundation, version 3 of the License.

    This program is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY; without even
    the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the GNU General Public
    License for more details.

    You should have received a copy of the GNU General Public License along with this program.
    If not, see <https://www.gnu.org/licenses/>.

The full licence text is in [`LICENSE`](LICENSE).

## This port

Rust sources under `crates/` are a new work derived from the upstream C#/XAML implementation and are released under
the same licence (GPL-3.0-only). UI strings, icons, fonts and visualizer assets are carried over from upstream — see
[`THIRD_PARTY.md`](THIRD_PARTY.md) for their provenance and terms.

## Upstream third-party components

The upstream project bundles or links the following, and its `NOTICE.md` carries their full texts. They are recorded
here because the port reuses assets or links equivalent libraries:

| Component | Licence | Relevance to the port |
|---|---|---|
| LibVLCSharp | LGPL-2.1 | Upstream's managed libvlc binding. The port calls libvlc directly and does not ship LibVLCSharp code. |
| libvlc / VLC | LGPL-2.1-or-later (core), GPL-2.0-or-later (some modules) | Dynamically loaded at runtime, never bundled. See `context/playback.md`. |
| Windows UI Library (WinUI) | MIT | Fluent design language reference only; no code is ported. |
| Windows Community Toolkit | MIT | Behaviour reference for controls; reimplemented. |
| MVVM Toolkit | MIT | Architectural reference (see `docs/adr`); reimplemented with Rust idioms. |
| Microsoft.Data.Sqlite | MIT | Replaced by `rusqlite` with bundled SQLite (public domain). |
| ReswPlus | MIT | Replaced by the `.resw` extraction pipeline in `screenbox-i18n`. |
| Sentry | MIT | Not ported; crash reporting is opt-in and local-first in this port. |

## Bundled assets from upstream

| Asset | Path upstream | Licence / note |
|---|---|---|
| `ScreenboxFluentIcons.ttf`, `ScreenboxMDL2Assets.ttf` | `Screenbox/Assets/Fonts/` | Icon fonts generated from Microsoft's MDL2/Fluent icon set; see `THIRD_PARTY.md`. |
| `Music Tunnel` visualizer | `Screenbox/Assets/Visualizers/Music Tunnel/` | Ships its own `License.txt`; includes Montserrat under the SIL Open Font License 1.1. |
| App images/logos | `assets/images/`, `Screenbox/Assets/` | Project artwork, GPL-3.0 with the rest of the project. |
