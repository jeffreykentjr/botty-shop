#!/usr/bin/env python3
"""Grade captures from pixels and from the DOM rectangle dump. Standard library only.

  grade.py determinism A [B]         two capture sets are pixel-identical (B defaults to A/repeat)
  grade.py luma DIR [--spec FILE]    mean and spread of luminance per shot, and shifts between shots;
                                     without --spec it prints the measurements and passes
  grade.py chroma DIR --spec FILE    chromaticity shift between shots
  grade.py motion BEFORE AFTER       changed-pixel fraction between two frames
  grade.py motion ROUTE_DIR          the same for every accepted action in a gd-route --frames record
  grade.py overlap DIR               UI rectangles overlap, leave the viewport, clip or overflow
  grade.py contrast DIR              text contrast ratio (WCAG 2)

DIR is a gd-capture output directory: <shot>@<W>x<H>[@t200].png beside a JSON sidecar
holding sceneReport(). Exit 0 on a pass, 1 on a failure, 2 on a usage error.
"""
from __future__ import annotations

import argparse
from collections import Counter
import json
from math import hypot, sqrt
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "shared"))
from pngio import read_png  # noqa: E402
import ui_overlap  # noqa: E402

MOTION_MIN = 0.001        # at least 0.1% of pixels change where motion is expected
MOTION_TOLERANCE = 8      # (default) per-channel difference below which a pixel is unchanged
CONTRAST_MIN = 4.5        # WCAG 2 AA, body text
CONTRAST_LARGE_MIN = 3.0  # WCAG 2 AA, large text: 24 px, or 18.66 px bold
OVERLAP_TOLERANCE = ui_overlap.TOLERANCE   # (default) CSS pixels of touching that do not count
OPAQUE_MAX = 0.25         # opaque UI share of the viewport at 100% text
SPREAD_SAMPLES = 120_000


class Usage(Exception):
    pass


# ---- pixels -----------------------------------------------------------------

def load_rgb(path: Path):
    """Return (width, height, rgb bytes)."""
    width, height, channels, pixels = read_png(path)
    if channels == 4:
        rgb = bytearray(width * height * 3)
        rgb[0::3], rgb[1::3], rgb[2::3] = pixels[0::4], pixels[1::4], pixels[2::4]
        pixels = bytes(rgb)
    return width, height, pixels


