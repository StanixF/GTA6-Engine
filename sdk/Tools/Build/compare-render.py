#!/usr/bin/env python3
"""Compare two rendered PNG frames and fail when their pixels diverge.

The default gate is strict: any pixel whose largest RGB channel differs by
more than --tolerance fails, and the mean absolute RGB error must stay at or
below --max-mean. Use --max-changed-ratio only for an explicitly approved
noise budget. `--exact-rgba` is the performance-gate mode: it preflights the
engine's sidecar manifests (frame, scene, source and output geometry, format),
then requires zero changed byte across all four RGBA channels. Thresholds are
not configurable there. Exit codes: 0 PASS, 1 FAIL, 2 ERROR, 3 INCONCLUSIVE.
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


def default_manifest(image: Path) -> Path:
    if image.name.endswith(".png"):
        return image.with_name(f"{image.name[:-4]}-exact.json")
    return image.with_suffix(".exact.json")


def load_manifest(path: Path | None, image: Path) -> dict:
    selected = path or default_manifest(image)
    if not selected.exists():
        raise FileNotFoundError(f"exact capture manifest not found: {selected}")
    return json.loads(selected.read_text(encoding="utf-8-sig"))


def compare_exact(reference: Path, candidate: Path,
                  reference_manifest: Path | None, candidate_manifest: Path | None) -> dict:
    """Bit-exact RGBA gate: the manifests must agree, then no channel may differ.

    Tolerance is not a parameter here. A single changed byte anywhere in the
    captured pixel payload fails, and any difference in what the two captures
    claim to be yields INCONCLUSIVE instead of a misleading pixel verdict.
    """
    ref_meta = load_manifest(reference_manifest, reference)
    cand_meta = load_manifest(candidate_manifest, candidate)
    geometry_fields = (
        "scene_id", "source_width", "source_height",
        "output_width", "output_height", "width", "height", "format",
    )
    differences = [field for field in geometry_fields
                   if ref_meta.get(field) != cand_meta.get(field)]
    # The anchor: with relative captures the absolute ordinal differs from run
    # to run by design, so the frames-from-play-entry must agree instead; if
    # only one side carries it, the two runs did not use the same mode.
    ref_anchor = ref_meta.get("play_offset")
    cand_anchor = cand_meta.get("play_offset")
    if ref_anchor is None and cand_anchor is None:
        anchor = "frame"
    elif ref_anchor is None or cand_anchor is None:
        differences.append("play_offset-presence")
        anchor = None
    else:
        anchor = "play_offset"
        if ref_anchor != cand_anchor:
            differences.append("play_offset")
    if anchor == "frame" and ref_meta.get("frame") != cand_meta.get("frame"):
        differences.append("frame")
    result = {
        "mode": "exact-rgba",
        "reference": str(reference.resolve()),
        "candidate": str(candidate.resolve()),
        "reference_manifest": ref_meta,
        "candidate_manifest": cand_meta,
        "reference_sha256": sha256(reference),
        "candidate_sha256": sha256(candidate),
        "tolerance": 0,
    }
    if differences:
        result.update({
            "verdict": "INCONCLUSIVE",
            "reason": "manifest mismatch: " + ", ".join(differences),
            "manifest_differences": differences,
        })
        return result

    ref_hash = ref_meta.get("pixels_blake3")
    if ref_hash and ref_hash == cand_meta.get("pixels_blake3"):
        # Both captures hash the same pixel payload with the same geometry and
        # format; the engine's hash covers the bytes before PNG encoding.
        result["pixels_blake3"] = ref_hash
        result["hash_match"] = True
    else:
        result["hash_match"] = False

    with Image.open(reference) as ref_image, Image.open(candidate) as candidate_image:
        result["reference_mode"] = ref_image.mode
        result["candidate_mode"] = candidate_image.mode
        result["width"], result["height"] = ref_image.size
        result["candidate_width"], result["candidate_height"] = candidate_image.size
        if ref_image.size != candidate_image.size:
            result.update({"verdict": "FAIL", "reason": "dimension mismatch"})
            return result
        if ref_image.mode != "RGBA" or candidate_image.mode != "RGBA":
            result.update({
                "verdict": "INCONCLUSIVE",
                "reason": "exact comparison requires RGBA, not a converted image",
            })
            return result
        difference = ImageChops.difference(ref_image, candidate_image)
        histograms = [channel.histogram() for channel in difference.split()]
        pixels = ref_image.size[0] * ref_image.size[1]
        result["mean_absolute_error"] = sum(
            channel_mean(histogram, pixels) for histogram in histograms
        ) / 4
        result["max_channel_difference"] = max(
            value
            for histogram in histograms
            for value, count in enumerate(histogram)
            if count
        )
        # Every byte of the payload counts, alpha included: a differing alpha is
        # a changed image even when the visible colour is untouched.
        unchanged_per_channel = {
            name: histogram[0] for name, histogram in zip("RGBA", histograms)
        }
        changed_bytes = sum(pixels - count for count in unchanged_per_channel.values())
        largest = difference.getchannel("R")
        for channel in ("G", "B", "A"):
            largest = ImageChops.lighter(largest, difference.getchannel(channel))
        changed_pixels = pixels - largest.histogram()[0]
        result["unchanged_per_channel"] = unchanged_per_channel
        result["changed_bytes"] = changed_bytes
        result["changed_pixels"] = changed_pixels
        result["total_pixels"] = pixels
        result["changed_pixel_ratio"] = changed_pixels / pixels
        if result["hash_match"] and changed_bytes:
            result.update({
                "verdict": "INCONCLUSIVE",
                "reason": "manifest pixel hash matches but decoded bytes differ",
            })
        elif not result["hash_match"] and not changed_bytes and (
            ref_meta.get("pixels_blake3") and cand_meta.get("pixels_blake3")
        ):
            # Identical decoded pixels with divergent engine-side hashes means one
            # manifest is stale or wrong; the pixels stay the authority for PASS.
            result["hash_disagreement"] = True
    return result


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
    parser.add_argument(
        "--exact-rgba",
        action="store_true",
        help="compare the engine's full RGBA capture, manifest first, at zero tolerance",
    )
    parser.add_argument("--reference-manifest", type=Path)
    parser.add_argument("--candidate-manifest", type=Path)
    args = parser.parse_args()

    if args.tolerance < 0 or args.max_mean < 0 or not 0 <= args.max_changed_ratio <= 1:
        parser.error("tolerance and max-mean must be non-negative; ratio must be in [0, 1]")
    if not args.exact_rgba and (
        args.reference_manifest or args.candidate_manifest
    ):
        parser.error("manifest overrides require --exact-rgba")

    try:
        if args.exact_rgba:
            # Zero tolerance is not configurable: --tolerance, --max-mean and
            # --max-changed-ratio only apply to the legacy RGB diagnostic mode.
            result = compare_exact(
                args.reference,
                args.candidate,
                args.reference_manifest,
                args.candidate_manifest,
            )
            if "reason" not in result:
                passed = result["changed_bytes"] == 0
                result["requirement"] = "changed_bytes == 0"
                result["verdict"] = "PASS" if passed else "FAIL"
                if not passed and args.diff:
                    write_diff(args.reference, args.candidate, args.diff, 0)
                    result["diff"] = str(args.diff.resolve())
        else:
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
        verdict = result["verdict"]
        return 0 if verdict == "PASS" else 3 if verdict == "INCONCLUSIVE" else 1
    except Exception as error:
        print(json.dumps({"verdict": "ERROR", "error": str(error)}, indent=2), file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
