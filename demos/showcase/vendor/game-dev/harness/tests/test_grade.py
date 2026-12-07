"""Grader tests on synthetic captures: every grader passes a good input and fails a bad one."""
import contextlib
import io
import json
from pathlib import Path
import struct
import sys
import tempfile
import unittest
import zlib

KIT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(KIT / "graders"))
sys.path.insert(0, str(KIT.parent / "shared"))

import grade  # noqa: E402
from pngio import SIGNATURE, chunk, read_png, write_png  # noqa: E402

SKY, EARTH, INK, PAPER = (111, 177, 228), (77, 53, 38), (35, 26, 20), (243, 234, 215)


def image(width, height, fill, boxes=()):
    """RGB bytes: a fill colour with (x, y, w, h, colour) boxes painted over it."""
    pixels = bytearray(bytes(fill) * (width * height))
    for x, y, w, h, colour in boxes:
        for row in range(y, y + h):
            pixels[(row * width + x) * 3:(row * width + x + w) * 3] = bytes(colour) * w
    return bytes(pixels)


def run(*argv):
    out, err = io.StringIO(), io.StringIO()
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
        code = grade.main([str(arg) for arg in argv])
    return code, out.getvalue() + err.getvalue()


class Captures:
    """A gd-capture directory built by hand."""

    def __init__(self, folder: Path):
        self.folder = folder
        folder.mkdir(parents=True, exist_ok=True)

    def add(self, shot, pixels, size=(64, 40), ui=(), text_scale=1):
        name = f"{shot}@{size[0]}x{size[1]}" + ("" if text_scale == 1 else f"@t{int(text_scale * 100)}")
        write_png(self.folder / f"{name}.png", size[0], size[1], 3, pixels)
        sidecar = {"version": 1, "name": name, "shot": shot, "viewport": list(size), "text_scale": text_scale,
                   "scene": {"version": 1, "viewport": list(size), "text_scale": text_scale, "ui": list(ui)}}
        (self.folder / f"{name}.json").write_text(json.dumps(sidecar))
        return self


class GradeTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        self.addCleanup(self.temp.cleanup)

    def spec(self, data):
        path = self.root / "grade.json"
        path.write_text(json.dumps({"version": 1, **data}))
        return path

    def test_determinism_passes_identical_sets_and_fails_one_changed_pixel(self):
        pixels = image(64, 40, SKY)
        Captures(self.root / "a").add("noon", pixels)
        Captures(self.root / "a" / "repeat").add("noon", pixels)
        code, text = run("determinism", self.root / "a")
        self.assertEqual(code, 0, text)
        self.assertIn("noon@64x40.png: identical", text)

        Captures(self.root / "b").add("noon", image(64, 40, SKY, [(5, 5, 1, 1, (112, 177, 228))]))
        code, text = run("determinism", self.root / "a", self.root / "b")
        self.assertEqual(code, 1)
        self.assertIn("0.0391% of pixels differ between two runs", text)

        Captures(self.root / "c").add("noon", pixels).add("extra", pixels)
        code, text = run("determinism", self.root / "a", self.root / "c")
        self.assertEqual(code, 1)
        self.assertIn("extra@64x40.png: only in", text)

    def test_luma_checks_means_spread_and_shifts(self):
        day = image(64, 40, SKY, [(0, 26, 64, 14, EARTH)])
        night = image(64, 40, (11, 16, 38), [(0, 26, 64, 14, (42, 29, 21))])
        spec = self.spec({"luma": {"shots": {"noon": {"mean": [0.4, 0.7], "min_spread": 0.05}, "night": {"mean": [0.02, 0.2]}},
                                   "shifts": [{"from": "noon", "to": "night", "min": 0.2}]}})
        Captures(self.root / "good").add("noon", day).add("night", night)
        code, text = run("luma", self.root / "good", "--spec", spec)
        self.assertEqual(code, 0, text)
        self.assertIn("luma shift", text)

        Captures(self.root / "flat").add("noon", day).add("night", day)   # night never darkens
        code, text = run("luma", self.root / "flat", "--spec", spec)
        self.assertEqual(code, 1)
        self.assertIn("night@64x40: mean luma", text)
        self.assertIn("luma shift 0.0 below 0.2", text)

        Captures(self.root / "blank").add("noon", image(64, 40, (140, 140, 140))).add("night", night)
        code, text = run("luma", self.root / "blank", "--spec", spec)
        self.assertEqual(code, 1)
        self.assertIn("luma spread 0.0 below 0.05", text)

        Captures(self.root / "missing").add("noon", day)
        self.assertIn("night: no capture", run("luma", self.root / "missing", "--spec", spec)[1])
        code, text = run("luma", self.root / "good")           # no spec: measure and report
        self.assertEqual(code, 0)
        self.assertIn("night@64x40: mean luma 0.0849", text)
        self.assertEqual(run("chroma", self.root / "good")[0], 2)

    def test_luma_values(self):
        self.assertEqual(grade.luma_stats(bytes([255, 255, 255] * 100)), {"mean": 1.0, "spread": 0.0})
        self.assertEqual(grade.luma_stats(bytes([0, 0, 0] * 50 + [255, 255, 255] * 50)), {"mean": 0.5, "spread": 0.5})
        self.assertAlmostEqual(grade.luma_stats(bytes([255, 0, 0] * 10))["mean"], 0.2126, places=4)

    def test_chroma_measures_a_hue_shift_and_fails_without_one(self):
        noon, dusk = image(64, 40, SKY), image(64, 40, (242, 162, 87))
        spec = self.spec({"chroma": {"shifts": [{"from": "noon", "to": "dusk", "min": 0.02}]}})
        Captures(self.root / "good").add("noon", noon).add("dusk", dusk)
        code, text = run("chroma", self.root / "good", "--spec", spec)
        self.assertEqual(code, 0, text)
        Captures(self.root / "flat").add("noon", noon).add("dusk", noon)
        code, text = run("chroma", self.root / "flat", "--spec", spec)
        self.assertEqual(code, 1)
        self.assertIn("chromaticity shift 0.0 below 0.02", text)
        # A grey of any brightness sits at the white point.
        for level in (40, 128, 250):
            u, v = grade.chromaticity(bytes([level] * 300))
            self.assertAlmostEqual(u, 0.1978, places=3)
            self.assertAlmostEqual(v, 0.4683, places=3)
        self.assertEqual(grade.chromaticity(bytes(300)), (0.1978, 0.4683))

    def test_motion_needs_a_tenth_of_a_percent_of_pixels(self):
        before = image(100, 100, SKY)
        write_png(self.root / "before.png", 100, 100, 3, before)
        write_png(self.root / "moved.png", 100, 100, 3, image(100, 100, SKY, [(10, 10, 5, 2, EARTH)]))     # 10 px = 0.1%
        write_png(self.root / "still.png", 100, 100, 3, image(100, 100, SKY, [(10, 10, 9, 1, EARTH)]))     # 9 px = 0.09%
        write_png(self.root / "drift.png", 100, 100, 3, image(100, 100, (115, 181, 232)))                   # every pixel +4
        code, text = run("motion", self.root / "before.png", self.root / "moved.png")
        self.assertEqual(code, 0, text)
        self.assertIn("0.100% of pixels changed", text)
        code, text = run("motion", self.root / "before.png", self.root / "still.png")
        self.assertEqual(code, 1)
        self.assertIn("0.090% of pixels changed, need 0.1%", text)
        self.assertEqual(run("motion", self.root / "before.png", self.root / "drift.png")[0], 1, "a slow drift is not motion")
        self.assertEqual(run("motion", self.root / "before.png", self.root / "drift.png", "--tolerance", "2")[0], 0)
        self.assertEqual(run("motion", self.root / "before.png", self.root / "moved.png", "--min", "0.01")[0], 1)

    def test_motion_reads_a_route_record(self):
        route = self.root / "route"
        (route / "frames").mkdir(parents=True)
        write_png(route / "frames/000-before.png", 100, 100, 3, image(100, 100, SKY))
        write_png(route / "frames/000-after.png", 100, 100, 3, image(100, 100, SKY, [(0, 0, 20, 20, EARTH)]))
        write_png(route / "frames/001-before.png", 100, 100, 3, image(100, 100, SKY))
        write_png(route / "frames/001-after.png", 100, 100, 3, image(100, 100, SKY))
        steps = [{"i": 0, "ok": True, "action": {"type": "release"}, "frame_before": "frames/000-before.png", "frame_after": "frames/000-after.png"},
                 {"i": 1, "ok": True, "action": {"type": "hold"}, "frame_before": "frames/001-before.png", "frame_after": "frames/001-after.png"},
                 {"i": 2, "ok": False, "action": {"type": "release"}}]
        (route / "record.json").write_text(json.dumps({"steps": steps}))
        code, text = run("motion", route)
        self.assertEqual(code, 1)
        self.assertIn('ok   step 0 {"type": "release"}: 4.000% of pixels changed', text)
        self.assertIn('FAIL step 1 {"type": "hold"}: 0.000% of pixels changed, need 0.1%', text)
        (route / "record.json").write_text(json.dumps({"steps": steps[2:]}))
        self.assertEqual(run("motion", route)[0], 2)

    def test_overlap_flags_overlap_offscreen_clipping_and_opaque_share(self):
        scene = {"viewport": [390, 844], "text_scale": 1, "ui": [
            {"id": "hud", "rect": [12, 12, 300, 40], "opaque": False},
            {"id": "hud-water", "rect": [12, 12, 90, 40], "opaque": True, "parent": "hud"},
            {"id": "hud-field", "rect": [110, 12, 90, 40], "opaque": True, "parent": "hud"},
            {"id": "prompt", "rect": [12, 60, 366, 50], "opaque": True},
            {"id": "btn-release", "rect": [12, 780, 110, 44], "opaque": True},
            {"id": "btn-hold", "rect": [122.5, 780, 80, 44], "opaque": True},   # touching within tolerance
        ]}
        self.assertEqual(grade.ui_problems(scene), [])

        bad = json.loads(json.dumps(scene))
        bad["ui"][3]["rect"] = [180, 24, 420, 50]                    # over the HUD and off the right edge
        bad["ui"][4]["clipped"] = True
        bad["ui"][5]["overflow"] = True
        problems = grade.ui_problems(bad)
        self.assertIn("prompt leaves the 390x844 viewport (rect 180,24 420x50)", problems)
        self.assertIn("hud overlaps prompt", problems)
        self.assertIn("hud-field overlaps prompt", problems)
        self.assertIn("btn-release clips its content", problems)
        self.assertIn("btn-hold content overflows its box", problems)
        self.assertNotIn("hud overlaps hud-water", problems)

        tooltip = json.loads(json.dumps(scene))
        tooltip["ui"].append({"id": "tip", "rect": [20, 20, 60, 20], "opaque": False, "allow_overlap": True})
        self.assertEqual(grade.ui_problems(tooltip), [])

        heavy = {"viewport": [100, 100], "text_scale": 1, "ui": [{"id": "panel", "rect": [0, 0, 100, 30], "opaque": True}]}
        self.assertEqual(grade.ui_problems(heavy), ["opaque UI covers 30.0% of the viewport, limit 25%"])
        heavy["text_scale"] = 2
        self.assertEqual(grade.ui_problems(heavy), [], "the opaque share is judged at 100% text")

        blank = image(390, 844, SKY)
        Captures(self.root / "good").add("noon", blank, (390, 844), scene["ui"])
        Captures(self.root / "bad").add("noon", blank, (390, 844), bad["ui"], text_scale=2)
        self.assertEqual(run("overlap", self.root / "good")[0], 0)
        code, text = run("ui-overlap", self.root / "bad")
        self.assertEqual(code, 1)
        self.assertIn("FAIL noon@390x844@t200: hud overlaps prompt", text)

    def test_contrast_uses_declared_colours_and_measures_text_over_the_scene(self):
        self.assertAlmostEqual(grade.contrast_ratio((0, 0, 0), (255, 255, 255)), 21.0, places=2)
        self.assertAlmostEqual(grade.contrast_ratio((119, 119, 119), (255, 255, 255)), 4.48, places=2)
        scene = image(200, 100, SKY, [(0, 60, 200, 40, EARTH)] + [(20 + 6 * i, 70, 3, 14, (246, 239, 224)) for i in range(12)])
        ui = [
            {"id": "chip", "rect": [10, 10, 80, 24], "text": "Water 4", "font_px": 16, "font_weight": 400, "color": list(INK), "background": list(PAPER)},
            {"id": "goal", "rect": [16, 66, 120, 22], "text": "Water the field", "font_px": 16, "font_weight": 400, "color": [246, 239, 224], "background": None},
            {"id": "canvas-label", "rect": [16, 66, 120, 22], "text": "drawn in the canvas"},
            {"id": "frame", "rect": [0, 0, 200, 100]},
        ]
        Captures(self.root / "good").add("noon", scene, (200, 100), ui)
        code, text = run("contrast", self.root / "good")
        self.assertEqual(code, 0, text)

        grey = [{"id": "prompt", "rect": [10, 10, 80, 24], "text": "Press Release", "font_px": 16, "font_weight": 400, "color": [134, 134, 134], "background": [154, 154, 154]},
                {"id": "goal", "rect": [16, 66, 120, 22], "text": "Water the field", "font_px": 16, "font_weight": 400, "color": [93, 67, 50], "background": None},
                {"id": "title", "rect": [10, 40, 80, 30], "text": "Sluice", "font_px": 24, "font_weight": 400, "color": [119, 119, 119], "background": [255, 255, 255]}]
        Captures(self.root / "bad").add("noon", scene, (200, 100), grey)
        code, text = run("contrast", self.root / "bad")
        self.assertEqual(code, 1)
        self.assertIn("prompt contrast 1.29:1 below 4.5:1 (text rgb(134, 134, 134) on rgb(154, 154, 154), 16 px)", text)
        self.assertIn("goal contrast 1.25:1 below 4.5:1 (text rgb(93, 67, 50) on rgb(77, 53, 38), 16 px)", text)
        self.assertNotIn("title", text, "24 px text needs 3:1")
        self.assertEqual(run("contrast", self.root / "bad", "--large-min", "4.5")[0], 1)

        # WCAG exempts an inactive control: a disabled button's faded label is not a failure
        faded = [dict(grey[0], disabled=True), grey[2]]
        Captures(self.root / "disabled").add("noon", scene, (200, 100), faded)
        self.assertEqual(run("contrast", self.root / "disabled")[0], 0)

        Captures(self.root / "none").add("noon", scene, (200, 100), [{"id": "frame", "rect": [0, 0, 200, 100]}])
        self.assertEqual(run("contrast", self.root / "none")[0], 2)

    def test_usage_errors_exit_two(self):
        self.assertEqual(run("overlap", self.root / "nowhere")[0], 2)
        (self.root / "empty").mkdir()
        self.assertEqual(run("overlap", self.root / "empty")[0], 2)
        code, text = run("--json", "motion", self.fixture_pair()[0], self.fixture_pair()[1])
        self.assertEqual(json.loads(text)["grader"], "motion")

    def fixture_pair(self):
        return KIT / "fixtures/diff/baseline/gate.png", KIT / "fixtures/diff/changed/gate.png"

    def test_shared_pngio_reads_filtered_rows(self):
        width, height, channels = 7, 5, 3
        pixels = bytes((x * 31 + 17) & 255 for x in range(width * height * channels))
        size = width * channels

        def paeth(a, b, c):
            p = a + b - c
            pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
            return a if pa <= pb and pa <= pc else b if pb <= pc else c

        raw = bytearray()
        for y in range(height):
            kind = y % 5
            raw.append(kind)
            for x in range(size):
                left = pixels[y * size + x - channels] if x >= channels else 0
                up = pixels[(y - 1) * size + x] if y else 0
                corner = pixels[(y - 1) * size + x - channels] if y and x >= channels else 0
                predicted = (0, left, up, (left + up) >> 1, paeth(left, up, corner))[kind]
                raw.append((pixels[y * size + x] - predicted) & 255)
        path = self.root / "filtered.png"
        path.write_bytes(SIGNATURE + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
                         + chunk(b"IDAT", zlib.compress(bytes(raw))) + chunk(b"IEND", b""))
        self.assertEqual(read_png(path), (width, height, channels, pixels))
        write_png(self.root / "plain.png", width, height, channels, pixels)
        self.assertEqual(read_png(self.root / "plain.png")[3], pixels)


if __name__ == "__main__":
    unittest.main()
