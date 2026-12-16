#!/usr/bin/env python3
"""Sample memory, CPU and thread counts for a running process and check budgets.

Reads `/proc/<pid>/status` (VmRSS, VmHWM, Threads) and `/proc/<pid>/stat` (utime+stime)
so it works on any Linux without extra packages. Output is a JSON timeline plus a
human-readable summary; with `--check` it compares the peak values against
`tests/baselines/budgets.json` and exits non-zero on a breach.

Usage:
    # attach to an already-running process
    python3 scripts/bench.py --pid 1234 --duration 10 --label idle --check idle_rss_mb.empty_library

    # launch a command, sample it, and stop it afterwards
    python3 scripts/bench.py --spawn "target/release/screenbox --test-mode" --duration 20 --out /tmp/bench.json

    # list the budget keys you can pass to --check
    python3 scripts/bench.py --list-budgets

Exit codes: 0 ok, 1 budget breach or process died, 2 bad arguments.
"""
from __future__ import annotations

import argparse
import json
import os
import shlex
import signal
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BUDGETS = ROOT / "tests" / "baselines" / "budgets.json"
CLK_TCK = os.sysconf("SC_CLK_TCK") if hasattr(os, "sysconf") else 100


def read_status(pid: int) -> dict[str, int]:
    """Return VmRSS/VmHWM (kB), Threads, and VmSize from /proc/<pid>/status."""
    values: dict[str, int] = {}
    try:
        with open(f"/proc/{pid}/status", encoding="utf-8") as handle:
            for line in handle:
                key, _, rest = line.partition(":")
                if key in {"VmRSS", "VmHWM", "VmSize", "Threads"}:
                    values[key] = int(rest.strip().split()[0])
    except (FileNotFoundError, ProcessLookupError):
        return {}
    return values


def read_cpu_seconds(pid: int) -> float | None:
    """Return total CPU seconds consumed so far, from /proc/<pid>/stat fields 14+15."""
    try:
        with open(f"/proc/{pid}/stat", encoding="utf-8") as handle:
            fields = handle.read().rsplit(")", 1)[1].split()
    except (FileNotFoundError, ProcessLookupError, IndexError):
        return None
    # After the comm field: state is index 0, so utime=11, stime=12 in this slice.
    try:
        utime = int(fields[11])
        stime = int(fields[12])
    except (IndexError, ValueError):
        return None
    return (utime + stime) / CLK_TCK


def read_pss(pid: int) -> int | None:
    """PSS in kB from smaps_rollup (more accurate than RSS for shared pages)."""
    try:
        with open(f"/proc/{pid}/smaps_rollup", encoding="utf-8") as handle:
            for line in handle:
                if line.startswith("Pss:"):
                    return int(line.split()[1])
    except (FileNotFoundError, ProcessLookupError, PermissionError):
        return None
    return None


def load_budgets() -> dict:
    try:
        return json.loads(BUDGETS.read_text())
    except FileNotFoundError:
        return {"budgets": {}}


def flatten_budgets(budgets: dict) -> dict[str, float]:
    """Turn {"idle_rss_mb": {"empty_library": 70}} into {"idle_rss_mb.empty_library": 70}.

    Both the shipping `budgets` group and the `harness_budgets` regression guards are flattened;
    the latter are prefixed `harness.` so a run cannot confuse the two.
    """
    flat: dict[str, float] = {}
    for group_name, prefix in (("budgets", ""), ("harness_budgets", "harness.")):
        group = budgets.get(group_name)
        if not isinstance(group, dict):
            continue
        for name, spec in group.items():
            if not isinstance(spec, dict):
                continue
            for key, value in spec.items():
                if isinstance(value, (int, float)):
                    flat[f"{prefix}{name}.{key}"] = float(value)
    return flat


def sample(pid: int, interval: float, duration: float, label: str) -> dict:
    """Collect a timeline of samples for `duration` seconds."""
    samples = []
    cpu_start = read_cpu_seconds(pid)
    t0 = time.monotonic()
    peak = {"rss_kb": 0, "hwm_kb": 0, "threads": 0, "pss_kb": 0}

    while True:
        elapsed = time.monotonic() - t0
        if elapsed > duration:
            break
        status = read_status(pid)
        if not status:
            break
        cpu = read_cpu_seconds(pid)
        pss = read_pss(pid)
        entry = {
            "t": round(elapsed, 3),
            "rss_kb": status.get("VmRSS", 0),
            "hwm_kb": status.get("VmHWM", 0),
            "pss_kb": pss,
            "threads": status.get("Threads", 0),
            "cpu_s": None if cpu is None else round(cpu, 3),
        }
        samples.append(entry)
        peak["rss_kb"] = max(peak["rss_kb"], entry["rss_kb"])
        peak["hwm_kb"] = max(peak["hwm_kb"], entry["hwm_kb"])
        peak["pss_kb"] = max(peak["pss_kb"], pss or 0)
        peak["threads"] = max(peak["threads"], entry["threads"])
        time.sleep(interval)

    cpu_end = read_cpu_seconds(pid)
    cpu_used = None
    if cpu_start is not None and cpu_end is not None:
        cpu_used = round(cpu_end - cpu_start, 3)
    wall = time.monotonic() - t0
    return {
        "label": label,
        "pid": pid,
        "duration_s": round(wall, 3),
        "interval_s": interval,
        "samples": samples,
        "peak": peak,
        "cpu_seconds": cpu_used,
        "cpu_percent_of_one_core": round(cpu_used / wall * 100.0, 1) if cpu_used and wall else None,
        "avg_rss_mb": round(sum(s["rss_kb"] for s in samples) / len(samples) / 1024, 1) if samples else None,
        "peak_rss_mb": round(peak["rss_kb"] / 1024, 1),
        "peak_pss_mb": round(peak["pss_kb"] / 1024, 1) if peak["pss_kb"] else None,
    }


