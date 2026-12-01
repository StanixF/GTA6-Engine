"""Reads an A/A pair and prints what the gate is judged from.

Written the 1st of December after the 260 s pair lost its side A: the numbers a
course is credited with must come from its own folder, not from the console
scroll, so this opens both runs, lists every exact capture with the draw count
the host logged for that presentation, and compares the two sides.

Usage: python aa-read.py <runA-dir> <runB-dir>
"""
import json
import os
import re
import sys

ANSI = re.compile(r"\x1b\[[0-9;]*m")
FRAME = re.compile(r"\| frame (\d+): ([\d.]+) ms, (\d+) draws")
ENTRY = re.compile(r"play entry seen.*?frame=(\d+) draws=(\d+)")
CUT = re.compile(r"input script cut.*?entry=(\d+) dropped=(\d+) scheduled=(\d+)")


def read_run(path):
    log = ANSI.sub("", open(os.path.join(path, "stderr.log"), encoding="utf-8",
                            errors="replace").read())
    frames = {int(m.group(1)): (float(m.group(2)), int(m.group(3)))
              for m in FRAME.finditer(log)}
    entry = ENTRY.search(log)
    cut = CUT.search(log)
    captures = []
    for name in sorted(os.listdir(os.path.join(path, "exact-capture"))):
        if not name.endswith("-exact.json"):
            continue
        manifest = json.load(open(os.path.join(path, "exact-capture", name),
                                  encoding="utf-8-sig"))
        png = os.path.join(path, "exact-capture", "frame-%d.png" % manifest["frame"])
        ms, draws = frames.get(manifest["frame"], (None, None))
        captures.append({
            "frame": manifest["frame"],
            "entry": manifest["entry_frame"],
            "offset": manifest["play_offset"],
            "size": "%dx%d %s" % (manifest["width"], manifest["height"],
                                  manifest["format"]),
            "blake3": manifest["pixels_blake3"],
            "png_bytes": os.path.getsize(png) if os.path.exists(png) else None,
            "frame_ms": ms,
            "draws": draws,
        })
    summary = json.load(open(os.path.join(path, "summary.json"),
                             encoding="utf-8-sig"))
    gate = summary["gameplayCheck"]
    return {
        "path": path,
        "captures": sorted(captures, key=lambda c: c["offset"]),
        "entry": (int(entry.group(1)), int(entry.group(2))) if entry else None,
        "cut": (int(cut.group(1)), int(cut.group(2)), int(cut.group(3))) if cut else None,
        "census_lines": log.count("clock reads so far"),
        "frame_lines": len(frames),
        "play_frames": sum(1 for _, d in frames.values() if d and d >= 2000),
        "engine": summary["engineSha256"][:16],
        "engine_bytes": summary["engineBytes"],
        "commit": summary["source"]["commit"][:7],
        "dirty": summary["source"]["dirtyEntries"],
        "gate_passed": gate["passed"],
        "stop": gate["stopReason"],
        "qualified_at": gate["firstQualifiedSecond"],
        "max_draws": gate["observedMaxDraws"],
        "cache_fingerprint": summary["cacheBeforeRun"]["fingerprint"][:16],
        "cache_files": summary["cacheBeforeRun"]["files"],
    }


def main():
    a, b = (read_run(p) for p in sys.argv[1:3])
    for side in (a, b):
        print("== %s" % side["path"])
        print("   engine %s %d bytes  commit %s dirty %d"
              % (side["engine"], side["engine_bytes"], side["commit"], side["dirty"]))
        print("   entry %s  cut %s  census lines %d"
              % (side["entry"], side["cut"], side["census_lines"]))
        print("   gate %s stop %s qualified@%ss max draws %s"
              % (side["gate_passed"], side["stop"], side["qualified_at"], side["max_draws"]))
        print("   cache %s files %d  frame lines %d (%d at >=2000 draws)"
              % (side["cache_fingerprint"], side["cache_files"], side["frame_lines"],
                 side["play_frames"]))
        for cap in side["captures"]:
            print("   off %-4d frame %-6d draws %-6s ms %-8s %s png %s"
                  % (cap["offset"], cap["frame"], cap["draws"], cap["frame_ms"],
                     cap["size"], cap["png_bytes"]))
            print("            blake3 %s" % cap["blake3"])

    print("\n== differential")
    same_engine = a["engine"] == b["engine"] and a["engine_bytes"] == b["engine_bytes"]
    same_cache = a["cache_fingerprint"] == b["cache_fingerprint"] and a["cache_files"] == b["cache_files"]
    same_commit = a["commit"] == b["commit"] and a["dirty"] == b["dirty"]
    print("   same binary %s  same start cache %s  same source %s"
          % (same_engine, same_cache, same_commit))
    print("   entry ordinal %s vs %s (relative offsets are the comparison)"
          % (a["entry"][0] if a["entry"] else None, b["entry"][0] if b["entry"] else None))
    by_off = {c["offset"]: c for c in a["captures"]}
    worst = None
    for cap in b["captures"]:
        left = by_off.get(cap["offset"])
        if not left:
            print("   offset %d missing on side A" % cap["offset"])
            worst = False
            continue
        equal = left["blake3"] == cap["blake3"]
        delta = None
        if left["draws"] is not None and cap["draws"] is not None:
            delta = cap["draws"] - left["draws"]
        print("   offset %-4d %s  draws %s -> %s (delta %s)  ms %s -> %s"
              % (cap["offset"], "IDENTICAL" if equal else "DIFFERENT",
                 left["draws"], cap["draws"], delta,
                 left["frame_ms"], cap["frame_ms"]))
        worst = equal if worst is None else (worst and equal)
    print("\nVERDICT=%s" % ("zero-differential" if worst and same_engine and same_cache
                            else "differential-not-zero"))


if __name__ == "__main__":
    main()
