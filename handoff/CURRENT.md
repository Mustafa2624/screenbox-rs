# CURRENT HANDOFF — Active Batch

**Updated:** 2026-12-17
**Project:** Screenbox → Linux (Rust) port, workspace `/home/zain/Projects/screenbox-rs`
**Reference source:** `/home/zain/Projects/screenbox` @ `e267e222` (GPL-3.0, read-only)
**Knowledge graph:** `/home/zain/Projects/screenbox/graphify-out/`
**Active batch:** **P3-B3 — Settings storage & contexts** (`IN_PROGRESS`)
**Plan:** `plan/phase-03-persistence-settings-search.md#p3-b3---settings-storage--contexts`
**Previous batches:** Phase 0 complete; Phase 1 complete; **Phase 2 complete**; **P3-B1 DONE** (`3488472`),
**P3-B2 DONE** (`feat(db): bind DTO SQL values and cover the library cache (P3-B2)`).

---

## 1. What is being done

Two things:

1. **The JSON settings store** at `$XDG_CONFIG_HOME/screenbox/settings.json` — the Linux replacement for UWP
   `ApplicationData.Current.LocalSettings.Values` (`IPropertySet`). Atomic write, corruption fallback, typed get/set.
2. **The four settings contexts** — already ported in `crates/screenbox-core/src/state/contexts.rs` (P1-B2) with
   exact keys/defaults; P3-B3 verifies them against source, adds the descriptor table, restart-required metadata,
   and the ported `SettingsContextTests` as integration tests.

Upstream sources:

- `Screenbox.Core/Services/ISettingsStorage.cs` (24), `SettingsStorage.cs` (36) — `GetValue<T>`/`SetValue<T>`.
- `Screenbox.Core/Contexts/Settings/{SettingsContextBase,GeneralSettingsContext,LibrarySettingsContext,
  PlaybackSettingsContext,PlayerSettingsContext}.cs` (141/51/44/58/161).
- `Screenbox.Core/Messages/SettingChangedMessage.cs` (20).
- Tests: `Screenbox.Core.Tests/Contexts/SettingsContextTests.cs` (160), `Helpers/MemorySettingsStorage.cs` (26).
- `Screenbox/Pages/SettingsPage.xaml` + `SettingsPageViewModel` for which settings are advanced/relaunch-required.

## 2. Already in place (do not rewrite)

- `SettingsStorage` trait + `SettingsStorageExt` + `SettingsStorageValue` (bool/i32/f64/String) in
  `crates/screenbox-core/src/state/contexts.rs`; `Arc<T>` shares one store across contexts.
- `MemorySettingsStorage` in `crates/screenbox-core/src/testing/`.
- `SettingsContextCore` with `get`/`set`, `get_enum`/`set_enum`, the write-through cache, the "first write always
  writes and notifies" rule, `PropertyChanged` local listeners, `PropertyChangedMessage<T>` and
  `SettingChangedMessage<C,T>` on the `MessageBus`.
- The four contexts as `settings_context!` tables with every upstream key, default and property name.
- `PersistedEnum::to_i32`/`from_i32` and the contiguous-from-zero test.

## 3. What P3-B3 must still do

### T3.3.1 JSON file store

- New `crates/screenbox-core/src/settings/store.rs` (or `state/settings_store.rs`) implementing `SettingsStorage`
  over a file:
  - **Format:** one flat JSON object `{ "<key>": <scalar> }` with the upstream key strings verbatim
    (`"General/Theme"`, `"Values/Volume"`, …). Values are JSON `bool`/`number`/`string`; **enums are numbers**
    (`PersistedEnum::to_i32`), because that is what `Set<TEnum>` writes into `IPropertySet` today, so an existing
    Windows settings export can be read.
  - `f64` must round-trip exactly (serde_json writes shortest-round-trip; do not format with `{}`).
  - **Load:** missing file → empty map (all defaults). Unreadable/malformed JSON → log, quarantine to
    `settings.json.corrupt` (overwrite, or `.corrupt.<utc ticks>` on failure, mirroring the DB quarantine), start
    empty. A value of the wrong JSON type is kept but simply fails the `T` downcast, which the trait already
    handles — do **not** fail the whole load for one bad entry.
  - **Write:** temp file in the same directory + `rename` (atomic on POSIX), `fsync` the file before rename and
    the directory after; create the directory first. Debounce is optional — the upstream store is write-through
    and settings writes are rare; prefer write-through for simplicity and correctness, and document it.
  - `XdgDirs` lives in `screenbox-media`, and `screenbox-core` may not depend on it: take the path in the
    constructor (`SettingsFile::new(path)`) and let `screenbox-app` resolve `XdgDirs::resolve().config`.
- Keep `#![forbid(unsafe_code)]`; only `std::fs` is needed.

### T3.3.2 Context verification + descriptors

