# CURRENT HANDOFF — Active Batch

**Updated:** 2026-12-18
**Project:** Screenbox → Linux (Rust) port, workspace `/home/zain/Projects/screenbox-rs`
**Reference source:** `/home/zain/Projects/screenbox` @ `e267e222` (GPL-3.0, read-only)
**Knowledge graph:** `/home/zain/Projects/screenbox/graphify-out/`
**Active batch:** **P3-B5 — Search service & index** (`IN_PROGRESS`)
**Plan:** `plan/phase-03-persistence-settings-search.md#p3-b5---search-service--index`
**Previous batches:** Phase 0, 1 and 2 complete; **P3-B1** (`3488472`), **P3-B2** (`8cec418`), **P3-B3**
(`61c2414`), **P3-B4** (`feat(playlists): port the playlist and playback-progress services (P3-B4)`) all DONE.
**Phase 3 ends with this batch** — when it is green, promote P4-B1 without asking (phase End Note).

---

## 1. What is being done

Port `Screenbox.Core/Services/SearchService.cs` (131 lines) — the local-library search used by the
`AutoSuggestBox` dropdown and the search results page. Two entry points:

- `SearchLocalLibrary(query)` → the five ranked category lists.
- `GetSuggestions(query)` → at most 10 dropdown suggestions, ranked by match quality.

Upstream sources (all read for this brief):

