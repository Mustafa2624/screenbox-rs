#!/usr/bin/env python3
"""Tolerance-based comparison for the P6-B2 component-gallery goldens (P-022).

The capture script writes PNGs; this script is the regression gate that compares a candidate
capture against the committed reference set in ``tests/golden/p6-b2/``.

Usage:
    scripts/compare_widget_goldens.py --candidate /tmp/goldens
    scripts/compare_widget_goldens.py --capture            # capture fresh goldens, then compare
    scripts/compare_widget_goldens.py --reference DIR --candidate DIR

A pixel counts as different when any RGB channel differs by more than ``--tolerance`` (default 3,
which absorbs GPU/AA jitter). A golden passes when the differing-pixel ratio is at most
``--max-pixel-ratio`` (default 0.002 = 0.2 %) and the mean absolute channel difference is at most
``--max-mean-diff`` (default 0.75). Missing or extra PNGs also fail the comparison.

``--capture`` runs ``scripts/capture_widget_goldens.sh`` into a temporary directory with
``DISP_LOW``/``DISP_HIGH`` honoured (default 7/8; set them to avoid a running MCP gallery).

Exit codes: 0 pass, 1 mismatch/missing files, 2 setup error (missing Pillow/directory).
"""
from __future__ import annotations

import argparse
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_REFERENCE = ROOT / "tests" / "golden" / "p6-b2"


def load_rgb(path: Path):
    try:
        from PIL import Image
    except ImportError as error:  # pragma: no cover - environment check
        raise SystemExit("compare_widget_goldens: Pillow (PIL) is required") from error
    with Image.open(path) as image:
        return image.convert("RGB")


def compare_pair(reference: Path, candidate: Path, tolerance: int, max_ratio: float, max_mean: float):
    """Return (passed, detail) for one reference/candidate pair."""
    from PIL import ImageChops

    ref_image = load_rgb(reference)
    cand_image = load_rgb(candidate)
    if ref_image.size != cand_image.size:
        return False, f"size differs: {ref_image.size} vs {cand_image.size}"
    diff = ImageChops.difference(ref_image, cand_image)
    # Per-channel absolute difference.
    channels = diff.split()
    max_channel = ImageChops.lighter(ImageChops.lighter(channels[0], channels[1]), channels[2])
    histogram = max_channel.histogram()
    total_pixels = ref_image.size[0] * ref_image.size[1]
    differing = sum(histogram[tolerance + 1 :])
    ratio = differing / total_pixels if total_pixels else 0.0
    # Mean absolute difference over all channels (sum of per-channel absolute differences divided
    # by the number of channel samples).
    channel_sum = sum(
        sum(i * count for i, count in enumerate(channel.histogram())) for channel in channels
    )
    mean_diff = channel_sum / (3 * total_pixels) if total_pixels else 0.0
    passed = ratio <= max_ratio and mean_diff <= max_mean
    detail = f"diff_px={differing}/{total_pixels} ({ratio:.4%}), mean_abs={mean_diff:.3f}"
    return passed, detail


def capture_fresh(displays: tuple[str, str]) -> Path:
    out = Path(tempfile.mkdtemp(prefix="screenbox-goldens-"))
    env = os.environ.copy()
    env["OUT"] = str(out)
    env["DISP_LOW"], env["DISP_HIGH"] = displays
    print(f"capturing fresh goldens into {out} (displays :{displays[0]}/:{displays[1]})")
    subprocess.run(["bash", str(ROOT / "scripts" / "capture_widget_goldens.sh")], cwd=ROOT, env=env, check=True)
    return out


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--reference", type=Path, default=DEFAULT_REFERENCE)
    parser.add_argument("--candidate", type=Path, default=None)
    parser.add_argument("--capture", action="store_true", help="capture fresh goldens first, then compare")
    parser.add_argument("--tolerance", type=int, default=3, help="per-channel tolerance (0-255)")
    parser.add_argument("--max-pixel-ratio", type=float, default=0.002, help="max fraction of differing pixels")
    parser.add_argument("--max-mean-diff", type=float, default=0.75, help="max mean absolute channel difference")
    parser.add_argument("--disp-low", default=os.environ.get("DISP_LOW", "7"))
    parser.add_argument("--disp-high", default=os.environ.get("DISP_HIGH", "8"))
    args = parser.parse_args()
    if args.tolerance < 0:
        print("--tolerance must be >= 0", file=sys.stderr)
        return 2

    reference: Path = args.reference
    if not reference.is_dir():
        print(f"reference directory not found: {reference}", file=sys.stderr)
        return 2
    temporary = None
    if args.capture:
        try:
            temporary = capture_fresh((args.disp_low, args.disp_high))
        except (subprocess.CalledProcessError, OSError) as error:
            print(f"fresh golden capture failed: {error}", file=sys.stderr)
            return 2
        candidate = temporary
    elif args.candidate is not None:
        candidate = args.candidate
    else:
        print("either --candidate DIR or --capture is required", file=sys.stderr)
        return 2
    if not candidate.is_dir():
        print(f"candidate directory not found: {candidate}", file=sys.stderr)
        return 2

    try:
        reference_files = {p.name for p in reference.glob("*.png")}
        candidate_files = {p.name for p in candidate.glob("*.png")}
        missing = sorted(reference_files - candidate_files)
        extra = sorted(candidate_files - reference_files)
        failed = 0
        if not reference_files:
            print(f"no reference PNGs in {reference}", file=sys.stderr)
            return 2
        for name in sorted(reference_files & candidate_files):
            passed, detail = compare_pair(
                reference / name,
                candidate / name,
                args.tolerance,
                args.max_pixel_ratio,
                args.max_mean_diff,
            )
            status = "PASS" if passed else "FAIL"
            print(f"{status}  {name}  {detail}")
            if not passed:
                failed += 1
        for name in missing:
            print(f"MISSING  {name}")
        for name in extra:
            print(f"EXTRA    {name}")
        if missing or extra:
            failed += len(missing) + len(extra)
        print(
            f"{len(reference_files & candidate_files)} compared, {failed} failed "
            f"(tolerance={args.tolerance}, max_pixel_ratio={args.max_pixel_ratio}, max_mean_diff={args.max_mean_diff})"
        )
        return 1 if failed else 0
    finally:
        if temporary is not None:
            shutil.rmtree(temporary, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
