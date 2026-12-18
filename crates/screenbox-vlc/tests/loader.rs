//! Loader and symbol-table tests against a real libvlc runtime.
//!
//! Everything here needs an actual `libvlc.so`. The tests **skip with an explanatory message** when none can be
//! found, so `cargo test -p screenbox-vlc` stays green on a machine without VLC, and the reference machine (which
//! has both a 3.x and a 4.x bundle) exercises every assertion. Enabling the `libvlc-tests` feature turns the skip
//! into a failure: asking for the feature is a statement that a runtime must be present, and silently passing
//! would hide a mis-set `SCREENBOX_LIBVLC_DIR` on the very machine that is supposed to prove the bindings.
//!
//! The symbol-table tests are the important ones: they assert that the hand-written `#[repr(C)]` tables resolve
//! **every** declared symbol against the runtime they claim to support, and that the 3.x-only and 4.x-only lists
//! really are disjoint. A typo in a symbol name or a wrong ABI split fails here instead of at the first play.
//!
//! `SCREENBOX_LIBVLC_DIR` selects the runtime; without it the loader falls back to its normal search order.

use screenbox_vlc::abi::v3::V3Api;
use screenbox_vlc::abi::v4::V4Api;
use screenbox_vlc::abi::{Backend, LoadError, TimeUnit};
use screenbox_vlc::loader;

/// The runtime for this process, or `None` when the machine has no libvlc.
///
/// With `libvlc-tests` enabled the absence of a runtime is a test failure, not a skip.
fn loaded() -> Option<&'static loader::Libvlc> {
    match loader::load() {
        Ok(lib) => Some(lib),
        Err(err) => {
            #[cfg(feature = "libvlc-tests")]
            panic!(
                "libvlc-tests is enabled but no runtime loaded: {err}\n\
                 set SCREENBOX_LIBVLC_DIR to the directory containing libvlc.so.<n>"
            );

            #[cfg(not(feature = "libvlc-tests"))]
            {
                eprintln!(
                    "skipping libvlc test: no runtime available ({err})\n\
                     set SCREENBOX_LIBVLC_DIR to the directory containing libvlc.so.<n>"
                );
                None
            }
        }
    }
}

/// Fail the test when no runtime is present, for assertions that must run on the reference machine.
macro_rules! require_libvlc {
    () => {
        match loaded() {
            Some(lib) => lib,
            None => return,
        }
    };
}

#[test]
fn loads_a_runtime_and_reports_its_backend() {
    let lib = require_libvlc!();

    assert!(
        matches!(lib.backend(), Backend::Vlc3 | Backend::Vlc4),
        "backend must be one of the two supported ABIs"
    );
    assert!(!lib.version().is_empty(), "version string must be present");
    assert!(
        lib.library_path().exists(),
        "loaded library path {} must exist",
        lib.library_path().display()
    );

    // Exactly one table is populated; the other accessor returns `None` so a caller cannot reach a missing symbol.
    match lib.backend() {
        Backend::Vlc3 => {
            assert!(lib.v3().is_some(), "3.x backend must expose the v3 table");
            assert!(lib.v4().is_none(), "3.x backend must not expose a v4 table");
        }
        Backend::Vlc4 => {
            assert!(lib.v4().is_some(), "4.x backend must expose the v4 table");
            assert!(lib.v3().is_none(), "4.x backend must not expose a v3 table");
        }
    }
}

#[test]
fn time_units_match_the_backend() {
    let lib = require_libvlc!();
    let expected = match lib.backend() {
        Backend::Vlc3 => TimeUnit::Milliseconds,
        Backend::Vlc4 => TimeUnit::Microseconds,
    };
    assert_eq!(lib.backend().time_unit(), expected);
}