- `Screenbox.Core/Services/{ISearchService.cs, SearchService.cs}`.
- `Screenbox.Core/Models/{SearchResult.cs, SearchSuggestion.cs}`, `Enums/SearchSuggestionType.cs`.
- `Screenbox.Core/ViewModels/MainPageViewModel.cs:177–245` (the two call sites and `SelectSuggestion`'s type switch),
  `ViewModels/SearchResultPageViewModel.cs:52+` (how the result is consumed: `Take(5)` per section, `HasMore*`).
- `Screenbox.Core/Models/{MusicLibrary.cs, VideosLibrary.cs}` (the snapshot shapes being searched).
- **There is no `SearchServiceTests.cs` upstream** — the port writes its own cases from the branches.

## 2. Already in place (do not rewrite)

- `crates/screenbox-core/src/models/search.rs`: `SearchResult<S, A, B, P>` (`query`, `songs`, `videos`, `artists`,
  `albums`, `playlists`, `new`, `has_items`) and `SearchSuggestion<S, A, B, P>` +
  `SearchSuggestionData::{Media, Artist, Album, Playlist}` + `text_only`/`with_data`. 3 unit tests.
- `crates/screenbox-core/src/enums/search.rs`: `SearchSuggestionType` (`None`=0, `Song`=1, `Composer`=2, `Genre`=3,
  `Album`=4, `Artist`=5, `Video`=6, `Playlist`=7; `COUNT`=8). There is **no** `History` member (the phase plan guessed
  one; the source has none, and a test pins that).
- `crates/screenbox-core/src/models/library.rs`: `MusicLibrary<S, A, R>` (`songs() -> &[Arc<S>]`, `albums()`/
  `artists() -> &BTreeMap<String, Arc<_>>`, `genres()`, `empty()`), `VideosLibrary<V>` (`videos() -> &[Arc<V>]`),
  and the `Located` trait with the lazy case-insensitive location index.
- `crates/screenbox-core/src/state/contexts.rs`: `LibraryContext<MusicHandle, VideosHandle, S, A, R, V>`
  (`music()`, `videos()`), `PlaylistsContext<P>` (`playlists() -> &ObservableCollection<P>`, `as_slice`/`iter`/`len`).
- `crates/screenbox-core/src/runtime/registry.rs:255`: `service("ISearchService", "SearchService", "screenbox-media")`
  — the slot exists; the owner string says `screenbox-media`, which is where the architecture doc puts search.
- `screenbox-media` depends on `screenbox-core` and nothing else workspace-internal; it has an `examples/` dir
  (`probe_bench.rs`) for benchmarks.

## 3. What P3-B5 must still do

### T3.5.1 Matching semantics — port these rules exactly

Both entry points search **only the display name** (`MediaViewModel.Name`, `AlbumViewModel.Name`,
`ArtistViewModel.Name`, `PlaylistViewModel.Name`). Not artist/album/genre tags, not paths, not composers.

`SearchLocalLibrary(query)` per category (songs, videos, artists, albums, playlists, in that order internally):

1. `index = name.IndexOf(query, StringComparison.CurrentCultureIgnoreCase)`; keep `index >= 0`.
2. `OrderBy(index)` — **stable**, so equal ranks keep library order (`MusicLibrary.Songs` order; for albums/artists the
   dictionary's value order, see the deviation below).
3. Drop the index; the result is the ranked list.

There is **no result cap** in the service (the results page does `Take(5)` per section itself) and **no query guard**:
`SearchLocalLibrary("")` matches every item at index 0 (upstream's caller trims and checks `Length > 0` first).

`GetSuggestions(query)`:

1. `query.trim()` empty → `[]`.
2. `result = SearchLocalLibrary(trimmed)`.
3. Candidates: up to **6 per category** (`MaxSuggestionsPerCategory`), in category order songs → videos → artists →
   albums → playlists, each carrying `(type, name, entity)`.
4. Rank each candidate with `GetRanking(text, query)`:
   - `text` or `query` blank → `-1`.
   - `index = text.IndexOf(query, CurrentCultureIgnoreCase)`.
   - **if `query` contains a space, or `index < 0` → return `index` as f64.**
   - else `wordRank = average of `word.IndexOf(query)` over the words of `text` that contain it`
     (`text.Split(' ')`, `RemoveEmptyEntries`, `.Where(i => i >= 0).Average()`).
   - `return index * 0.1 + wordRank` (`IndexWeightFactor = 0.1`).
5. **Stable** sort ascending by rank, `Take(10)` (`MaxTotalSuggestions`).
6. Empty result → one `SearchSuggestionType::None` with the trimmed query and **no** data.

`index < 0` inside `GetRanking` is effectively unreachable for non-blank candidates (they came from the same
`IndexOf`), but keep it: it is what makes a whitespace text rank `-1` and sort first. The `Average()` is over at least
one word whenever the branch is reached (a match without a space in the query cannot span two words), so no
empty-sequence case exists — if the port uses a fold, assert that rather than inventing a `0.0`.

### T3.5.2 Where it lives and how it is called

- Add `pub trait Named { fn name(&self) -> &str; }` next to `Located` in `models/library.rs`. It is the same
  inversion `Located` already is: the concrete view models (`MediaViewModel`, `AlbumViewModel`, `ArtistViewModel`,
  `PlaylistViewModel`) implement it in P5-B3.
- Put the algorithm in `crates/screenbox-media/src/search.rs` (registry owner, architecture §"crates") as **pure
  functions over borrowed inputs**, because the service holds no state and generic entity types cannot be `dyn`:

  ```rust
  pub fn search_local_library<S: Named, A: Named, B: Named, P: Named>(
      query: &str,
      songs: &[Arc<S>],
      videos: &[Arc<S>],
      artists: &BTreeMap<String, Arc<A>>,
      albums: &BTreeMap<String, Arc<B>>,
      playlists: &[Arc<P>],
  ) -> SearchResult<S, A, B, P>;

  pub fn get_suggestions<S: Named, A: Named, B: Named, P: Named>(/* same inputs */)
      -> Vec<SearchSuggestion<S, A, B, P>>;
  ```

  One `S` for songs and videos: `SearchResult<S, A, B, P>` already declares `videos: Vec<Arc<S>>`, and upstream has
  one `MediaViewModel` for both. The library types are `MusicLibrary<S, A, R>` / `VideosLibrary<V>`, so a caller
  passes `music.songs()` and `videos.videos()` — which unify as soon as `S == V`, and P5-B3 makes both
  `MediaViewModel`. Do **not** add a fifth type parameter to `SearchResult`; that would touch a model P1-B1 already
  settled.
- No trait is needed. The functions are stateless and generic, nothing holds a `dyn SearchService`, and
  `CORE_REGISTRATIONS` is a data-only checklist (`validate_core_registrations` checks names/categories, never that a
  trait exists). Add a trait only if a call site needs one.
- **Performance:** one `to_lowercase` per name per query would allocate 50k strings. Lowercase the *query* once and
  scan with an allocation-free case-insensitive substring search (chars + `to_lowercase` per character, or ASCII fast
  path with a Unicode fallback). Budget: **50k songs < 16 ms** (`context/performance.md` §1). If a plain scan misses
  the budget, a lazily built lowercase index (`OnceLock<Vec<(folded_name, index)>>`) is acceptable, but only with a
  measured before/after — correctness first.

### T3.5.3 Deviations to document (do not silently "fix")

- **`CurrentCultureIgnoreCase` → Unicode lowercase folding.** Same divergence already documented for
  `helpers::genre` and `LocationIndex`: Turkish dotless-ı, `ß`/`SS` and a few other pairs differ from .NET's
  culture-aware comparison. English tags are identical.
- **Album/artist tie order.** Upstream iterates `IReadOnlyDictionary.Values`, which for `Dictionary<,>` is insertion
  order but unspecified; the port's `BTreeMap` is key order. `OrderBy` is stable, so this only reorders *equal-rank*
  albums/artists. Document it; do not switch to `HashMap` to imitate an unspecified order.
- **`IndexOf` returns a UTF-16 code-unit index in .NET, a byte index in Rust.** The rank compares indexes of the same
  string across candidates, so a multi-byte name can rank differently. Either rank on `chars()` positions (closer to
  .NET's *ordering*, since both are monotone in the same prefix) or on byte offsets (cheaper) — **pick chars** and
  record why: two names whose match starts at the same character must tie, which byte offsets can break for non-ASCII.
- `SearchResultPageViewModel`'s `Take(5)` + `HasMore*` are P5-B3/P7-B6; the service returns everything.

### T3.5.4 Tests and benchmark

- `crates/screenbox-media/tests/search.rs` (or core, wherever the functions land): matching is name-only and
  case-insensitive; rank ordering (earlier match first); stable ties keep library order; every category; empty query
  returns everything at index 0; no-match returns empty lists; suggestions: whitespace → empty, per-category cap 6,
  total cap 10, `None` fallback with the trimmed text and no data, the space-in-query branch, the word-rank formula
  (a name whose match starts later in a later word ranks worse), and the category-order tie-break.
- `crates/screenbox-media/examples/search_bench.rs`: 50k synthetic songs, time `search_local_library` (cold and warm)
  and `get_suggestions`; record p50/p95 in `context/performance.md` under a new "P3-B5 search" subsection.

### Verification gate

- All ported/derived search cases pass; 50k-song query under 16 ms (record the number); no per-query allocation of
  per-item strings on the scan path (state how you checked — e.g. the benchmark's allocator or a code read).
- `cargo test --workspace`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`,
  `RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps`, `./scripts/check-deps.sh`, `cargo deny check`,
  `./scripts/ci.sh` all green.

### Docs to update when done

- `context/batch-log.md`: P3-B5 entry (matching semantics, deviations, benchmark numbers, evidence table).
- `context/performance.md`: the 50k search measurement.
- `context/architecture.md`: search module row + the "Phase 3 complete" note.
- `handoff/phase-03.md`: P3-B5 DONE and **phase complete**; `BATCH_INDEX.md` + `plan/phase-03-…md` statuses;
  rewrite this file for **P4-B1** (libvlc FFI & safe bindings) and move to Phase 4.

## 4. Practical commands & environment gotchas

```bash
cd /home/zain/Projects/screenbox-rs
cargo test -p screenbox-media
cargo test --workspace
cargo clippy --workspace --all-targets --all-features -- -D warnings
RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps
./scripts/check-deps.sh
cargo deny check
./scripts/ci.sh                           # full gate; --quick skips docs + release build
cargo run --release -p screenbox-media --example search_bench
```

- `cargo fmt --all` after any `.rs` edit; CI starts with `cargo fmt --check`.
- `screenbox-media` may depend on `screenbox-core` only (plus third-party). It must not use `unsafe`.
- `cargo::unused_dependencies = "warn"` is active: add a dependency only when the code uses it.
- Clippy `-D warnings` rejects `field_reassign_with_default`, redundant closures, `collapsed_ref_to_slice_refs`/
  `cloned_ref_to_slice_refs`, collapsible `if`, non-snake-case fn names, `inconsistent_digit_grouping`;
  `clippy::float_cmp` fires on `assert_eq!(f64, f64)` — compare with a tolerance or assert the *order*.
- rustdoc `-D warnings` rejects private/incorrect intra-doc links.
- Commit signing unavailable: write the message to a file and `git -c commit.gpgsign=false commit -F <file>`.
- Root `tests/fixtures/` and `tests/e2e/out/` are git-ignored; tracked test data lives under
  `crates/.../tests/fixtures/`. Keep `tests/e2e/runner.py`, `tests/baselines/budgets.json` and the `SBX_E2E` marker
  format untouched (P0-B4).
- Upstream C# tests cannot be executed here (no `dotnet`/`mono`/`csi`): port by reading source.

## 5. Facts worth not re-deriving

- **`SearchService` is stateless and takes its inputs from `LibraryContext`/`PlaylistsContext`**, so there is nothing
  to subscribe to and no cache to invalidate: a search always reads the current snapshot.
- **Only `Name` is searched.** Artist/album/genre fields are not.
- **`GetSuggestions` caps at 6 per category and 10 total**, ranks with `index * 0.1 + average word index`, and falls
  back to a single `None` suggestion carrying the trimmed query when nothing matches.
- **`SearchResult` has no cap** and no empty-query guard; the callers trim and check length.
- **No upstream test file** exists for the search service, so the port's cases are derived from the branches.
- **`SearchSuggestionType` has no `History`** member; `Composer` and `Genre` exist but are never produced by
  `GetSuggestions`.
- P3-B4 facts that P5/P7 depend on: `PlaylistService::delete_playlist` deletes the DB row before the collage;
  `add_to_playlist` returns `Ok(())` for an empty list *before* loading; the tracker never reads a setting and the
  `PersistPlaybackPosition`/`RestorePlaybackPosition`/throttle/near-end rules live in `SeekBarViewModel` (P4/P7);
  `PlaybackProgressTracker::register_suspend_handler` is called on the UI thread because `Subscription` is `!Send`.
