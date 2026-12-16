#!/usr/bin/env python3
"""Verify that the generated artefacts match their upstream sources.

Three things can silently rot:

1. `crates/screenbox-i18n/resources/en-US/*.resw` drifting from `Screenbox/Strings/en-US/*.resw`.
2. `crates/screenbox-app/resources/Package.appxmanifest` drifting from `Screenbox/Package.appxmanifest`.
3. `crates/screenbox-i18n/src/generated.rs` or `crates/screenbox-app/resources/manifest.json` being stale relative
   to their inputs (someone edited a `.resw` or the manifest and forgot to rebuild).

Checks 1 and 2 need the upstream checkout, which a CI runner does not have. They are skipped with a notice when
`SCREENBOX_UPSTREAM` is unset or missing, so the gate stays green on a clean checkout while still catching drift on a
developer machine. Check 3 always runs: it re-runs the build scripts' logic by rebuilding and comparing the committed
files.

Usage:
    python3 scripts/check-generated.py [--upstream PATH]

Exit codes: 0 all checks pass, 1 drift detected, 2 could not run.
"""

from __future__ import annotations

import argparse
import hashlib
import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# (copied file in the workspace, path inside the upstream repository)
MIRRORED = [
    ("crates/screenbox-i18n/resources/en-US/Resources.resw", "Screenbox/Strings/en-US/Resources.resw"),
    (
        "crates/screenbox-i18n/resources/en-US/KeyboardResources.resw",
        "Screenbox/Strings/en-US/KeyboardResources.resw",
    ),
    (
        "crates/screenbox-i18n/resources/en-US/ManifestResources.resw",
        "Screenbox/Strings/en-US/ManifestResources.resw",
    ),
    ("crates/screenbox-app/resources/Package.appxmanifest", "Screenbox/Package.appxmanifest"),
]

GENERATED = [
    "crates/screenbox-i18n/src/generated.rs",
    "crates/screenbox-app/resources/manifest.json",
]


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def check_mirrors(upstream: Path) -> int:
    """Fail when a copied source file differs from upstream."""
    failures = 0
    for local_rel, upstream_rel in MIRRORED:
        local = ROOT / local_rel
        source = upstream / upstream_rel
        if not local.exists():
            print(f"  MISSING  {local_rel}", file=sys.stderr)
            failures += 1
            continue
        if not source.exists():
            print(f"  ?        {upstream_rel} not found upstream (skipped)")
            continue
        if digest(local) != digest(source):
            print(f"  DRIFT    {local_rel} != {upstream_rel}", file=sys.stderr)
            failures += 1
        else:
            print(f"  ok       {local_rel}")
    return failures


def check_generated() -> int:
    """Fail when a generated file is not what the build script would produce now."""
    before = {rel: digest(ROOT / rel) for rel in GENERATED if (ROOT / rel).exists()}
    missing = [rel for rel in GENERATED if rel not in before]
    if missing:
        for rel in missing:
            print(f"  MISSING  {rel}", file=sys.stderr)
        return len(missing)

    # Force the build scripts to re-run, then compare. `cargo build` alone will not re-run them when only the
    # generated output was edited, so touch the inputs first.
    for rel, _ in MIRRORED:
        os.utime(ROOT / rel, None)
    env = dict(os.environ, CARGO_TERM_COLOR="never")
    result = subprocess.run(
        ["cargo", "build", "--quiet", "-p", "screenbox-i18n", "-p", "screenbox-app"],
        cwd=ROOT,
        env=env,
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        print(result.stdout, file=sys.stderr)
        print(result.stderr, file=sys.stderr)
        print("  FAILED   cargo build failed; cannot verify generated files", file=sys.stderr)
        return 1

    failures = 0
    for rel in GENERATED:
        after = digest(ROOT / rel)
        if after != before[rel]:
            print(f"  STALE    {rel} was regenerated during the check", file=sys.stderr)
            failures += 1
        else:
            print(f"  ok       {rel}")
    return failures


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument(
        "--upstream",
        default=os.environ.get("SCREENBOX_UPSTREAM", str(Path.home() / "Projects" / "screenbox")),
        help="path to the upstream Screenbox checkout (default: ~/Projects/screenbox)",
    )
    args = parser.parse_args()

    upstream = Path(args.upstream)
    failures = 0

    print("generated files vs build scripts")
    failures += check_generated()

    print("mirrored sources vs upstream")
    if (upstream / "Screenbox").is_dir():
        failures += check_mirrors(upstream)
    else:
        print(f"  ?        upstream checkout not found at {upstream}; skipping source-drift check")

    if failures:
        print(f"\n{failures} problem(s) found", file=sys.stderr)
        return 1
    print("\nall generated artefacts are current")
    return 0


if __name__ == "__main__":
    sys.exit(main())