#[test]
fn every_declared_symbol_resolves_in_its_own_table() {
    let lib = require_libvlc!();

    // The tables were resolved during `load()`, so reaching here already proves every symbol was found. This test
    // pins the *size* of the surface so a symbol cannot be silently dropped from a table during a refactor.
    match lib.backend() {
        Backend::Vlc3 => {
            assert!(
                V3Api::SYMBOLS.len() >= 120,
                "the v3 table should cover the full upstream surface, found {} symbols",
                V3Api::SYMBOLS.len()
            );
            assert!(lib.v3().is_some());
        }
        Backend::Vlc4 => {
            assert!(
                V4Api::SYMBOLS.len() >= 110,
                "the v4 table should cover the full upstream surface, found {} symbols",
                V4Api::SYMBOLS.len()
            );
            assert!(lib.v4().is_some());
        }
    }
}

#[test]
fn the_v3_and_v4_symbol_lists_do_not_overlap() {
    // Both lists are `&'static [&'static str]` constants, so this holds on any machine with or without libvlc.
    let v3_only: std::collections::HashSet<&str> = V3Api::V3_ONLY.iter().copied().collect();
    let v4_only: std::collections::HashSet<&str> = V4Api::V4_ONLY.iter().copied().collect();

    let overlap: Vec<&&str> = v3_only.intersection(&v4_only).collect();
    assert!(
        overlap.is_empty(),
        "a symbol cannot be exclusive to both ABIs: {overlap:?}"
    );

    // Every "only" symbol must actually be in the corresponding table, otherwise the list is documentation that
    // drifted away from the code.
    let v3_table: std::collections::HashSet<&str> = V3Api::SYMBOLS.iter().copied().collect();
    let v4_table: std::collections::HashSet<&str> = V4Api::SYMBOLS.iter().copied().collect();
    for symbol in &v3_only {
        assert!(
            v3_table.contains(*symbol),
            "{symbol} is listed as 3.x-only but absent from the v3 table"
        );
    }
    for symbol in &v4_only {
        assert!(
            v4_table.contains(*symbol),
            "{symbol} is listed as 4.x-only but absent from the v4 table"
        );
    }
}

#[test]
fn a_missing_directory_names_the_path() {
    let missing = std::path::PathBuf::from("/nonexistent/screenbox-vlc-test");
    let err = loader::load_from_directory(&missing).expect_err("a missing directory must not load");
    match err {
        LoadError::DirectoryMissing { path } => assert_eq!(path, missing),
        other => panic!("expected DirectoryMissing, got {other}"),
    }
}

#[test]
fn an_empty_directory_reports_a_missing_core() {
    let dir = std::env::temp_dir().join(format!("screenbox-vlc-empty-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let result = loader::load_from_directory(&dir);
    std::fs::remove_dir(&dir).ok();

    match result {
        Err(LoadError::CoreMissing { path }) => assert_eq!(path, dir),
        Err(other) => panic!("expected CoreMissing, got {other}"),
        Ok(_) => panic!("an empty directory cannot contain a libvlc runtime"),
    }
}

#[test]
fn the_backend_probe_agrees_with_the_version_string() {
    let lib = require_libvlc!();

    // The loader decides the ABI by probing for a symbol, never by parsing the version string. This test compares
    // the decision against that independent signal, so a probe that matched the wrong runtime would fail here.
    let version_major = lib
        .version()
        .split(['.', '-', ' '])
        .next()
        .and_then(|major| major.parse::<u32>().ok())
        .unwrap_or_else(|| panic!("unparseable version string {:?}", lib.version()));

    let expected = match version_major {
        3 => Backend::Vlc3,
        4 => Backend::Vlc4,
        other => panic!("unexpected libvlc major version {other}"),
    };
    assert_eq!(lib.backend(), expected, "version was {}", lib.version());

    // The probe symbol is in the 3.x table only: if it ever appeared in the 4.x table the probe would misclassify
    // a 4.x runtime as 3.x.
    let probe = "libvlc_media_player_event_manager";
    assert!(
        V3Api::SYMBOLS.contains(&probe),
        "the probe symbol belongs to the 3.x table"
    );
    assert!(
        !V4Api::SYMBOLS.contains(&probe),
        "the probe symbol must not be in the 4.x table"
    );
}
