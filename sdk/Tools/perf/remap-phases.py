"""Cut the XMem remap meter into phases by crossing report and frame-log timestamps.

Every `remap_meter` line is a slice of the calls since the previous report and carries
a UTC timestamp. Every `usual frame` line — printed about every five seconds — carries
the draws *per frame* of the settled mean, the remapping calls and ms of that window,
and the same kind of timestamp. Crossing the two gives, for each report, how busy the
game really was when those calls happened, so a redundancy counter can be read for the
settled scene alone instead of over a run that is mostly loading. It also says, per
phase, how wide the title's batches really are — the assumption the range-coalescing
change was built on.

Usage: python cache/perf-test/remap-phases.py <run-dir> [<run-dir> ...]
"""

import re
import sys
from datetime import datetime

REPORT = re.compile(
    r"^(?P<ts>\S+) .*remap_meter: title memory remap meter: (?P<calls>\d+) calls, "
    r"(?P<ms>[\d.]+) ms each \((?P<host>[\d.]+) ms the host's mapping calls = "
    r"(?P<split>[\d.]+) ms splitting the placeholder \+ "
    r"(?P<mapping>[\d.]+) ms mapping the view \+ "
    r"(?P<commit>[\d.]+) ms committing it \+ "
    r"(?P<takeback>[\d.]+) ms taking views back, "
    r"(?P<listing>[\d.]+) ms our page listing, "
    r"(?P<gpu>[\d.]+) ms telling the GPU side\); "
    r"(?P<returned>\d+) views returned, (?P<unlisted>\d+) pages unlisted, "
    r"(?P<single>\d+) of them asked for one page at a time, "
    r"widest call (?P<widest>\d+) KiB, "
    r"(?P<committed>\d+) of the maps came in already committed; "
    r"(?P<views>\d+) views mapped and (?P<held>\d+) physical pages held, "
    r"(?P<given>\d+) pages given back since the last report, "
    r"(?P<at_base>\d+) of the calls found a view showing that address and "
    r"(?P<same>\d+) of them showed already the exact pages being asked for; "
    r"(?P<alias>\d+) of the calls came from our own page-mapping copy and are worth "
    r"(?P<alias_ms>[\d.]+) ms of the (?P<slice_ms>[\d.]+) ms"
    r"(?:, (?P<alias_same>\d+) of them asked the destination to show what it already shows)?"
)
USUAL = re.compile(
    r"^(?P<ts>\S+) .*framelog: usual frame \(the mean of \d+ not long\): (?P<frame>[\d.]+) ms .*?"
    r"remapping: (?P<calls>\d+) calls (?P<ms>[\d.]+) ms .*?\| (?P<draws>\d+) draws"
)
STAMP = "%Y-%m-%dT%H:%M:%S.%fZ"

SUMS = ("reports", "calls", "ms", "takeback", "returned", "single", "committed", "at_base",
        "same", "alias", "alias_ms", "alias_same", "wide", "wide_alias", "wide_views", "given")


def blank():
    return dict.fromkeys(SUMS, 0) | {"views": 0, "widest": 0}


def stamp(text):
    return datetime.strptime(text, STAMP)


def phase(draws):
    if draws is None:
        return "before the first reading"
    if draws < 500:
        return "loading"
    if draws < 2000:
        return "ramping"
    return "in game"


def analyse(run_dir):
    with open(run_dir.rstrip("/") + "/stderr.log", "rb") as handle:
        text = re.sub(r"\x1b\[[0-9;]*m", "", handle.read().decode("utf-8", "replace"))
    buckets, frames, draws, unparsed = {}, [], None, 0
    for line in text.splitlines():
        usual = USUAL.match(line)
        if usual:
            draws = int(usual["draws"])
            frames.append((stamp(usual["ts"]), float(usual["frame"]), int(usual["calls"]),
                           float(usual["ms"]), draws))
            continue
        match = REPORT.match(line)
        if match:
            calls = int(match["calls"])
            if calls == 0:
                continue
            bucket = buckets.setdefault(phase(draws), blank())
            bucket["reports"] += 1
            bucket["calls"] += calls
            bucket["ms"] += calls * float(match["ms"])
            bucket["takeback"] += calls * float(match["takeback"])
            for name in ("returned", "single", "committed", "at_base", "same", "alias",
                         "alias_same", "given"):
                bucket[name] += int(match[name] or 0)
            bucket["alias_ms"] += float(match["alias_ms"])
            bucket["views"] = max(bucket["views"], int(match["views"]))
            bucket["widest"] = max(bucket["widest"], int(match["widest"]))
            if int(match["widest"]) > 64:
                bucket["wide"] += 1
                bucket["wide_alias"] += int(match["alias"])
                bucket["wide_views"] += int(match["returned"])
        elif "remap meter" in line:
            unparsed += 1
    return buckets, frames, unparsed


def report(run_dir, buckets, frames, unparsed):
    name = run_dir.rstrip("/").split("/")[-1]
    settled = [f for f in frames if f[4] >= 2000]
    print(f"\n=== {name}")
    print(f"    {len(frames)} frame readings "
          f"({len(settled)} at 2 000+ draws, peak {max((f[4] for f in frames), default=0)}), "
          f"{unparsed} unread meter lines")
    if settled:
        mean = sum(f[1] for f in settled) / len(settled)
        calls = sum(f[2] for f in settled) / len(settled)
        ms = sum(f[3] for f in settled) / len(settled)
        print(f"    frame-log window, settled: {mean:.1f} ms, remapping {calls:.0f} calls {ms:.1f} ms per frame")
    total = sum(b["calls"] for b in buckets.values())
    head = f"{'phase':<24}{'calls':>9}{'share':>7}{'meter ms':>10}{'alias %':>9}{'alias ms':>10}"
    head += f"{'of ms':>7}{'takeback':>10}{'views/call':>11}{'wide rep':>9}{'found':>7}{'same':>6}"
    print(head)
    for label in ("before the first reading", "loading", "ramping", "in game"):
        bucket = buckets.get(label)
        if not bucket:
            continue
        calls = bucket["calls"]
        print(f"{label:<24}{calls:>9,}{100 * calls / total:>6.1f}%{bucket['ms']:>10,.0f}"
              f"{100 * bucket['alias'] / calls:>8.1f}%{bucket['alias_ms']:>10,.0f}"
              f"{100 * bucket['alias_ms'] / bucket['ms']:>6.1f}%{bucket['takeback']:>10,.0f}"
              f"{bucket['returned'] / max(bucket['alias'], 1):>11.2f}{bucket['wide']:>9,}"
              f"{bucket['at_base']:>7,}{bucket['same']:>6,}")
    if "in game" in buckets:
        game = buckets["in game"]
        print(f"    settled scene: widest call {game['widest']:,} KiB, "
              f"{game['wide']} of {game['reports']} reports wider than one page, "
              f"{game['single']:,} calls that asked for one page at a time, "
              f"{game['views']:,} views mapped at the peak, {game['given']:,} pages given back")


def main():
    for run_dir in sys.argv[1:]:
        report(run_dir, *analyse(run_dir))


if __name__ == "__main__":
    main()
