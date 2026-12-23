# Linux-specific requirements (cross-cutting)

The target is **Linux**, not a Windows app reproduced on Linux. Upstream defines behaviour where it expresses
intent; Windows-only chrome, APIs and assumptions are replaced by Linux equivalents and recorded as deviations.
Every phase applies this checklist; the "Owning" lines name the batches that must prove each area.

Display policy: **Wayland first-class, X11 fallback.** Compositors are a test dimension (Hyprland, sway/wlroots,
GNOME/KDE where available), not an afterthought.

## 1. Window management & compositors

- Client-side decorations: the app draws its own titlebar; no server-side Windows chrome.
- **Caption buttons: close only.** No minimize/maximize buttons in the in-app titlebar: on Hyprland and other
  tiling compositors the window manager owns those actions. Approved by the user 2026-12-23. The drag region and
  the close action remain; maximize/minimize stay reachable through compositor keybinds.
- Tiling compositors (Hyprland): dialogs request floating; PiP and fullscreen are toplevels, not child windows;
  popups stay within the parent surface; focus stealing follows `xdg-activation`.
- No Win32 window styles, snap layouts, taskbar jump lists or Windows maximize animations.
- Monitor and scale-factor changes, multi-monitor with negative coordinates, 100/200 % and fractional scaling.
- Owning: U1-B2, U9-B3, U11-B5.

## 2. Services & desktop integration

freedesktop standards only: XDG base directories, XDG portals (file picker, open URI, notification, background,
screencast, global shortcuts, settings), D-Bus (single instance, MPRIS, `org.freedesktop.FileManager1`), `xdg-open`,
the trash spec, MIME associations. Each portal use has a documented fallback and both paths are tested.

Windows surface disposition (from the upstream scan):

| Windows surface | Used for | Linux disposition | Type |
|---|---|---|---|
| `StorageFile`/`StorageFolder` | file access everywhere | `std::fs` + XDG paths | substitute (core) |
| `FutureAccessList` | remember picked/recent files across sessions | XDG path persistence, token column preserved | substitute (core) |
| `KnownFolders` | Music/Videos/Removable | XDG user dirs; removable under `/run/media`/`/media` | substitute (core) |
| `ApplicationData` | settings/cache | XDG config/data/cache | substitute (core) |
| `Launcher` | open folder/URI | `xdg-open` / `org.freedesktop.FileManager1` | substitute (core) |
| `FileOpen/Save/FolderPicker` | pickers | XDG portal | substitute (core) |
| `SystemMediaTransportControls` | media keys/OSD | MPRIS2 | substitute (core) |
| `DisplayRequest` | keep screen on | logind/portal inhibitor | substitute (core) |
| `Package.Current` | app identity/install path | build/install metadata | substitute (core) |
| `DataTransfer`/`DataPackageView` | clipboard/DnD | winit/egui data device | substitute (core) |
| `MediaPlayer`/`MediaPlayerElement` | playback | libvlc + wgpu | substitute (core) |
| WinUI XAML/AutomationPeers | UI/a11y | egui + AccessKit | substitute (core) |
| `GlobalizationPreferences.Languages` | UI language | `LANG`/`LC_*` | substitute (core) |
| `SystemInformation.IsXbox` / Xbox device family | removable storage, library folders | **not ported**; desktop path always | **extra** |
| Lively wallpaper project + WebView2 | wallpaper hosting | **not ported** | **extra** |
| `ms-settings:` links | privacy/search settings | app Settings placeholder | deviation |
| Windows taskbar/jump lists | shell integration | none: the dock/compositor owns it | **extra** |

Owning: U6-B4, U9-B4, U10-B1/B2/B3, U12-B2; dispositions audited in U0-B1.

## 3. Appearance & theming

- Follow the system dark/light preference, accent colour, high contrast and reduced-motion setting where a portal
  or settings source exists; keep in-app overrides.
