"""Catalog fit map: every orderable car, its clashes, and the placement check."""

import hashlib
import json
import os
from pathlib import Path
import re
import shutil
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
        q = subprocess.run([BIN, "--project", p, "--json", *args], capture_output=True, text=True)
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
    # Every rule it proposes excludes a clash it found.
    clashes = {(f["path"], f["part"], f["obstacle"], f["against"]) for f in by_code["clash"]}
    for rule in first["proposed_rules"].values():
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

    # A known-bad part must come out dead everywhere: a supplier tire with the stock
    # bead and width and a 544 mm radius (tools/coachworks/arch_tire.mjs).
    shutil.copy(ROOT / "tests/fixtures/oversize-tire.glb", p / "parts/oversize-tire.glb")
    c = json.loads((p / "botty.json").read_text())
    c["parts"]["tire.oversize@1"] = {"kind": "tire", "source": {"type": "whole", "file": "parts/oversize-tire.glb"}}
    c["pins"]["parts/oversize-tire.glb"] = hashlib.sha256((p / "parts/oversize-tire.glb").read_bytes()).hexdigest()
    (p / "botty.json").write_text(json.dumps(c))
    challenged = cli("fit-map")
    rows = {(o["path"], o["part"]): o for o in challenged["options"]}
    for hub in ("WheelFL", "WheelFR", "WheelRL", "WheelRR"):
        row = rows[(hub + "__Tire", "tire.oversize@1")]
        assert not row["fits"] and row["best_clearance_mm"] < -50, row
    assert challenged["fitting"] == first["fitting"], "a dead option adds no fitting cars"

    # The composer and an unrelated overlap test agree with every prediction they check.
    replayed = cli("fit-map", "--replay")
    assert replayed["replays"] and all(r["agrees"] for r in replayed["replays"]), replayed["replays"]

    # Writing the proposed rules closes the offer: every orderable car fits, and the
    # released van's own order is now refused until its front tires change.
    ruled = cli("fit-map", "--write-rules")
    assert ruled["orderable"] == ruled["fitting"] == first["fitting"], (ruled["orderable"], ruled["fitting"], first["fitting"], ruled["proposed_rules"], ruled.get("catalog"))
    assert not ruled["proposed_rules"] and not ruled["base_fits"]
    q = cli("check", "panel-van", ok=False)
    assert {v["code"] for v in json.loads(q.stdout)["violations"]} == {"excluded-option"}
    cli("check", "panel-van", "--set", "WheelFL__Tire=tire.slick@1", "--set", "WheelFR__Tire=tire.slick@1")
    c = json.loads((p / "botty.json").read_text())
    c.pop("rules")
    (p / "botty.json").write_text(json.dumps(c))

    # A rule with a mistyped position would never fire; the catalog check says so.
    c = json.loads((p / "botty.json").read_text())
    c["rules"] = {"typo": {"when": {"Body": "body.panel-van@1"}, "excludes": {"WheelFL__Tyre": "tire.slick@1"}}}
    (p / "botty.json").write_text(json.dumps(c))
    inert = cli("fit-map")["catalog"]
    assert [(v["code"], v["path"]) for v in inert] == [("inert-rule", "rules.typo")], inert
    c.pop("rules")
    c["trims"]["broken"] = {"select": {"Equipment__Front": "front.missing@1"}}
    (p / "botty.json").write_text(json.dumps(c))
    assert [v["code"] for v in cli("fit-map")["catalog"]] == ["trim-invalid"]
    c["trims"].pop("broken")
    (p / "botty.json").write_text(json.dumps(c))

    # Slowing the steering revives the released tire: the lock is what bites.
    c = json.loads((p / "botty.json").read_text())
    for slot in ("WheelFL", "WheelFR"):
        c["motion"][slot]["steer_max_rad"] = 0.30
    (p / "botty.json").write_text(json.dumps(c))
    slower = cli("fit-map")
    assert slower["base_fits"], [f for f in slower["findings"] if f["code"] == "base-clash"]
print("fit map ok")
