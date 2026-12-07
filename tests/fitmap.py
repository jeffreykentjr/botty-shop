"""Catalog fit map: every orderable car, its clashes, and the placement check.

    python3 tests/fitmap.py         # the panel van with a short parts shelf
    python3 tests/fitmap.py --full  # the panel van with the whole Coachworks shelf

The short shelf keeps the van's own parts and the alternatives every assertion below
names or depends on: a dead tire set that clashes with the body, a supplier tire
that also clashes with a front option, the tightest fit the replay picks, a fit
below the replay tolerance and an interface revision. It yields the same finding
codes, rule kinds and replayed cars as the full shelf. The full shelf sweeps every
part in kits/coachworks through the fit worker; run it before a release and after
changing those parts, geometry/fit.mjs or src/fitmap.rs.
"""

import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
import keys  # noqa: E402 (local tools directory)

keys.isolate()
import coachworks

BIN = os.getenv("BOTTY_SHOP_BIN", str(ROOT / "target/debug/botty-shop"))
FULL = "--full" in sys.argv[1:]

# Alternatives the short shelf offers beside the van's own parts.
SHELF = {
    "tire.slick@1",  # fits with room to spare, and revives the van at full lock
    "tire.slick@2",  # a revision carrying a rim interface
    "tire.paddle@1",  # the tightest fit, which the replay rebuilds with front.billet@1
    "tire.diamond@1",  # dead in front, inside the replay tolerance at the rear
    "tire.plus-size@1",  # supplier tires the stock arches cannot take
    "tire.oversize@1",
    "rim.clover@1",
    "front.billet@1",
    "front.splitter@1",  # an exclusion rule against equipment, not the body
}


def shorten(project):
    """Drop every part the van neither uses nor offers on the short shelf."""
    c = json.loads((project / "botty.json").read_text())
    used = {child["part"] for a in c["assemblies"].values() for child in a["children"].values()}
    used.add(c["base"]["Body"])
    c["parts"] = {r: part for r, part in c["parts"].items() if r in used | SHELF}
    files = {part["source"]["file"] for part in c["parts"].values()}
    for path in set(c["pins"]) - files:
        (project / path).unlink()
    c["pins"] = {path: sha for path, sha in c["pins"].items() if path in files}
    (project / "botty.json").write_text(json.dumps(c, indent=2, sort_keys=True) + "\n")


# The steering lock the fit map assumes is the one the game client drives with.
client = (ROOT / "demos/godot/track/track.gd").read_text()
lock = re.search(r"Basis\(Vector3\.UP,steer\*([0-9.]+)", client)
assert lock and float(lock.group(1)) == coachworks.STEER_MAX_RAD, lock

with tempfile.TemporaryDirectory() as tmp:
    p = Path(tmp) / "van"
    coachworks.prepare("panel-van", p)
    if not FULL:
        shorten(p)
    keys.trust(p)

    def cli(*args, ok=True):
        q = subprocess.run([BIN, "--project", p, "--json", *args], capture_output=True, text=True)
        assert (q.returncode == 0) == ok, (args, q.stderr)
        return json.loads(q.stdout) if ok else q

    first = cli("fit-map")
    # The replay run maps the catalog again and must match the first run.
    replayed = cli("fit-map", "--replay")
    assert {k: v for k, v in replayed.items() if k != "replays"} == first, "the fit map is deterministic"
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

    # Known-bad parts must come out dead everywhere: the supplier's plus-size and
    # oversized tires keep the stock bead and width and grow the sidewall.
    for hub in ("WheelFL", "WheelFR", "WheelRL", "WheelRR"):
        for tire in ("tire.plus-size@1", "tire.oversize@1"):
            row = rows[(hub + "__Tire", tire)]
            assert not row["fits"] and row["best_clearance_mm"] < -40, row

    # The composer and an unrelated overlap test agree with every prediction they check.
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

    # A rule with a mistyped position would never fire, and a trim naming a missing
    # part never resolves; the catalog check names each once, and nothing else.
    c = json.loads((p / "botty.json").read_text())
    c["rules"] = {"typo": {"when": {"Body": "body.panel-van@1"}, "excludes": {"WheelFL__Tyre": "tire.slick@1"}}}
    c["trims"]["broken"] = {"select": {"Equipment__Front": "front.missing@1"}}
    (p / "botty.json").write_text(json.dumps(c))
    found = sorted((v["code"], v["path"]) for v in cli("fit-map")["catalog"])
    assert found == [("inert-rule", "rules.typo"), ("trim-invalid", "trims.broken")], found
    c.pop("rules")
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