- Fonts: Segoe UI does not exist here. Use the project's bundled font strategy and verify metrics and layout at
  100/200 %.
- Respect the icon and cursor themes where practical; never ship Windows-only assets.
- Owning: U4-B5, U8-B1, U11-B3/B5.

## 4. Input, IME & clipboard

- Wayland text-input-v3 for IME; compose/dead keys; no global key grabs on Wayland (portal global shortcuts only).
- Clipboard and primary selection through the Wayland data device (X11 fallback); drag and drop through the data
  device; touchpad gestures; gamepad via evdev/SDL; cursor theme.
- Owning: U3-B1, U9-B1/B2, U11-B2.

## 5. Media, audio, video & hardware

- PipeWire/PulseAudio (ALSA fallback), libvlc output selection, wgpu backends (Vulkan/GL), VA-API/dmabuf where
  available.
- Screen-saver/sleep inhibition through logind or the portal; release on pause/stop/exit.
- Owning: U10-B5, U11-B4/B5.

## 6. Accessibility

- AccessKit on Linux reaches AT-SPI; verify with Orca/accerciser where available, plus keyboard-only and high
  contrast passes.
- Owning: U11-B3.

## 7. Packaging & sandboxing

- Flatpak with portals (Wayland socket, DRI device, MPRIS, notifications), deb/rpm, AppImage.
- Desktop file, MIME associations, metainfo, icon cache, installed-tree validation.
- Owning: U12-B1/B2.

## 8. Data & paths

XDG config/data/cache for settings, database, logs and thumbnails. No Windows paths, registry or KnownFolder
emulation in the production path.

## 9. Testing on Linux

- Automated: headless Xwayland `:9`.
- Wayland: a headless sway/wlroots compositor (or Hyprland when runnable) for marker smoke and, where possible,
  full runs; otherwise the exact deferred cells are recorded.
- `dbus-run-session`, portal mocks, isolated XDG dirs, PipeWire null sink, fake gamepad, AT-SPI tree.
- The T6 matrix in `TEST-STRATEGY.md` gains **compositor** and **portal availability** dimensions.

## 10. Approved Linux deviations register (seed)

| Item | Upstream | Linux | Reason | Approved |
|---|---|---|---|---|
| Titlebar caption buttons | minimize/maximize/close | **close only** | Hyprland/tiling compositors own min/max | yes (user, 2026-12-23) |
| Privacy settings action | `ms-settings:` | app Settings placeholder | no Windows settings | pending |
| Lively wallpaper | Lively | **not ported** | Windows-only extra, no substitute (user, 2026-12-23) | yes (user) |
| Xbox shell integration | WinRT/Xbox | **not ported**; gamepad input via evdev/SDL (core) | platform extra vs core input | pending |
| Visual goldens | screenshots | chat description | user rule (no screenshots) | yes (user) |
| Cast renderers | Windows devices | libvlc discoverers | platform capability | pending |

New deviations are appended here and in the owning contract; approval is required.

## 11. Wayland constraints that change the design

- **No client-side window positioning.** `--geometry`, saved bounds and window placement are X11-only. Under
  Wayland the compositor decides; the app records this as a documented limitation and relies on compositor rules.
- **CSD vs SSD is negotiated.** If the compositor forces server-side decorations, the app must not draw a second
  titlebar; it suppresses its own chrome and records the deviation.
- **No global key grabs.** Media keys and global shortcuts go through MPRIS or the global-shortcuts portal.
- **Clipboard does not outlive the app** without a clipboard manager; primary selection is separate.
- **Popups are constrained to their parent surface**; menus and tooltips must flip/clamp accordingly.
- **Activation is token-based** (`xdg-activation`), not "raise my window".
- **Fractional scaling** changes `pixels_per_point`; layout tests cover 100/200 % and a fractional value.
- **GPU/audio stacks vary** (Vulkan/GL, PipeWire/PulseAudio/ALSA); fallbacks are tested or documented.
