"""Catalog fit map: every orderable car, its clashes, and the placement check."""

import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
import coachworks

BIN = os.getenv("BOTTY_SHOP_BIN", str(ROOT / "target/debug/botty-shop"))

# The steering lock the fit map assumes is the one the game client drives with.
client = (ROOT / "demos/godot/track/track.gd").read_text()
lock = re.search(r"Basis\(Vector3\.UP,steer\*([0-9.]+)", client)
assert lock and float(lock.group(1)) == coachworks.STEER_MAX_RAD, lock

with tempfile.TemporaryDirectory() as tmp:
    p = Path(tmp) / "van"
    coachworks.prepare("panel-van", p)

    def cli(*args, ok=True):
        q = subprocess.run([BIN, "--project", p, *args], capture_output=True, text=True)
        assert (q.returncode == 0) == ok, (args, q.stderr)
        return json.loads(q.stdout) if ok else q

    first = cli("fit-map")
    assert cli("fit-map") == first, "the fit map is deterministic"
    by_code = {}
    for f in first["findings"]:
        by_code.setdefault(f["code"], []).append(f)

    # The released van's own front tire reaches into its arch at full lock.
    assert not first["base_fits"]
    assert {(f["path"], f["part"]) for f in by_code["base-clash"]} == {
        ("WheelFL__Tire", "tire.herringbone@1"),
        ("WheelFR__Tire", "tire.herringbone@1"),
    }
    rows = {(o["path"], o["part"]): o for o in first["options"]}
    assert not rows[("WheelFL__Tire", "tire.herringbone@1")]["fits"]
    slick = rows[("WheelFL__Tire", "tire.slick@1")]
    assert slick["fits"] and slick["best_clearance_mm"] > 15
    assert slick["witness"]["WheelFL__Tire"] == "tire.slick@1"
    assert 0 < int(first["fitting"]) < int(first["orderable"])
    # Every exclusion it proposes removes a clash it found.
    clashes = {(f["path"], f["part"], f["obstacle"], f["against"]) for f in by_code["clash"]}
    for rule in first["proposed_exclusions"]:
        ((o, x),) = rule["when"].items()
        ((path, part),) = rule["excludes"].items()
        assert (path, part, o, x) in clashes

    # A wheel assembly may not be ordered onto another hub.
    assert {(f["path"], f["assembly"]) for f in by_code["duplicate-placement"]} >= {
        ("WheelFL", "wheel.panel-van-rr@1")
    }
    q = cli("check", "panel-van", "--set", "WheelFL=wheel.panel-van-rr@1", ok=False)
    report = json.loads(q.stdout)
    assert [v["code"] for v in report["violations"]] == ["duplicate-placement"] * 2, report

    # Slowing the steering revives the released tire: the lock is what bites.
    c = json.loads((p / "botty.json").read_text())
    for slot in ("WheelFL", "WheelFR"):
        c["motion"][slot]["steer_max_rad"] = 0.30
    (p / "botty.json").write_text(json.dumps(c))
    slower = cli("fit-map")
    assert slower["base_fits"], [f for f in slower["findings"] if f["code"] == "base-clash"]
print("fit map ok")
