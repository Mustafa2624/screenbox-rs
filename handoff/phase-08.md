> **Authority note (2026-12-23):** historical ledger. P6 delivered (acceptance re-verified by `ui_plan` U0–U5);
> P7–P10 are frozen and superseded by `ui_plan/` (see `ui_plan/COVERAGE-MAP.md`). Live status lives in
> `ui_plan/LEDGER.md` and `handoff/CURRENT.md`.

# Handoff Ledger — Phase 8: Linux Platform Integration

Plan: `../plan/phase-08-platform-integration.md` · Active handoff: `CURRENT.md`

| Batch | Name | Status | Completed |
|---|---|---|---|
| P8-B1 | MPRIS2 & media transport | PENDING | — |
| P8-B2 | Desktop integration & file associations | PENDING | — |
| P8-B3 | Network shares & remote browsing | PENDING | — |
| P8-B4 | Casting & renderer discovery | PENDING | — |

---

## P8-B1 — MPRIS2 & media transport

- **Status:** PENDING · **Plan:** ../plan/phase-08-platform-integration.md#p8-b1---mpris2--media-transport
- **What:** `org.mpris.MediaPlayer2.screenbox` service (root + Player interfaces, metadata/artwork mapping, signals, actions
  to queue/player via messages), replacement of P4-B6 transport trait fake, screen-saver inhibitor via D-Bus with mock tests.
- **How:** tasks T8.1.1–T8.1.4; private session-bus D-Bus integration tests; E2E `mpris_control` using gdbus/busctl/playerctl
  (helper `scripts/mpris_drive.sh`); PropertiesChanged + artwork URL checks; no-crash when bus unavailable.
- **Next:** after P4-B6 + P7-B10 → implement MPRIS + inhibitor, run bus tests/E2E, table metadata mapping in context, promote P8-B2.

## P8-B2 — Desktop integration & file associations

- **Status:** PENDING · **Plan:** ../plan/phase-08-platform-integration.md#p8-b2---desktop-integration--file-associations
- **What:** `screenbox.desktop` + MIME list generated from manifest/FilesHelpers, icons/app-id, single-instance activation
  over D-Bus respecting `Advanced/MultipleInstances`, file/URI CLI activation + raise token, FileManager1/xdg-open,
  desktop notifications mapping, metadata validation.
- **How:** tasks T8.2.1–T8.2.5; E2E `file_activation` (cold file arg, second-instance forward, multi-instance true, missing
  file) with isolated XDG; desktop-file/MIME validation tests; stubs for open-folder/open-with.
- **Next:** after P7-B1 + P2-B2 → implement + E2E, record activation flow in context, promote P8-B3.

## P8-B3 — Network shares & remote browsing

- **Status:** PENDING · **Plan:** ../plan/phase-08-platform-integration.md#p8-b3---network-shares--remote-browsing
- **What:** Audit upstream Network page capability; Linux `NetworkDiscovery` backends (GVFS mounts, avahi SMB browse,
  smbclient fallback, saved manual locations JSON), credential policy (no plaintext persistence; libvlc options/dialog),
  libvlc protocol/module support check.
- **How:** tasks T8.3.1–T8.3.4; unit tests for parser/CRUD, graceful absent-tools tests, env-gated real SMB (`SCREENBOX_TEST_SMB_URL`),
  E2E `network_page` with manual HTTP location add/remove/play; capability matrix recorded.
- **Next:** after P4-B1 + P7-B7 → finalize network backend + E2E, document schemes/credentials in context, promote P8-B4.

## P8-B4 — Casting & renderer discovery

- **Status:** PENDING · **Plan:** ../plan/phase-08-platform-integration.md#p8-b4---casting--renderer-discovery
- **What:** Finalize libvlc renderer discoverer on Linux (modules present, lifecycle), `CastControl` UI (list/connect/
  stop/empty/error, Ctrl+K), CastService wiring into player context, test-mode renderer injection.
- **How:** tasks T8.4.1–T8.4.4; fake discoverer unit tests for CastControlViewModel state machine; 100-cycle start/stop
  leak smoke; E2E `cast_ui` (open flyout/button/Ctrl+K, mock connect/disconnect); goldens.
- **Next:** after P4-B4 → implement + E2E, document Cone libvlc renderer capabilities/limits in `context/playback.md`;
  Phase 8 complete → promote P9-B1.