def luma_stats(rgb: bytes) -> dict:
    """Mean and standard deviation of Rec. 709 luma on encoded sRGB, both in [0, 1]."""
    count = len(rgb) // 3
    mean = (0.2126 * sum(rgb[0::3]) + 0.7152 * sum(rgb[1::3]) + 0.0722 * sum(rgb[2::3])) / (count * 255)
    stride = max(1, count // SPREAD_SAMPLES) * 3
    values = [(0.2126 * r + 0.7152 * g + 0.0722 * b) / 255
              for r, g, b in zip(rgb[0::stride], rgb[1::stride], rgb[2::stride])]
    centre = sum(values) / len(values)
    spread = sqrt(sum((v - centre) ** 2 for v in values) / len(values))
    return {"mean": round(mean, 4), "spread": round(spread, 4)}


def linear(value: float) -> float:
    value /= 255
    return value / 12.92 if value <= 0.04045 else ((value + 0.055) / 1.055) ** 2.4


LINEAR = [linear(v) for v in range(256)]


def chromaticity(rgb: bytes) -> tuple[float, float]:
    """CIE 1976 u'v' of the image's mean linear colour."""
    count = len(rgb) // 3
    mean = []
    for channel in range(3):
        histogram = Counter(rgb[channel::3])
        mean.append(sum(LINEAR[value] * n for value, n in histogram.items()) / count)
    r, g, b = mean
    x = 0.4124 * r + 0.3576 * g + 0.1805 * b
    y = 0.2126 * r + 0.7152 * g + 0.0722 * b
    z = 0.0193 * r + 0.1192 * g + 0.9505 * b
    total = x + 15 * y + 3 * z
    if total <= 1e-9:
        return 0.1978, 0.4683  # D65: a black frame has no hue
    return 4 * x / total, 9 * y / total


def changed_fraction(a, b, tolerance: int = MOTION_TOLERANCE) -> float:
    """Fraction of pixels where any channel differs by more than tolerance. a, b: (width, height, rgb)."""
    if a[:2] != b[:2]:
        return 1.0
    width, height, left = a
    right = b[2]
    if left == right:
        return 0.0
    row = width * 3
    changed = 0
    for y in range(height):
        one, two = left[y * row:(y + 1) * row], right[y * row:(y + 1) * row]
        if one == two:
            continue
        deltas = [abs(p - q) > tolerance for p, q in zip(one, two)]
        changed += sum(1 for x in range(0, row, 3) if deltas[x] or deltas[x + 1] or deltas[x + 2])
    return changed / (width * height)


def relative_luminance(colour) -> float:
    r, g, b = (LINEAR[max(0, min(255, int(round(v))))] for v in colour[:3])
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def contrast_ratio(a, b) -> float:
    one, two = relative_luminance(a), relative_luminance(b)
    return (max(one, two) + 0.05) / (min(one, two) + 0.05)


def region_colours(image, rect) -> Counter:
    width, height, rgb = image
    x0, y0 = max(0, int(rect[0])), max(0, int(rect[1]))
    x1, y1 = min(width, int(rect[0] + rect[2] + 0.999)), min(height, int(rect[1] + rect[3] + 0.999))
    colours: Counter = Counter()
    for y in range(y0, y1):
        line = rgb[(y * width + x0) * 3:(y * width + x1) * 3]
        colours.update(zip(line[0::3], line[1::3], line[2::3]))
    return colours


# ---- capture sets -----------------------------------------------------------

def captures(folder: Path) -> list[dict]:
    """Sidecars of a gd-capture directory, each with its PNG path."""
    if not folder.is_dir():
        raise Usage(f"no such directory: {folder}")
    rows = []
    for path in sorted(folder.glob("*.json")):
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
        except json.JSONDecodeError as error:
            raise Usage(f"{path}: {error}") from None
        if isinstance(data, dict) and "scene" in data and "shot" in data:
            if data.get("version") != 1:
                raise Usage(f"{path}: unsupported capture version {data.get('version')}")
            data["png"] = path.with_suffix(".png")
            data["name"] = path.stem
            rows.append(data)
    if not rows:
        raise Usage(f"{folder}: no capture sidecars (run gd-capture first)")
    return rows


def variant(name: str) -> str:
    """The part of a capture name after the shot id: @1280x800 or @390x844@t200."""
    return name[name.index("@"):] if "@" in name else ""


def load_spec(path, section: str) -> dict:
    if not path:
        raise Usage(f"{section} needs --spec grade.json")
    spec = json.loads(Path(path).read_text(encoding="utf-8"))
    if spec.get("version") != 1:
        raise Usage(f"{path}: unsupported grade spec version {spec.get('version')}")
    if section not in spec:
        raise Usage(f"{path}: no \"{section}\" section")
    return spec[section]


def by_shot(rows: list[dict]) -> dict[str, dict[str, dict]]:
    table: dict[str, dict[str, dict]] = {}
    for row in rows:
        table.setdefault(row["shot"], {})[variant(row["name"])] = row
    return table


# ---- graders: each returns (lines, failures) --------------------------------

def grade_determinism(args):
    first = Path(args.paths[0])
    second = Path(args.paths[1]) if len(args.paths) > 1 else first / "repeat"
    for folder in (first, second):
        if not folder.is_dir():
            raise Usage(f"no such directory: {folder}")
    one = {p.name: p for p in first.glob("*.png")}
    two = {p.name: p for p in second.glob("*.png")}
    if not one:
        raise Usage(f"{first}: no PNG files")
    lines, failures = [], []
    for name in sorted(set(one) | set(two)):
        if name not in one or name not in two:
            failures.append(f"{name}: only in {first if name in one else second}")
            continue
        a, b = load_rgb(one[name]), load_rgb(two[name])
        if a == b:
            lines.append(f"ok   {name}: identical")
        else:
            fraction = changed_fraction(a, b, 0)
            failures.append(f"{name}: {fraction * 100:.4f}% of pixels differ between two runs")
    return lines, failures


def grade_luma(args):
    table = by_shot(captures(Path(args.paths[0])))
    if not args.spec:
        # No expectations given: report what was measured, so a spec can be written from it.
        return [f"     {row['name']}: mean luma {(got := luma_stats(load_rgb(row['png'])[2]))['mean']}, spread {got['spread']}"
                for rows in table.values() for row in rows.values()], []
    spec = load_spec(args.spec, "luma")
    stats: dict[str, dict] = {}

    def measure(row):
        if row["name"] not in stats:
            stats[row["name"]] = luma_stats(load_rgb(row["png"])[2])
        return stats[row["name"]]

    lines, failures = [], []
    for shot, want in spec.get("shots", {}).items():
        if shot not in table:
            failures.append(f"{shot}: no capture")
            continue
        for row in table[shot].values():
            got = measure(row)
            problems = []
            if "mean" in want and not want["mean"][0] <= got["mean"] <= want["mean"][1]:
                problems.append(f"mean luma {got['mean']} outside {want['mean'][0]} to {want['mean'][1]}")
            if "min_spread" in want and got["spread"] < want["min_spread"]:
                problems.append(f"luma spread {got['spread']} below {want['min_spread']}")
            if problems:
                failures.extend(f"{row['name']}: {problem}" for problem in problems)
            else:
                lines.append(f"ok   {row['name']}: mean luma {got['mean']}, spread {got['spread']}")
    for shift in spec.get("shifts", []):
        pairs = shared_variants(table, shift, failures)
        for a, b in pairs:
            delta = round(abs(measure(a)["mean"] - measure(b)["mean"]), 4)
            if delta < shift["min"]:
                failures.append(f"{a['name']} -> {b['name']}: luma shift {delta} below {shift['min']}")
            else:
                lines.append(f"ok   {a['name']} -> {b['name']}: luma shift {delta}")
    return lines, failures


def shared_variants(table, shift, failures):
    missing = [shot for shot in (shift["from"], shift["to"]) if shot not in table]
    if missing:
        failures.extend(f"{shot}: no capture" for shot in missing)
        return []
    common = sorted(set(table[shift["from"]]) & set(table[shift["to"]]))
    if not common:
        failures.append(f"{shift['from']} and {shift['to']} share no viewport")
    return [(table[shift["from"]][v], table[shift["to"]][v]) for v in common]


def grade_chroma(args):
    spec = load_spec(args.spec, "chroma")
    table = by_shot(captures(Path(args.paths[0])))
    cache: dict[str, tuple[float, float]] = {}

    def measure(row):
        if row["name"] not in cache:
            cache[row["name"]] = chromaticity(load_rgb(row["png"])[2])
        return cache[row["name"]]

    lines, failures = [], []
    for shift in spec.get("shifts", []):
        for a, b in shared_variants(table, shift, failures):
            (u1, v1), (u2, v2) = measure(a), measure(b)
            delta = round(hypot(u1 - u2, v1 - v2), 4)
            if delta < shift["min"]:
                failures.append(f"{a['name']} -> {b['name']}: chromaticity shift {delta} below {shift['min']}")
            else:
                lines.append(f"ok   {a['name']} -> {b['name']}: chromaticity shift {delta}")
    if not spec.get("shifts"):
        raise Usage("chroma spec lists no shifts")
    return lines, failures


def grade_motion(args):
    lines, failures = [], []
    pairs = []
    if len(args.paths) == 2:
        pairs.append((f"{Path(args.paths[0]).name} -> {Path(args.paths[1]).name}", Path(args.paths[0]), Path(args.paths[1])))
    else:
        folder = Path(args.paths[0])
        record = folder / "record.json"
        if not record.is_file():
            raise Usage(f"{folder}: no record.json (run gd-route --frames, or pass two PNG files)")
        for step in json.loads(record.read_text(encoding="utf-8")).get("steps", []):
            if step.get("ok") and step.get("frame_before") and step.get("frame_after"):
                label = f"step {step['i']} {json.dumps(step.get('action'))}"
                pairs.append((label, folder / step["frame_before"], folder / step["frame_after"]))
        if not pairs:
            raise Usage(f"{folder}: the record holds no frames (run gd-route with --frames)")
    for label, before, after in pairs:
        fraction = changed_fraction(load_rgb(before), load_rgb(after), args.tolerance)
        text = f"{label}: {fraction * 100:.3f}% of pixels changed"
        if fraction >= args.min:
            lines.append(f"ok   {text}")
        else:
            failures.append(f"{text}, need {args.min * 100:g}%")
    return lines, failures


def ui_problems(scene: dict, tolerance: float = OVERLAP_TOLERANCE, opaque_max: float | None = OPAQUE_MAX) -> list[str]:
    """Overlap, off-screen, clipping and overflow problems for one sceneReport()."""
    ui = scene.get("ui", [])
    width, height = scene["viewport"]

    def ancestors(name):
        return ui_overlap.ancestors(ui, name)

    problems = []
    for index, row in enumerate(ui):
        x, y, w, h = row["rect"]
        if x < -tolerance or y < -tolerance or x + w > width + tolerance or y + h > height + tolerance:
            problems.append(f"{row['id']} leaves the {width}x{height} viewport (rect {x:g},{y:g} {w:g}x{h:g})")
        if row.get("clipped"):
            problems.append(f"{row['id']} clips its content")
        if row.get("overflow"):
            problems.append(f"{row['id']} content overflows its box")
    problems.extend(f"{a['id']} overlaps {b['id']}" for a, b in ui_overlap.overlaps(ui, tolerance))
    if opaque_max is not None and scene.get("text_scale", 1) == 1 and width and height:
        opaque = {row["id"] for row in ui if row.get("opaque")}
        area = sum(row["rect"][2] * row["rect"][3] for row in ui
                   if row["id"] in opaque and not any(parent in opaque for parent in ancestors(row["id"])))
        if area / (width * height) > opaque_max:
            problems.append(f"opaque UI covers {area / (width * height) * 100:.1f}% of the viewport, limit {opaque_max * 100:g}%")
    return problems


def grade_overlap(args):
    lines, failures = [], []
    for row in captures(Path(args.paths[0])):
        problems = ui_problems(row["scene"], args.tolerance, args.max_opaque)
        if problems:
            failures.extend(f"{row['name']}: {problem}" for problem in problems)
        else:
            lines.append(f"ok   {row['name']}: {len(row['scene'].get('ui', []))} UI rectangles clear")
    return lines, failures


def text_contrast(row: dict, image) -> tuple[float, tuple, tuple] | None:
    """Contrast of one UI text row: declared colours when the DOM gives both, else measured from the capture."""
    ink, ground = row.get("color"), row.get("background")
    if ink and ground:
        return contrast_ratio(ink, ground), tuple(ink), tuple(ground)
    colours = region_colours(image, row["rect"])
    if not colours:
        return None
    total = sum(colours.values())
    ground = colours.most_common(1)[0][0]
    if not ink:
        # The text colour is the common colour furthest from the background.
        solid = [colour for colour, n in colours.items() if n >= max(2, total * 0.01)]
        ink = max(solid, key=lambda colour: contrast_ratio(colour, ground))
    return contrast_ratio(ink, ground), tuple(ink), tuple(ground)


def grade_contrast(args):
    lines, failures = [], []
    checked = 0
    for capture in captures(Path(args.paths[0])):
        image = None
        worst = None
        for row in capture["scene"].get("ui", []):
            if not row.get("text") or row.get("disabled"):
                continue   # WCAG 1.4.3 exempts inactive controls
            if image is None and not (row.get("color") and row.get("background")):
                image = load_rgb(capture["png"])
            result = text_contrast(row, image)
            if result is None:
                continue
            ratio, ink, ground = result
            checked += 1
            size, weight = row.get("font_px", 0), row.get("font_weight", 400)
            large = size >= 24 or (size >= 18.66 and weight >= 700)
            need = args.large_min if large else args.min
            if ratio < need:
                failures.append(f"{capture['name']}: {row['id']} contrast {ratio:.2f}:1 below {need:g}:1 "
                                f"(text rgb{ink} on rgb{ground}, {size:g} px)")
            elif worst is None or ratio < worst:
                worst = ratio
        if worst is not None:
            lines.append(f"ok   {capture['name']}: lowest passing text contrast {worst:.2f}:1")
    if not checked:
        raise Usage("no UI text rows to check: mark HUD elements with data-ui")
    return lines, failures


GRADERS = {
    "determinism": grade_determinism, "luma": grade_luma, "chroma": grade_chroma,
    "motion": grade_motion, "overlap": grade_overlap, "ui-overlap": grade_overlap, "contrast": grade_contrast,
}


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("grader", choices=sorted(GRADERS))
    parser.add_argument("paths", nargs="+", help="capture directory, route directory or two PNG files")
    parser.add_argument("--spec", help="grade.json with luma and chroma expectations")
    parser.add_argument("--min", type=float, help="motion: changed fraction needed (0.001); contrast: ratio needed (4.5)")
    parser.add_argument("--large-min", type=float, default=CONTRAST_LARGE_MIN, help="contrast ratio for large text (3.0)")
    parser.add_argument("--tolerance", type=float, help="motion: per-channel levels (8); overlap: CSS pixels (1)")
    parser.add_argument("--max-opaque", type=float, default=OPAQUE_MAX, help="overlap: opaque UI share of the viewport at 100%% text (0.25)")
    parser.add_argument("--json", action="store_true", help="print the result as JSON")
    args = parser.parse_args(argv)
    limit = {"determinism": 2, "motion": 2}.get(args.grader, 1)
    if len(args.paths) > limit:
        parser.error(f"{args.grader} takes at most {limit} path(s)")
    if args.min is None:
        args.min = CONTRAST_MIN if args.grader == "contrast" else MOTION_MIN
    if args.tolerance is None:
        args.tolerance = OVERLAP_TOLERANCE if "overlap" in args.grader else MOTION_TOLERANCE
    elif args.grader == "motion":
        args.tolerance = int(args.tolerance)
    try:
        lines, failures = GRADERS[args.grader](args)
    except (Usage, FileNotFoundError, ValueError) as error:
        print(f"{args.grader}: {error}", file=sys.stderr)
        return 2
    name = "overlap" if args.grader == "ui-overlap" else args.grader
    if args.json:
        print(json.dumps({"grader": name, "ok": not failures, "passed": lines, "failures": failures}, indent=1))
    else:
        for line in lines:
            print(line)
        for failure in failures:
            print(f"FAIL {failure}")
        print(f"{name}: {'pass' if not failures else f'{len(failures)} failure(s)'}")
    return int(bool(failures))


if __name__ == "__main__":
    raise SystemExit(main())
