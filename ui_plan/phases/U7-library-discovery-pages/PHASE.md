# Phase U7 — Library & discovery pages

**Part:** II (integration) · **Status:** PENDING · **Depends on:** U2 (collections L6), U3 (inputs/dialogs L6), U6 (shell & services)
**Upstream spec:** `Screenbox/Pages/{HomePage,MusicPage,VideosPage,AllVideosPage,SongsPage,AlbumsPage,AlbumDetailsPage,ArtistsPage,ArtistDetailsPage,PlaylistsPage,PlaylistDetailsPage,FolderViewPage,FolderListViewPage,NetworkPage,PlayQueuePage}.xaml(.cs)`,
`Screenbox/Pages/Search/**`, `Screenbox.Core/ViewModels/**`.

**Goal:** every library and discovery page assembled from L6 components, bound to real ViewModels, with all upstream
states (loading, empty, error, filtered, selected).

**Exit criteria:** every page contract DONE; every page navigable from the shell; all page commands work; every empty/
error state uses the real ContentUnavailableView; user acceptance per page.

| Batch | Name | Depends on | Status |
|---|---|---|---|
| U7-B1 | Home page & recent cards | U2, U6 | PENDING |
| U7-B2 | Video library pages | U2, U6 | PENDING |
| U7-B3 | Music library pages | U2, U6 | PENDING |
| U7-B4 | Playlists pages & dialogs | U2, U3, U6 | PENDING |
| U7-B5 | Search experience | U2, U3, U6 | PENDING |
| U7-B6 | Network page & streaming | U3, U6 | PENDING |
| U7-B7 | Play queue page | U2, U5-B4, U6 | PENDING |

Each page batch uses the same per-page procedure:

1. Contract `C-PAGE-<Name>` from the upstream page XAML + code-behind + ViewModel.
2. Enumerate regions, controls, commands, bindings, states, dialogs and navigation entry/exit.
3. Build/integrate from existing L6 components; no page-local widget variants unless upstream has them.
4. Test: T1 ViewModel/state mapping; T3 AccessKit page semantics; T4 injected navigation and commands; T5 real
   services with seeded data; T6 widths/themes; T8 regressions.
5. Gate: every region present, every command works, every state reachable, zero open findings.

---

## U7-B1 — Home page & recent cards

- **Upstream:** `HomePage.xaml(.cs)`, `HomeViewModel`, recent/continue-watching cards.
- **Scope:** hero/continue section, recent shelves, card templates, play/shuffle, see-all navigation, loading skeleton,
  empty state, context menus, selection if upstream.
- **Tests:** card content model; click/play/shuffle; shelf overflow; empty/loading; a11y names; seeded recent list.
- **Gate:** every Home section present and driven.

## U7-B2 — Video library pages

- **Upstream:** `VideosPage`, `AllVideosPage`, `FolderViewPage`, `FolderListViewPage`.
- **Scope:** list/grid toggle, sorting/filtering, folder navigation + breadcrumb, selection + SelectionBar commands,
  context menus, empty/error states, play all.
- **Tests:** sort/filter reducers; breadcrumb chain; selection commands; folder navigation with seeded tree; a11y.
- **Linux:** library roots come from XDG user dirs; removable media from `/run/media/$USER`/`/media` mounts instead
  of `KnownFolders.RemovableDevices`; the `IsXbox` branch is not ported (`LINUX-SPECIFIC.md` §2).
- **Gate:** every view mode and folder path driven.

## U7-B3 — Music library pages

- **Upstream:** `MusicPage`, `SongsPage`, `AlbumsPage`, `AlbumDetailsPage`, `ArtistsPage`, `ArtistDetailsPage`.
- **Scope:** grouped music sections, song list, album/artist grids, details headers with artwork, play/shuffle, sorting,
  selection commands, context menus.
- **Tests:** grouping; details navigation; play actions; thumbnails; a11y; seeded library.
- **Gate:** every music route and action driven.

## U7-B4 — Playlists pages & dialogs

- **Upstream:** `PlaylistsPage`, `PlaylistDetailsPage`, playlist dialogs (create/rename/delete/add-to).
- **Scope:** playlist grid/list, create/rename/delete, add/remove items, reorder, play, context menus, confirmation
  dialogs, empty state.
- **Tests:** dialog flows; playlist mutations against the real service; reorder; a11y; seeded playlists.
- **Gate:** every dialog flow and mutation driven.

## U7-B5 — Search experience

- **Upstream:** `Screenbox/Pages/Search/**`, SearchViewModel, shell search suggestions.
- **Scope:** query input, suggestion dropdown, results grouped by media type, filters, no-results state, navigation to
  results, history if upstream.
- **Tests:** query/filter reducer; result grouping; suggestion keyboard; a11y; seeded index.
- **Gate:** every result type reachable; no-results state verified.

## U7-B6 — Network page & streaming

- **Upstream:** `NetworkPage`, network library source.
- **Scope:** server/network media browsing, URL opening, credentials dialog if upstream, loading/error states,
  streaming playback.
- **Tests:** browse with a local fixture server; credential dialog; error state; playback of a stream fixture.
- **Gate:** browse and stream against fixtures; errors handled.

## U7-B7 — Play queue page

- **Upstream:** `PlayQueuePage`.
- **Scope:** full-page queue using `C-PLR-PlayQueue`, current item, reorder, clear, play now.
- **Tests:** reorder/remove/play via the real queue service; a11y; long queue.
- **Gate:** all queue actions driven.

---

## Phase U7 gate

U7-B1..B7 DONE; every page navigable and driven with seeded data; empty/error states real; user acceptance per page;
`context/ui-design.md` § pages updated.