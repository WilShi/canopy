#!/usr/bin/env python3
"""Canopy latency scoreboard — cheap, repeatable numbers for optimisation work.

Usage:
    python3 scripts/bench.py                 # fast path + observe, no network
    python3 scripts/bench.py --llm           # adds one real model round (needs an API key)

Times are medians. Set CANOPY_BIN to point at another build.
"""
import argparse
import json
import os
import statistics
import subprocess
import sys
import time

FAST = ["scroll down", "open github.com"]


def timed(cmd, timeout=240):
    t = time.monotonic()
    p = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
    return (time.monotonic() - t) * 1000.0, p


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--canopy", default=os.environ.get("CANOPY_BIN", "canopy"))
    ap.add_argument("--samples", type=int, default=3)
    ap.add_argument("--llm", action="store_true",
                    help="also time one model round (dry-run; needs a key)")
    ap.add_argument("--json", action="store_true", help="print machine-readable JSON")
    a = ap.parse_args()

    ver = None
    try:
        v = subprocess.run([a.canopy, "--version"], capture_output=True, text=True).stdout.strip()
        ver = v.split()[-1] if v else None
    except Exception:
        pass

    out = {"version": ver, "samples": a.samples}

    fast = {}
    for goal in FAST:
        xs = []
        for _ in range(a.samples):
            ms, p = timed([a.canopy, "--policy", "dry_run", "run", goal])
            xs.append(ms)
        fast[goal] = round(statistics.median(xs), 1)
    out["fast_path_ms"] = fast

    xs = []
    for _ in range(a.samples):
        ms, p = timed([a.canopy, "observe"])
        xs.append(ms)
    out["observe_ms"] = round(statistics.median(xs), 1)

    if a.llm:
        xs = []
        for _ in range(max(1, min(a.samples, 2))):
            ms, p = timed([a.canopy, "--policy", "dry_run", "--max-steps", "1",
                           "run", "Look at the screen and reply with done <one line summary>."])
            xs.append(ms)
        out["model_round_ms"] = round(statistics.median(xs), 1)

    if a.json:
        print(json.dumps(out, indent=2))
    else:
        print(f"canopy {ver or '?'} · {a.samples} samples (median)")
        for k, v in out["fast_path_ms"].items():
            print(f"  fast path  {k:<26} {v:8.1f} ms")
        print(f"  observe (default width)                 {out['observe_ms']:8.1f} ms")
        if "model_round_ms" in out:
            print(f"  one model round (dry-run)               {out['model_round_ms']:8.1f} ms")


if __name__ == "__main__":
    main()
