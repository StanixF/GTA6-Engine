#!/usr/bin/env python3
"""Compare two rendered PNG frames and fail when their pixels diverge.

The default gate is strict: any pixel whose largest RGB channel differs by
more than --tolerance fails, and the mean absolute RGB error must stay at or
below --max-mean. Use --max-changed-ratio only for an explicitly approved
noise budget. Requires Pillow.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
from pathlib import Path

from PIL import Image, ImageChops, ImageEnhance


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def channel_mean(histogram: list[int], pixels: int) -> float:
    return sum(value * count for value, count in enumerate(histogram)) / pixels


def compare(reference: Path, candidate: Path, tolerance: int) -> dict:
    with Image.open(reference) as ref_image, Image.open(candidate) as candidate_image:
        ref = ref_image.convert("RGB")
        candidate_rgb = candidate_image.convert("RGB")
        width, height = ref.size
        candidate_width, candidate_height = candidate_rgb.size
        result = {
            "reference": str(reference.resolve()),
            "candidate": str(candidate.resolve()),
            "reference_sha256": sha256(reference),
            "candidate_sha256": sha256(candidate),
            "width": width,
            "height": height,
            "candidate_width": candidate_width,
            "candidate_height": candidate_height,
            "tolerance": tolerance,
        }
        if ref.size != candidate_rgb.size:
            result.update({"verdict": "FAIL", "reason": "dimension mismatch"})
            return result

        difference = ImageChops.difference(ref, candidate_rgb)
        histograms = [channel.histogram() for channel in difference.split()]
        pixels = width * height
        means = [channel_mean(histogram, pixels) for histogram in histograms]
        maximum = max(
            value
            for histogram in histograms
            for value, count in enumerate(histogram)
            if count
        )
        red, green, blue = difference.split()
        largest_channel = ImageChops.lighter(ImageChops.lighter(red, green), blue)
        mask = largest_channel.point(
            lambda value: 255 if value > tolerance else 0,
            mode="L",
        )
        changed_pixels = mask.histogram()[255]
        result.update(
            {
                "mean_absolute_error": sum(means) / 3,
                "max_channel_difference": maximum,
                "changed_pixels": changed_pixels,
                "total_pixels": pixels,
                "changed_pixel_ratio": changed_pixels / pixels,
            }
        )
        return result


def write_diff(reference: Path, candidate: Path, output: Path, tolerance: int) -> None:
    with Image.open(reference) as ref_image, Image.open(candidate) as candidate_image:
        ref = ref_image.convert("RGB")
        candidate_rgb = candidate_image.convert("RGB")
        if ref.size != candidate_rgb.size:
            return
        difference = ImageChops.difference(ref, candidate_rgb)
        red, green, blue = difference.split()
        largest_channel = ImageChops.lighter(ImageChops.lighter(red, green), blue)
        mask = largest_channel.point(
            lambda value: 255 if value > tolerance else 0,
            mode="L",
        )
        dimmed = ImageEnhance.Brightness(ref).enhance(0.35)
        visual = Image.composite(Image.new("RGB", ref.size, (255, 0, 0)), dimmed, mask)
        output.parent.mkdir(parents=True, exist_ok=True)
        visual.save(output)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--tolerance", type=int, default=1)
    parser.add_argument("--max-mean", type=float, default=0.05)
    parser.add_argument("--max-changed-ratio", type=float, default=0.0)
    parser.add_argument("--diff", type=Path)
    parser.add_argument("--json", type=Path)
    args = parser.parse_args()

    if args.tolerance < 0 or args.max_mean < 0 or not 0 <= args.max_changed_ratio <= 1:
        parser.error("tolerance and max-mean must be non-negative; ratio must be in [0, 1]")

    try:
        result = compare(args.reference, args.candidate, args.tolerance)
        if "reason" not in result:
            passed = (
                result["mean_absolute_error"] <= args.max_mean
                and result["changed_pixel_ratio"] <= args.max_changed_ratio
            )
            result.update(
                {
                    "max_mean": args.max_mean,
                    "max_changed_ratio": args.max_changed_ratio,
                    "verdict": "PASS" if passed else "FAIL",
                }
            )
            if args.diff:
                write_diff(args.reference, args.candidate, args.diff, args.tolerance)
                result["diff"] = str(args.diff.resolve())
        encoded = json.dumps(result, indent=2, ensure_ascii=False)
        if args.json:
            args.json.parent.mkdir(parents=True, exist_ok=True)
            args.json.write_text(encoded + "\n", encoding="utf-8")
        print(encoded)
        return 0 if result["verdict"] == "PASS" else 1
    except Exception as error:
        print(json.dumps({"verdict": "ERROR", "error": str(error)}, indent=2), file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