def check_budgets(result: dict, checks: list[str], flat: dict[str, float]) -> int:
    """Compare measured peaks to budgets. Returns number of breaches."""
    breaches = 0
    for key in checks:
        if key not in flat:
            print(f"  ? {key}: no such budget (use --list-budgets)", file=sys.stderr)
            breaches += 1
            continue
        budget = flat[key]
        if key.endswith("rss_mb") or "rss_mb." in key:
            measured = result["peak_rss_mb"]
            unit = "MB"
        elif key.startswith("idle_cpu_percent"):
            measured = result["cpu_percent_of_one_core"] or 0.0
            unit = "%"
        elif "first_frame_ms" in key:
            measured = result.get("first_frame_ms")
            unit = "ms"
        elif key.startswith("frame_time"):
            measured = result.get("frame_p95_ms")
            unit = "ms"
        else:
            print(f"  ? {key}: no automatic comparison for this budget yet", file=sys.stderr)
            continue
        if measured is None:
            print(f"  ? {key}: nothing measured")
            continue
        status = "ok" if measured <= budget else "BREACH"
        print(f"  {status:6s} {key}: measured {measured} {unit} (budget {budget} {unit})")
        if measured > budget:
            breaches += 1
    return breaches


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    source = parser.add_mutually_exclusive_group(required=False)
    source.add_argument("--pid", type=int, help="sample an existing process")
    source.add_argument("--spawn", help="launch this command and sample it")
    parser.add_argument("--duration", type=float, default=10.0, help="seconds to sample (default 10)")
    parser.add_argument("--interval", type=float, default=0.25, help="seconds between samples (default 0.25)")
    parser.add_argument("--label", default="run", help="label stored in the JSON output")
    parser.add_argument("--out", help="write JSON timeline to this path")
    parser.add_argument("--check", nargs="*", default=[], metavar="BUDGET", help="budget keys to enforce")
    parser.add_argument("--list-budgets", action="store_true", help="print available budget keys and exit")
    args = parser.parse_args()

    flat = flatten_budgets(load_budgets())
    if args.list_budgets:
        for key, value in sorted(flat.items()):
            print(f"{key} = {value:g}")
        return 0

    child: subprocess.Popen | None = None
    if args.spawn:
        argv = shlex.split(args.spawn)
        try:
            child = subprocess.Popen(argv)
        except FileNotFoundError:
            print(f"bench: cannot launch {argv[0]!r}", file=sys.stderr)
            return 2
        pid = child.pid
        # Give the process a moment to allocate its initial heap.
        time.sleep(0.4)
    elif args.pid:
        pid = args.pid
    else:
        parser.error("one of --pid or --spawn is required")
        return 2

    if not read_status(pid):
        print(f"bench: process {pid} is not running", file=sys.stderr)
        return 2

    result = sample(pid, args.interval, args.duration, args.label)
    if not result["samples"]:
        print(f"bench: process {pid} died before any sample", file=sys.stderr)
        return 1

    print(
        f"{result['label']}: pid {pid}, {result['duration_s']}s, "
        f"peak RSS {result['peak_rss_mb']} MB"
        + (f" (PSS {result['peak_pss_mb']} MB)" if result["peak_pss_mb"] else "")
        + f", peak threads {result['peak']['threads']}"
        + (f", CPU {result['cpu_percent_of_one_core']}% of one core" if result["cpu_percent_of_one_core"] is not None else "")
    )

    if args.out:
        Path(args.out).parent.mkdir(parents=True, exist_ok=True)
        Path(args.out).write_text(json.dumps(result, indent=2))
        print(f"timeline: {args.out}")

    breaches = check_budgets(result, args.check, flat) if args.check else 0

    if child is not None:
        if child.poll() is None:
            child.send_signal(signal.SIGTERM)
            try:
                child.wait(timeout=5)
            except subprocess.TimeoutExpired:
                child.kill()

    return 1 if breaches else 0


if __name__ == "__main__":
    sys.exit(main())