- Build **one descriptor table** in `crates/screenbox-core/src/settings/descriptors.rs` (key, type, default,
  context, relaunch flag, upstream file:line) that the four `settings_context!` blocks can be checked against by a
  test, so a typo in a key literal fails the build rather than silently persisting a new key. **35 keys** total by
  the current tables (5 general + 4 library + 6 playback + 20 player, gestures included in the player's 20) —
  recount from source and record the number.
- **Relaunch-required:** audit `Screenbox/Pages/SettingsPage.xaml` and its view model for restart prompts. Known
  candidates: `Advanced/MultipleInstances` (single-instance mutex is created at startup) and
  `Values/GlobalArguments` (libvlc is created once). Language may or may not need one. Record what the source
  actually says — do not guess.
- **Default sanity:** `PlayerAutoResizeOption` default is `Never` (2), not variant 0 — already handled in the
  macro table; the descriptor test must assert defaults, not `Default::default()`.

### T3.3.3 Optional Windows data migration

- Best effort only: read a copied `screenbox.db` (schema already compatible, P3-B1) and, if a Windows
  `settings.dat`/registry export is not practical, document the key→JSON mapping so a user can hand-write it.
  Record the path-mapping caveat (Windows `C:\…` paths do not resolve on Linux).

### T3.3.4 Tests

- Port all 6 `SettingsContextTests` as `crates/screenbox-core/tests/settings.rs` (or extend
  `state_and_messaging.rs`): rewind-step write/no-op/notify-once, theme change broadcasts both messages, domain
  routing (a `PlayerSettingsContext` message is not seen by a `GeneralSettingsContext` recipient), position flags,
  global arguments, double overload.
- New store tests: round-trip every value type, exact `f64`, atomic replace leaves no temp file, missing file →
  defaults, corrupt file → quarantine + defaults, wrong-typed entry → default for that key only, concurrent
  writes from two handles do not lose a key (last write wins per file, no torn JSON), key with `/` round-trips.
- Descriptor test: every key in the table exists in a context and vice versa; defaults match source.

### Verification gate

- Descriptor table test lists every key (count recorded) and matches upstream source lines.
- Ported `SettingsContextTests` pass; restart-required metadata verified against `SettingsPage` source.
- Store handles a corrupt file by restoring defaults and quarantining; no partial writes on crash (temp+rename).
- `cargo test --workspace`, clippy `-D warnings`, rustdoc `-D warnings`, `./scripts/check-deps.sh`,
  `cargo deny check`, `./scripts/ci.sh` all green.

### Docs to update when done

- `context/persistence.md`: settings file format, key table (key, type, default, relaunch flag, source line),
  atomic-write and quarantine rules.
- `context/batch-log.md`: P3-B3 entry with evidence.
- `handoff/phase-03.md`: P3-B3 DONE; `BATCH_INDEX.md` + `plan/phase-03-…md` statuses; rewrite this file for P3-B4.

## 4. Practical commands & environment gotchas

```bash
cd /home/zain/Projects/screenbox-rs
cargo test -p screenbox-core
cargo test --workspace
cargo clippy --workspace --all-targets --all-features -- -D warnings
RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps
./scripts/check-deps.sh
cargo deny check
./scripts/ci.sh                           # full gate; --quick skips docs + release build
```

- `cargo fmt --all` after any `.rs` edit; CI starts with `cargo fmt --check`.
- `screenbox-core` must not depend on `screenbox-media`/`screenbox-db`/`screenbox-vlc`/`screenbox-ui`
  (`scripts/check-deps.sh` enforces it) — the store takes a path, it does not resolve XDG itself.
- `cargo::unused_dependencies = "warn"` is active; `serde_json` is currently only a **dev**-dependency of
  `screenbox-core`, so promote it to a normal dependency only when the store actually uses it.
- Clippy `-D warnings` rejects `field_reassign_with_default`, redundant closures, collapsible `if`, non-snake-case
  fn names; rustdoc `-D warnings` rejects private intra-doc links.
- Commit signing unavailable: write the message to a file and
  `git -c commit.gpgsign=false commit -F <file>`.
- Root `tests/fixtures/` and `tests/e2e/out/` are git-ignored; tracked test data lives under
  `crates/.../tests/fixtures/`. Keep `tests/e2e/runner.py`, `tests/baselines/budgets.json` and the `SBX_E2E`
  marker format untouched (P0-B4).
- Upstream C# tests cannot be executed here (no `dotnet`/`mono`/`csi`): port by reading source.

## 5. Facts worth not re-deriving

- **`GetValue<T>` semantics:** a stored value counts only if it really is a `T`; otherwise the default is
  returned. The port keeps that as a `dyn Any` downcast, which is why a hand-edited `settings.json` cannot crash
  a context.
- **First `set` always writes and always notifies**, even when the value equals storage's current one; only a
  later equal `set` is a no-op. Upstream's `SetCore` distinguishes "not cached yet" from "cached and equal".
- **Enum storage is `int`** (`(int)(object)value`), and a stored integer that is not a member falls back to the
  default on read (`E::from_i32(raw).unwrap_or(default)` in the port; upstream casts blindly, which is why the
  port's fallback is a documented hardening).
- **`SettingChangedMessage<TContext,TValue>` is typed by the context**, so a recipient registers for its own
  domain and never sees another context's changes (`SettingChangedMessage_RoutesExclusivelyToMatchingContextDomain`).
- **`PlayerSettingsContext` gesture defaults branch on `SystemInformation.IsXbox`**, which is always `false` on
  Linux (`helpers::system_info`), so the desktop values are the only ones that occur.
- **P3-B2 delivered** `crates/screenbox-db/src/bind.rs`, `RawCacheLoadResultDto::folder_paths_changed`/`is_empty`,
  8 cache integration tests and `examples/cache_bench.rs` (10k rows: save ~25 ms, load ~25 ms, 20.4 MB peak RSS).
