#!/usr/bin/env bash
# Enforce the crate dependency boundaries described in context/architecture.md.
#
# Rather than grepping `cargo tree` text, this reads the resolved dependency graph from
# `cargo metadata` (JSON) and checks explicit forbidden edges, so a new dependency cannot
# sneak in through a renamed or re-exported path.
#
# Rules (see context/architecture.md §2 "Crate graph & dependency rules"):
#   R1  screenbox-core depends on no other workspace crate        (it is the bottom of the graph)
#   R2  screenbox-ui depends on no DB/VLC/media/core crate        (pure design/widget layer)
#   R3  screenbox-vlc depends on no UI/DB/media crate             (it only implements core contracts)
#   R4  screenbox-media / screenbox-db depend on core only
#   R5  screenbox-i18n depends on no workspace crate
#   R6  only screenbox-vlc may use `unsafe` or depend on libloading (FFI boundary)
#   R7  only screenbox-app may depend on screenbox-ui (it is the binary/composition root)
#
# Exit codes: 0 all rules pass, 1 a violation was found, 2 could not run (metadata/parse error).
set -uo pipefail
cd "$(dirname "$0")/.."

if ! command -v python3 >/dev/null 2>&1; then
  echo "check-deps: python3 is required" >&2
  exit 2
fi

cargo metadata --no-deps --format-version 1 > /tmp/screenbox-meta.$$.json 2>/tmp/screenbox-meta.$$.err
rc=$?
if [[ $rc -ne 0 ]]; then
  echo "check-deps: cargo metadata failed:" >&2
  cat /tmp/screenbox-meta.$$.err >&2
  rm -f /tmp/screenbox-meta.$$.json /tmp/screenbox-meta.$$.err
  exit 2
fi

python3 - /tmp/screenbox-meta.$$.json <<'PY'
import json
import sys
from pathlib import Path

meta = json.loads(Path(sys.argv[1]).read_text())
root = Path(meta["workspace_root"])

# Internal crate -> set of internal crates it must NOT depend on.
FORBIDDEN = {
    "screenbox-core": {
        "screenbox-media", "screenbox-db", "screenbox-vlc", "screenbox-ui",
        "screenbox-i18n", "screenbox-app",
    },
    "screenbox-ui": {
        "screenbox-core", "screenbox-media", "screenbox-db", "screenbox-vlc", "screenbox-app",
    },
    "screenbox-vlc": {
        "screenbox-media", "screenbox-db", "screenbox-ui", "screenbox-app", "screenbox-i18n",
    },
    "screenbox-media": {"screenbox-db", "screenbox-vlc", "screenbox-ui", "screenbox-app", "screenbox-i18n"},
    "screenbox-db": {"screenbox-media", "screenbox-vlc", "screenbox-ui", "screenbox-app", "screenbox-i18n"},
    "screenbox-i18n": {
        "screenbox-core", "screenbox-media", "screenbox-db", "screenbox-vlc", "screenbox-ui",
        "screenbox-app",
    },
    "screenbox-app": set(),
}

# Where a crate is allowed to depend on a given crate name.
ONLY_FROM = {
    "screenbox-ui": {"screenbox-app"},      # R7: only the app composes the UI
    "libloading": {"screenbox-vlc"},        # R6: only the FFI boundary loads native libraries
    "screenbox-vlc": {"screenbox-app"},     # only the app pulls in the playback backend
}

violations = []


def report(msg: str) -> None:
    """Record a violation once, preserving discovery order."""
    if msg not in violations:
        violations.append(msg)

packages = {p["name"]: p for p in meta["packages"]}
internal = set(packages) & set(FORBIDDEN)

for name in sorted(internal):
    pkg = packages[name]
    for dep in pkg["dependencies"]:
        dep_name = dep["name"]
        # Path/workspace-internal dependency (normal, build or dev).
        kind = dep.get("kind") or "normal"
        allowed_from = ONLY_FROM.get(dep_name)
        if dep_name in internal and dep_name in FORBIDDEN[name]:
            report(f"{name} -> {dep_name} ({kind}): forbidden edge")
        elif allowed_from is not None and name not in allowed_from:
            report(
                f"{name} -> {dep_name} ({kind}): only {sorted(allowed_from)} may depend on it"
            )

# R6: no `unsafe` outside screenbox-vlc. Scan source, not manifests.
for name in sorted(internal - {"screenbox-vlc"}):
    src = root / "crates" / name / "src"
    if not src.is_dir():
        continue
    for path in sorted(src.rglob("*.rs")):
        text = path.read_text(encoding="utf-8", errors="replace")
        for lineno, line in enumerate(text.splitlines(), 1):
            stripped = line.strip()
            if stripped.startswith("//"):
                continue
            if "unsafe" not in stripped:
                continue
            # Lint attributes that *forbid* unsafe are the rule, not a violation of it.
            if "unsafe_code" in stripped:
                continue
            # Doc comments mentioning `unsafe` are fine.
            if stripped.startswith(("///", "//!", "*")):
                continue
            report(f"{path.relative_to(root)}:{lineno}: `unsafe` outside screenbox-vlc")

# Sanity: every workspace crate should have a rule entry (so a new crate cannot be unclassified).
for name in sorted(internal):
    if name not in FORBIDDEN:
        report(f"{name}: new workspace crate has no dependency rule in scripts/check-deps.sh")

print(f"check-deps: {len(internal)} workspace crates, "
      f"{sum(len(FORBIDDEN[n]) for n in internal)} forbidden edges, "
      f"{len(ONLY_FROM)} single-owner rules")
if violations:
    print("check-deps: FAILED")
    for v in violations:
        print(f"  ✗ {v}")
    sys.exit(1)
print("check-deps: OK — dependency boundaries respected")
PY
rc=$?
rm -f /tmp/screenbox-meta.$$.json /tmp/screenbox-meta.$$.err
exit $rc
